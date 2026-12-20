//! A VVC Annex B stream as MP4 samples: what a muxer needs from an encoder's output (ADR 0013 §3:
//! the muxer computes the timestamps, not the encoder).
//!
//! The encoder emits access units in decoding order. Every access unit becomes one length-prefixed
//! sample without its parameter sets (they live in the `vvcC` record of the `vvc1` sample entry);
//! presentation order comes from the picture order counts ([`crate::poc`]), the decode and
//! composition times from the sample index and that order.

use cfa4_bitstream::annexb_nals;

use crate::nal::{NalType, annexb_access_units};
use crate::poc::presentation_order;
use crate::{Error, Result, VvcConfig};

/// One sample of a `vvc1` track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Length-prefixed NAL units (4-byte lengths), parameter sets removed.
    pub data: Vec<u8>,
    /// Decoding index = decode time in frame durations.
    pub dts: u64,
    /// Composition time in frame durations (`dts` plus the reorder delay at least).
    pub pts: u64,
    /// Random-access point (IDR, CRA, GDR).
    pub sync: bool,
}

/// A stream ready for the muxer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mp4Stream {
    /// The `vvcC` box payload.
    pub vvcc: Vec<u8>,
    pub samples: Vec<Sample>,
    /// Frames the presentation lags the decoding (the edit-list start, in frame durations).
    pub delay: u64,
}

/// More access units than this are refused (a hostile or runaway encoder output).
const MAX_SAMPLES: usize = 100_000_000;

fn is_parameter_set(t: NalType) -> bool {
    matches!(t, NalType::Opi | NalType::Dci | NalType::Vps | NalType::Sps | NalType::Pps)
}

/// Convert the Annex B output of an encoder. Fails when there is no parameter set, no picture, or
/// the picture order cannot be read.
pub fn annexb_to_mp4(data: &[u8]) -> Result<Mp4Stream> {
    let aus = annexb_access_units(data);
    if aus.is_empty() || aus.len() > MAX_SAMPLES {
        return Err(Error::Invalid("no access units"));
    }
    let mut sets: Vec<Vec<u8>> = Vec::new();
    for n in annexb_nals(data) {
        let t = crate::nal::NalHeader::parse(n)?.nal_type;
        if is_parameter_set(t) && !sets.iter().any(|s| s.as_slice() == n) {
            sets.push(n.to_vec());
        }
    }
    if !sets.iter().any(|s| crate::nal::NalHeader::parse(s).is_ok_and(|h| h.nal_type == NalType::Sps)) {
        return Err(Error::Invalid("no SPS in the stream"));
    }
    let vvcc = VvcConfig::build(4, &sets).ok_or(Error::Invalid("vvcC does not fit"))?;
    let order = presentation_order(&aus).ok_or(Error::Invalid("picture order unknown"))?;
    // order[k] = decoding index of the k-th picture shown
    let mut shown = vec![0u64; aus.len()];
    for (k, n) in order.iter().enumerate() {
        *shown.get_mut(*n).ok_or(Error::Invalid("picture order"))? = k as u64;
    }
    let delay = (0..aus.len()).map(|n| (n as u64).saturating_sub(shown.get(n).copied().unwrap_or(0))).max().unwrap_or(0);
    let mut samples = Vec::with_capacity(aus.len());
    for (n, au) in aus.iter().enumerate() {
        let mut out = Vec::new();
        for nal in &au.nals {
            let h = crate::nal::NalHeader::parse(nal)?;
            if is_parameter_set(h.nal_type) {
                continue;
            }
            out.extend_from_slice(&u32::try_from(nal.len()).map_err(|_| Error::Invalid("NAL unit too long"))?.to_be_bytes());
            out.extend_from_slice(nal);
        }
        let k = shown.get(n).copied().unwrap_or(n as u64);
        samples.push(Sample { data: out, dts: n as u64, pts: k + delay, sync: au.is_random_access() });
    }
    Ok(Mp4Stream { vvcc, samples, delay })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_streams_without_pictures_or_parameter_sets() {
        assert!(annexb_to_mp4(&[]).is_err());
        assert!(annexb_to_mp4(&[0, 0, 0, 1, 0x00, 0x71, 0x01]).is_err());
    }
}
