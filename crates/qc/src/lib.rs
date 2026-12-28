//! CFA4 media quality control (layer L3).
//!
//! Checks media files before and after a render and records the result as a portable,
//! versioned report: input, integrity, audio and picture checks (plan:
//! `docs/plans/MEDIA-QC-2026-10-27.md`).
//!
//! - [`catalog`]: every check CFA4 knows, with its stable id and unit.
//! - [`profile`]: QC profiles (`cfa4-qc-profile/1`, TOML): which checks run, which are
//!   mandatory, and the bounds for PASS / WARN / FAIL. Built-in: `profiles/*.toml`.
//! - [`report`]: the report (`cfa4-qc-report/2`, JSON) and its verdict, which never passes a
//!   missing, skipped or failed mandatory result.
//! - [`hash`]: SHA-256 of the checked files.
//! - [`expect`]: the render plan a file is compared with.
//! - [`inspect`]: facts about a file from CFA4's own demuxers and software decoders.
//! - [`audio`], [`picture`]: loudness, peaks, clipping, silence; black pictures, luma clipping
//!   and the contact sheet, measured on the decoded samples.
//! - [`checks`]: facts → results.
//! - [`crosscheck`]: the second, independent reading of a file (a registered engine) and the
//!   `crosscheck.*` checks that compare it with the own one.
//! - [`run`]: hash, inspect, judge, assemble.
//!
//! QC only reads media and writes its own report: it never changes a project, a timeline or
//! render settings, and it has no cloud service. Measurements use CFA4's own decoders; the
//! `crosscheck.*` checks compare them with a second engine that the application registers
//! ([`crosscheck::register`]); without one they are NOT_RUN.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod audio;
pub mod captions;
pub mod catalog;
pub mod checkpoint;
pub mod checks;
pub mod crosscheck;
pub mod expect;
pub mod flash;
pub mod hash;
pub mod inspect;
pub mod mxf;
pub mod patterns;
pub mod picture;
pub mod pink2095;
pub mod profile;
pub mod report;
pub mod run;
pub mod target;
pub mod userdir;

pub use checkpoint::Checkpoint;
pub use expect::Expectation;
pub use profile::{Bounds, CheckSpec, ProfileRef, QcProfile, Requirement};
pub use report::{CheckResult, FileRef, HumanReview, Parts, QcReport, Status, Verdict};
pub use run::{CaptionInput, Checked, Options, check, check_resumable, check_with_outputs};
#[cfg(any(unix, windows))]
pub use run::{check_file, check_file_resumable, check_file_with_outputs};

/// Errors of the QC crate. Every failure is reported, never a panic.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("i/o: {0}")]
    Io(String),
    #[error("cancelled")]
    Cancelled,
    #[error("invalid QC profile: {0}")]
    InvalidProfile(String),
    #[error("unknown QC profile `{0}`")]
    UnknownProfile(String),
    #[error("invalid render plan: {0}")]
    InvalidExpectation(String),
    #[error("invalid QC report: {0}")]
    InvalidReport(String),
}
