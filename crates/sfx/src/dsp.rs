//! Small, allocation-light helpers for the procedural generators. Original code; no `audio-dsp`
//! dependency, so this crate stays usable while that crate is under other work.

use crate::pcm::sanitize_sample;

/// One-pole low-pass. `cutoff_hz` is clamped below Nyquist.
#[derive(Debug, Clone)]
pub struct OnePole {
    a: f32,
    z: f32,
}

impl OnePole {
    pub fn lowpass(sample_rate: u32, cutoff_hz: f32) -> Self {
        let nyquist = (sample_rate as f32) * 0.49;
        let fc = if cutoff_hz.is_finite() { cutoff_hz.clamp(10.0, nyquist.max(10.0)) } else { 1_000.0 };
        let x = (-2.0 * std::f32::consts::PI * fc / sample_rate.max(1) as f32).exp();
        Self { a: x, z: 0.0 }
    }

    pub fn process(&mut self, x: f32) -> f32 {
        let x = sanitize_sample(x);
        self.z = x + self.a * (self.z - x);
        sanitize_sample(self.z)
    }
}

/// High-pass as input minus a low-pass of the same cutoff.
#[derive(Debug, Clone)]
pub struct HighPass {
    lp: OnePole,
}

impl HighPass {
    pub fn new(sample_rate: u32, cutoff_hz: f32) -> Self {
        Self { lp: OnePole::lowpass(sample_rate, cutoff_hz) }
    }

    pub fn process(&mut self, x: f32) -> f32 {
        sanitize_sample(x - self.lp.process(x))
    }
}

/// Exponential decay envelope, 1 at t=0.
pub fn exp_decay(i: usize, sample_rate: u32, half_life_s: f32) -> f32 {
    let hl = if half_life_s.is_finite() { half_life_s.clamp(0.001, 8.0) } else { 0.05 };
    let t = i as f32 / sample_rate.max(1) as f32;
    sanitize_sample((-std::f32::consts::LN_2 * t / hl).exp())
}

/// Linear fade-in / fade-out gain at sample `i` of a `frames`-long layer.
pub fn fade_gain(i: usize, frames: usize, fade_in: usize, fade_out: usize) -> f32 {
    if frames == 0 {
        return 0.0;
    }
    let mut g = 1.0f32;
    if fade_in > 0 && i < fade_in {
        g *= i as f32 / fade_in as f32;
    }
    if fade_out > 0 {
        let start = frames.saturating_sub(fade_out);
        if i >= start {
            let remain = frames.saturating_sub(i);
            g *= remain as f32 / fade_out as f32;
        }
    }
    sanitize_sample(g.clamp(0.0, 1.0))
}

/// Constant-power pan. `pan` is `-1` (left) … `1` (right). Returns `(left, right)` gains.
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let p = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
    let angle = (p + 1.0) * std::f32::consts::FRAC_PI_4;
    (sanitize_sample(angle.cos()), sanitize_sample(angle.sin()))
}

/// Sine oscillator sample.
pub fn sine(phase: f32) -> f32 {
    sanitize_sample(phase.sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_is_constant_power_and_centred() {
        let (l, r) = pan_gains(0.0);
        assert!((l - r).abs() < 1e-5);
        let (l, r) = pan_gains(-1.0);
        assert!(l > 0.99 && r.abs() < 1e-5);
        let (l, r) = pan_gains(f32::NAN);
        assert!((l - r).abs() < 1e-5);
    }

    #[test]
    fn fade_starts_silent_and_ends_silent() {
        assert_eq!(fade_gain(0, 100, 10, 10), 0.0);
        assert!(fade_gain(50, 100, 10, 10) > 0.99);
        assert!(fade_gain(99, 100, 10, 10) < 0.15);
    }
}
