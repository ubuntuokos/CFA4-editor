// SPDX-License-Identifier: GPL-3.0-or-later
//! `qc.pink_st2095`: the band-limited calibration pink noise of SMPTE ST 2095-1, re-expressed in
//! Rust from the BSD-3-Clause reference script `ST-2095-Generator.py` (SMPTE, st2095-1a,
//! commit b77131a22d4cdfddf287df5abd2a3fa8ec8f947f; see `COPYING.BSD-3-SMPTE` and the reused
//! code register in `docs/licensing.md`). Copyright (c) 2015, 2021, The Society of Motion
//! Picture and Television Engineers. All rights reserved.
//!
//! The signal is a linear congruential PRNG, a parallel network of first-order low-pass filters
//! (the pink slope), a four-biquad band-pass (10 Hz to 22.4 kHz) and a clip at -9.5 dBFS. It is
//! fully deterministic, so the same samples come out on every machine (`f64` throughout, like
//! the reference). Only 48 kHz and 96 kHz are defined by the standard.

/// Peak clip threshold of the standard, dB FS.
const MAX_PEAK_DB: f64 = -9.5;
/// Longest signal this generator produces, seconds (bounds the allocation, R2.4).
pub const MAX_SECONDS: f32 = 600.0;
/// Most channels it produces.
pub const MAX_CHANNELS: usize = 64;
/// RMS level of the ST 2095-1 noise on a true digital full-scale scale (sine peak = 0 dBFS
/// would read 3.01 dB higher: the standard's -18.5 dB AES FS), dB FS.
pub const ST2095_RMS_DBFS: f64 = -21.5;
/// The reference level of the calibration chain, dB FS RMS, for RP 200 style monitor
/// alignment (a pink noise at this level is the 85 dB SPL reference per screen channel).
/// The level itself must be checked against the RP 200 text before a release claim.
pub const RP200_REFERENCE_DBFS: f64 = -20.0;

struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    w1: f64,
    w2: f64,
}

impl Biquad {
    fn new(b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) -> Self {
        Biquad { b0, b1, b2, a1, a2, w1: 0.0, w2: 0.0 }
    }

    /// Direct Form II, as the reference.
    fn run(&mut self, x: f64) -> f64 {
        let w = x - self.a1 * self.w1 - self.a2 * self.w2;
        let y = self.b0 * w + self.b1 * self.w1 + self.b2 * self.w2;
        self.w2 = self.w1;
        self.w1 = w;
        y
    }
}

fn highpass(re: f64, im: f64, w0t: f64) -> Biquad {
    let a1 = -2.0 * (-re * w0t).exp() * (im * w0t).cos();
    let a2 = (2.0 * -re * w0t).exp();
    let b0 = (1.0 - a1 + a2) / 4.0;
    Biquad::new(b0, -2.0 * b0, b0, a1, a2)
}

fn lowpass(k: f64, q: f64) -> Biquad {
    let k2 = k * k;
    let d = k2 + k / q + 1.0;
    let b0 = k2 / d;
    Biquad::new(b0, 2.0 * b0, b0, 2.0 * (k2 - 1.0) / d, (k2 - k / q + 1.0) / d)
}

/// The ST 2095-1 noise as 24-bit signed samples (the reference script's output, bit for bit),
/// one channel; `None` when `rate` is not 48000 or 96000 or `seconds` is not in `0..=MAX_SECONDS`.
/// The length is a whole number of generator periods (10.92 s at 48 kHz, 10.92 s at 96 kHz),
/// at least `seconds` long and at least one period.
pub fn pink_st2095_24bit(rate: u32, seconds: f32) -> Option<Vec<i32>> {
    if !(0.0..=MAX_SECONDS).contains(&seconds) || seconds.is_nan() {
        return None;
    }
    let (period, step): (u64, u64) = match rate {
        48_000 => (524_288, 52_737),
        96_000 => (1_048_576, 163_841),
        _ => return None,
    };
    let rand_max = period - 1;
    let scale = 2.0 / rand_max as f64;
    let max_amp = 10f64.powf(MAX_PEAK_DB / 20.0);
    let fs = f64::from(rate);
    let (hp_fc, lp_fc) = (10.0, 22_400.0f64.min(fs / 2.0));
    let w0t = 2.0 * std::f64::consts::PI * hp_fc / fs;
    let k = ((2.0 * std::f64::consts::PI * lp_fc / fs) / 2.0).tan();
    let mut band = [highpass(0.382_683_5, 0.923_879_5, w0t), highpass(0.923_879_5, 0.382_683_5, w0t), lowpass(k, 1.306_563), lowpass(k, 0.541_196)];

    let wanted = period + (f64::from(rate) * f64::from(seconds)).ceil() as u64;
    let total = wanted.div_ceil(period) * period;
    let mut out = Vec::with_capacity((total - period) as usize);
    let (mut seed, mut lp, mut lp6) = (0u64, [0.0f64; 5], 0.0f64);
    for i in 0..total {
        seed = (1_664_525u64.wrapping_mul(seed).wrapping_add(step)) & rand_max;
        let white = seed as f64 * scale - 1.0;
        lp[0] = 0.999_455_1 * lp[0] + 0.001_981_666_886_219_89 * white;
        lp[1] = 0.996_985_9 * lp[1] + 0.002_637_023_341_840_61 * white;
        lp[2] = 0.984_447_0 * lp[2] + 0.006_432_137_102_023_31 * white;
        lp[3] = 0.916_175_7 * lp[3] + 0.014_389_525_383_628_2 * white;
        lp[4] = 0.656_339_9 * lp[4] + 0.026_984_085_410_646_1 * white;
        let mut pink = lp.iter().sum::<f64>() + lp6 + white * 0.034_267_583_215_930_6;
        lp6 = white * 0.008_876_611_800_935_6;
        for stage in &mut band {
            pink = stage.run(pink);
        }
        pink = pink.clamp(-max_amp, max_amp);
        if i > rand_max {
            // the script scales to a 32-bit integer (truncating toward zero) and drops the low byte
            let v = (pink * 2_147_483_647.0) as i32;
            out.push(v >> 8);
        }
    }
    Some(out)
}

/// `qc.pink_st2095`: the standard's noise as planar `f32` (every channel identical, as in the
/// standard). `None` as for [`pink_st2095_24bit`], or when `channels` is 0 or above
/// [`MAX_CHANNELS`].
pub fn pink_st2095(rate: u32, channels: usize, seconds: f32) -> Option<Vec<Vec<f32>>> {
    if channels == 0 || channels > MAX_CHANNELS {
        return None;
    }
    let mono: Vec<f32> = pink_st2095_24bit(rate, seconds)?.into_iter().map(|v| v as f32 / 8_388_608.0).collect();
    Some(vec![mono; channels])
}
