// SPDX-License-Identifier: GPL-3.0-or-later
//! Errors of the Audio Vivid decoder.

/// Errors of the Audio Vivid decoder.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The data ends before the syntax element is complete.
    #[error("Audio Vivid data is truncated")]
    Truncated,
    /// A value is out of range or a syntax constraint is violated.
    #[error("malformed Audio Vivid stream: {0}")]
    Malformed(&'static str),
    /// The stream is valid but uses a tool this decoder does not implement.
    #[error("unsupported Audio Vivid stream: {0}")]
    Unsupported(&'static str),
}

impl From<cfa4_bitstream::BitError> for Error {
    fn from(_: cfa4_bitstream::BitError) -> Self {
        Error::Truncated
    }
}

/// Result alias of the Audio Vivid decoder.
pub type Result<T> = core::result::Result<T, Error>;
