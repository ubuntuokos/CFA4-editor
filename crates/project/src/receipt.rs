//! Import receipts: what was read from an interchange document (CFA4-RENDER-INTEGRATION-PLAN-001
//! 16.5, G-AM-5). A receipt is history: it is written once, by the import, and never edited. It does
//! not keep the document itself. Schema v35.

use serde::{Deserialize, Serialize};

use crate::ItemId;

/// One line of the import's loss report, as it stood at import time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptEntry {
    /// `info` or `warning`.
    pub level: String,
    /// `converted`, `unsupported` or `skipped`, when the importer classified the element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    pub message: String,
    pub count: u32,
    /// Where in the document it occurred (track, clip, frame), when the importer knew.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

/// The record of one interchange import.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReceipt {
    /// The source file's name, without its folder.
    pub file_name: String,
    /// SHA-256 of the source file's bytes, lowercase hex.
    pub sha256: String,
    /// The format's name, as the import reports it.
    pub format: String,
    /// The document's flavour of the format (`kdenlive`, `shotcut`, `fcpxml 1.10`, …), when it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialect: Option<String>,
    /// The version of the application that wrote the document, when it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_version: Option<String>,
    /// The version of the CFA4 importer that read it.
    pub importer_version: String,
    /// The sequences the import made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sequences: Vec<ItemId>,
    /// The loss report.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<ReceiptEntry>,
    /// Report entries left out because the report was larger than a receipt keeps.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub omitted_entries: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}
