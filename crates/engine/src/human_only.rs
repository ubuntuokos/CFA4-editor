//! ADR 0017 (R5.12): short-lived, single-use request-bound challenges and hash-chained audit
//! records for `human_only` commands.
//!
//! Every `human_only` command (`external.approval.decide`, `expr.approve`, `expr.revoke`,
//! `gate.review`, `gate.promote`, `gate.notApplicable`, ...) is refused on the shared entry point
//! (`Session::execute`, CLI, control channel, MCP). Only the GUI's own user-gesture path
//! (`Session::execute_human`) may run it, and only with a valid, unexpired, single-use challenge
//! issued by the engine and bound to the exact command id and canonical request parameters
//! (including `requestId` when present).
//!
//! Every attempt — accepted or refused — appends a hash-chained `HumanAuditEntry`, and every
//! refusal also records an Events/Inbox warning so the user sees attempted bypasses.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Default validity window of a single-use human-only challenge (ADR 0017 §5).
pub const CHALLENGE_TTL: Duration = Duration::from_secs(60);
/// Most unconsumed challenges kept in memory at once.
pub const MAX_PENDING_CHALLENGES: usize = 32;
/// Most audit entries retained in session memory.
pub const MAX_AUDIT_ENTRIES: usize = 512;

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// A short-lived, single-use challenge bound to one `human_only` command call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanChallenge {
    pub challenge: String,
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    pub request_hash: String,
    pub ttl_secs: u64,
}

/// One hash-chained audit record for a `human_only` command attempt (ADR 0017 §6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanAuditEntry {
    pub seq: u64,
    pub ts_utc: String,
    pub command: String,
    pub channel: String,
    pub outcome: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub request_hash: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

struct PendingChallenge {
    token: String,
    command: String,
    request_id: Option<String>,
    request_hash: String,
    expires_at: web_time::Instant,
}

/// Session-local state for `human_only` challenges and their hash-chained audit log.
pub struct HumanOnlyState {
    pending: Vec<PendingChallenge>,
    audit: Vec<HumanAuditEntry>,
    last_hash: String,
    next_seq: u64,
    token_nonce: u64,
}

impl Default for HumanOnlyState {
    fn default() -> Self {
        Self { pending: Vec::new(), audit: Vec::new(), last_hash: GENESIS_HASH.to_string(), next_seq: 1, token_nonce: 0 }
    }
}

fn canonicalize(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, Value> = map.iter().map(|(k, v)| (k, canonicalize(v))).collect();
            let mut out = serde_json::Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k.clone(), v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize).collect()),
        other => other.clone(),
    }
}

