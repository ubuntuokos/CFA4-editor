//! Multi-camera timestamp and clock synchronisation (F6).
//!
//! Common timeline is [`cfa4_time::Tick`]. Conversions match the existing CFA4
//! primitives without taking a crate dependency on them (camera-core stays L1 on
//! `cfa4-time` only):
//!
//! - capture `FrameClocks.stream` is already a `Tick`; `tai_ns` is PTP/TAI nanoseconds
//!   (ST 2110 / SMPTE Epoch);
//! - ST 2110-10 media clock is 90 kHz, RTP timestamps are the low 32 bits;
//! - LTC / MTC labels convert through the frame number at a rational rate (`tcsync`).
//!
//! Offsets are integer ticks. Frame-rate math uses `Tick::from_rational`; there is
//! no `f64` seconds in the mapping (R5.10).

use crate::CameraError;
use crate::ids::CameraId;
use crate::units::Rational;
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// ST 2110-20 video media clock (Hz).
pub const ST2110_VIDEO_CLOCK: i64 = 90_000;
/// Nanoseconds in one second.
const NANOS_PER_SEC: i128 = 1_000_000_000;
/// RTP timestamp modulus (32-bit).
const RTP_MOD: u64 = 1 << 32;

/// Where a camera timestamp came from. Names follow `capture` / `st2110` / `tcsync`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockSource {
    #[default]
    LocalTick,
    CaptureStream,
    CaptureTai,
    St2110Ptp,
    St2110Rtp90k,
    Ltc,
    Mtc,
}

/// One paired observation: a camera's local time and the shared reference time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockSample {
    pub camera: CameraId,
    pub source: ClockSource,
    pub local: Tick,
    pub reference: Tick,
}

/// Per-camera offset that maps `local + offset` onto the reference timeline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockLock {
    pub offsets: BTreeMap<CameraId, Tick>,
    pub source: ClockSource,
}

/// Convert PTP/TAI nanoseconds since the SMPTE Epoch to ticks.
pub fn tick_from_tai_ns(tai_ns: u64) -> Result<Tick, CameraError> {
    let n = i128::from(tai_ns);
    let ticks = n.checked_mul(i128::from(TICKS_PER_SECOND)).ok_or_else(|| CameraError::Invalid("TAI nanoseconds overflow".into()))? / NANOS_PER_SEC;
    i64::try_from(ticks).map(Tick).map_err(|_| CameraError::Invalid("TAI time out of Tick range".into()))
}

/// Convert a 90 kHz media-clock count (unwrapped) to ticks.
pub fn tick_from_rtp90k(media_clock: u64) -> Tick {
    let n = i64::try_from(media_clock).unwrap_or(i64::MAX);
    Tick::from_units(n, ST2110_VIDEO_CLOCK)
}

/// Unwrap a 32-bit RTP timestamp against the previous unwrapped value.
pub fn unwrap_rtp32(prev_unwrapped: Option<u64>, rtp: u32) -> u64 {
    let cur = u64::from(rtp);
    let Some(prev) = prev_unwrapped else {
        return cur;
    };
    let prev_low = prev % RTP_MOD;
    let mut cand = (prev - prev_low).saturating_add(cur);
    if cur < prev_low && prev_low - cur > RTP_MOD / 2 {
        cand = cand.saturating_add(RTP_MOD);
    } else if cur > prev_low && cur - prev_low > RTP_MOD / 2 {
        cand = cand.saturating_sub(RTP_MOD);
    }
    cand
}

/// LTC / MTC frame number at `rate` → ticks. `rate.num` is frames, `rate.den` is seconds.
pub fn tick_from_timecode_frame(frame: i64, rate: Rational) -> Result<Tick, CameraError> {
    if rate.num <= 0 || rate.den <= 0 {
        return Err(CameraError::Invalid("timecode rate must be positive".into()));
    }
    Ok(Tick::from_rational(frame, rate.den, rate.num))
}

/// Capture stream clock is already a Tick.
pub fn tick_from_capture_stream(stream: Tick) -> Result<Tick, CameraError> {
    if stream.0 < 0 {
        return Err(CameraError::Invalid("negative capture stream tick".into()));
    }
    Ok(stream)
}

