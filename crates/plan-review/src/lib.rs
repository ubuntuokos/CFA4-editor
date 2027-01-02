//! CFA4 Plan Review, layer L2 (PLR-F1; plan `docs/plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`).
//!
//! Pure logic, **no I/O**: no network, no shell, no file access. This first phase holds
//!
//! - [`submission`]: the intake check of a submitted plan (size, encoding, required fields) and the
//!   `Not Provided` rule: a missing field is never inferred;
//! - [`blocks`]: the Markdown **block model** (section tree, blocks with canonical text and source
//!   range). Raw HTML is kept as source text and is never something to render;
//! - [`anchor`]: annotation anchors (PLR-F2): scalar offsets, NFC comparison;
//! - [`canon`]: the content hash and the canonical text rules.
//!
//! Every limit in [`limits`] is a provisional value; F1 measures and the owner confirms (Q-PR-14).

pub mod anchor;
pub mod blocks;
pub mod canon;
pub mod decision;
pub mod diff;
pub mod limits;
pub mod reanchor;
pub mod submission;

pub use anchor::{Anchor, AnchorError, make_anchor, make_anchor_in_text, nfc, section_text, text_hash};
pub use blocks::{Block, BlockKind, BlockModel, Section, parse_blocks};
pub use canon::{content_sha256, normalize_newlines};
pub use decision::{ChallengeKind, DecisionError, check_comment, check_scope, transition};
pub use diff::{PlanDiff, diff_plans};
pub use reanchor::{Candidate, Reanchored, reanchor};
pub use submission::{Field, IntakeError, PlanSubmission, ValidatedPlan, validate_submission};