/// Canonical JSON representation (recursively sorted object keys) for request hashing.
pub fn canonical_json(value: &Value) -> String {
    serde_json::to_string(&canonicalize(value)).unwrap_or_default()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// SHA-256 hex digest of the canonical `(command, params)` request envelope.
pub fn request_hash(command: &str, params: &Value) -> String {
    let payload = canonical_json(&json!({"command": command, "params": params}));
    sha256_hex(payload.as_bytes())
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[allow(clippy::too_many_arguments)]
fn compute_entry_hash(seq: u64, ts_utc: &str, command: &str, channel: &str, outcome: &str, reason: Option<&str>, req_hash: &str, prev_hash: &str) -> String {
    let payload = canonical_json(&json!({
        "seq": seq,
        "tsUtc": ts_utc,
        "command": command,
        "channel": channel,
        "outcome": outcome,
        "reason": reason,
        "requestHash": req_hash,
        "prevHash": prev_hash,
    }));
    sha256_hex(payload.as_bytes())
}

impl HumanOnlyState {
    fn prune_expired(&mut self, now: web_time::Instant) {
        self.pending.retain(|p| now <= p.expires_at);
    }

    /// Issues a fresh single-use challenge bound to `command` and canonical `params`.
    pub fn issue(&mut self, command: &str, params: &Value, ttl: Duration) -> HumanChallenge {
        let now = web_time::Instant::now();
        self.prune_expired(now);
        let req_hash = request_hash(command, params);
        let request_id = params.get("requestId").and_then(Value::as_str).map(str::to_string);
        self.token_nonce = self.token_nonce.wrapping_add(1);
        let mut h = Sha256::new();
        h.update(uuid::Uuid::now_v7().as_bytes());
        h.update(RandomState::new().hash_one(self.token_nonce).to_le_bytes());
        h.update(RandomState::new().hash_one(&req_hash).to_le_bytes());
        h.update(self.token_nonce.to_le_bytes());
        h.update(req_hash.as_bytes());
        let digest = h.finalize();
        let mut token = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut token, "{b:02x}");
        }
        if self.pending.len() >= MAX_PENDING_CHALLENGES {
            self.pending.remove(0);
        }
        let expires_at = now.checked_add(ttl).unwrap_or(now);
        self.pending.push(PendingChallenge {
            token: token.clone(),
            command: command.to_string(),
            request_id: request_id.clone(),
            request_hash: req_hash.clone(),
            expires_at,
        });
        HumanChallenge { challenge: token, command: command.to_string(), request_id, request_hash: req_hash, ttl_secs: ttl.as_secs() }
    }

    /// Verifies and consumes `token` for `(command, params)`. Always single-use: a matched token
    /// is removed even when expired or bound to a different request.
    pub fn verify_and_consume(&mut self, command: &str, params: &Value, token: &str) -> std::result::Result<String, &'static str> {
        let now = web_time::Instant::now();
        if token.trim().is_empty() {
            self.prune_expired(now);
            return Err("missing challenge");
        }
        let Some(pos) = self.pending.iter().position(|p| ct_eq(p.token.as_bytes(), token.as_bytes())) else {
            self.prune_expired(now);
            return Err("unknown or already used challenge");
        };
        let entry = self.pending.remove(pos);
        self.prune_expired(now);
        if now > entry.expires_at {
            return Err("expired challenge");
        }
        let req_hash = request_hash(command, params);
        let req_id = params.get("requestId").and_then(Value::as_str);
        if entry.command != command || entry.request_hash != req_hash || entry.request_id.as_deref() != req_id {
            return Err("challenge does not match request");
        }
        Ok(req_hash)
    }

    /// Appends a hash-chained audit entry.
    pub fn record_audit(&mut self, command: &str, channel: &str, outcome: &str, reason: Option<String>, req_hash: String) -> HumanAuditEntry {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let now_dur = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default();
        let ts_utc = chrono::DateTime::from_timestamp(now_dur.as_secs().cast_signed(), now_dur.subsec_nanos())
            .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
            .unwrap_or_default();
        let prev_hash = self.last_hash.clone();
        let entry_hash = compute_entry_hash(seq, &ts_utc, command, channel, outcome, reason.as_deref(), &req_hash, &prev_hash);
        self.last_hash = entry_hash.clone();
        let entry = HumanAuditEntry {
            seq,
            ts_utc,
            command: command.to_string(),
            channel: channel.to_string(),
            outcome: outcome.to_string(),
            reason,
            request_hash: req_hash,
            prev_hash,
            entry_hash,
        };
        if self.audit.len() >= MAX_AUDIT_ENTRIES {
            self.audit.remove(0);
        }
        self.audit.push(entry.clone());
        entry
    }

    pub fn audit_entries(&self) -> &[HumanAuditEntry] {
        &self.audit
    }

    /// Verifies the internal hash chain of all retained audit entries.
    pub fn verify_audit_chain(&self) -> bool {
        let mut expected_prev: Option<&str> = None;
        for entry in &self.audit {
            if let Some(prev) = expected_prev {
                if entry.prev_hash != prev {
                    return false;
                }
            } else if entry.seq == 1 && entry.prev_hash != GENESIS_HASH {
                return false;
            }
            let recomputed = compute_entry_hash(
                entry.seq,
                &entry.ts_utc,
                &entry.command,
                &entry.channel,
                &entry.outcome,
                entry.reason.as_deref(),
                &entry.request_hash,
                &entry.prev_hash,
            );
            if recomputed != entry.entry_hash {
                return false;
            }
            expected_prev = Some(entry.entry_hash.as_str());
        }
        true
    }
}
