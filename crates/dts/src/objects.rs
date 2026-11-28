// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors
//! CFA4: the DTS:X waveforms on their own places, for the headphone monitor
//! (`docs/plans/CFA4-BINAURAL-MONITOR-001.md` B-06).
//!
//! The encoder has folded the heights and objects of a DTS:X stream into its compatible bed.
//! [`ObjectDecoder`] takes the bed apart again: it reads the frame's private metadata
//! ([`XMetadata`]), builds the fold ([`FoldPlan`], the encoder's own render of an unstated object
//! through [`FoldRenderer`], measured gains through [`FoldEstimator`]), subtracts every waveform
//! from the bed channels it is in, and gives the clean bed and the waveforms with their places.
//! A waveform whose fold nothing can state is left in the bed and not played a second time, so
//! nothing sounds twice.
//!
//! The extension is the research-grade part of the format (see `spatial.rs`): when a frame's
//! metadata does not parse, or the waveforms do not decode, the frame gives its bed unchanged.

use crate::cfa4::{Error, Speaker};
use crate::dcadec::core::DCA_SPEAKER_COUNT;
use crate::hd::{ExssKind, HdDecoder, HdError, HdFrame, exss_declared_size, exss_kind, exss_substream_size};
use crate::parser::{ParseError, SYNCWORD_CORE_BE, SYNCWORD_SUBSTREAM, parse_header};
use crate::spatial::SpatialChannel;
use crate::{FoldEstimator, FoldPlan, FoldRenderer, SourceRole, XMetadata};

const CORE_SYNC: [u8; 4] = SYNCWORD_CORE_BE.to_be_bytes();
const EXSS_SYNC: [u8; 4] = SYNCWORD_SUBSTREAM.to_be_bytes();

/// Where an extension waveform plays from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// A fixed height or wide feed.
    Channel(SpatialChannel),
    /// An object: azimuth (degrees, negative to the left), elevation (degrees, up) and distance
    /// (1 is the reference distance).
    Direction { azimuth: f32, elevation: f32, distance: f32 },
}

/// One extension waveform of a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub place: Place,
    /// The frame's samples; silence when the waveform's fold is unknown (it is then in the bed).
    pub waveform: Vec<f32>,
    /// Whether the waveform was taken out of the bed and is to be played on its own.
    pub separated: bool,
}

/// One decoded DTS:X frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectFrame {
    pub sample_rate: u32,
    /// The bed channels, in DCA speaker order, with the waveforms' folds removed.
    pub bed: Vec<(Speaker, Vec<f32>)>,
    /// The extension waveforms in stream order; always the same count within a stream.
    pub sources: Vec<Source>,
}

/// Decodes DTS:X streams into a bed and waveforms with places (see the module notes).
#[derive(Default)]
pub struct ObjectDecoder {
    hd: HdDecoder,
    frame: HdFrame,
    renderer: FoldRenderer,
    estimator: FoldEstimator,
}

fn speaker(i: usize) -> Option<Speaker> {
    use Speaker::*;
    Some(match i {
        0 => C,
        1 => L,
        2 => R,
        3 => Ls,
        4 => Rs,
        5 => LFE,
        6 => Cs,
        7 => Lb,
        8 => Rb,
        9 => Lss,
        10 => Rss,
        11 => Lc,
        12 => Rc,
        13 => Tfl,
        14 => Tfc,
        15 => Tfr,
        16 => LFE2,
        17 => Lw,
        18 => Rw,
        19 => Tc,
        20 => Tsl,
        21 => Tsr,
        22 => Tbc,
        23 => Tbl,
        24 => Tbr,
        _ => return None,
    })
}

