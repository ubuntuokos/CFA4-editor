//! One error type with stable codes.

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct PreviewError {
    /// Stable `PREVIEW_*` code for tests and callers.
    pub code: &'static str,
    pub message: String,
}

impl PreviewError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}
