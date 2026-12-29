// SPDX-License-Identifier: GPL-3.0-or-later
//! Media operations: a fixed set of ffmpeg-skill operations behind a Rust API
//! (docs/plans/CFA4-FFMPEG-SKILL-PLAN-001.md, phase F1).
//!
//! The skill runs as a **separate process** (never imported) with CFA4's own FFmpeg first on `PATH`.
//! This crate decides *what may run*, and nothing else in CFA4 sees the skill:
//!
//! - [`catalog`]: the allow-list. Per operation the script, the role and every accepted parameter with
//!   its type and range; a key that is not listed is refused (no raw `argv`, no shell, no ASR, no `--hw`).
//! - [`request`]: the JSON request (`operation`, `inputs`, `output`, `params`, `readRoots`, `workDir`,
//!   `timeoutSeconds`), bounded in size and strict about unknown keys.
//! - [`paths`]: the path rules (absolute, canonical, no symlink, inside the allowed roots, new output
//!   directly in the work directory).
//! - [`plan`]: request → [`plan::Plan`] (the exact argument vector, the clean environment, the staging
//!   names). Building a plan runs nothing.
//! - [`outcome`]: the skill's stdout and exit → CFA4's error kinds (F2).
//! - [`runtime`]: where the pinned skill, CFA4's FFmpeg and Python are, and the `doctor` report.
//!
//! [`run`] executes a plan: its own process group, bounded time and memory, the source files' SHA-256
//! before and after (AC-03), staging then commit by hard link or roll-back (AC-15), cancellation of the whole
//! group (AC-10), and a provenance record. The crate never writes into a project or a timeline.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod catalog;
pub mod denoise;
mod error;
pub mod outcome;
pub mod paths;
pub mod plan;
pub mod request;
pub mod run;
pub mod runtime;
pub mod tracks;

pub use error::Reject;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_denoise;
#[cfg(test)]
mod tests_f6;
#[cfg(test)]
mod tests_i18n;
#[cfg(test)]
mod tests_run;
