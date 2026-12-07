//! A preview must never take the engine down (R2.5): its work runs under `catch_unwind`, and a panic
//! comes back as a value.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Longest failure text kept.
const MAX_MESSAGE: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("preview failed: {message}")]
pub struct PreviewFailure {
    pub message: String,
}

/// Runs `work`; a panic inside it becomes a [`PreviewFailure`] instead of unwinding into the caller.
pub fn run_isolated<T>(work: impl FnOnce() -> T) -> Result<T, PreviewFailure> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|payload| {
        let text = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown failure".to_string());
        PreviewFailure { message: text.chars().take(MAX_MESSAGE).collect() }
    })
}
