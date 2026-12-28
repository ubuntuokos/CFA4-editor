//! Broadcast delivery package validation (TV-F2, plan `CFA4-TV-F2-CSOMAG-VALIDATOR-RESZLETES-TERV`).
//!
//! The pattern is that of `cfa4-dcp-validate`: rules with stable ids (`PKG.INTEG.003`), versioned
//! profiles that name the rules they need and which of them are required, and a verdict kept apart
//! from the findings. The result states and their JSON form are the same as the DCP validator's; a
//! conformance test (dev-dependency on `cfa4-dcp-validate`) keeps them from drifting. No code is
//! shared on purpose (PV-0, option C): this crate must not pull in DCP dependencies.
//!
//! Rules:
//! - a rule the validator does not implement, or cannot run, is `Unchecked`, never `Pass`;
//! - a required rule that is not `Pass`/`NotApplicable` keeps the verdict from `PASS`;
//! - the package is only ever read: nothing is written, repaired or followed through a symlink.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod glob;
mod hashing;
mod manifest;
mod meta;
pub mod profile;
mod qc;
pub mod report;
pub mod rules;
mod validate;
mod walk;

pub use profile::{Algorithm, ManifestSpec, MetaSpec, PackageProfile, ProfileError, ProfileRule, QcSpec};
pub use report::{Counts, Overall, ValidationReport, Verdict};
pub use validate::{ValidationControl, ValidationRequest, validate};

use serde::{Deserialize, Serialize};

/// The result of one check. Only `Pass` and `NotApplicable` count towards a `PASS` verdict
/// (a `Warning` does not fail a required rule, as in the DCP validator).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    Pass,
    NotApplicable,
    Warning,
    /// Left out on purpose.
    Skipped,
    /// Could not be checked.
    Unchecked,
    /// The validation was cancelled before the check finished.
    Interrupted,
    Fail,
}

/// The four states of the Media QC report (`cfa4-qc`) a status maps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QcStatus {
    Pass,
    Warn,
    Fail,
    NotRun,
}

impl Status {
    /// `None` for `NotApplicable`, which a QC report leaves out.
    pub fn qc(self) -> Option<QcStatus> {
        match self {
            Status::Pass => Some(QcStatus::Pass),
            Status::Warning => Some(QcStatus::Warn),
            Status::Fail => Some(QcStatus::Fail),
            Status::Skipped | Status::Unchecked | Status::Interrupted => Some(QcStatus::NotRun),
            Status::NotApplicable => None,
        }
    }
}

/// Where a finding points. Paths are relative to the package root.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

impl Location {
    pub fn file(file: impl Into<String>) -> Location {
        Location { file: Some(file.into()), ..Location::default() }
    }
}

fn is_default(l: &Location) -> bool {
    *l == Location::default()
}

/// One result of one rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "is_default")]
    pub location: Location,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remedy: Option<String>,
}

impl Finding {
    pub fn new(rule: &str, status: Status, message: impl Into<String>) -> Finding {
        Finding { rule: rule.to_string(), status, location: Location::default(), message: message.into(), evidence: None, remedy: None }
    }
    pub fn at(mut self, location: Location) -> Finding {
        self.location = location;
        self
    }
    pub fn evidence(mut self, evidence: impl Into<String>) -> Finding {
        self.evidence = Some(evidence.into());
        self
    }
}

/// Resource limits of one validation (hostile packages, plan section 3 principle 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// More files than this is a `Fail` of `PKG.STRUCT.005`; the rest is not read.
    pub max_files: usize,
    /// Directory depth below the root.
    pub max_depth: usize,
    /// Findings kept per rule before they are summarised in one.
    pub max_findings_per_rule: usize,
    /// Manifest size.
    pub max_manifest_bytes: u64,
    /// QC report size.
    pub max_report_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_files: 100_000, max_depth: 16, max_findings_per_rule: 100, max_manifest_bytes: 64 << 20, max_report_bytes: 64 << 20 }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ValidationError {
    #[error("package root is not a directory: {0}")]
    NotADirectory(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}
