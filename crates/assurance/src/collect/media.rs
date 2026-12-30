//! CAR-MEDIA-*: the media backends behind `cfa4-route` and the capability status file.

use serde_json::Value;

use super::{Recorder, blocked, not_applicable, not_tested};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

const STATUS_FILE: &str = "docs/audit/f7-media-capability-status.json";
/// Where a backend program may be started.
const BACKENDS: &[&str] = &["crates/ffmpeg/", "crates/gstreamer/", "crates/route/"];

/// The line where the unit tests of a Rust file begin.
fn test_start(clone: &Clone, path: &str) -> u64 {
    let start =
        clone.text(path).and_then(|t| t.lines().position(|l| l.trim_start().starts_with("#[cfg(test)]") || l.trim_start().starts_with("#[cfg(all(test")));
    start.map_or(u64::MAX, |i| u64::try_from(i).unwrap_or(u64::MAX))
}

fn test_path(path: &str) -> bool {
    path.split('/').any(|p| p == "tests" || p == "examples" || p == "benches" || p.ends_with("tests.rs") || p == "synth.rs")
}

/// CAR-MEDIA-001: a direct start of a backend program outside the backend crates fails. A text
/// search cannot prove that there is none, so a clean search is left to a person.
pub fn route_only(clone: &Clone) -> Result<Outcome, AssuranceError> {
    if !clone.files().any(|f| f.starts_with("crates/") && f.ends_with(".rs")) {
        return Ok(not_applicable("the repository has no crate"));
    }
    let pattern = r#"Command::new\([^)]*(ffmpeg|ffprobe|gst-launch)"#;
    let Some(found) = clone.grep(pattern, &["crates/*.rs", "apps/*.rs"]) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    let direct: Vec<String> = found
        .iter()
        .filter(|(path, line, _)| !test_path(path) && !BACKENDS.iter().any(|b| path.starts_with(b)) && *line <= test_start(clone, path))
        .map(|(path, line, _)| format!("{path}:{line}"))
        .collect();
    Ok(not_tested(
        Reason::ManualReview,
        if direct.is_empty() {
            "no direct start of a backend program was found; that every call goes through cfa4-route needs a person".to_owned()
        } else {
            format!("a person must judge these direct starts of a backend program: {}", direct.join(", "))
        },
    ))
}

/// CAR-MEDIA-002: every capability has a status and names evidence that exists.
pub fn capability_status(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    if !clone.has(STATUS_FILE) {
        return Ok(not_applicable("no media capability status file"));
    }
    let Some(value) = clone.text(STATUS_FILE).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return rec.fail("report", &clone.source(), STATUS_FILE, STATUS_FILE, "the file is not readable JSON");
    };
    let Some(capabilities) = value.get("capabilities").and_then(Value::as_object).filter(|c| !c.is_empty()) else {
        return rec.fail("report", &clone.source(), STATUS_FILE, STATUS_FILE, "the file lists no capability");
    };
    let mut problems = Vec::new();
    for (name, entry) in capabilities {
        if entry.get("status").and_then(Value::as_str).is_none_or(str::is_empty) {
            problems.push(format!("{name}: no status"));
        }
        match entry.get("evidence").and_then(Value::as_str) {
            Some(path) if clone.has(path) => {}
            Some(path) => problems.push(format!("{name}: evidence {path} does not exist")),
            None => problems.push(format!("{name}: no evidence")),
        }
    }
    rec.verdict("report", &clone.source(), &format!("{} capabilities", capabilities.len()), &problems, STATUS_FILE)
}
