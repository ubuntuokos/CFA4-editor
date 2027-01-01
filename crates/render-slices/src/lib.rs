//! Sliced render, process side and worker side (KDN-14, slice S2b of
//! `CFA4-KDENLIVE-EXECUTION-PLAN-001` chapter 8C; owner decision D-21, 2026-12-28).
//!
//! The slice runner (`cfa4_tasks::run_slices`, S2a) is generic over a [`cfa4_tasks::SliceWorker`].
//! This crate gives it the real one: [`ProcessWorker`] starts a separate worker process (no shell,
//! an absolute program path and a list of separate arguments), speaks the render-contracts version
//! handshake with it and then gives it one slice job, a time range to render into a file. A killed,
//! hung or garbled worker is a retryable failure of that slice, and the process is always killed
//! and waited for, so none is left behind.
//!
//! The render contract (C0, `cfa4-render-contracts`) is used, not changed: its `Hello`, `HelloAck`
//! and `Reject` messages negotiate the version, the slice job and its result are this crate's own
//! messages ([`SliceMessage`], tags `slice…`). The worker side is [`serve`]: it reads the
//! handshake and the jobs from a reader, runs each job through a closure under `catch_unwind`
//! (R2.5) and writes the result; the real renderer closure is supplied by `cfa4-cli render-worker`.
//!
//! The slice files are joined into the finished file by [`join_slices`] (slice S3): end to end without
//! touching a payload byte, read back and compared sample by sample, then renamed into place.
//!
//! Every line is bounded ([`protocol::MAX_LINE`]) and every number from the other side is hostile
//! (R2.4): a bad line is a refusal, not a panic.

pub mod join;
pub mod process;
pub mod protocol;
pub mod serve;

pub use join::{JoinError, JoinReport, join_slices};
pub use process::{ProcessWorker, SliceRange};
pub use protocol::{MAX_LINE, ProtocolError, SliceMessage, SliceRun};
pub use serve::{ServeError, serve};
