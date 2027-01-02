//! CFA4 central audit and repository audit (CFA4-AUDIT-PROJECT-001, layer L2).
//!
//! Five statuses, evidence-backed results, a rule registry, a run builder that enforces "no `PASS`
//! without evidence" and `BLOCKER = STOP`, a redacting evidence store, the import of earlier audits
//! and the canonical JSON report. The crate has no database: `cfa4-store` persists its values.

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented, clippy::unreachable, clippy::indexing_slicing)
)]

pub mod ci_import;
pub mod collect;
mod error;
pub mod evidence;
pub mod fingerprint;
pub mod github;
pub mod legacy;
pub mod redact;
pub mod repo;
pub mod repo_audit;
pub mod report;
pub mod report_md;
pub mod rule;
pub mod run;
pub mod sarif;
pub mod schedule;
pub mod status;

pub use error::AssuranceError;
pub use evidence::{Evidence, EvidenceStore};
pub use rule::{Rule, RuleSet};
pub use run::{Outcome, ResultRecord, Run, RunBuilder, RunMeta};
pub use status::{EvidenceLevel, Reason, Severity, Status};

/// SHA-256 of `bytes` as lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    cfa4_audit::to_hex(&Sha256::digest(bytes))
}
