// SPDX-License-Identifier: GPL-3.0-or-later
//! The object audio of a DTS:X track, unrendered, for the headphone monitor
//! (`docs/plans/CFA4-BINAURAL-MONITOR-001.md` B-06; [`cfa4_media::MediaSource::object_audio`]).
//!
//! [`DtsObjects::read`] decodes the packets covering the block with `cfa4_dts::objects` after a
//! warm-up (the object folds are fitted across frames), and keeps decoding forward while the
//! blocks follow each other. A jump back, or more than [`MAX_SKIP_SECONDS`] ahead, starts over.
//! Each slot's place becomes the same [`Event`]s a Dolby object stream gives: a bed or fixed
//! height loudspeaker as a bed label, an object (and the loudspeakers no label names) as a point
//! of the room cube. Offsets are media samples.

use std::sync::Mutex;

use cfa4_dts::SpatialChannel;
use cfa4_dts::cfa4::Speaker;
use cfa4_dts::objects::{ObjectChunk, ObjectDecoder, ObjectRole, RoleUpdate};
use cfa4_media::{MediaError, ObjectAudio};
use cfa4_truehd::render::{Event, MAX_OBJECTS, ObjectState, Source};
use cfa4_truehd::structs::oamd::SpeakerLabels;

/// How far ahead a block may start and still be reached by decoding on, in seconds.
pub const MAX_SKIP_SECONDS: i64 = 4;
/// Seconds decoded before a block so the folds' fit has settled.
const WARM_UP_SECONDS: f64 = 0.25;

/// A point of the room cube (x 0 left … 1 right, y 0 front … 1 back, z 0 floor … 1 ceiling) in a
/// direction: azimuth in degrees, positive to the left, and elevation, so that the scene's
/// `room_direction` gives the direction back.
pub fn direction_point(azimuth_left: f32, elevation: f32) -> [f32; 3] {
    let az = if azimuth_left.is_finite() { azimuth_left } else { 0.0 };
    let el = if elevation.is_finite() { elevation.clamp(0.0, 90.0) } else { 0.0 };
    // undo the scene's warp of the azimuth
    let w = az.abs();
    let a = if w <= 30.0 {
        w * 45.0 / 30.0
    } else if w <= 90.0 {
        45.0 + (w - 30.0) * 45.0 / 60.0
    } else {
        w
    }
    .copysign(az)
    .to_radians();
    let (r, up) = if el <= 45.0 {
        (1.0, el.to_radians().tan())
    } else {
        let t = el.to_radians().tan();
        (if t > 0.0 { 1.0 / t } else { 1.0 }, 1.0)
    };
    let x = -r * a.sin();
    let ahead = r * a.cos();
    [0.5 + x / 2.0, 0.5 - ahead / 2.0, up.clamp(0.0, 1.0)]
}

fn point(azimuth_left: f32, elevation: f32) -> Source {
    Source::Point { position: direction_point(azimuth_left, elevation), size: 0.0, zone: 0, snap: false, elevation: true }
}

fn bed_source(s: Speaker) -> Source {
    use Speaker as S;
    use SpeakerLabels as L;
    match s {
        S::L => Source::Bed(L::L),
        S::R => Source::Bed(L::R),
        S::C => Source::Bed(L::C),
        S::LFE => Source::Bed(L::LFE),
        S::LFE2 => Source::Bed(L::LFE2),
        // a 5.1 surround sits behind the side: the side loudspeaker is the nearest
        S::Ls | S::Lss => Source::Bed(L::Lss),
        S::Rs | S::Rss => Source::Bed(L::Rss),
        S::Lb => Source::Bed(L::Lrs),
        S::Rb => Source::Bed(L::Rrs),
        S::Lw => Source::Bed(L::Lw),
        S::Rw => Source::Bed(L::Rw),
        S::Tfl => Source::Bed(L::Lfh),
        S::Tfr => Source::Bed(L::Rfh),
        S::Tsl => Source::Bed(L::Lts),
        S::Tsr => Source::Bed(L::Rts),
        S::Tbl => Source::Bed(L::Lrh),
        S::Tbr => Source::Bed(L::Rrh),
        S::Lc => point(15.0, 0.0),
        S::Rc => point(-15.0, 0.0),
        S::Cs => point(180.0, 0.0),
        S::Tfc => point(0.0, 45.0),
        S::Tc => point(0.0, 90.0),
        S::Tbc => point(180.0, 45.0),
        S::Bfc | S::Bfl | S::Bfr => point(0.0, 0.0),
    }
}

