//! In-memory audit chain that uses the shared `cfa4-audit` canonical form and hash.
//!
//! This is **not** a second audit store: events are hashed with [`cfa4_audit::event_hash`] so a later
//! writer can append the same objects to the durable `cfa4_audit` chain. No database lives here.

use cfa4_audit::{GENESIS_PREV_HASH, event_hash, to_hex};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{CreativeError, Result};
use crate::ids::MAX_AUDIT;

/// One hashed audit event ready for the shared chain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    pub seq: u64,
    pub kind: String,
    pub actor: String,
    pub subject: String,
    pub prev_hash: String,
    pub hash: String,
    pub body: Value,
}

/// Append-only in-memory chain. Persistence is the caller's job through `cfa4_audit`.
#[derive(Clone, Debug, Default)]
pub struct AuditChain {
    events: Vec<AuditEvent>,
}

impl AuditChain {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> &[AuditEvent] {
        &self.events
    }

    /// Rebuilds a chain from stored events and verifies the hashes.
    pub fn restore(events: Vec<AuditEvent>) -> Result<Self> {
        if events.len() > MAX_AUDIT {
            return Err(CreativeError::new("CREATIVE_AUDIT_FULL", "the in-memory audit chain is full"));
        }
        let chain = Self { events };
        chain.verify()?;
        Ok(chain)
    }

    pub fn last_hash_hex(&self) -> String {
        self.events.last().map(|e| e.hash.clone()).unwrap_or_else(|| to_hex(&GENESIS_PREV_HASH))
    }

    /// Appends one event. `body` must be a JSON object without floats (audit rule).
    pub fn append(&mut self, kind: &str, actor: &str, subject: &str, body: Value) -> Result<&AuditEvent> {
        if self.events.len() >= MAX_AUDIT {
            return Err(CreativeError::new("CREATIVE_AUDIT_FULL", "the in-memory audit chain is full"));
        }
        if !body.is_object() {
            return Err(CreativeError::new("CREATIVE_AUDIT_BODY", "the audit body must be a JSON object"));
        }
        let seq = self.events.len() as u64;
        let prev = self.last_hash_hex();
        let mut event = json!({
            "seq": seq,
            "kind": kind,
            "actor": actor,
            "subject": subject,
            "prev_hash": prev,
            "body": body,
        });
        let hash = event_hash(&event).map_err(|e| CreativeError::new(e.code(), e.to_string()))?;
        let hash_hex = to_hex(&hash);
        if let Value::Object(map) = &mut event {
            map.insert("hash".into(), Value::String(hash_hex.clone()));
        }
        self.events.push(AuditEvent {
            seq,
            kind: kind.to_string(),
            actor: actor.to_string(),
            subject: subject.to_string(),
            prev_hash: prev,
            hash: hash_hex,
            body,
        });
        self.events.last().ok_or_else(|| CreativeError::new("CREATIVE_AUDIT_FULL", "the event vanished"))
    }

    /// Recomputes every hash and checks the `prev_hash` links.
    pub fn verify(&self) -> Result<()> {
        let mut prev = to_hex(&GENESIS_PREV_HASH);
        for (i, ev) in self.events.iter().enumerate() {
            if ev.seq != i as u64 {
                return Err(CreativeError::new("CREATIVE_AUDIT_SEQ", format!("event {i} has seq {}", ev.seq)));
            }
            if ev.prev_hash != prev {
                return Err(CreativeError::new("CREATIVE_AUDIT_CHAIN", format!("event {i} prev_hash does not match")));
            }
            let value = json!({
                "seq": ev.seq,
                "kind": ev.kind,
                "actor": ev.actor,
                "subject": ev.subject,
                "prev_hash": ev.prev_hash,
                "body": ev.body,
                "hash": ev.hash,
            });
            let hash = event_hash(&value).map_err(|e| CreativeError::new(e.code(), e.to_string()))?;
            if to_hex(&hash) != ev.hash {
                return Err(CreativeError::new("CREATIVE_AUDIT_HASH", format!("event {i} hash does not match")));
            }
            prev = ev.hash.clone();
        }
        Ok(())
    }
}
