//! The crate's error type: every failure is a value the caller can act on, never a panic.

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CtxError {
    /// The budget is outside the supported range.
    #[error("budget must be between {min} and {max} bytes (got {got})")]
    BadBudget { min: usize, max: usize, got: usize },
    /// The text is larger than the whole handle store; it cannot be kept.
    #[error("output of {size} bytes does not fit the handle store of {cap} bytes")]
    TooLargeToKeep { size: usize, cap: usize },
    /// The reference is not `ctx://<id>` (optionally with `?offset=&limit=`).
    #[error("bad reference: {0}")]
    BadRef(String),
    /// The handle belongs to another process run, was evicted, or never existed.
    #[error("unknown or expired reference {0}")]
    NotFound(String),
}
