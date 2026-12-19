//! The production gate engine (F8, decision B): a seven-stage state machine for a motion production, the
//! gate runs that check each stage, the human review that no machine can replace, and the rule that an old
//! result dies the moment the artefact it checked changes.
//!
//! Pure logic: no file, clock, database, provider or UI. All time is [`cfa4_time::Tick`] (R5.10).
//! The result feeds the approval record of S1 (`cfa4-approval`) through [`Production::approval_input`];
//! this crate does not depend on it.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod error;
pub mod measure;
pub mod production;
pub mod rules;
pub mod stage;

pub use error::GateError;
pub use measure::{MEASURED, Shot, measure};
pub use production::{ApprovalInput, Artifact, BeatGrid, GateRun, HumanReview, Production};
pub use rules::{Rule, RuleKind, RuleMode, Verdict, audit_table, default_rules};
pub use stage::{Stage, StageState};
