//! Multi-layer Sound Design scene: [`FoleyLayer`]s mixed into planar `f32` (AC-22).
//!
//! Start, duration and fades are [`Tick`]s. Mixing converts those ticks to sample offsets at the
//! scene sample rate, so 44.1 / 48 / 96 kHz renders stay aligned with the timeline.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::dsp::{fade_gain, pan_gains};
use crate::error::DesignError;
use crate::generators::{ProceduralKind, render_mono};
use crate::pcm::{DEFAULT_SAMPLE_RATE, MAX_LAYERS, PlanarAudio, check_rate, duration_frames, tick_to_frames};
use crate::rng::Rng;

/// One layer of a [`SoundDesignScene`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoleyLayer {
    pub id: String,
    /// Offset from the scene start.
    pub start: Tick,
    pub duration: Tick,
    /// Linear gain, typically `0..=1`. Values outside `0..=4` are rejected.
    pub gain: f32,
    /// `-1` left … `1` right. Ignored for mono scenes.
    pub pan: f32,
    pub fade_in: Tick,
    pub fade_out: Tick,
    pub seed: u64,
    pub generator: ProceduralKind,
}

impl FoleyLayer {
    pub fn new(id: impl Into<String>, generator: ProceduralKind, start: Tick, duration: Tick, seed: u64) -> Self {
        Self { id: id.into(), start, duration, gain: 1.0, pan: 0.0, fade_in: Tick::ZERO, fade_out: Tick::ZERO, seed, generator }
    }
}

/// A multi-layer procedural scene. Render is deterministic for a given scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundDesignScene {
    pub sample_rate: u32,
    /// 1 = mono, 2 = stereo.
    pub channels: u16,
    pub duration: Tick,
    pub layers: Vec<FoleyLayer>,
}

impl Default for SoundDesignScene {
    fn default() -> Self {
        Self { sample_rate: DEFAULT_SAMPLE_RATE, channels: 2, duration: Tick::from_units(1, 1), layers: Vec::new() }
    }
}

impl SoundDesignScene {
    pub fn new(sample_rate: u32, channels: u16, duration: Tick) -> Result<Self, DesignError> {
        check_rate(sample_rate)?;
        if channels != 1 && channels != 2 {
            return Err(DesignError::BadChannelCount);
        }
        duration_frames(duration, sample_rate)?;
        Ok(Self { sample_rate, channels, duration, layers: Vec::new() })
    }

    pub fn push(&mut self, layer: FoleyLayer) -> Result<(), DesignError> {
        if self.layers.len() >= MAX_LAYERS {
            return Err(DesignError::TooManyLayers(MAX_LAYERS));
        }
        validate_layer(&layer, self.sample_rate)?;
        self.layers.push(layer);
        Ok(())
    }

    /// Mix every layer into a planar `f32` buffer. Same scene → same samples.
    pub fn render(&self) -> Result<PlanarAudio, DesignError> {
        check_rate(self.sample_rate)?;
        let channels = usize::from(self.channels);
        if channels != 1 && channels != 2 {
            return Err(DesignError::BadChannelCount);
        }
        if self.layers.len() > MAX_LAYERS {
            return Err(DesignError::TooManyLayers(MAX_LAYERS));
        }
        let frames = duration_frames(self.duration, self.sample_rate)?;
        let mut out = PlanarAudio::silence(self.sample_rate, channels, frames)?;
        for layer in &self.layers {
            mix_layer(&mut out, layer)?;
        }
        out.sanitize();
        Ok(out)
    }
}

fn validate_layer(layer: &FoleyLayer, sample_rate: u32) -> Result<(), DesignError> {
    if layer.id.trim().is_empty() || layer.id.len() > 64 {
        return Err(DesignError::BadLayer { id: layer.id.clone(), reason: "id must be 1–64 characters".into() });
    }
    if !layer.gain.is_finite() || !layer.pan.is_finite() {
        return Err(DesignError::NonFinite);
    }
    if !(0.0..=4.0).contains(&layer.gain) {
        return Err(DesignError::BadLayer { id: layer.id.clone(), reason: "gain must be between 0 and 4".into() });
    }
    if !(-1.0..=1.0).contains(&layer.pan) {
        return Err(DesignError::BadLayer { id: layer.id.clone(), reason: "pan must be between -1 and 1".into() });
    }
    if layer.start.0 < 0 || layer.duration.0 <= 0 || layer.fade_in.0 < 0 || layer.fade_out.0 < 0 {
        return Err(DesignError::BadLayer { id: layer.id.clone(), reason: "start, duration and fades must be non-negative ticks".into() });
    }
    duration_frames(layer.duration, sample_rate)?;
    Ok(())
}

