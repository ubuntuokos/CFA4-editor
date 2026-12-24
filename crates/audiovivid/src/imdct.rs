// SPDX-License-Identifier: GPL-3.0-or-later
//! Inverse MDCT with windowing and overlap-add (7.12).
//!
//! From the standard: 2048-point sine window for long frames, 256-point for the eight short blocks, the
//! cut-in window (1024 sine, 448 ones, 128 sine, 448 zeros) and cut-out window (the mirror image), and the
//! overlap rule (first half of a frame added to the second half of the previous one).
//! Not in the text, assumed (unverified): the transform is the usual
//! `y[n] = 2/M * w[n] * sum_k X[k] cos(pi/M (n + 1/2 + M/2)(k + 1/2))` (M = N / 2 coefficients), the eight
//! short blocks start at sample 448 + 128 b of the 2048-sample frame buffer (the geometry that makes the
//! cut-in and cut-out windows line up), and the frame hop is 1024 samples.
use crate::error::{Error, Result};

/// Window control parameter (`transformType`): 0 long, 1 short, 2 cut-in, 3 cut-out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowType {
    /// 0x0.
    Long,
    /// 0x1: eight short blocks.
    Short,
    /// 0x2: long-to-short transition.
    CutIn,
    /// 0x3: short-to-long transition.
    CutOut,
}

impl WindowType {
    /// From the 2-bit `transformType`.
    pub fn from_bits(v: u32) -> Option<Self> {
        Some(match v {
            0 => Self::Long,
            1 => Self::Short,
            2 => Self::CutIn,
            3 => Self::CutOut,
            _ => return None,
        })
    }
}

const M: usize = 1024;
const FRAME: usize = 2 * M;

/// Cosine table for `cos(pi / (4 m) * i)`, `i` in `0..8 m`.
fn cos_table(m: usize) -> Vec<f32> {
    (0..8 * m).map(|i| (std::f64::consts::PI * i as f64 / (4 * m) as f64).cos() as f32).collect()
}

/// Raw inverse MDCT of `m` coefficients to `2 m` samples (no window), scaled by `2 / m`.
fn imdct_raw(x: &[f32], m: usize, tab: &[f32], out: &mut [f32]) {
    let period = 8 * m;
    for (n, o) in out.iter_mut().enumerate().take(2 * m) {
        let mut acc = 0f64;
        let a = 2 * n + 1 + m;
        for (k, &c) in x.iter().enumerate().take(m) {
            acc += f64::from(c) * f64::from(tab[(a * (2 * k + 1)) % period]);
        }
        *o = (acc * 2.0 / m as f64) as f32;
    }
}

fn sine_window(len: usize) -> Vec<f32> {
    (0..len).map(|n| (std::f64::consts::PI * (n as f64 + 0.5) / len as f64).sin() as f32).collect()
}

/// The 2048-sample window of a long, cut-in or cut-out frame.
pub fn frame_window(t: WindowType) -> Vec<f32> {
    let long = sine_window(FRAME);
    let short = sine_window(256);
    let mut w = vec![0f32; FRAME];
    match t {
        WindowType::Long | WindowType::Short => w.copy_from_slice(&long),
        WindowType::CutIn => {
            w[..1024].copy_from_slice(&long[..1024]);
            w[1024..1472].fill(1.0);
            w[1472..1600].copy_from_slice(&short[128..]);
        }
        WindowType::CutOut => {
            w[448..576].copy_from_slice(&short[..128]);
            w[576..1024].fill(1.0);
            w[1024..].copy_from_slice(&long[1024..]);
        }
    }
    w
}

/// Stateful synthesis of one channel: keeps the overlapping second half of the previous frame.
pub struct Synthesis {
    tail: Vec<f32>,
    tab_long: Vec<f32>,
    tab_short: Vec<f32>,
    long_win: [Vec<f32>; 3],
    short_win: Vec<f32>,
}

impl Default for Synthesis {
    fn default() -> Self {
        Self::new()
    }
}