fn height_source(c: SpatialChannel) -> Source {
    use SpeakerLabels as L;
    match c {
        SpatialChannel::TopFrontLeft => Source::Bed(L::Lfh),
        SpatialChannel::TopFrontRight => Source::Bed(L::Rfh),
        SpatialChannel::TopFrontCenter => point(0.0, 45.0),
        SpatialChannel::TopSideLeft => Source::Bed(L::Lts),
        SpatialChannel::TopSideRight => Source::Bed(L::Rts),
        SpatialChannel::TopBackLeft => Source::Bed(L::Lrh),
        SpatialChannel::TopBackRight => Source::Bed(L::Rrh),
        SpatialChannel::WideLeft => Source::Bed(L::Lw),
        SpatialChannel::WideRight => Source::Bed(L::Rw),
    }
}

/// The scene source of a role. DTS azimuths are negative to the left.
pub fn role_source(role: ObjectRole) -> Source {
    match role {
        ObjectRole::Bed(s) => bed_source(s),
        ObjectRole::Height(c) => height_source(c),
        ObjectRole::Object { azimuth_degrees, elevation_degrees } => point(-azimuth_degrees, elevation_degrees),
    }
}

fn event(base: i64, u: &RoleUpdate) -> Event {
    let offset = base.saturating_add(i64::try_from(u.offset).unwrap_or(0));
    Event { offset: u64::try_from(offset).unwrap_or(0), object: u.slot, state: ObjectState { source: role_source(u.role), gain: 1.0 }, ramp: 0 }
}

struct State {
    decoder: ObjectDecoder,
    /// The media sample of the decoder's first sample.
    base: i64,
    /// The next packet to decode.
    next: usize,
    rate: u32,
    /// Samples held, from `from`.
    from: i64,
    signals: Vec<Vec<f32>>,
    /// Each slot's last update before `from`.
    current: Vec<Option<Event>>,
    /// Updates at or after `from`, in order (media samples).
    events: Vec<Event>,
    ended: bool,
}

impl State {
    fn end(&self) -> i64 {
        self.from + self.signals.first().map_or(0, Vec::len) as i64
    }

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
        for s in &mut self.signals {
            s.drain(..n.min(s.len()));
        }
        self.from = at;
    }

    fn add(&mut self, chunk: ObjectChunk) {
        let have = self.signals.first().map_or(0, Vec::len);
        let count = chunk.signals.len().min(MAX_OBJECTS);
        if self.signals.len() < count {
            self.signals.resize(count, vec![0.0; have]);
        }
        let len = chunk.signals.first().map_or(0, Vec::len);
        for (c, s) in self.signals.iter_mut().enumerate() {
            match chunk.signals.get(c) {
                Some(x) => s.extend_from_slice(x),
                None => s.resize(s.len() + len, 0.0),
            }
        }
        let base = self.base;
        self.events.extend(chunk.updates.iter().filter(|u| u.slot < MAX_OBJECTS).map(|u| event(base, u)));
    }
}

/// A DTS track's object decoding state (one per track).
#[derive(Default)]
pub struct DtsObjects {
    state: Mutex<Option<State>>,
}

impl DtsObjects {
    pub fn new() -> Self {
        Self::default()
    }

