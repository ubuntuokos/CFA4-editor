//! The DTS:X waveforms of a DTS track on their own places, unrendered, for the headphone monitor
//! (`docs/plans/CFA4-BINAURAL-MONITOR-001.md` B-06; [`cfa4_media::MediaSource::object_audio`]).
//!
//! [`DtsObjects::read`] decodes the track with `cfa4_dts::objects::ObjectDecoder` from a few
//! packets before the block (the codec's pre-roll), keeps decoding forward while the blocks
//! follow each other, and gives the bed channels (taken apart from the waveforms) and the
//! waveforms as objects, beds first, with their places as the TrueHD renderer's [`Event`]s.
//! A jump back, or more than [`MAX_SKIP_SECONDS`] ahead, starts over.
//!
//! The objects of a stream are fixed by its first frame (bed channels, then waveforms); a later
//! frame with other channels plays into those, a missing channel as silence.

use std::sync::Mutex;

use cfa4_dts::cfa4::Speaker;
use cfa4_dts::objects::{ObjectDecoder, ObjectFrame, Place};
use cfa4_dts::spatial::SpatialChannel;
use cfa4_media::{MediaError, ObjectAudio};
use cfa4_truehd::render::{Event, ObjectState, Source};
use cfa4_truehd::structs::oamd::SpeakerLabels;

/// How far ahead a block may start and still be reached by decoding on, in seconds.
pub const MAX_SKIP_SECONDS: i64 = 4;
/// Most objects kept.
const MAX_OBJECTS: usize = 64;

/// The unit room cube point (x left → right, y front → back, z up; see `cfa4_hrtf::scene`) in the
/// direction `azimuth` (degrees, negative to the left, as DTS codes it) and `elevation` (degrees)
/// on the room's walls and ceiling, undoing the renderer's azimuth warp.
pub fn room_point(azimuth: f32, elevation: f32) -> [f32; 3] {
    let left = if azimuth.is_finite() { -azimuth.clamp(-180.0, 180.0) } else { 0.0 };
    let a = left.abs();
    let unwarped = if a <= 30.0 {
        a * 45.0 / 30.0
    } else if a <= 90.0 {
        45.0 + (a - 30.0) * 45.0 / 60.0
    } else {
        a
    };
    let theta = unwarped.copysign(left).to_radians();
    let (s, c) = theta.sin_cos();
    let mut r = 1.0 / s.abs().max(c.abs()).max(1e-3);
    let el = if elevation.is_finite() { elevation.clamp(-90.0, 89.0) } else { 0.0 };
    let up = if el > 0.0 {
        let t = el.to_radians().tan();
        if r * t > 1.0 {
            r = 1.0 / t;
            1.0
        } else {
            r * t
        }
    } else {
        0.0
    };
    // the renderer reads azimuth = atan2(-x, ahead), x right-positive
    [0.5 - s * r / 2.0, 0.5 - c * r / 2.0, up]
}

fn point(azimuth: f32, elevation: f32) -> Source {
    Source::Point { position: room_point(azimuth, elevation), size: 0.0, zone: 0, snap: false, elevation: true }
}

/// What a bed loudspeaker plays as.
fn bed_source(s: Speaker) -> Source {
    use Speaker as S;
    use SpeakerLabels as L;
    let label = |l| Source::Bed(l);
    match s {
        S::L => label(L::L),
        S::R => label(L::R),
        S::C => label(L::C),
        S::LFE | S::LFE2 => label(L::LFE),
        S::Ls | S::Lss => label(L::Lss),
        S::Rs | S::Rss => label(L::Rss),
        S::Lb => label(L::Lrs),
        S::Rb => label(L::Rrs),
        S::Lw => label(L::Lw),
        S::Rw => label(L::Rw),
        S::Tfl => label(L::Lfh),
        S::Tfr => label(L::Rfh),
        S::Tsl => label(L::Lts),
        S::Tsr => label(L::Rts),
        S::Tbl => label(L::Lrh),
        S::Tbr => label(L::Rrh),
        S::Lc => point(-15.0, 0.0),
        S::Rc => point(15.0, 0.0),
        S::Cs => point(180.0, 0.0),
        S::Tfc => point(0.0, 45.0),
        S::Tc => point(0.0, 90.0),
        S::Tbc => point(180.0, 45.0),
        S::Bfc => point(0.0, -30.0),
        S::Bfl => point(-30.0, -30.0),
        S::Bfr => point(30.0, -30.0),
    }
}

