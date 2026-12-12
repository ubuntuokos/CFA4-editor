// SPDX-License-Identifier: GPL-3.0-or-later
//! CFA4: the DTS:X presentation as separate signals, unrendered, for the headphone monitor
//! (`docs/plans/CFA4-BINAURAL-MONITOR-001.md` B-06).
//!
//! [`ObjectDecoder::decode`] takes the same container packets as [`crate::cfa4::Decoder`]. A frame
//! with an extension gives the bed (the compatible loudspeaker channels, with the folds of the
//! extension waveforms taken out: the plan comes from the frame's private metadata, the unstated
//! folds from the encoder's own object renderer and the rest from a fit, see [`FoldPlan`]), then
//! the extension waveforms, each at the place its metadata gives (a fixed height loudspeaker or an
//! object position). A frame without an extension, or whose metadata cannot be read, gives
//! `None`: its channels are all there is.
//!
//! The signals keep their slots from frame to frame: the bed loudspeakers first, in the DCA order
//! they appear in, then the waveform feeds. A slot's place is announced as a [`RoleUpdate`] when
//! it starts and each time it changes (a moving object); offsets count samples from the first
//! frame decoded.

use crate::cfa4::{Speaker, dca_speaker};
use crate::dcadec::core::DCA_SPEAKER_COUNT;
use crate::hd::{ExssKind, HdDecoder, HdError, HdFrame, exss_declared_size, exss_kind, exss_substream_size};
use crate::parser::{ParseError, SYNCWORD_CORE_BE, SYNCWORD_SUBSTREAM, parse_header};
use crate::{FoldEstimator, FoldPlan, FoldRenderer, SourceRole, SpatialChannel, XMetadata};

const CORE_SYNC: [u8; 4] = SYNCWORD_CORE_BE.to_be_bytes();
const EXSS_SYNC: [u8; 4] = SYNCWORD_SUBSTREAM.to_be_bytes();
/// Most signals one frame may give (a bed of at most 32 loudspeakers and the extension feeds).
const MAX_SLOTS: usize = DCA_SPEAKER_COUNT + crate::MAX_SOURCES;

/// Where a signal plays from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObjectRole {
    /// A bed loudspeaker.
    Bed(Speaker),
    /// A fixed height (or wide) loudspeaker.
    Height(SpatialChannel),
    /// An object at a direction: azimuth in degrees, 0 front and negative to the left, elevation
    /// in degrees, positive up.
    Object { azimuth_degrees: f32, elevation_degrees: f32 },
}

/// A slot taking a role, from sample `offset` on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoleUpdate {
    pub offset: u64,
    pub slot: usize,
    pub role: ObjectRole,
}

/// The signals of one or more frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectChunk {
    pub sample_rate: u32,
    /// One signal per slot, all the same length.
    pub signals: Vec<Vec<f32>>,
    pub updates: Vec<RoleUpdate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Bed(usize),
    Feed(usize),
}

/// The DTS:X object decoder of a stream.
#[derive(Default)]
pub struct ObjectDecoder {
    hd: HdDecoder,
    frame: HdFrame,
    renderer: FoldRenderer,
    estimator: FoldEstimator,
    slots: Vec<(Key, Option<ObjectRole>)>,
    /// Samples given so far.
    position: u64,
}

fn height_role(c: SpatialChannel) -> ObjectRole {
    ObjectRole::Height(c)
}

