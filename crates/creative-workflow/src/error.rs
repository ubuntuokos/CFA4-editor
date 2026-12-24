//! One error type with stable `CREATIVE_*` codes.

/// What can go wrong in the creative workflow core.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct CreativeError {
    /// Stable `CREATIVE_*` code for tests and callers.
    pub code: &'static str,
    pub message: String,
}

impl CreativeError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

pub type Result<T> = std::result::Result<T, CreativeError>;
