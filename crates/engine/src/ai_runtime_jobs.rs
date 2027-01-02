//! Model jobs of the AI service (CFA4-MODEL-RUNTIME-MANAGER-001 MR-25.5): `aiRuntime.jobStart`,
//! `jobStatus` and `jobCancel` pass to the running service, which plans, records and runs the job
//! and answers with its execution report.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::ai_runtime::{call_service, coded, new_token};
use crate::commands::{CommandSpec, always, bool_p};
use crate::{EngineError, Result, Session};

/// Starting hashes the model file and probes the hardware.
const START_TIMEOUT: Duration = Duration::from_secs(120);
const TIMEOUT: Duration = Duration::from_secs(5);

/// The job `jobStatus` answers about when the caller names none.
static LAST: Mutex<Option<String>> = Mutex::new(None);

fn text<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn required(p: &Value, key: &str) -> Result<Value> {
    p.get(key).cloned().ok_or_else(|| EngineError::Other(format!("`{key}` is required")))
}

fn start(s: &mut Session, p: &Value) -> Result<Value> {
    let model = text(p, "modelId").ok_or_else(|| EngineError::Other("`modelId` is required".into()))?;
    let job = match text(p, "jobId") {
        Some(id) => id.to_owned(),
        None => new_token()?.chars().take(32).collect(),
    };
    let device = text(p, "device").unwrap_or("cpu");
    // a GPU job runs only on cards that are reserved (CFA4-VRAMSHARE-001 WP-06)
    crate::ai_gpu::check(s);
    if device != "cpu" && !crate::ai_gpu::holds_cards(s) {
        return Err(coded("RESOURCE_REJECTED", "a GPU job needs the cards reserved: load an AI model first"));
    }
    let body = json!({
        "job_id": job,
        "model_id": model,
        "shape": required(p, "shape")?,
        "data": required(p, "data")?,
        "device": device,
        "allow_experimental": bool_p(p, "allowExperimental").unwrap_or(false),
    });
    let reply = call_service("POST", "/v1/jobs/start", Some(&body), START_TIMEOUT)?;
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(job);
    Ok(reply)
}

/// Without a `jobId`: the last started job, or `{"phase":"none"}`. The service is asked either way,
/// so a stopped or older service is reported as such.
fn status(_: &mut Session, p: &Value) -> Result<Value> {
    let named = text(p, "jobId").map(str::to_owned);
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let explicit = named.is_some();
    let job = named.or(last).unwrap_or_else(|| "none".into());
    match call_service("POST", "/v1/jobs/status", Some(&json!({"job_id": job})), TIMEOUT) {
        // A restarted service does not know the jobs of the one before.
        Err(e) if !explicit && e.to_string().starts_with("AI_RUNTIME_INVALID_REQUEST: ") => Ok(json!({"phase": "none"})),
        other => other,
    }
}

fn cancel(_: &mut Session, p: &Value) -> Result<Value> {
    let job = text(p, "jobId").ok_or_else(|| EngineError::Other("`jobId` is required".into()))?;
    call_service("POST", "/v1/jobs/cancel", Some(&json!({"job_id": job})), TIMEOUT)
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        spec(
            "aiRuntime.jobStart",
            "Start AI Model Job",
            r#"{"modelId":str,"shape":[int],"data":[float],"device"?:"cpu"|"cuda","allowExperimental"?:bool,"jobId"?:str}"#,
            start,
        ),
        spec("aiRuntime.jobStatus", "AI Model Job Status", r#"{"jobId"?:str}"#, status),
        spec("aiRuntime.jobCancel", "Cancel AI Model Job", r#"{"jobId":str}"#, cancel),
    ]
}