    /// The objects of `frames` samples from `start`. `starts[i]` is packet `i`'s first sample
    /// (media samples at the stream's rate `rate`), `read(i)` its bytes. `None` when the track
    /// has no object presentation at `start`.
    pub fn read(
        &self,
        starts: &[i64],
        rate: u32,
        start: i64,
        frames: usize,
        read: impl Fn(usize) -> Result<Vec<u8>, MediaError>,
    ) -> Option<Result<ObjectAudio, MediaError>> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let skip = MAX_SKIP_SECONDS.saturating_mul(i64::from(rate.max(1)));
        let start = start.max(0);
        let reuse = guard.as_ref().is_some_and(|s| start >= s.from && start <= s.end().saturating_add(skip));
        if !reuse {
            let warm = (WARM_UP_SECONDS * f64::from(rate)) as i64;
            let i = starts.partition_point(|&x| x <= start.saturating_sub(warm)).saturating_sub(1);
            let base = *starts.get(i)?;
            *guard = Some(State {
                decoder: ObjectDecoder::new(),
                base,
                next: i,
                rate,
                from: base,
                signals: Vec::new(),
                current: Vec::new(),
                events: Vec::new(),
                ended: false,
            });
        }
        let st = guard.as_mut()?;
        let want = start.saturating_add(frames as i64);
        let mut any = !st.signals.is_empty();
        while st.end() < want && !st.ended {
            if st.next >= starts.len() {
                st.ended = true;
                break;
            }
            let data = match read(st.next) {
                Ok(d) => d,
                Err(e) => {
                    *guard = None;
                    return Some(Err(e));
                }
            };
            st.next += 1;
            let chunk = match st.decoder.decode(&data) {
                Ok(Some(c)) => c,
                Ok(None) => {
                    if !any && st.next > 64 {
                        // a long stretch without objects at the start: not an object stream here
                        *guard = None;
                        return None;
                    }
                    continue;
                }
                Err(e) => {
                    *guard = None;
                    return Some(Err(MediaError::Decode(e.to_string())));
                }
            };
            if chunk.sample_rate != st.rate {
                *guard = None;
                return Some(Err(MediaError::Decode("the DTS objects' rate differs from the track's".into())));
            }
            any = true;
            st.add(chunk);
            let keep_from = start.min(st.end());
            st.pass(keep_from.max(st.from));
        }
        if !any {
            *guard = None;
            return None;
        }
        st.pass(start.min(st.end()).max(st.from));
        let block_end = u64::try_from(want).unwrap_or(0);
        let begin = st.events.partition_point(|e| e.offset < u64::try_from(start).unwrap_or(0));
        let end = st.events.partition_point(|e| e.offset < block_end);
        let lead = usize::try_from(st.from - start).unwrap_or(0);
        let objects = st
            .signals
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

    /// The scene's reading of a room-cube point (`cfa4_hrtf::scene::room_direction`).
    fn room_direction(p: [f32; 3]) -> (f32, f32) {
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
    fn a_direction_comes_back_from_the_room_cube() {
        for (az, el) in [(0.0f32, 0.0f32), (30.0, 0.0), (-30.0, 0.0), (90.0, 0.0), (135.0, 20.0), (-110.0, 40.0), (20.0, 60.0), (0.0, 85.0)] {
            let p = direction_point(az, el);
            assert!(p.iter().all(|v| (0.0..=1.0).contains(v)), "{p:?}");
            let (a, e) = room_direction(p);
            assert!((a - az).abs() < 0.6, "azimuth {az} came back as {a}");
            assert!((e - el).abs() < 0.6, "elevation {el} came back as {e}");
        }
    }

    #[test]
    fn a_track_without_packets_has_no_objects() {
        assert!(DtsObjects::new().read(&[], 48_000, 0, 100, |_| Ok(vec![])).is_none());
        let objects = DtsObjects::new();
        assert!(objects.read(&[0, 512], 48_000, 0, 100, |_| Ok(vec![0; 16])).is_none());
        let failing = objects.read(&[0, 512], 48_000, 0, 100, |_| Err(MediaError::Decode("gone".into())));
        assert!(matches!(failing, Some(Err(_))));
    }
}