impl ObjectDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops all stream state (after a seek).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Decodes one container packet (a core frame and its extension substream, or the substream
    /// alone). `Ok(None)` for a packet that is not DTS:X (no extension, or none that decodes).
    pub fn decode_packet(&mut self, data: &[u8]) -> Result<Option<ObjectFrame>, Error> {
        let decoded = if data.get(..4) == Some(&EXSS_SYNC[..]) {
            let size = exss_declared_size(data).ok_or_else(|| Error::Decode("short substream".into()))?;
            let exss = data.get(..size).filter(|e| exss_substream_size(e).is_some()).ok_or_else(|| Error::Decode("bad substream".into()))?;
            self.hd.decode_exss_into(exss, &mut self.frame)
        } else {
            let start = data.windows(4).position(|w| w == CORE_SYNC).ok_or_else(|| Error::Decode("no core frame".into()))?;
            let data = &data[start..];
            let info = parse_header(data).map_err(|e: ParseError| Error::Decode(format!("{e:?}")))?;
            let core = data.get(..info.frame_size).ok_or_else(|| Error::Decode("short core frame".into()))?;
            let after = data.get(info.frame_size..).unwrap_or_default();
            let exss = (after.get(..4) == Some(&EXSS_SYNC[..]))
                .then(|| exss_declared_size(after))
                .flatten()
                .and_then(|n| after.get(..n))
                .filter(|e| exss_substream_size(e).is_some() && exss_kind(e) != ExssKind::Core);
            match exss {
                Some(exss) => self.hd.decode_into(core, exss, &mut self.frame),
                None => return Ok(None),
            }
        };
        match decoded {
            Ok(()) => {}
            Err(HdError::Pending | HdError::NeedsCore) => return Ok(None),
            Err(e) => return Err(Error::Decode(format!("{e:?}"))),
        }
        Ok(self.split())
    }

    fn split(&mut self) -> Option<ObjectFrame> {
        let frame = &self.frame;
        if frame.x_samples.is_empty() || frame.x_payload.is_empty() || frame.x_decode_error.is_some() {
            return None;
        }
        let len = frame.bed_sample_count();
        if len == 0 || frame.x_samples.iter().any(|w| w.len() != len) {
            return None;
        }
        let metadata = XMetadata::parse(&frame.x_payload, frame.x_samples.len()).ok()?;
        let mut plan = FoldPlan::from_metadata(&metadata);
        self.renderer.apply(&mut plan, &metadata, len);
        self.estimator.refine(&mut plan, &frame.samples, &frame.x_samples);
        let mut bed = Vec::new();
        for (i, channel) in frame.samples.iter().take(DCA_SPEAKER_COUNT).enumerate() {
            let (Some(s), Some(samples)) = (speaker(i), channel) else { continue };
            let mut out = vec![0.0; samples.len()];
            plan.clean_channel(i, samples, &frame.x_samples, &mut out);
            bed.push((s, out));
        }
        if bed.is_empty() {
            return None;
        }
        let sources = frame
            .x_samples
            .iter()
            .enumerate()
            .map(|(feed, waveform)| {
                let place = match metadata.source(feed).map(|s| s.role) {
                    Some(SourceRole::Height(c)) => Place::Channel(c),
                    Some(SourceRole::Object { position, .. }) => Place::Direction {
                        azimuth: position.azimuth_degrees() as f32,
                        elevation: position.elevation_degrees() as f32,
                        distance: position.distance() as f32,
                    },
                    None => Place::Direction { azimuth: 0.0, elevation: 0.0, distance: 1.0 },
                };
                let separated = plan.source_is_known(feed);
                Source { place, waveform: if separated { waveform.clone() } else { vec![0.0; len] }, separated }
            })
            .collect();
        Some(ObjectFrame { sample_rate: frame.sample_rate, bed, sources })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_input_is_an_error_or_not_dts_x_and_never_a_panic() {
        let mut d = ObjectDecoder::new();
        assert!(d.decode_packet(&[]).is_err());
        assert!(d.decode_packet(&[0; 64]).is_err());
        assert!(d.decode_packet(&EXSS_SYNC).is_err());
        let mut junk = EXSS_SYNC.to_vec();
        junk.extend((0..200u8).map(|i| i.wrapping_mul(37)));
        let _ = d.decode_packet(&junk);
        let mut core = CORE_SYNC.to_vec();
        core.extend((0..200u8).map(|i| i.wrapping_mul(11)));
        let _ = d.decode_packet(&core);
        d.reset();
    }
}
