// SPDX-License-Identifier: GPL-3.0-or-later
//! Errors of the AC-4 decoder.

/// Errors of the AC-4 decoder.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The data ends before the syntax element is complete.
    #[error("AC-4 data is truncated")]
    Truncated,
    /// A value is out of range or a syntax constraint is violated.
    #[error("malformed AC-4 stream: {0}")]
    Malformed(&'static str),
    /// The stream is valid but uses a tool this decoder does not implement.
    #[error("unsupported AC-4 stream: {0}")]
    Unsupported(&'static str),
}

impl From<cfa4_bitstream::BitError> for Error {
    fn from(_: cfa4_bitstream::BitError) -> Self {
        Error::Truncated
    }
}

/// Result alias of the AC-4 decoder.
pub type Result<T> = core::result::Result<T, Error>;