fn place_source(p: Place) -> Source {
    use SpeakerLabels as L;
    match p {
        Place::Channel(c) => match c {
            SpatialChannel::TopFrontLeft => Source::Bed(L::Lfh),
            SpatialChannel::TopFrontRight => Source::Bed(L::Rfh),
            SpatialChannel::TopFrontCenter => point(0.0, 45.0),
            SpatialChannel::TopSideLeft => Source::Bed(L::Lts),
            SpatialChannel::TopSideRight => Source::Bed(L::Rts),
            SpatialChannel::TopBackLeft => Source::Bed(L::Lrh),
            SpatialChannel::TopBackRight => Source::Bed(L::Rrh),
            SpatialChannel::WideLeft => Source::Bed(L::Lw),
            SpatialChannel::WideRight => Source::Bed(L::Rw),
        },
        Place::Direction { azimuth, elevation, .. } => point(azimuth, elevation),
    }
}

struct State {
    decoder: ObjectDecoder,
    /// The next packet to decode.
    next: usize,
    rate: u32,
    /// The media sample of the first sample kept.
    from: i64,
    /// The beds' speakers, as the first frame fixed them.
    beds: Vec<Speaker>,
    /// The waveform count the first frame fixed.
    waveforms: usize,
    objects: Vec<Vec<f32>>,
    /// Each object's last update before `from`.
    current: Vec<Option<Event>>,
    /// The state each object was last given, to emit changes only.
    last: Vec<Option<ObjectState>>,
    /// Updates at or after `from`, in order (media samples).
    events: Vec<Event>,
    ended: bool,
}

impl State {
    fn end(&self) -> i64 {
        self.from + self.objects.first().map_or(0, Vec::len) as i64
    }

    /// Forgets what lies before `at`, keeping the objects' last updates.
    fn pass(&mut self, at: i64) {
        let n = usize::try_from(at - self.from).unwrap_or(0);
        if n == 0 {
            return;
        }
        let at_u = u64::try_from(at).unwrap_or(0);
        let gone = self.events.partition_point(|e| e.offset < at_u);
        for e in self.events.drain(..gone) {
            if self.current.len() <= e.object {
                self.current.resize(e.object + 1, None);
            }
            self.current[e.object] = Some(e);
        }
        for o in &mut self.objects {
            o.drain(..n.min(o.len()));
        }
        self.from = at;
    }

    /// Adds one decoded frame whose first sample is `at`. `false` when the frame cannot play in
    /// this stream's objects (another rate).
    fn push(&mut self, f: ObjectFrame, at: i64, first: bool) -> bool {
        if f.sample_rate != self.rate {
            return false;
        }
        let len = f.bed.first().map_or(0, |(_, c)| c.len());
        if first {
            self.beds = f.bed.iter().map(|(s, _)| *s).take(MAX_OBJECTS.saturating_sub(f.sources.len())).collect();
            self.waveforms = f.sources.len().min(MAX_OBJECTS - self.beds.len());
            let total = self.beds.len() + self.waveforms;
            let have = self.objects.first().map_or(0, Vec::len);
            self.objects = vec![vec![0.0; have]; total];
            self.last = vec![None; total];
        }
        let offset = u64::try_from(at).unwrap_or(0);
        let ramp = if first { 0 } else { len as u64 };
        for (k, speaker) in self.beds.clone().into_iter().enumerate() {
            match f.bed.iter().find(|(s, _)| *s == speaker) {
                Some((_, c)) => self.objects[k].extend_from_slice(c),
                None => {
                    let n = self.objects[k].len() + len;
                    self.objects[k].resize(n, 0.0);
                }
            }
            self.update(k, ObjectState { source: bed_source(speaker), gain: 1.0 }, offset, 0);
        }
        for w in 0..self.waveforms {
            let k = self.beds.len() + w;
            match f.sources.get(w) {
                Some(s) => {
                    self.objects[k].extend_from_slice(&s.waveform);
                    let gain = if s.separated { 1.0 } else { 0.0 };
                    self.update(k, ObjectState { source: place_source(s.place), gain }, offset, ramp);
                }
                None => {
                    let n = self.objects[k].len() + len;
                    self.objects[k].resize(n, 0.0);
                }
            }
        }
        true
    }

