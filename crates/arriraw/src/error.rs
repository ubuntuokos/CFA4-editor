//! The reader's errors. Every input is hostile (`docs/rules/never-crash.md`): a bad field is an
//! error value, never a panic.

/// Why a file, header field or frame was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The first bytes are not the ARRIRAW magic number.
    #[error("not an ARRIRAW file (magic number)")]
    NotArriRaw,
    /// The input is shorter than a structure it must hold.
    #[error("truncated: {what} needs {need} bytes, {have} available")]
    Truncated { what: &'static str, need: usize, have: usize },
    /// A value is outside what the document allows.
    #[error("invalid {0}")]
    Invalid(&'static str),
    /// A valid value this reader does not handle (another version, HDE, 18-bit processing, ...).
    #[error("unsupported {what}: {value}")]
    Unsupported { what: &'static str, value: u64 },
    /// Metadata the processing needs is not set in the file.
    #[error("missing metadata: {0}")]
    Missing(&'static str),
    /// The picture is larger than the reader's allocation limit.
    #[error("picture too large: {width} x {height}")]
    TooLarge { width: u64, height: u64 },
}

pub type Result<T> = std::result::Result<T, Error>;
