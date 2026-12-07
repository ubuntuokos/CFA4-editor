//! CFA4 output budget core (layer L2), phase C1 of `CFA4-APP-CONTEXT-MODE-001`.
//!
//! Pure logic with no database and no I/O. A tool result that is larger than the budget is cut to a
//! summary that keeps the structure (typed JSON: every key, the counts of what was left out) or the
//! lines that matter (logs: head, tail and every error, panic, failure and exit-code line), and the
//! whole text stays in a bounded in-memory [`HandleStore`] behind a [`CtxRef`] (`ctx://<id>`) that
//! can be read back page by page. The transport layer (`cfa4-automation`) decides *when* to apply
//! it; nothing here changes what the engine returns.
//!
//! Hostile input is an error value, never a panic: oversized or deeply nested JSON, control
//! characters, very long lines, zero-length ranges. Plan: [`docs/plans/CFA4-APP-CONTEXT-MODE-001-1.0.md`]
//! §4.1, decision: ADR 0017.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod budget;
mod error;
mod handle;
mod summary;

pub use budget::{Applied, Budget, Envelope, Kind, MAX_BUDGET, MIN_BUDGET, classify};
pub use error::CtxError;
pub use handle::{CtxRef, HandleStore, MAX_PAGE, Page, ParsedUri};
