//! CFA4 output budget core (layer L2).
//!
//! Pure logic with no I/O and no database. A tool result that is larger than the budget is stored
//! once, as compact JSON, in a bounded in-memory [`HandleStore`], and the caller gets a small typed
//! [`digest`](digest::digest) plus a `ctx://<id>` reference instead. The full content comes back
//! page by page (or as a JSON sub-value picked with a JSON Pointer) through
//! [`Budgeter::get`]. Plan: `CFA4-APP-CONTEXT-MODE-001` (C1), [ADR 0017](../../docs/adr/ADR-0017-context-budget.md).
//!
//! Only the *principles* of the donor project are used (ADR 0017 §1): no donor code, no sandbox
//! that runs code, no database. Handles live as long as the process that created them.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod budgeter;
pub mod digest;
pub mod store;

pub use budgeter::{Budgeter, GetRequest, MIN_BUDGET, Shaped};
pub use digest::{digest, kind_of};
pub use store::{HandleStore, Limits, Page, page_text};

/// Errors of the handle store and of the retrieval request. All are plain data errors: a bad
/// reference or pointer from a client never panics.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CtxError {
    #[error("bad reference `{0}`: expected `ctx://<id>` with an optional `?offset=N&limit=N`")]
    BadRef(String),
    #[error("`{0}` is unknown or was evicted: handles live only as long as this server process, oldest first")]
    NotFound(String),
    #[error("bad JSON Pointer `{0}`: it must be empty or start with `/` (e.g. `/tracks/0`)")]
    BadPointer(String),
    #[error("nothing at JSON Pointer `{0}` in `{1}`")]
    NoSuchPath(String, String),
    #[error("content of {0} bytes is larger than the {1}-byte limit of one handle")]
    TooLarge(usize, usize),
    #[error("stored content could not be read back: {0}")]
    Corrupt(String),
}

#[cfg(test)]
mod tests;
