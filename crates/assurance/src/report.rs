//! The JSON report (plan ch. 8): canonical bytes, with their own SHA-256. The same run always
//! gives the same bytes.

use serde_json::{Value, json};

use chrono::{DateTime, TimeDelta, Utc};

use crate::{AssuranceError, RuleSet, Run, Status, sha256_hex};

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

/// The results of a stored report whose `PASS` has expired at `now`, as `rule scope`. The report
/// itself is not changed.
pub fn expired(report: &Value, rules: &RuleSet, now: DateTime<Utc>) -> Vec<String> {
    let started = report.pointer("/run/started_at").and_then(Value::as_str).and_then(|t| DateTime::parse_from_rfc3339(t).ok());
    let results = report.pointer("/run/results").and_then(Value::as_array);
    results
        .into_iter()
        .flatten()
        .filter(|r| r.get("status").and_then(Value::as_str) == Some("PASS"))
        .filter_map(|r| {
            let id = r.get("rule_id").and_then(Value::as_str)?;
            let limit = TimeDelta::try_hours(rules.get(id).ok()?.max_age_hours?.into())?;
            // An unreadable start time cannot prove that the result is still young.
            let old = started.is_none_or(|at| now.signed_duration_since(at) > limit);
            old.then(|| format!("{id} {}", r.get("scope").and_then(Value::as_str).unwrap_or_default()))
        })
        .collect()
}
