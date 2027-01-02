//! What the Inference Runtime views read and the two cache actions they offer
//! (CFA4-MODEL-RUNTIME-MANAGER-001 MR-13): `aiRuntime.overview`, `aiRuntime.cacheDelete` and
//! `aiRuntime.cacheLimit`. The service owns the data; these only pass it on. Devices come from
//! `aiRuntime.devices`, models from `aiRuntime.models`.

use std::time::Duration;

use serde_json::{Value, json};

use crate::ai_runtime::call_service;
use crate::commands::{CommandSpec, always};
use crate::{Result, Session};

/// The overview reads the database; the cache actions also delete files.
const TIMEOUT: Duration = Duration::from_secs(10);

fn overview(_: &mut Session, _: &Value) -> Result<Value> {
    call_service("GET", "/v1/overview", None, TIMEOUT)
}

fn cache_delete(_: &mut Session, p: &Value) -> Result<Value> {
    let key = p.get("key").and_then(Value::as_str).filter(|k| !k.is_empty()).ok_or_else(|| crate::ai_runtime::coded("INVALID_REQUEST", "`key` is required"))?;
    call_service("POST", "/v1/cache/delete", Some(&json!({ "key": key })), TIMEOUT)
}

fn cache_limit(_: &mut Session, p: &Value) -> Result<Value> {
    let limit = p
        .get("limitBytes")
        .and_then(Value::as_u64)
        .ok_or_else(|| crate::ai_runtime::coded("INVALID_REQUEST", "`limitBytes` must be a whole number of bytes"))?;
    call_service("POST", "/v1/cache/limit", Some(&json!({ "limit_bytes": limit })), TIMEOUT)
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        spec("aiRuntime.overview", "AI Runtime Overview", "{}", overview),
        spec("aiRuntime.cacheDelete", "Delete AI Cache Entry", r#"{"key":str}"#, cache_delete),
        spec("aiRuntime.cacheLimit", "Limit AI Cache Size", r#"{"limitBytes":int}"#, cache_limit),
    ]
}
