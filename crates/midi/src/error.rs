// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Crate-wide error type. Every fallible path returns [`MidiError`].

/// Failure while reading, writing or editing a musical score or instrument bank.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MidiError {
    /// The input ended before a required field.
    #[error("truncated MIDI or score data at byte {offset}")]
    Truncated { offset: usize },
    /// A header, chunk or XML document is not the expected format.
    #[error("invalid {what}: {detail}")]
    Invalid { what: &'static str, detail: String },
    /// A count, length or index from the input is outside the allowed range.
    #[error("{what} is out of range: {detail}")]
    OutOfRange { what: &'static str, detail: String },
    /// Tempo, PPQN or sample-rate math would divide by zero or overflow.
    #[error("time conversion failed: {0}")]
    Time(String),
    /// The local instrument file could not be read, or its digest did not match.
    #[error("instrument bank: {0}")]
    Bank(String),
    /// Automatic download of a soundfont or model is refused (R4.7).
    #[error("refusing to fetch a remote instrument or model: {0}")]
    RemoteFetch(String),
    /// The isolated plugin host reported a crash or a protocol failure.
    #[error("isolated plugin host: {0}")]
    Host(String),
    /// An edit would produce an illegal pitch, velocity or duration.
    #[error("edit rejected: {0}")]
    Edit(String),
    /// Filesystem or other I/O failure.
    #[error("I/O: {0}")]
    Io(String),
}

impl MidiError {
    pub(crate) fn invalid(what: &'static str, detail: impl Into<String>) -> Self {
        Self::Invalid { what, detail: detail.into() }
    }

    pub(crate) fn range(what: &'static str, detail: impl Into<String>) -> Self {
        Self::OutOfRange { what, detail: detail.into() }
    }
}
