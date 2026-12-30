//! CAR-SEC-*: known vulnerabilities, secrets, panics and suppressions.

use serde_json::Value;

use super::{Recorder, blocked, not_applicable, not_tested};
use crate::github::{GithubError, Transport, get_json};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

/// Secret formats that are specific enough to fail on. Each is an extended regular expression.
const SECRETS: &[(&str, &str)] = &[
    ("private key", r"^[[:space:]]*-----BEGIN ([A-Z]+ )?PRIVATE KEY-----"),
    ("GitHub token", r"gh[pousr]_[A-Za-z0-9]{36}"),
    ("GitHub fine-grained token", r"github_pat_[A-Za-z0-9_]{60,}"),
    ("AWS access key", r"(AKIA|ASIA)[0-9A-Z]{16}"),
    ("Slack token", r"xox[baprs]-[0-9]{10,}-[A-Za-z0-9-]{10,}"),
    ("Hugging Face token", r"hf_[A-Za-z0-9]{34}"),
    ("Anthropic key", r"sk-ant-[A-Za-z0-9_-]{40,}"),
];

/// CAR-SEC-002: no secret of a known format in `HEAD`. Only the place and the type are recorded.
pub fn no_secrets(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let mut problems = Vec::new();
    for (kind, pattern) in SECRETS {
        let Some(found) = clone.grep(pattern, &[]) else {
            return Ok(blocked(Reason::Partial, "git cannot search the clone"));
        };
        problems.extend(found.into_iter().map(|(path, line, _)| format!("{path}:{line} ({kind})")));
    }
    let kinds: Vec<&str> = SECRETS.iter().map(|(kind, _)| *kind).collect();
    rec.verdict("report", &clone.source(), &format!("HEAD searched for: {}", kinds.join(", ")), &problems, "secrets")
}

/// Open Dependabot alerts that have a fixed version; `Err` when the list cannot be read whole.
pub fn fixable_alerts(transport: &dyn Transport, repo: &str) -> Result<Vec<String>, Outcome> {
    // This list has no `page` parameter, so one full page is as much as is read.
    let value = get_json(transport, &format!("/repos/{repo}/dependabot/alerts?state=open&per_page=100")).map_err(|e| {
        let reason = if matches!(e, GithubError::Refused { .. }) { Reason::NoAccess } else { Reason::NoTool };
        blocked(reason, e.to_string())
    })?;
    let alerts = value.as_array().ok_or_else(|| blocked(Reason::Partial, "the alert list is not a list"))?;
    if alerts.len() >= 100 {
        return Err(blocked(Reason::Partial, "more alerts than the client reads"));
    }
    Ok(alerts
        .iter()
        .filter(|a| a.pointer("/security_vulnerability/first_patched_version/identifier").and_then(Value::as_str).is_some())
        .map(|a| {
            let number = a.get("number").and_then(Value::as_u64).unwrap_or_default();
            let package = a.pointer("/dependency/package/name").and_then(Value::as_str).unwrap_or("?");
            format!("alert {number}: {package}")
        })
        .collect())
}

/// CAR-SEC-003: Clippy is the existing analyzer, but it denies panics only in the crates that ask
/// for it, so its success alone is not a pass.
pub fn no_panics(clippy: Outcome) -> Outcome {
    match clippy {
        Outcome::Pass { .. } => not_tested(Reason::ManualReview, "Clippy passed; it denies unwrap, panic and unsafe only in the crates that ask for it"),
        other => other,
    }
}

const SUPPRESSION: &str = r"(#|//|/\*)[[:space:]]*(nosemgrep|nosec|cppcheck-suppress)";
const SOURCES: &[&str] = &[
    "*.py",
    "*.rs",
    "*.c",
    "*.cc",
    "*.cpp",
    "*.h",
    "*.hpp",
    "*.js",
    ":!vendor",
    ":!docs",
    ":!.semgrep",
    ":!scripts/ci/check-suppressions.py",
    ":!crates/assurance",
];

/// CAR-SEC-004: every suppression marker has `reason:` on its line, like `check-suppressions.py`.
pub fn suppressions(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Some(found) = clone.grep(SUPPRESSION, SOURCES) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    if clone.files().next().is_none() {
        return Ok(not_applicable("the repository has no file"));
    }
    let problems: Vec<String> = found
        .iter()
        .filter(|(.., text)| !text.split_once("reason:").is_some_and(|(_, why)| !why.trim().is_empty()))
        .map(|(path, line, _)| format!("{path}:{line}"))
        .collect();
    rec.verdict("report", &clone.source(), &format!("{} suppression(s)", found.len()), &problems, "suppressions")
}
