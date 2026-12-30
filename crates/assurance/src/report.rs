//! The JSON report (plan ch. 8): canonical bytes, with their own SHA-256. The same run always
//! gives the same bytes.

use serde_json::{Value, json};

use crate::{AssuranceError, Run, Status, sha256_hex};

pub const REPORT_SCHEMA: &str = "cfa4-assurance-report-v1";

/// The report object, including `sha256` over every other field.
pub fn report(run: &Run) -> Result<Value, AssuranceError> {
    let body = serde_json::to_value(run).map_err(|e| AssuranceError::Report(e.to_string()))?;
    let count = |status: Status| run.results.iter().filter(|r| r.outcome.status() == status).count();
    let mut report = json!({
        "schema": REPORT_SCHEMA,
        "status": run.status().as_str(),
        "release_readiness": run.release_readiness(),
        "summary": {
            "PASS": count(Status::Pass),
            "FAIL": count(Status::Fail),
            "BLOCKED": count(Status::Blocked),
            "NOT_TESTED": count(Status::NotTested),
            "NOT_APPLICABLE": count(Status::NotApplicable),
        },
        "run": body,
    });
    let digest = sha256_hex(&cfa4_audit::canonical_bytes(&report)?);
    if let Some(object) = report.as_object_mut() {
        object.insert("sha256".into(), Value::String(digest));
    }
    Ok(report)
}

/// Check the digest of a stored report.
pub fn verify(report: &Value) -> Result<(), AssuranceError> {
    let mut body = report.clone();
    let stored = body.as_object_mut().and_then(|o| o.remove("sha256"));
    match stored.as_ref().and_then(Value::as_str) {
        Some(stored) if stored == sha256_hex(&cfa4_audit::canonical_bytes(&body)?) => Ok(()),
        _ => Err(AssuranceError::Report("the report does not match its SHA-256".into())),
    }
}
