//! The result envelope and the report (plan, section 2.2 and 2.3), parsed strictly.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Result, SkillError, is_skill_id};

pub const RESULT_SCHEMA: &str = "cfa4.skillqa.result/1";
pub const REPORT_SCHEMA: &str = "cfa4.skillqa.report/1";

/// Bounds for hostile data.
pub const MAX_FINDINGS: usize = 10_000;
pub const MAX_CHECKS: usize = 64;
pub const MAX_TEXT: usize = 8_192;
pub const MAX_SHORT: usize = 256;

/// The quality-gate states (FINAL 1.1, section 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gate {
    #[serde(rename = "PASS")]
    Pass,
    #[serde(rename = "WARN")]
    Warn,
    #[serde(rename = "REVIEW")]
    Review,
    #[serde(rename = "BLOCK")]
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Coverage {
    Complete,
    Partial,
    None,
}

/// The registry state machine (FINAL 1.1, section 7; plus the `release` return to `validated`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Imported,
    Validated,
    Approved,
    Review,
    Blocked,
    Quarantined,
    Active,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Done,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub status: CheckStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub category: String,
    pub severity: Severity,
    pub file: String,
    #[serde(default)]
    pub line: Option<u32>,
    pub rationale: String,
    #[serde(default)]
    pub fix: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub schema: String,
    pub report_id: String,
    pub input_sha256: String,
    pub origin: String,
    pub policy_version: String,
    pub scanner_version: String,
    pub coverage: Coverage,
    pub incomplete: bool,
    pub gate: Gate,
    pub state: State,
    #[serde(default)]
    pub mandatory_checks: Vec<Check>,
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// UTC, RFC 3339 with a trailing `Z`.
    pub created_at: String,
}

fn invalid(msg: impl Into<String>) -> SkillError {
    SkillError::OutputInvalid(msg.into())
}

fn short(field: &str, s: &str) -> Result<()> {
    if s.len() > MAX_SHORT {
        return Err(invalid(format!("{field} is too long")));
    }
    Ok(())
}

impl Report {
    /// Parse and validate a report from untrusted JSON.
    pub fn from_value(v: &Value) -> Result<Report> {
        let r: Report = serde_json::from_value(v.clone()).map_err(|e| invalid(format!("report: {e}")))?;
        r.validate()?;
        Ok(r)
    }

    /// Fail-closed consistency rules: bounded sizes, and an incomplete or partial scan can never be
    /// PASS or WARN (FINAL 1.1, D3).
    pub fn validate(&self) -> Result<()> {
        if self.schema != REPORT_SCHEMA {
            return Err(invalid("unknown report schema"));
        }
        if !is_skill_id(&self.input_sha256) {
            return Err(invalid("input_sha256 is not a SHA-256 digest"));
        }
        for (f, s) in [
            ("report_id", &self.report_id),
            ("origin", &self.origin),
            ("policy_version", &self.policy_version),
            ("scanner_version", &self.scanner_version),
            ("created_at", &self.created_at),
        ] {
            short(f, s)?;
        }
        if self.report_id.is_empty() || self.report_id.contains(['/', '\\', '\0']) || self.report_id.contains("..") {
            return Err(invalid("report_id is not a plain name"));
        }
        if !self.created_at.ends_with('Z') {
            return Err(invalid("created_at is not UTC"));
        }
        if self.findings.len() > MAX_FINDINGS || self.mandatory_checks.len() > MAX_CHECKS {
            return Err(invalid("too many findings or checks"));
        }
        for f in &self.findings {
            short("finding.id", &f.id)?;
            short("finding.category", &f.category)?;
            short("finding.file", &f.file)?;
            if f.rationale.len() > MAX_TEXT || f.fix.len() > MAX_TEXT {
                return Err(invalid("finding text is too long"));
            }
        }
        let missing = self.mandatory_checks.iter().any(|c| c.status == CheckStatus::Missing);
        let weak = self.incomplete || self.coverage != Coverage::Complete || missing;
        if weak && matches!(self.gate, Gate::Pass | Gate::Warn) {
            return Err(invalid("an incomplete scan cannot be PASS or WARN"));
        }
        Ok(())
    }
}