fn median_tick(values: &mut [i64]) -> Option<i64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values.get(mid).copied()
    } else {
        let a = *values.get(mid.checked_sub(1)?)?;
        let b = *values.get(mid)?;
        Some(a.saturating_add(b) / 2)
    }
}

/// Estimate a constant offset per camera from paired samples (`reference - local`).
pub fn estimate_offsets(samples: &[ClockSample]) -> Result<ClockLock, CameraError> {
    if samples.is_empty() {
        return Err(CameraError::Invalid("no clock samples".into()));
    }
    if samples.len() > 100_000 {
        return Err(CameraError::Invalid("too many clock samples".into()));
    }
    let source = samples[0].source;
    let mut buckets: BTreeMap<CameraId, Vec<i64>> = BTreeMap::new();
    for s in samples {
        if s.local.0 < 0 || s.reference.0 < 0 {
            return Err(CameraError::Invalid("negative clock tick".into()));
        }
        if s.source != source {
            return Err(CameraError::Invalid("mixed clock sources in one lock".into()));
        }
        let delta = s.reference.0.saturating_sub(s.local.0);
        buckets.entry(s.camera).or_default().push(delta);
    }
    if buckets.len() < 2 {
        return Err(CameraError::Invalid("need at least two cameras to lock clocks".into()));
    }
    let mut offsets = BTreeMap::new();
    for (id, mut deltas) in buckets {
        let off = median_tick(&mut deltas).ok_or_else(|| CameraError::Invalid("empty camera clock bucket".into()))?;
        offsets.insert(id, Tick(off));
    }
    Ok(ClockLock { offsets, source })
}

/// Map a local camera tick onto the reference timeline.
pub fn map_to_reference(local: Tick, offset: Tick) -> Result<Tick, CameraError> {
    if local.0 < 0 {
        return Err(CameraError::Invalid("negative local tick".into()));
    }
    let mapped = local.0.saturating_add(offset.0);
    if mapped < 0 {
        return Err(CameraError::Invalid("mapped tick underflow".into()));
    }
    Ok(Tick(mapped))
}

fn frame_duration_ticks(rate: Rational) -> Result<i64, CameraError> {
    if rate.num <= 0 || rate.den <= 0 {
        return Err(CameraError::Invalid("frame rate must be positive".into()));
    }
    let t = Tick::from_rational(1, rate.den, rate.num);
    if t.0 <= 0 {
        return Err(CameraError::Invalid("frame duration is zero".into()));
    }
    Ok(t.0)
}

/// Peak pairwise |t_i - t_j| of already-mapped simultaneous events, in frames.
pub fn sync_error_frames(mapped: &[Tick], rate: Rational) -> Result<f64, CameraError> {
    if mapped.len() < 2 {
        return Err(CameraError::Invalid("need at least two mapped timestamps".into()));
    }
    let frame = frame_duration_ticks(rate)?;
    let mut min_t = i64::MAX;
    let mut max_t = i64::MIN;
    for t in mapped {
        if t.0 < 0 {
            return Err(CameraError::Invalid("negative mapped tick".into()));
        }
        min_t = min_t.min(t.0);
        max_t = max_t.max(t.0);
    }
    let delta = max_t.saturating_sub(min_t);
    let frames = delta as f64 / frame as f64;
    if !frames.is_finite() {
        return Err(CameraError::Invalid("sync error is not finite".into()));
    }
    Ok(frames)
}

/// Apply a lock to one simultaneous event per camera and return the residual in frames.
pub fn locked_sync_error(event: &[(CameraId, Tick)], lock: &ClockLock, rate: Rational) -> Result<f64, CameraError> {
    if event.len() < 2 {
        return Err(CameraError::Invalid("need at least two cameras in the event".into()));
    }
    let mut mapped = Vec::with_capacity(event.len());
    for (id, local) in event {
        let off = lock.offsets.get(id).copied().ok_or_else(|| CameraError::Invalid("camera missing from clock lock".into()))?;
        mapped.push(map_to_reference(*local, off)?);
    }
    sync_error_frames(&mapped, rate)
}
