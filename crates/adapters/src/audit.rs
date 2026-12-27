// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Canonical adapter lifecycle audit events (`crates/audit` hash).

use cfa4_audit::{event_hash, to_hex};
use serde_json::json;

use crate::error::AdapterError;
use crate::lifecycle::AdapterState;

/// One successful or rejected state change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterAuditEvent {
    pub adapter_id: String,
    pub from_state: AdapterState,
    pub to_state: AdapterState,
    pub reason: String,
    pub canonical_hash: String,
}

/// Build a deterministic audit event. The hash covers the canonical JSON of the other fields.
pub fn make_event(adapter_id: &str, from_state: AdapterState, to_state: AdapterState, reason: &str) -> Result<AdapterAuditEvent, AdapterError> {
    let body = json!({
        "schema_ver": 1,
        "type": "adapter.state_changed",
        "adapter_id": adapter_id,
        "from_state": from_state.as_str(),
        "to_state": to_state.as_str(),
        "reason": reason,
    });
    let hash = event_hash(&body).map_err(|e| AdapterError::SchemaInvalid(e.to_string()))?;
    Ok(AdapterAuditEvent { adapter_id: adapter_id.to_string(), from_state, to_state, reason: reason.to_string(), canonical_hash: to_hex(&hash) })
}

/// Recompute the hash of an event; used by tests to prove determinism.
pub fn hash_event(event: &AdapterAuditEvent) -> Result<String, AdapterError> {
    Ok(make_event(&event.adapter_id, event.from_state, event.to_state, &event.reason)?.canonical_hash)
}
