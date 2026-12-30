//! Earlier audits (plan ch. 7): imported as they are, never run again. The original record is kept
//! verbatim; the mapped status is computed here and a `PASS` needs a still valid fingerprint.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{AssuranceError, Reason, Status, sha256_hex};

/// The largest inventory file that is read.
pub const MAX_INVENTORY_BYTES: usize = 8 * 1024 * 1024;
pub const INVENTORY_SCHEMA: &str = "cfa4-assurance-legacy-inventory-v1";

/// Whether the examined paths are unchanged since the original audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Validity {
    Valid,
    Stale,
    Unknown,
}

impl Validity {
    pub fn as_str(self) -> &'static str {
        match self {
            Validity::Valid => "valid",
            Validity::Stale => "stale",
            Validity::Unknown => "unknown",
        }
    }
}

/// One earlier audit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegacyRecord {
    pub sha256: String,
    pub original_status: Option<String>,
    pub mapped: Status,
    pub reason: Option<Reason>,
    pub validity: Validity,
    /// The record of the inventory, unchanged.
    pub original: Value,
}

/// The status of an earlier audit in today's terms (plan ch. 7).
pub fn map_status(original: Option<&str>, validity: Validity) -> (Status, Option<Reason>) {
    let Some(text) = original.map(str::trim).filter(|t| !t.is_empty()) else {
        return (Status::NotTested, Some(Reason::LegacyNoStatus));
    };
    match text.to_ascii_uppercase().as_str() {
        "PASS" if validity == Validity::Valid => (Status::Pass, None),
        "PASS" => (Status::NotTested, Some(Reason::Stale)),
        "FAIL" | "BLOCK" => (Status::Fail, None),
        "HOLD" | "BLOCKED" => (Status::Blocked, None),
        "OPEN" | "WARN" | "REVIEW" | "REVIEW REQUIRED" => (Status::NotTested, Some(Reason::LegacyOpen)),
        "PARTIAL" => (Status::NotTested, Some(Reason::Partial)),
        _ => (Status::NotTested, Some(Reason::LegacyNoStatus)),
    }
}

/// Read the records of an inventory file.
pub fn parse_inventory(text: &str) -> Result<Vec<LegacyRecord>, AssuranceError> {
    let fail = |why: String| AssuranceError::Legacy(why);
    if text.len() > MAX_INVENTORY_BYTES {
        return Err(fail(format!("larger than {MAX_INVENTORY_BYTES} bytes")));
    }
    let root: Value = serde_json::from_str(text).map_err(|e| fail(e.to_string()))?;
    if root.get("schema").and_then(Value::as_str) != Some(INVENTORY_SCHEMA) {
        return Err(fail("unknown inventory schema".into()));
    }
    let records = root.get("records").and_then(Value::as_array).ok_or_else(|| fail("no records".into()))?;
    records
        .iter()
        .map(|record| {
            let sha256 = record
                .get("sha256")
                .and_then(Value::as_str)
                .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(|| fail("a record has no SHA-256".into()))?;
            let original_status = record.get("original_status").and_then(Value::as_str).map(str::to_owned);
            let validity = match record.get("validity").and_then(Value::as_str) {
                Some("valid") => Validity::Valid,
                Some("stale") => Validity::Stale,
                _ => Validity::Unknown,
            };
            let (mapped, reason) = map_status(original_status.as_deref(), validity);
            Ok(LegacyRecord { sha256: sha256.to_owned(), original_status, mapped, reason, validity, original: record.clone() })
        })
        .collect()
}

/// A key for one record: its content hash (the inventory has one record per content).
pub fn record_key(record: &LegacyRecord) -> Result<String, AssuranceError> {
    Ok(sha256_hex(&cfa4_audit::canonical_bytes(&record.original)?))
}
