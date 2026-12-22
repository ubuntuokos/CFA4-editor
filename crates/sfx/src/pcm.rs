//! Planar 32-bit float audio (D8) and exact [`Tick`] ↔ sample conversion (AC-05).
//!
//! Default project rate is 48 kHz. The 44.1 kHz family (44.1 / 88.2 / 176.4) and 96 kHz stay
//! supported. Every conversion goes through [`Tick`], never through `f64` seconds.

use cfa4_time::Tick;

use crate::error::DesignError;

/// Default project sample rate (D8).
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;
/// Sample rates the Sound Design renderer accepts (D8).
pub const SUPPORTED_SAMPLE_RATES: [u32; 5] = [44_100, 48_000, 88_200, 96_000, 176_400];
/// Longest scene or layer the renderer will allocate, in seconds.
pub const MAX_RENDER_SECONDS: i64 = 60;
/// Layers in one [`crate::scene::SoundDesignScene`].
pub const MAX_LAYERS: usize = 64;

/// Whether `sample_rate` is one of [`SUPPORTED_SAMPLE_RATES`].
pub fn is_supported_rate(sample_rate: u32) -> bool {
    SUPPORTED_SAMPLE_RATES.contains(&sample_rate)
}

/// Planar `f32` audio: one `Vec` per channel, samples in `-1..=1` after sanitising.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanarAudio {
    pub sample_rate: u32,
    /// Channel planes. Length 1 (mono) or 2 (stereo: left, right).
    pub planes: Vec<Vec<f32>>,
}

impl PlanarAudio {
    /// Silent buffer. `channels` is 1 or 2; `frames` is capped by [`MAX_RENDER_SECONDS`].
    pub fn silence(sample_rate: u32, channels: usize, frames: usize) -> Result<Self, DesignError> {
        check_rate(sample_rate)?;
        if channels != 1 && channels != 2 {
            return Err(DesignError::BadChannelCount);
        }
        let cap = max_frames(sample_rate)?;
        if frames == 0 || frames > cap {
            return Err(DesignError::BadDuration);
        }
        Ok(Self { sample_rate, planes: vec![vec![0.0; frames]; channels] })
    }

    pub fn frames(&self) -> usize {
        self.planes.first().map(Vec::len).unwrap_or(0)
    }

    pub fn channels(&self) -> usize {
        self.planes.len()
    }

    /// Replace NaN/Inf with 0 and clamp to a safe peak so later mix stages stay finite.
    pub fn sanitize(&mut self) {
        for plane in &mut self.planes {
            for s in plane {
                *s = sanitize_sample(*s);
            }
        }
    }

    /// Peak absolute sample, or 0 when empty.
    pub fn peak(&self) -> f32 {
        let mut peak = 0.0f32;
        for plane in &self.planes {
            for &s in plane {
                let a = s.abs();
                if a.is_finite() && a > peak {
                    peak = a;
                }
            }
        }
        peak
    }

    /// RMS over every channel, or 0 when empty.
    pub fn rms(&self) -> f32 {
        let mut sum = 0.0f64;
        let mut n = 0usize;
        for plane in &self.planes {
            for &s in plane {
                if s.is_finite() {
                    sum += f64::from(s) * f64::from(s);
                    n = n.saturating_add(1);
                }
            }
        }
        if n == 0 { 0.0 } else { (sum / n as f64).sqrt() as f32 }
    }

    /// Duration of the buffer as a [`Tick`].
    pub fn duration(&self) -> Tick {
        frames_to_tick(self.frames(), self.sample_rate)
    }
}

/// Finite sample in a bounded range; NaN/Inf become 0.
pub fn sanitize_sample(s: f32) -> f32 {
    if s.is_finite() { s.clamp(-4.0, 4.0) } else { 0.0 }
}

pub fn check_rate(sample_rate: u32) -> Result<(), DesignError> {
    if is_supported_rate(sample_rate) { Ok(()) } else { Err(DesignError::UnsupportedSampleRate(sample_rate)) }
}

pub fn max_frames(sample_rate: u32) -> Result<usize, DesignError> {
    check_rate(sample_rate)?;
    let n = MAX_RENDER_SECONDS.saturating_mul(i64::from(sample_rate));
    usize::try_from(n).map_err(|_| DesignError::BadDuration)
}

/// Floor conversion of a non-negative [`Tick`] to a sample count at `sample_rate`.
pub fn tick_to_frames(t: Tick, sample_rate: u32) -> Result<usize, DesignError> {
    check_rate(sample_rate)?;
    if t.0 < 0 {
        return Err(DesignError::BadDuration);
    }
    let n = t.to_units_floor(i64::from(sample_rate));
    if n < 0 {
        return Err(DesignError::BadDuration);
    }
    usize::try_from(n).map_err(|_| DesignError::BadDuration)
}

/// Exact [`Tick`] of `frames` samples at `sample_rate`. A zero rate yields [`Tick::ZERO`].
pub fn frames_to_tick(frames: usize, sample_rate: u32) -> Tick {
    let Ok(n) = i64::try_from(frames) else {
        return Tick::MAX;
    };
    Tick::from_units(n, i64::from(sample_rate))
}

/// Frames covering `duration` at `sample_rate`, at least 1 when duration is positive.
pub fn duration_frames(duration: Tick, sample_rate: u32) -> Result<usize, DesignError> {
    let frames = tick_to_frames(duration, sample_rate)?;
    let cap = max_frames(sample_rate)?;
    if frames == 0 || frames > cap {
        return Err(DesignError::BadDuration);
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_roundtrip_is_exact_at_supported_rates() {
        for &sr in &SUPPORTED_SAMPLE_RATES {
            let t = Tick::from_units(sr as i64, sr as i64);
            assert_eq!(tick_to_frames(t, sr).unwrap(), sr as usize);
            assert_eq!(frames_to_tick(sr as usize, sr), t);
        }
    }

    #[test]
    fn unsupported_rate_and_zero_duration_are_errors() {
        assert_eq!(PlanarAudio::silence(22_050, 1, 16).unwrap_err(), DesignError::UnsupportedSampleRate(22_050));
        assert_eq!(duration_frames(Tick::ZERO, 48_000).unwrap_err(), DesignError::BadDuration);
        assert_eq!(tick_to_frames(Tick(-1), 48_000).unwrap_err(), DesignError::BadDuration);
    }

    #[test]
    fn sanitize_drops_nan_and_inf() {
        let mut a = PlanarAudio::silence(48_000, 1, 4).unwrap();
        a.planes[0][0] = f32::NAN;
        a.planes[0][1] = f32::INFINITY;
        a.planes[0][2] = 0.25;
        a.sanitize();
        assert_eq!(a.planes[0][0], 0.0);
        assert_eq!(a.planes[0][1], 0.0);
        assert_eq!(a.planes[0][2], 0.25);
        assert!(a.peak().is_finite());
    }
}
