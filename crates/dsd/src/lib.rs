//! Pure-Rust **DSD** (Direct Stream Digital, the 1-bit format of SACD and hi-fi downloads):
//!
//! - [`read`]: DSF (Sony "DSF File Format Specification" 1.01) and DSDIFF (Philips "DSDIFF"
//!   1.5) files with uncompressed DSD. DST-compressed DSDIFF is refused with [`Error::Dst`].
//! - [`decimate::to_pcm`]: DSD → 32-bit float PCM at 88.2 kHz (a linear-phase Kaiser FIR,
//!   evaluated eight bits at a time from lookup tables).
//! - [`modulate::encode`]: PCM → DSD with a 5th-order sigma-delta modulator (Butterworth
//!   noise transfer function, out-of-band gain 1.5).
//! - [`dsf::write`]: a DSF file.
//!
//! Levels follow the SACD convention: PCM full scale (±1.0) is 50 % DSD modulation, so the
//! decimator scales the ±1 bit stream by 2 and the modulator by ½.
//!
//! Every parser checks its sizes against the input and returns an error on damaged files; it
//! never panics.

pub mod analysis;
pub mod decimate;
pub mod dff;
pub mod dsf;
pub mod modulate;

#[cfg(test)]
mod tests;

/// The DSD64 bit rate per channel (64 × 44.1 kHz).
pub const DSD64: u32 = 2_822_400;
/// The DSD128 bit rate per channel (128 × 44.1 kHz).
pub const DSD128: u32 = 5_644_800;
/// The DSD256 bit rate per channel.
pub const DSD256: u32 = 11_289_600;

/// Errors.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("not a DSD file (no DSF or DSDIFF header)")]
    NotDsd,
    #[error("invalid DSD file: {0}")]
    Invalid(&'static str),
    #[error("unsupported DSD file: {0}")]
    Unsupported(&'static str),
    #[error("DST-compressed DSD is not supported yet (only uncompressed DSD)")]
    Dst,
    #[error("no audio in the DSD file")]
    Empty,
}

pub type Result<T> = std::result::Result<T, Error>;

/// The container a [`Dsd`] came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Dsf,
    Dsdiff,
}

impl Container {
    pub fn label(self) -> &'static str {
        match self {
            Container::Dsf => "DSF",
            Container::Dsdiff => "DSDIFF",
        }
    }
}

/// A DSD stream: planar channels of bits, most significant bit first (the earliest bit is bit 7
/// of byte 0), in the WAV / SMPTE channel order (L, R, C, LFE, Ls, Rs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dsd {
    /// Bits per second per channel (2 822 400 for DSD64).
    pub rate: u32,
    /// Bits per channel.
    pub samples: u64,
    /// One packed bit stream per channel, `ceil(samples / 8)` bytes each.
    pub channels: Vec<Vec<u8>>,
    pub container: Container,
}

impl Dsd {
    /// The duration in seconds.
    pub fn seconds(&self) -> f64 {
        if self.rate == 0 { 0.0 } else { self.samples as f64 / f64::from(self.rate) }
    }

    /// "DSD64", "DSD128"… (the rate as a multiple of 44.1 kHz).
    pub fn rate_label(&self) -> String {
        format!("DSD{}", self.rate / 44_100)
    }
}

/// Reads a DSF or DSDIFF file.
pub fn read(bytes: &[u8]) -> Result<Dsd> {
    match bytes.get(..4) {
        Some(b"DSD ") => dsf::read(bytes),
        Some(b"FRM8") => dff::read(bytes),
        _ => Err(Error::NotDsd),
    }
}

/// Bit rates we read: multiples of 44.1 kHz × 64 up to DSD512.
pub(crate) fn check_rate(rate: u32) -> Result<()> {
    if rate >= DSD64 && rate.is_multiple_of(DSD64) && rate <= 8 * DSD64 {
        Ok(())
    } else {
        Err(Error::Unsupported("DSD rate (only DSD64, DSD128, DSD256 and DSD512)"))
    }
}

/// At most this many channels (DSF and SACD allow six).
pub(crate) const MAX_CHANNELS: usize = 6;
