//! CFA4 Plan Review, layer L2 (PLR-F1; plan `docs/plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`).
//!
//! Pure logic, **no I/O**: no network, no shell, no file access. This first phase holds
//!
//! - [`submission`]: the intake check of a submitted plan (size, encoding, required fields) and the
//!   `Not Provided` rule: a missing field is never inferred;
//! - [`blocks`]: the Markdown **block model** (section tree, blocks with canonical text and source
//!   range). Raw HTML is kept as source text and is never something to render;
//! - [`canon`]: the content hash and the canonical text rules.
//!
//! Every limit in [`limits`] is a provisional value; F1 measures and the owner confirms (Q-PR-14).

pub mod anchor;
pub mod blocks;
pub mod canon;
pub mod diff;
pub mod limits;
pub mod reanchor;
pub mod submission;

pub use anchor::{Anchor, AnchorError, make_anchor, nfc, section_text};
pub use blocks::{Block, BlockKind, BlockModel, Section, parse_blocks};
pub use canon::{content_sha256, normalize_newlines};
pub use diff::{BlockDiff, ChangeKind, FieldDiff, PlanDiff, ScopeDiff, SectionDiff, SectionStatus, WordOp, diff_plans};
pub use reanchor::{Candidate, Outcome, ReanchorResult, reanchor};
pub use submission::{Field, IntakeError, PlanSubmission, ValidatedPlan, validate_submission};
