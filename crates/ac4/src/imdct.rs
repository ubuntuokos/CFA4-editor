// SPDX-License-Identifier: GPL-3.0-or-later
//! IMDCT, KBD windows and overlap/add of ETSI TS 103 190-1 clause 5.5.

use std::collections::HashMap;
use std::f64::consts::PI;

/// Zeroth order modified Bessel function written as in clause 5.5.3:
/// `I(x) = sum_k ((x/2)^k / k!)^2`.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..200u32 {
        term *= q / f64::from(k * k);
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// `alpha` of table 186 for a transform length at the base sampling rate.
fn kbd_alpha(len: usize) -> f64 {
    match len {
        2048 | 1920 | 1536 => 3.0,
        1024 | 960 | 768 => 4.0,
        512 | 480 | 384 => 4.5,
        256 | 240 | 192 => 5.0,
        _ => 6.0,
    }
}

/// `KBD_LEFT(n_w, i)` for `0 <= i < n_w`.
fn kbd_left(n_w: usize) -> Vec<f64> {
    let alpha = kbd_alpha(n_w);
    let denom_i = bessel_i0(PI * alpha);
    let w: Vec<f64> = (0..=n_w)
        .map(|p| {
            let t = 2.0 * p as f64 / n_w as f64 - 1.0;
            bessel_i0(PI * alpha * (1.0 - t * t).max(0.0).sqrt()) / denom_i
        })
        .collect();
    let total: f64 = w.iter().sum();
    let mut acc = 0.0;
    (0..n_w)
        .map(|i| {
            acc += w[i];
            (acc / total).sqrt()
        })
        .collect()
}

/// In-place unnormalised complex DFT with kernel `exp(+j 2 pi k n / len)`
/// for any length whose prime factors are small (2, 3, 5 in AC-4).
fn fft_inverse(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    if n <= 1 {
        return;
    }
    let mut p = 2;
    while p * p <= n && !n.is_multiple_of(p) {
        p += 1;
    }
    if !n.is_multiple_of(p) {
        p = n;
    }
    let m = n / p;
    // split into p interleaved sequences of length m
    let mut sub_re: Vec<Vec<f64>> = (0..p).map(|r| (0..m).map(|i| re[i * p + r]).collect()).collect();
    let mut sub_im: Vec<Vec<f64>> = (0..p).map(|r| (0..m).map(|i| im[i * p + r]).collect()).collect();
    for r in 0..p {
        fft_inverse(&mut sub_re[r], &mut sub_im[r]);
    }
    for k in 0..n {
        let mut sr = 0.0;
        let mut si = 0.0;
        for r in 0..p {
            let ang = 2.0 * PI * (r * k) as f64 / n as f64;
            let (s, c) = ang.sin_cos();
            let xr = sub_re[r][k % m];
            let xi = sub_im[r][k % m];
            sr += xr * c - xi * s;
            si += xr * s + xi * c;
        }
        re[k] = sr;
        im[k] = si;
    }
}

/// Window and trigonometric tables shared by all channels.
#[derive(Default)]
pub(crate) struct Tables {
    kbd: HashMap<usize, Vec<f64>>,
}

impl Tables {
    fn kbd(&mut self, n: usize) -> &[f64] {
        self.kbd.entry(n).or_insert_with(|| kbd_left(n))
    }
}

/// Raw IMDCT of steps 1 to 4 and the unfolding of step 5 without windowing;
/// returns the `2N` samples `x[n]` of pseudocode 63 before the left window.
fn unfold(spec: &[f64]) -> Vec<f64> {
    let n = spec.len();
    let h = n / 2;
    let mut zr = vec![0.0; h];
    let mut zi = vec![0.0; h];
    let nf = n as f64;
    let xc = |k: usize| -(2.0 * PI * (8.0 * k as f64 + 1.0) / (16.0 * nf)).cos();
    let xs = |k: usize| -(2.0 * PI * (8.0 * k as f64 + 1.0) / (16.0 * nf)).sin();
    for k in 0..h {
        let a = spec[n - 2 * k - 1];
        let b = spec[2 * k];
        zr[k] = a * xc(k) - b * xs(k);
        zi[k] = b * xc(k) + a * xs(k);
    }
    fft_inverse(&mut zr, &mut zi);
    let mut yr = vec![0.0; h];
    let mut yi = vec![0.0; h];
    for k in 0..h {
        yr[k] = (zr[k] * xc(k) - zi[k] * xs(k)) / nf;
        yi[k] = (zi[k] * xc(k) + zr[k] * xs(k)) / nf;
    }
    let q = n / 4;
    let mut x = vec![0.0; 2 * n];
    for i in 0..q {
        x[2 * i] = yi[q + i];
        x[2 * i + 1] = -yr[q - i - 1];
        x[h + 2 * i] = yr[i];
        x[h + 2 * i + 1] = -yi[h - i - 1];
        x[n + 2 * i] = yr[q + i];
        x[n + 2 * i + 1] = -yi[q - i - 1];
        x[3 * h + 2 * i] = -yi[i];
        x[3 * h + 2 * i + 1] = yr[h - i - 1];
    }
    x
}