/// The result envelope every skillqa verb prints (plan, section 2.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub schema: String,
    pub ok: bool,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub data: Value,
}

impl Envelope {
    pub fn parse(bytes: &[u8]) -> Result<Envelope> {
        let text = std::str::from_utf8(bytes).map_err(|_| invalid("not UTF-8"))?;
        let e: Envelope = serde_json::from_str(text).map_err(|e| invalid(format!("envelope: {e}")))?;
        if e.schema != RESULT_SCHEMA {
            return Err(invalid("unknown result schema"));
        }
        if !e.ok && e.code.as_deref().is_none_or(str::is_empty) {
            return Err(invalid("a failed result carries no code"));
        }
        if let Some(c) = &e.code
            && (c.len() > 64 || !c.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'))
        {
            return Err(invalid("error code is not a stable code"));
        }
        if e.detail.as_deref().is_some_and(|d| d.len() > MAX_TEXT) {
            return Err(invalid("detail is too long"));
        }
        Ok(e)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    pub(crate) fn report_json() -> Value {
        json!({
            "schema": REPORT_SCHEMA, "report_id": "r1", "input_sha256": "a".repeat(64), "origin": "local",
            "policy_version": "1", "scanner_version": "2.13.2", "coverage": "complete", "incomplete": false,
            "gate": "PASS", "state": "approved",
            "mandatory_checks": [{"name": "scan", "status": "done"}],
            "findings": [{"id": "f1", "category": "x", "severity": "low", "file": "SKILL.md", "line": 3, "rationale": "r", "fix": "f"}],
            "created_at": "2026-11-28T20:00:00Z"
        })
    }

    #[test]
    fn valid_report_parses() {
        assert!(Report::from_value(&report_json()).is_ok());
    }

    #[test]
    fn incomplete_scan_cannot_pass() {
        for (k, v) in [("incomplete", json!(true)), ("coverage", json!("partial")), ("coverage", json!("none"))] {
            let mut j = report_json();
            j[k] = v;
            assert_eq!(Report::from_value(&j).unwrap_err().code(), "SKILLQA_OUTPUT_INVALID");
            j["gate"] = json!("REVIEW");
            assert!(Report::from_value(&j).is_ok());
        }
    }

    #[test]
    fn missing_mandatory_check_cannot_warn() {
        let mut j = report_json();
        j["gate"] = json!("WARN");
        j["mandatory_checks"] = json!([{"name": "manual review", "status": "missing"}]);
        assert!(Report::from_value(&j).is_err());
    }

    #[test]
    fn hostile_fields_are_refused() {
        for (k, v) in [
            ("input_sha256", json!("../../etc")),
            ("report_id", json!("../x")),
            ("report_id", json!("a/b")),
            ("created_at", json!("2026-11-28T20:00:00+01:00")),
            ("schema", json!("other/9")),
            ("gate", json!("MAYBE")),
        ] {
            let mut j = report_json();
            j[k] = v;
            assert!(Report::from_value(&j).is_err(), "{k}");
        }
        let mut j = report_json();
        j["findings"][0]["rationale"] = json!("x".repeat(MAX_TEXT + 1));
        assert!(Report::from_value(&j).is_err());
    }

    #[test]
    fn envelope_rules() {
        let ok = br#"{"schema":"cfa4.skillqa.result/1","ok":true,"data":{}}"#;
        assert!(Envelope::parse(ok).is_ok());
        assert!(Envelope::parse(b"\xff\xfe").is_err());
        assert!(Envelope::parse(b"not json").is_err());
        assert!(Envelope::parse(br#"{"schema":"x","ok":true}"#).is_err());
        assert!(Envelope::parse(br#"{"schema":"cfa4.skillqa.result/1","ok":false}"#).is_err());
        assert!(Envelope::parse(br#"{"schema":"cfa4.skillqa.result/1","ok":false,"code":"bad code"}"#).is_err());
        assert!(Envelope::parse(br#"{"schema":"cfa4.skillqa.result/1","ok":false,"code":"GATE_BLOCKED"}"#).is_ok());
    }
}
