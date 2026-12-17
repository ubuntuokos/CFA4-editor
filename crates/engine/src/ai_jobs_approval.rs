//! The `ai.job.approve` audit chain (CFA4-AI-JOBS-001 WP5, D-G, D10).
//!
//! `ai.job.approve` is the human-only command that writes the person's decision into the session's
//! `cfa4-approval` ledger (`Session.approvals`) and into the `cfa4-audit` hash chain below
//! (`Session.ai_job_audit`).
//!
//! The editor does not link `cfa4-ai-jobs`: the F1-02 source gate forbids Cargo git sources, and
//! the cross-repo dependency is not allowed (D-I). The real `ApprovalPort` adapter therefore lives
//! with the loop host binding (WP8), not in this crate.

use serde_json::{Map, Value};

/// The hash chain of the `ai.job.approve` decisions, on the `cfa4-audit` rules: an event is a JSON
/// object with `seq`, `prev_hash`, `action`, the event's fields and `hash`
/// (`SHA-256("cfa4-audit/v1" || 0x00 || canonical bytes)` over every field except `hash`).
#[derive(Clone, Debug)]
pub struct AiJobAudit {
    seq: u64,
    prev_hash: String,
    events: Vec<Value>,
}

impl Default for AiJobAudit {
    fn default() -> Self {
        Self::new()
    }
}

impl AiJobAudit {
    /// A new chain at `seq = 1` with the genesis `prev_hash` of `cfa4-audit`.
    pub fn new() -> Self {
        Self { seq: 1, prev_hash: cfa4_audit::to_hex(&cfa4_audit::GENESIS_PREV_HASH), events: Vec::new() }
    }

    /// Appends the next event (`seq`, `prev_hash`, `action`, `fields`, `hash`) and returns it.
    /// Fields follow the `cfa4-audit` rules: only integers in the `int64` range, no floats.
    pub fn next(&mut self, action: &str, fields: Map<String, Value>) -> Result<Value, cfa4_audit::AuditError> {
        let mut event = Map::new();
        event.insert("seq".into(), Value::from(self.seq));
        event.insert("prev_hash".into(), Value::String(self.prev_hash.clone()));
        event.insert("action".into(), Value::String(action.to_owned()));
        for (key, value) in fields {
            event.insert(key, value);
        }
        let hash = cfa4_audit::event_hash(&Value::Object(event.clone()))?;
        let hex = cfa4_audit::to_hex(&hash);
        event.insert("hash".into(), Value::String(hex.clone()));
        self.seq = self.seq.saturating_add(1);
        self.prev_hash = hex;
        let event = Value::Object(event);
        self.events.push(event.clone());
        Ok(event)
    }

    /// Every event of the chain, in order.
    pub fn events(&self) -> &[Value] {
        &self.events
    }

    /// The last event, if any.
    pub fn last(&self) -> Option<&Value> {
        self.events.last()
    }
}