impl ObjectDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Samples decoded so far.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Decodes the frames of a container packet that carry objects. `Ok(None)` when none does.
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<ObjectChunk>, crate::cfa4::Error> {
        let mut out = ObjectChunk::default();
        let mut p = 0;
        while let Some(rest) = data.get(p..).filter(|r| r.len() >= 4) {
            let Some(sync) = rest.windows(4).position(|w| w == CORE_SYNC || w == EXSS_SYNC) else { break };
            let rest = &rest[sync..];
            p += sync;
            let used = if rest.get(..4) == Some(&EXSS_SYNC[..]) {
                let Some(size) = exss_declared_size(rest).filter(|&s| s <= rest.len()) else { break };
                let exss = &rest[..size];
                if exss_substream_size(exss).is_some() && self.hd.decode_exss_into(exss, &mut self.frame).is_ok() {
                    self.take_frame(&mut out);
                }
                size
            } else {
                let info = match parse_header(rest) {
                    Ok(i) => i,
                    Err(ParseError::InsufficientData) => break,
                    Err(_) => {
                        p += 4;
                        continue;
                    }
                };
                let Some(core) = rest.get(..info.frame_size) else { break };
                let after = rest.get(info.frame_size..).unwrap_or_default();
                let exss = (after.get(..4) == Some(&EXSS_SYNC[..]))
                    .then(|| exss_declared_size(after).and_then(|s| after.get(..s)))
                    .flatten()
                    .filter(|e| exss_substream_size(e).is_some() && exss_kind(e) != ExssKind::Core);
                if let Some(exss) = exss {
                    match self.hd.decode_into(core, exss, &mut self.frame) {
                        Ok(()) => self.take_frame(&mut out),
                        Err(HdError::Pending) => {}
                        Err(e) => return Err(crate::cfa4::Error::Decode(format!("{e:?}"))),
                    }
                }
                info.frame_size.saturating_add(exss.map_or(0, <[u8]>::len))
            };
            p += used.max(1);
        }
        Ok((!out.signals.is_empty()).then_some(out))
    }

    /// Forgets all state (after a seek).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Adds the decoded frame to `out`, when it has objects.
    fn take_frame(&mut self, out: &mut ObjectChunk) {
        let frame = &self.frame;
        let n = frame.bed_sample_count();
        if n == 0 || frame.x_samples.is_empty() || frame.x_payload.is_empty() || frame.x_decode_error.is_some() {
            return;
        }
        let Ok(metadata) = XMetadata::parse(&frame.x_payload, frame.x_samples.len()) else { return };
        let mut plan = FoldPlan::from_metadata(&metadata);
        self.renderer.apply(&mut plan, &metadata, n);
        self.estimator.refine(&mut plan, &frame.samples, &frame.x_samples);
        if plan.has_unknown() {
            return;
        }
        // the roles of this frame, in slot order: the bed in DCA order, then the feeds
        let mut roles: Vec<(Key, ObjectRole)> = Vec::new();
        for i in 0..DCA_SPEAKER_COUNT {
            if frame.samples.get(i).is_some_and(Option::is_some)
                && let Some(s) = dca_speaker(i)
            {
                roles.push((Key::Bed(i), ObjectRole::Bed(s)));
            }
        }
        for (feed, source) in metadata.sources().enumerate() {
            let role = match source.role {
                SourceRole::Height(c) => height_role(c),
                SourceRole::Object { position, .. } => {
                    ObjectRole::Object { azimuth_degrees: position.azimuth_degrees() as f32, elevation_degrees: position.elevation_degrees() as f32 }
                }
            };
            roles.push((Key::Feed(feed), role));
        }
        if out.signals.is_empty() {
            out.sample_rate = frame.sample_rate;
        } else if out.sample_rate != frame.sample_rate {
            return;
        }
        let have = out.signals.first().map_or(0, Vec::len);
        for (key, role) in roles {
            let slot = match self.slots.iter().position(|(k, _)| *k == key) {
                Some(s) => s,
                None if self.slots.len() < MAX_SLOTS => {
                    self.slots.push((key, None));
                    self.slots.len() - 1
                }
                None => continue,
            };
            if self.slots[slot].1 != Some(role) {
                self.slots[slot].1 = Some(role);
                out.updates.push(RoleUpdate { offset: self.position, slot, role });
            }
            if out.signals.len() <= slot {
                out.signals.resize(slot + 1, vec![0.0; have]);
            }
        }
        let slots = self.slots.clone();
        for (slot, (key, _)) in slots.iter().enumerate() {
            let mut block = vec![0.0f32; n];
            match *key {
                Key::Bed(i) => {
                    if let Some(Some(bed)) = frame.samples.get(i) {
                        plan.clean_channel(i, bed, &frame.x_samples, &mut block);
                    }
                }
                Key::Feed(f) => {
                    if let Some(x) = frame.x_samples.get(f) {
                        let m = x.len().min(n);
                        block[..m].copy_from_slice(&x[..m]);
                    }
                }
            }
            if out.signals.len() <= slot {
                out.signals.resize(slot + 1, vec![0.0; have]);
            }
            out.signals[slot].extend_from_slice(&block);
        }
        // a slot this frame did not extend stays level with the rest
        let len = have + n;
        for s in &mut out.signals {
            s.resize(len, 0.0);
        }
        self.position = self.position.saturating_add(n as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_packets_give_nothing_and_never_panic() {
        let mut d = ObjectDecoder::new();
        let mut x = 0x1234_5678u32;
        for len in [0usize, 3, 4, 17, 300, 5000] {
            let data: Vec<u8> = (0..len)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    x as u8
                })
                .collect();
            assert!(d.decode(&data).is_ok_and(|c| c.is_none()));
            // syncwords with garbage after them
            for sync in [CORE_SYNC, EXSS_SYNC] {
                let mut v = sync.to_vec();
                v.extend_from_slice(&data);
                let _ = d.decode(&v);
            }
        }
        assert_eq!(d.position(), 0);
    }
}
