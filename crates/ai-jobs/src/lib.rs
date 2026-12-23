//! CFA4 AI job client (layer L2): a client of [`cfa4_tasks`], never a second resource manager.
//!
//! The unified lifecycle lives in [`cfa4_tasks::lifecycle`]. This crate holds the §5.4 job
//! contract and admits work through the caller's [`cfa4_tasks::Manager`] and [`cfa4_tasks::Queue`].
//! GPU/VRAM shortage becomes an automatic fallback path or [`cfa4_tasks::JobState::ResourceUnavailable`].

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod client;
pub mod error;
pub mod job;

pub use cfa4_tasks::{BlockReason, JobMachine, JobState};
pub use client::{AdmitOutcome, JobClient, LiveJob, estimate_request};
pub use error::AiJobsError;
pub use job::{JobProgress, JobSpec, RetryPolicy};
