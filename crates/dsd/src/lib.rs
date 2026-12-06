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
    /// The file ended before all the audio its header announces: `samples` counts only what is
    /// there. The reader keeps what it got (a cut-off download still plays) and says so here.
    pub truncated: bool,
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

/// Bit rates we read: DSD64, DSD128, DSD256 and DSD512.
pub(crate) fn check_rate(rate: u32) -> Result<()> {
    if [DSD64, DSD128, DSD256, 8 * DSD64].contains(&rate) { Ok(()) } else { Err(Error::Unsupported("DSD rate (only DSD64, DSD128, DSD256 and DSD512)")) }
}

/// Where the channels of a DSF or DSDIFF layout go in the six-channel WAV order (L, R, C, LFE,
/// Ls, Rs).
pub(crate) const L: usize = 0;
pub(crate) const R: usize = 1;
pub(crate) const C: usize = 2;
pub(crate) const LFE: usize = 3;
pub(crate) const LS: usize = 4;
pub(crate) const RS: usize = 5;

/// The layouts a channel count alone stands for in CFA4 (WAV order): mono, stereo, L R C,
/// quad, 5.0 and 5.1.
pub(crate) fn standard_layout(n: usize) -> Option<&'static [usize]> {
    match n {
        1 => Some(&[C]),
        2 => Some(&[L, R]),
        3 => Some(&[L, R, C]),
        4 => Some(&[L, R, LS, RS]),
        5 => Some(&[L, R, C, LS, RS]),
        6 => Some(&[L, R, C, LFE, LS, RS]),
        _ => None,
    }
}

/// Planes whose speaker positions (`positions[i]` for `planes[i]`, in the WAV order) are not
/// the layout their count stands for become six-channel 5.1, the missing speakers silent, so
/// no speaker is mistaken for another (L R C LFE would otherwise play as quad).
pub(crate) fn to_known_layout(planes: Vec<Vec<u8>>, positions: &[usize]) -> Vec<Vec<u8>> {
    let mut sorted = positions.to_vec();
    sorted.sort_unstable();
    if standard_layout(planes.len()) == Some(sorted.as_slice()) && positions.windows(2).all(|w| w[0] < w[1]) {
        return planes;
    }
    let len = planes.iter().map(Vec::len).min().unwrap_or(0);
    // DSD silence is the alternating 0110 1001 pattern (zero modulation), not all zeros
    let mut out = vec![vec![0x69u8; len]; 6];
    for (plane, &at) in planes.into_iter().zip(positions) {
        if let Some(slot) = out.get_mut(at) {
            *slot = plane;
            slot.truncate(len);
        }
    }
    out
}

/// At most this many channels (DSF and SACD allow six).
pub(crate) const MAX_CHANNELS: usize = 6;