impl Synthesis {
    /// A synthesis with silent history.
    pub fn new() -> Self {
        Synthesis {
            tail: vec![0.0; M],
            tab_long: cos_table(M),
            tab_short: cos_table(128),
            long_win: [frame_window(WindowType::Long), frame_window(WindowType::CutIn), frame_window(WindowType::CutOut)],
            short_win: sine_window(256),
        }
    }

    /// Turns the 1024 coefficients of one frame into 1024 output samples. For a short frame
    /// `spectrum` holds the eight de-interleaved blocks one after the other (see `inverse_grouping`).
    pub fn process(&mut self, spectrum: &[f32], t: WindowType) -> Result<Vec<f32>> {
        if spectrum.len() != M {
            return Err(Error::Malformed("spectrum is not 1024 coefficients"));
        }
        let mut buf = vec![0f32; FRAME];
        match t {
            WindowType::Short => {
                let mut tmp = vec![0f32; 256];
                for b in 0..8 {
                    imdct_raw(&spectrum[b * 128..(b + 1) * 128], 128, &self.tab_short, &mut tmp);
                    for (n, v) in tmp.iter().enumerate() {
                        buf[448 + 128 * b + n] += v * self.short_win[n];
                    }
                }
            }
            _ => {
                imdct_raw(spectrum, M, &self.tab_long, &mut buf);
                let w = match t {
                    WindowType::Long => &self.long_win[0],
                    WindowType::CutIn => &self.long_win[1],
                    _ => &self.long_win[2],
                };
                buf.iter_mut().zip(w).for_each(|(v, w)| *v *= w);
            }
        }
        let out: Vec<f32> = buf[..M].iter().zip(&self.tail).map(|(a, b)| a + b).collect();
        self.tail.copy_from_slice(&buf[M..]);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test-only forward MDCT with the matching convention (window applied here).
    fn mdct(x: &[f32], w: &[f32], m: usize, tab: &[f32]) -> Vec<f32> {
        (0..m)
            .map(|k| {
                let mut acc = 0f64;
                for n in 0..2 * m {
                    acc += f64::from(x[n] * w[n]) * f64::from(tab[((2 * n + 1 + m) * (2 * k + 1)) % (8 * m)]);
                }
                acc as f32
            })
            .collect()
    }

    #[test]
    fn windows_have_the_documented_shape() {
        let ci = frame_window(WindowType::CutIn);
        assert_eq!((ci[1023] > 0.99, ci[1024], ci[1471], ci[1472] > 0.99, ci[1599] < 0.02, ci[1600], ci[2047]), (true, 1.0, 1.0, true, true, 0.0, 0.0));
        let co = frame_window(WindowType::CutOut);
        assert_eq!((co[447], co[448] < 0.02, co[575] > 0.99, co[576], co[1023], co[2047] < 0.01), (0.0, true, true, 1.0, 1.0, true));
    }

    #[test]
    fn perfect_reconstruction_across_all_window_transitions() {
        let types = [WindowType::Long, WindowType::Long, WindowType::CutIn, WindowType::Short, WindowType::CutOut, WindowType::Long, WindowType::Long];
        let total = 1024 * (types.len() + 1);
        let sig: Vec<f32> = (0..total).map(|i| ((i * 7919) % 211) as f32 / 211.0 - 0.5 + (i as f32 * 0.01).sin()).collect();
        let (tl, ts) = (cos_table(1024), cos_table(128));
        let mut syn = Synthesis::new();
        let mut out = Vec::new();
        for (f, &t) in types.iter().enumerate() {
            let seg = &sig[f * 1024..f * 1024 + 2048];
            let spec = if t == WindowType::Short {
                let sw = sine_window(256);
                (0..8).flat_map(|b| mdct(&seg[448 + 128 * b..448 + 128 * b + 256], &sw, 128, &ts)).collect()
            } else {
                mdct(seg, &frame_window(t), 1024, &tl)
            };
            out.extend(syn.process(&spec, t).expect("frame"));
        }
        // output frame f is the input delayed by one hop; skip the first frame (no history)
        for i in 1024..out.len() {
            assert!((out[i] - sig[i]).abs() < 2e-3, "sample {i}: {} vs {}", out[i], sig[i]);
        }
        assert!(syn.process(&[0.0; 10], WindowType::Long).is_err());
    }
}