fn mix_layer(out: &mut PlanarAudio, layer: &FoleyLayer) -> Result<(), DesignError> {
    validate_layer(layer, out.sample_rate)?;
    let start = tick_to_frames(layer.start, out.sample_rate)?;
    let len = duration_frames(layer.duration, out.sample_rate)?;
    let fade_in = tick_to_frames(layer.fade_in, out.sample_rate).unwrap_or(0).min(len);
    let fade_out = tick_to_frames(layer.fade_out, out.sample_rate).unwrap_or(0).min(len);
    let mono = render_mono(&layer.generator, out.sample_rate, len, layer.seed)?;
    let (lg, rg) = pan_gains(layer.pan);
    let frames = out.frames();
    for i in 0..len {
        let dst = start.saturating_add(i);
        if dst >= frames {
            break;
        }
        let env = fade_gain(i, len, fade_in, fade_out) * layer.gain;
        let sample = mono.get(i).copied().unwrap_or(0.0) * env;
        if out.channels() == 1 {
            if let Some(p) = out.planes.get_mut(0).and_then(|c| c.get_mut(dst)) {
                *p += sample;
            }
        } else {
            if let Some(p) = out.planes.get_mut(0).and_then(|c| c.get_mut(dst)) {
                *p += sample * lg;
            }
            if let Some(p) = out.planes.get_mut(1).and_then(|c| c.get_mut(dst)) {
                *p += sample * rg;
            }
        }
    }
    Ok(())
}

/// Mix two planar buffers of the same rate and channel count (layer-style overlay).
pub fn mix_planar(base: &PlanarAudio, overlay: &PlanarAudio, start: Tick, gain: f32) -> Result<PlanarAudio, DesignError> {
    if base.sample_rate != overlay.sample_rate {
        return Err(DesignError::UnsupportedSampleRate(overlay.sample_rate));
    }
    if base.channels() != overlay.channels() {
        return Err(DesignError::BadChannelCount);
    }
    if !gain.is_finite() {
        return Err(DesignError::NonFinite);
    }
    let mut out = base.clone();
    let offset = tick_to_frames(start, base.sample_rate)?;
    let g = gain.clamp(0.0, 4.0);
    for (ch, plane) in overlay.planes.iter().enumerate() {
        for (i, &s) in plane.iter().enumerate() {
            let dst = offset.saturating_add(i);
            if let Some(slot) = out.planes.get_mut(ch).and_then(|c| c.get_mut(dst)) {
                *slot += s * g;
            }
        }
    }
    out.sanitize();
    Ok(out)
}

/// Deterministic seed derived from a layer id, used when the caller does not pick one.
pub fn seed_from_id(id: &str) -> u64 {
    let mut rng = Rng::new(0xCFA4_5F58);
    for b in id.as_bytes() {
        rng = Rng::new(rng.next_u64() ^ u64::from(*b));
    }
    rng.next_u64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::{FootstepParams, RainParams};

    #[test]
    fn two_layers_offset_by_ticks_do_not_overlap_early() {
        let sr = 48_000;
        let half = Tick::from_units(sr as i64 / 2, sr as i64);
        let one = Tick::from_units(sr as i64, sr as i64);
        let mut scene = SoundDesignScene::new(sr, 1, one).unwrap();
        scene.push(FoleyLayer::new("a", ProceduralKind::Footstep(FootstepParams::default()), Tick::ZERO, half, 1)).unwrap();
        scene.push(FoleyLayer::new("b", ProceduralKind::Rain(RainParams::default()), half, half, 2)).unwrap();
        let mixed = scene.render().unwrap();
        let only_a = {
            let mut s = SoundDesignScene::new(sr, 1, one).unwrap();
            s.push(FoleyLayer::new("a", ProceduralKind::Footstep(FootstepParams::default()), Tick::ZERO, half, 1)).unwrap();
            s.render().unwrap()
        };
        let n = (sr / 2) as usize;
        assert_eq!(&mixed.planes[0][..n], &only_a.planes[0][..n]);
        assert!(mixed.planes[0][n..].iter().any(|s| s.abs() > 0.0001));
    }
}
