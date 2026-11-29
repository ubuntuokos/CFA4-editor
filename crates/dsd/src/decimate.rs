//! DSD → PCM: a linear-phase low-pass FIR evaluated at the output rate, eight bits at a time.
//!
//! The filter is a Kaiser-windowed sinc (β = 10, about 100 dB stop-band) of 1024 taps per
//! DSD64 (scaled with the bit rate), cut off at 30 kHz: flat to 20 kHz, and everything that
//! would fold into 0–20 kHz at the 88.2 kHz output (68.2 kHz and up) is in the stop band.
//! Each byte of input selects one of 256 precomputed partial sums, so one output sample costs
//! `taps / 8` table lookups.

use crate::{DSD64, Dsd, Error, Result};

/// The PCM rate [`to_pcm`] produces.
pub const OUT_RATE: u32 = 88_200;

/// The pass-band edge the filter keeps flat (Hz).
pub const PASS_HZ: f64 = 20_000.0;
const CUTOFF_HZ: f64 = 30_000.0;
const BETA: f64 = 10.0;

/// The zeroth-order modified Bessel function of the first kind (power series).
pub(crate) fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..64 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// A Kaiser-windowed sinc low-pass of `len` taps, cut off at `cutoff` (cycles per sample),
/// normalised to a DC gain of `gain`.
pub(crate) fn kaiser_lowpass(len: usize, cutoff: f64, beta: f64, gain: f64) -> Vec<f64> {
    let mid = (len as f64 - 1.0) / 2.0;
    let norm = bessel_i0(beta);
    let mut h: Vec<f64> = (0..len)
        .map(|k| {
            let t = k as f64 - mid;
            let sinc = if t == 0.0 { 2.0 * cutoff } else { (2.0 * std::f64::consts::PI * cutoff * t).sin() / (std::f64::consts::PI * t) };
            let r = if mid == 0.0 { 0.0 } else { t / mid };
            let w = bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / norm;
            sinc * w
        })
        .collect();
    let sum: f64 = h.iter().sum();
    if sum != 0.0 {
        for v in &mut h {
            *v *= gain / sum;
        }
    }
    h
}

/// A decimator for one DSD rate.
pub struct Decimator {
    /// Input bytes per output sample.
    step: usize,
    /// One table of 256 partial sums per byte of the filter.
    tables: Vec<[f32; 256]>,
    /// The taps themselves, for a final byte that is only partly audio.
    taps: Vec<f32>,
}

impl Decimator {
    pub fn new(rate: u32) -> Result<Self> {
        crate::check_rate(rate)?;
        let factor = (rate / OUT_RATE) as usize;
        if !factor.is_multiple_of(8) {
            return Err(Error::Unsupported("DSD rate"));
        }
        let taps = 1024 * (rate / DSD64) as usize;
        // ±1 bits; PCM full scale is 50 % modulation, hence the gain of 2.
        let h = kaiser_lowpass(taps, CUTOFF_HZ / f64::from(rate), BETA, 2.0);
        let tables = h
            .chunks_exact(8)
            .map(|c| {
                let mut t = [0f32; 256];
                for (b, slot) in t.iter_mut().enumerate() {
                    let s: f64 = c.iter().enumerate().map(|(i, &v)| if b & (0x80 >> i) != 0 { v } else { -v }).sum();
                    *slot = s as f32;
                }
                t
            })
            .collect();
        Ok(Self { step: factor / 8, tables, taps: h.iter().map(|&v| v as f32).collect() })
    }

    /// Decimates one channel of packed bits (most significant bit first) holding `samples` bits.
    pub fn run(&self, bits: &[u8], samples: u64) -> Vec<f32> {
        let factor = (self.step * 8) as u64;
        let out_len = samples.div_ceil(factor) as usize;
        let half = self.tables.len() as isize / 2;
        // Only the first `samples` bits are audio: the padding of a final partial byte (and any
        // bytes after it) contributes nothing.
        let whole = (samples / 8).min(bits.len() as u64) as usize;
        let partial = if whole < bits.len() { (samples % 8) as usize } else { 0 };
        let len = whole as isize;
        let mut out = Vec::with_capacity(out_len);
        for m in 0..out_len {
            // Centre the filter on the output instant: no delay to compensate later.
            let start = (m * self.step) as isize - half;
            let mut acc = 0f32;
            if start >= 0 && start + self.tables.len() as isize <= len {
                let window = &bits[start as usize..start as usize + self.tables.len()];
                for (t, &b) in self.tables.iter().zip(window) {
                    acc += t[usize::from(b)];
                }
            } else {
                for (j, t) in self.tables.iter().enumerate() {
                    let i = start + j as isize;
                    if (0..len).contains(&i) {
                        acc += t[usize::from(bits[i as usize])];
                    } else if i == len && partial > 0 {
                        let b = bits[whole];
                        acc += self.taps[j * 8..j * 8 + partial].iter().enumerate().map(|(k, &v)| if b & (0x80 >> k) != 0 { v } else { -v }).sum::<f32>();
                    }
                }
            }
            out.push(acc);
        }
        out
    }
}

/// Decimates every channel to [`OUT_RATE`].
pub fn to_pcm(dsd: &Dsd) -> Result<(u32, Vec<Vec<f32>>)> {
    let d = Decimator::new(dsd.rate)?;
    Ok((OUT_RATE, dsd.channels.iter().map(|c| d.run(c, dsd.samples)).collect()))
}