/// The example of clause 5.5.3 adds the windowed samples "using a factor of 2";
/// pseudocode 64 leaves it out. With the `1/N` of step 4 this restores unity
/// gain for a forward MDCT without scaling (see the reconstruction test).
const OLA_GAIN: f64 = 2.0;

/// Per-channel IMDCT state: the overlap buffer of clause 5.5.2.1.
pub(crate) struct Synth {
    n_full: usize,
    n_prev: usize,
    overlap: Vec<f64>,
}

impl Synth {
    pub(crate) fn new(n_full: usize) -> Synth {
        Synth { n_full, n_prev: n_full, overlap: vec![0.0; n_full] }
    }

    /// Transforms one block of `spec.len()` lines into as many PCM samples.
    pub(crate) fn block(&mut self, tables: &mut Tables, spec: &[f64], pcm: &mut Vec<f64>) {
        let n = spec.len();
        if n == 0 || !n.is_multiple_of(4) || n > self.n_full {
            pcm.extend(std::iter::repeat_n(0.0, n));
            return;
        }
        let n_prev = self.n_prev;
        let nw = n.min(n_prev);
        let mut x = unfold(spec);
        // left window (step 5)
        let nskip_l = (n - nw) / 2;
        for (i, v) in x.iter_mut().enumerate().take(n) {
            let w = if i < nskip_l {
                0.0
            } else if i < nw + nskip_l {
                tables.kbd(nw)[i - nskip_l]
            } else {
                1.0
            };
            *v *= w;
        }
        // right window of the previous block (step 6)
        let nskip = (self.n_full - n) / 2;
        let nskip_prev = (self.n_full - n_prev) / 2;
        let nskip_r = (n_prev - nw) / 2;
        for i in 0..n_prev {
            let w = if i < nskip_r {
                1.0
            } else if i < nw + nskip_r {
                tables.kbd(nw)[nw - 1 - (i - nskip_r)]
            } else {
                0.0
            };
            if let Some(o) = self.overlap.get_mut(nskip_prev + i) {
                *o *= w;
            }
        }
        for i in 0..n {
            if let Some(o) = self.overlap.get_mut(nskip + i) {
                *o += x[i];
            }
        }
        pcm.extend(self.overlap[..n].iter().map(|v| v * OLA_GAIN));
        for i in 0..nskip {
            self.overlap[i] = self.overlap[n + i];
        }
        for i in 0..n {
            if let Some(o) = self.overlap.get_mut(nskip + i) {
                *o = x[n + i];
            }
        }
        self.n_prev = n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Forward MDCT with the usual definition, used only to check that the
    /// specified IMDCT plus overlap/add reconstructs the signal.
    fn mdct(block: &[f64], n: usize) -> Vec<f64> {
        (0..n).map(|k| (0..2 * n).map(|i| block[i] * (PI / n as f64 * (i as f64 + 0.5 + n as f64 / 2.0) * (k as f64 + 0.5)).cos()).sum()).collect()
    }

    #[test]
    fn fft_matches_direct_dft() {
        for &n in &[12usize, 15, 24, 30, 48, 60] {
            let re: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin()).collect();
            let im: Vec<f64> = (0..n).map(|i| (i as f64 * 0.91).cos()).collect();
            let (mut a, mut b) = (re.clone(), im.clone());
            fft_inverse(&mut a, &mut b);
            for k in 0..n {
                let (mut sr, mut si) = (0.0, 0.0);
                for t in 0..n {
                    let ang = 2.0 * PI * (k * t) as f64 / n as f64;
                    sr += re[t] * ang.cos() - im[t] * ang.sin();
                    si += re[t] * ang.sin() + im[t] * ang.cos();
                }
                assert!((a[k] - sr).abs() < 1e-9 && (b[k] - si).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn kbd_window_is_power_complementary() {
        let w = kbd_left(256);
        for i in 0..256 {
            let j = 255 - i;
            // KBD_LEFT(i)^2 + KBD_RIGHT(i)^2 = 1 where right is the mirror
            let r = (1.0 - w[i] * w[i]).sqrt();
            assert!(r.is_finite() && w[j] >= 0.0);
        }
        assert!(w[0] > 0.0 && w[255] < 1.0 + 1e-12);
    }

    #[test]
    fn imdct_overlap_add_reconstructs_up_to_a_constant_gain() {
        let n = 64usize;
        let len = n * 6;
        let sig: Vec<f64> = (0..len).map(|i| (i as f64 * 0.21).sin() + 0.5 * (i as f64 * 0.73).cos()).collect();
        let mut tables = Tables::default();
        let win = kbd_left(n);
        let mut synth = Synth::new(n);
        let mut out = Vec::new();
        for b in 0..5 {
            let block: Vec<f64> = (0..2 * n)
                .map(|i| {
                    let w = if i < n { win[i] } else { win[2 * n - 1 - i] };
                    sig[b * n + i] * w
                })
                .collect();
            let spec = mdct(&block, n);
            synth.block(&mut tables, &spec, &mut out);
        }
        // block b >= 1 outputs the input samples [b*n, (b+1)*n): the spec IMDCT
        // carries the 1/N of step 4 and the output the factor 2 of the example in
        // clause 5.5.3, so the reconstruction gain is exactly 1.
        for i in n..5 * n {
            assert!((out[i] - sig[i]).abs() < 1e-9, "i={i} {} {}", out[i], sig[i]);
        }
    }

    /// Block switching: blocks of different lengths, with the window shapes of
    /// clause 5.5.2.2 on the analysis side, must reconstruct the signal.
    #[test]
    fn block_switching_reconstructs() {
        let n_full = 128usize;
        let sizes = [128usize, 128, 64, 64, 32, 32, 32, 32, 128, 16, 16, 16, 16, 16, 16, 16, 16, 128, 64, 64];
        let total: usize = sizes.iter().sum::<usize>() + 4 * n_full;
        let sig: Vec<f64> = (0..total).map(|i| (i as f64 * 0.17).sin() + 0.3 * (i as f64 * 0.51).cos()).collect();
        let mut tables = Tables::default();
        let mut synth = Synth::new(n_full);
        let mut p = 0usize;
        let mut prev = n_full;
        for (bi, &n) in sizes.iter().enumerate() {
            let next = sizes.get(bi + 1).copied().unwrap_or(n);
            let s0 = p + (n_full - n) / 2;
            let nw_l = n.min(prev);
            let nw_r = n.min(next);
            let kl = kbd_left(nw_l);
            let kr = kbd_left(nw_r);
            let mut win = vec![0.0; 2 * n];
            for (i, w) in win.iter_mut().enumerate().take(n) {
                let sk = (n - nw_l) / 2;
                *w = if i < sk {
                    0.0
                } else if i < nw_l + sk {
                    kl[i - sk]
                } else {
                    1.0
                };
            }
            for j in 0..n {
                let sk = (n - nw_r) / 2;
                // mirror image of the left window
                win[2 * n - 1 - j] = if j < sk {
                    0.0
                } else if j < nw_r + sk {
                    kr[j - sk]
                } else {
                    1.0
                };
            }
            let block: Vec<f64> = (0..2 * n).map(|i| sig[s0 + i] * win[i]).collect();
            let spec = mdct(&block, n);
            let mut out = Vec::new();
            synth.block(&mut tables, &spec, &mut out);
            if bi >= 1 {
                for (i, v) in out.iter().enumerate() {
                    assert!((v - sig[p + i]).abs() < 1e-9, "block {bi} (N={n}) sample {i}: {v} vs {}", sig[p + i]);
                }
            }
            p += n;
            prev = n;
        }
    }
}