    fn update(&mut self, object: usize, state: ObjectState, offset: u64, ramp: u64) {
        if self.last[object] == Some(state) {
            return;
        }
        let ramp = if self.last[object].is_none() { 0 } else { ramp };
        self.last[object] = Some(state);
        self.events.push(Event { offset, object, state, ramp });
    }
}

/// A DTS track's object decoding state (one per track; see the module notes).
#[derive(Default)]
pub struct DtsObjects {
    state: Mutex<Option<State>>,
}

impl DtsObjects {
    pub fn new() -> Self {
        Self::default()
    }

    /// The objects of `frames` samples from `start`. `starts[i]` is packet `i`'s first sample
    /// (media samples at the stream's rate `rate`), `read(i)` its bytes, `preroll_packets` the
    /// packets the decoder needs before `start`. `None` when the track is not DTS:X.
    pub fn read(
        &self,
        starts: &[i64],
        rate: u32,
        preroll_packets: usize,
        start: i64,
        frames: usize,
        read: impl Fn(usize) -> Result<Vec<u8>, MediaError>,
    ) -> Option<Result<ObjectAudio, MediaError>> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let skip = MAX_SKIP_SECONDS.saturating_mul(i64::from(rate.max(1)));
        let start = start.max(0);
        let reuse = guard.as_ref().is_some_and(|s| start >= s.from && start <= s.end().saturating_add(skip));
        if !reuse {
            *guard = None;
            let i0 = starts.partition_point(|&x| x <= start).saturating_sub(1).saturating_sub(preroll_packets);
            let base = *starts.get(i0)?;
            *guard = Some(State {
                decoder: ObjectDecoder::new(),
                next: i0,
                rate,
                from: base,
                beds: Vec::new(),
                waveforms: 0,
                objects: Vec::new(),
                current: Vec::new(),
                last: Vec::new(),
                events: Vec::new(),
                ended: false,
            });
        }
        let st = guard.as_mut()?;
        let want = start.saturating_add(frames as i64);
        let in_block = starts.partition_point(|&x| x <= start).saturating_sub(1);
        while st.end() < want && !st.ended {
            if st.next >= starts.len() {
                st.ended = true;
                break;
            }
            let i = st.next;
            let data = match read(i) {
                Ok(d) => d,
                Err(e) => {
                    *guard = None;
                    return Some(Err(e));
                }
            };
            st.next += 1;
            let len = usize::try_from(starts.get(i + 1).map_or(1024, |n| n - starts[i])).unwrap_or(0);
            let decoded = st.decoder.decode_packet(&data);
            let first = st.objects.is_empty();
            match decoded {
                Ok(Some(f)) => {
                    let at = st.end();
                    if !st.push(f, at, first) {
                        *guard = None;
                        return Some(Err(MediaError::Decode("the DTS:X objects' rate differs from the track's".into())));
                    }
                }
                other if first => {
                    // nothing yet: priming through the pre-roll, or not DTS:X at all
                    if i >= in_block {
                        *guard = None;
                        return match other {
                            Err(e) => Some(Err(MediaError::Decode(e.to_string()))),
                            _ => None,
                        };
                    }
                    st.from = starts.get(st.next).copied().unwrap_or(st.from);
                }
                // a frame that gives nothing or does not decode: its length of silence
                _ => {
                    for o in &mut st.objects {
                        o.resize(o.len() + len, 0.0);
                    }
                }
            }
            let keep_from = start.min(st.end());
            st.pass(keep_from.max(st.from));
        }
        if st.objects.is_empty() {
            *guard = None;
            return None;
        }
        st.pass(start.min(st.end()).max(st.from));
        let block_end = u64::try_from(want).unwrap_or(0);
        let begin = st.events.partition_point(|e| e.offset < u64::try_from(start).unwrap_or(0));
        let end = st.events.partition_point(|e| e.offset < block_end);
        let lead = usize::try_from(st.from - start).unwrap_or(0);
        let objects = st
            .objects
            .iter()
            .map(|o| {
                let mut v = vec![0.0; frames];
                for (k, x) in o.iter().take(frames.saturating_sub(lead)).enumerate() {
                    v[lead + k] = *x;
                }
                v
            })
            .collect();
        Some(Ok(ObjectAudio {
            format: "DTS:X",
            sample_rate: st.rate,
            start,
            objects,
            current: st.current.iter().flatten().cloned().collect(),
            events: st.events.get(begin..end).unwrap_or_default().to_vec(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cfa4_hrtf::scene::room_direction`'s azimuth and elevation (left positive), for a cube point.
    fn direction(p: [f32; 3]) -> (f32, f32) {
        let x = (p[0] - 0.5) * 2.0;
        let ahead = (0.5 - p[1]) * 2.0;
        let r = (x * x + ahead * ahead).sqrt();
        let azimuth = (-x).atan2(ahead).to_degrees();
        let a = azimuth.abs();
        let warped = if a <= 45.0 {
            a * 30.0 / 45.0
        } else if a <= 90.0 {
            30.0 + (a - 45.0) * 60.0 / 45.0
        } else {
            a
        };
        (warped.copysign(azimuth), p[2].atan2(r).to_degrees())
    }

    #[test]
    fn a_room_point_lies_in_its_direction() {
        for az in [-180.0f32, -135.0, -90.0, -60.0, -30.0, -10.0, 0.0, 10.0, 45.0, 90.0, 150.0, 180.0] {
            for el in [0.0f32, 10.0, 30.0, 45.0, 70.0, 89.0] {
                let p = room_point(az, el);
                assert!(p.iter().all(|v| (0.0..=1.0).contains(v) || (v - 0.5).abs() <= 0.5 + 1e-4), "{az} {el}: {p:?}");
                let (a, e) = direction(p);
                // DTS azimuths are negative to the left, the renderer's positive
                let dz = ((a + az + 540.0) % 360.0 - 180.0).abs();
                assert!(el >= 89.0 || dz < 0.5, "azimuth {az}/{el}: {a}");
                assert!((e - el).abs() < 0.5, "elevation {az}/{el}: {e}");
            }
        }
        // below the horizon the point stays at ear height; junk gives the front
        assert_eq!(room_point(0.0, -30.0)[2], 0.0);
        assert!(room_point(f32::NAN, f32::NAN).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn a_track_that_is_not_dts_x_has_no_objects() {
        let objects = DtsObjects::new();
        let starts = [0, 512, 1024, 1536];
        // packets that are no DTS at all: nothing before the block's own packet gives up quietly
        assert!(objects.read(&starts, 48_000, 2, 600, 100, |_| Ok(vec![0; 16])).is_none_or(|r| r.is_err()));
        let failing = objects.read(&starts, 48_000, 2, 600, 100, |_| Err(MediaError::Decode("gone".into())));
        assert!(matches!(failing, Some(Err(_))));
        assert!(objects.read(&[], 48_000, 2, 0, 100, |_| Ok(Vec::new())).is_none());
    }
}
