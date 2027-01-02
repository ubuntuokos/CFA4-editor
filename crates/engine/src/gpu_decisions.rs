//! `gpuDecisions.*` (CFA4-DONOR-UPSTASH-WORKFLOW-001 9.1, UI-3): the GPU-decision registry of the
//! AI service. The editor keeps no copy: every command asks the running `cfa4-ai-service`, which
//! reads the CFA4 database. Only a person may give a verdict on a proposed rule (R5.12).

use std::time::Duration;

use serde_json::{Value, json};

use crate::ai_runtime::call_service;
use crate::commands::{CommandSpec, always, str_p, u64_p};
use crate::{EngineError, Result, Session};

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
/// An export walks the whole registry.
const EXPORT_TIMEOUT: Duration = Duration::from_secs(600);

fn refused(message: &str) -> EngineError {
    crate::ai_runtime::coded("INVALID_REQUEST", message)
}

/// An id that goes into a query: nothing that would need percent-encoding.
fn id<'a>(p: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match str_p(p, key) {
        None => Ok(None),
        Some(v) if !v.is_empty() && v.len() <= 256 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b)) => Ok(Some(v)),
        Some(_) => Err(refused("not a decision id")),
    }
}

fn list(_: &mut Session, p: &Value) -> Result<Value> {
    let mut path = format!("/v1/gpu/decisions?limit={}", u64_p(p, "limit").unwrap_or(50).clamp(1, 100));
    if let Some(before) = id(p, "before")? {
        path.push_str("&before=");
        path.push_str(before);
    }
    call_service("GET", &path, None, HTTP_TIMEOUT)
}

fn get(_: &mut Session, p: &Value) -> Result<Value> {
    let id = id(p, "id")?.ok_or_else(|| refused("`id` is required"))?;
    call_service("GET", &format!("/v1/gpu/decisions?id={id}"), None, HTTP_TIMEOUT)
}

fn experience(_: &mut Session, _: &Value) -> Result<Value> {
    call_service("GET", "/v1/gpu/experience", None, HTTP_TIMEOUT)
}

fn policies(_: &mut Session, _: &Value) -> Result<Value> {
    call_service("GET", "/v1/gpu/policies", None, HTTP_TIMEOUT)
}

/// `human_only` (R5.12, ADR 0026): only the GUI's own user-gesture path reaches this.
fn decide_policy(_: &mut Session, p: &Value) -> Result<Value> {
    let field = |key: &str| str_p(p, key).filter(|v| !v.trim().is_empty()).ok_or_else(|| refused(&format!("`{key}` is required")));
    let action = field("action")?;
    if !matches!(action, "approve" | "reject" | "revoke") {
        return Err(refused("`action` is approve, reject or revoke"));
    }
    let body = json!({"candidate_id": field("candidateId")?, "action": action, "reason": field("reason")?});
    call_service("POST", "/v1/gpu/policies/decide", Some(&body), HTTP_TIMEOUT)
}

fn export(_: &mut Session, p: &Value) -> Result<Value> {
    let folder = str_p(p, "folder").filter(|v| std::path::Path::new(v).is_absolute()).ok_or_else(|| refused("`folder` must be an absolute path"))?;
    call_service("POST", "/v1/gpu/export", Some(&json!({"folder": folder})), EXPORT_TIMEOUT)
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        spec("gpuDecisions.list", "List GPU Decisions", r#"{"before"?:str,"limit"?:u64=50}"#, list),
        spec("gpuDecisions.get", "GPU Decision Details", r#"{"id":str}"#, get),
        spec("gpuDecisions.experience", "GPU Decision Experience", "{}", experience),
        spec("gpuDecisions.policies", "List GPU Rules", "{}", policies),
        spec("gpuDecisions.decidePolicy", "Decide GPU Rule", r#"{"candidateId":str,"action":"approve|reject|revoke","reason":str}"#, decide_policy),
        spec("gpuDecisions.export", "Export GPU Decisions", r#"{"folder":str}"#, export),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{EngineError, Session};

    #[test]
    fn a_verdict_on_a_gpu_rule_is_human_only() {
        let mut s = Session::default();
        let params = json!({"candidateId": "r", "action": "approve", "reason": "seen"});
        let err = s.execute("gpuDecisions.decidePolicy", params).unwrap_err();
        assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
        assert!(crate::commands::is_human_only("gpuDecisions.decidePolicy"));
        assert!(!crate::commands::is_human_only("gpuDecisions.list"));
    }

    #[test]
    fn a_bad_request_never_reaches_the_service() {
        let mut s = Session::default();
        for (command, params) in [
            ("gpuDecisions.get", json!({})),
            ("gpuDecisions.get", json!({"id": "a b"})),
            ("gpuDecisions.list", json!({"before": "x&limit=9"})),
            ("gpuDecisions.export", json!({"folder": "relative"})),
        ] {
            let err = s.execute(command, params).unwrap_err().to_string();
            assert!(err.starts_with("AI_RUNTIME_INVALID_REQUEST: "), "{command}: {err}");
        }
    }
}
