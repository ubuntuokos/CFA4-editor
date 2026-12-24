use thiserror::Error;

/// Why a `.tsnc` buffer was refused. Every variant is a stable, machine-readable reason; the
/// reader never panics and never allocates by a number it has not first checked against the
/// bytes it was given.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Error {
    #[error("bundle is {len} bytes, more than the {max} byte limit")]
    TooLarge { len: usize, max: usize },
    #[error("bundle ends at byte {have} but {what} needs {need} bytes from offset {at}")]
    Truncated { what: &'static str, at: u64, need: u64, have: usize },
    #[error("bad magic: not a TSNC bundle")]
    BadMagic,
    #[error("unsupported format version {0} (this reader knows 1 and 2)")]
    UnsupportedVersion(u8),
    #[error("{what} offset {offset} is outside the {len} byte bundle")]
    OffsetOutOfRange { what: &'static str, offset: u64, len: usize },
    #[error("{what} count {count} is above the limit {max}")]
    TooMany { what: &'static str, count: u64, max: u64 },
    #[error("unknown {what} value {value}")]
    UnknownEnum { what: &'static str, value: u8 },
    #[error("network layer {layer}: {reason}")]
    BadLayer { layer: usize, reason: &'static str },
    #[error("network layer {layer}: weight or bias {index} is not a finite number")]
    NonFinite { layer: usize, index: usize },
    #[error("latent {latent}: {reason}")]
    BadLatent { latent: usize, reason: &'static str },
}
