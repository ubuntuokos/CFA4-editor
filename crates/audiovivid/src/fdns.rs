// SPDX-License-Identifier: GPL-3.0-or-later
//! Inverse frequency-domain noise shaping (7.11): `DecodeFdShapingSideBits()` (table 45), LSF vector
//! dequantization (tables B.34 to B.46) and the LPC spectral envelope / inverse shaping of 7.11.3.4.
//!
//! The LSF-to-LPC conversion (7.11.3.3) follows 3GPP TS 26.445 clause 5.1.9.7 (formulas (59) to (62)); the LSF
//! values are in Hz on the `[0, 24000]` scale (the encoder's sampling rate is fixed to 48 kHz, table B.46 spans
//! 816 to 22046), `q = cos(pi f / 24000)`. See `lsf_to_lpc` for the misprints of the 3GPP text that were read
//! through the underlying mathematics. Assumed (unverified): the LPC polynomial is `A(z) = sum lpc[i] z^-i`
//! with `lpc[0] = 1` (the 3GPP convention; formula (24) of the standard prints the predictor form
//! `1 - sum a_i e^{j 2 pi i k / N}`, the same filter), `rawLpcGain` is the
//! reciprocal of the magnitude (not the square) of the FFT, the 4-fold interpolation is
//! `out[4 m + j] = g[m] + (g[m + 1] - g[m]) j / 4` (the last value held), and each sub-band's coefficients
//! are scaled by the band's mean envelope.
use crate::error::{Error, Result};
use crate::nn_tables as t;
use cfa4_bitstream::BitReader;

/// LPC order.
pub const LPC_ORDER: usize = 16;
/// 0.939999998 in the standard, the same f32 value as 0.94.
const GAMMA_LPC: f32 = 0.94;

/// Reads `DecodeFdShapingSideBits()`: 7 indices (high precision) or 5 (`lsfLbrFlag`).
pub fn parse_fd_shaping_side_bits(r: &mut BitReader<'_>, lsf_lbr: bool) -> Result<Vec<u16>> {
    let widths: &[u32] = if lsf_lbr { &[8, 8, 7, 7, 6] } else { &[8, 8, 7, 7, 6, 5, 5] };
    widths.iter().map(|&w| Ok(r.read_bits(w)? as u16)).collect()
}

fn vector(table: &[f32], dim: usize, idx: u16) -> Result<&[f32]> {
    let i = usize::from(idx);
    table.get(i * dim..(i + 1) * dim).ok_or(Error::Malformed("LSF codebook index out of range"))
}

/// Inverse quantization of the 16 LSF values: stage 1 vector (9 + 7) + stage 2 vector + mean (table B.46).
pub fn dequantize_lsf(indices: &[u16], lsf_lbr: bool) -> Result<[f32; LPC_ORDER]> {
    let (s1, s2): ([(&[f32], usize); 2], &[(&[f32], usize)]) = if lsf_lbr {
        ([(&t::B41, 9), (&t::B42, 7)], &[(&t::B43, 5), (&t::B44, 4), (&t::B45, 7)])
    } else {
        ([(&t::B34, 9), (&t::B35, 7)], &[(&t::B36, 3), (&t::B37, 3), (&t::B38, 3), (&t::B39, 3), (&t::B40, 4)])
    };
    if indices.len() != 2 + s2.len() {
        return Err(Error::Malformed("wrong number of LSF indices"));
    }
    let mut out = t::B46;
    let mut pos = 0;
    for (n, &(tab, dim)) in s1.iter().enumerate() {
        for (o, v) in out[pos..pos + dim].iter_mut().zip(vector(tab, dim, indices[n])?) {
            *o += v;
        }
        pos += dim;
    }
    pos = 0;
    for (n, &(tab, dim)) in s2.iter().enumerate() {
        for (o, v) in out[pos..pos + dim].iter_mut().zip(vector(tab, dim, indices[2 + n])?) {
            *o += v;
        }
        pos += dim;
    }
    Ok(out)
}

/// Upper bound of the LSF scale in Hz: the encoder's sampling rate is fixed to 48 kHz and the LSF range is
/// `[0, samplingRate / 2]` (7.11, annex encoder description d) 1)); table B.46 spans 816 to 22046 Hz.
pub const LSF_SCALE_HZ: f64 = 24000.0;

/// LSF to LPC conversion (7.11.3.3): LSF in Hz (scale `[0, 24000]`) to the LSP `q = cos(pi f / 24000)`, then
/// the LSP to LP coefficients of 3GPP TS 26.445 clause 5.1.9.7 (formulas (59) to (62)). Returns the coefficients
/// of `A(z) = sum lpc[i] z^-i` with `lpc[0] == 1`.
///
/// Reading of the printed formulas: they are the G.729 style recursions for the order 16 polynomials
/// `F1` / `F2` of degree 17 (`A(z) +- z^-17 A(1/z)`); the text prints `a_(16-i)` in (51) and `i = 8..16` in (62),
/// which only works with the coefficients indexed from 0 without `a_0`. The mathematically consistent forms
/// `a_(17-i)` are used: `a_i = (f1(i) + f2(i)) / 2` and `a_(17-i) = (f1(i) - f2(i)) / 2` for `i = 1..8`.
/// `F1` takes the LSPs `q[0], q[2], ..., q[14]`, `F2` the LSPs `q[1], q[3], ..., q[15]` (0-based).
pub fn lsf_to_lpc(lsf: &[f32; LPC_ORDER]) -> Result<[f32; LPC_ORDER + 1]> {
    if lsf.iter().any(|v| !v.is_finite()) {
        return Err(Error::Malformed("non-finite LSF value"));
    }
    let q: Vec<f64> = lsf.iter().map(|&f| (std::f64::consts::PI * f64::from(f) / LSF_SCALE_HZ).cos()).collect();
    let half = LPC_ORDER / 2;
    // formula (60): coefficients f'(0..=8) of the product of the quadratic factors
    let poly = |first: usize| -> [f64; 9] {
        let mut f = [0f64; 9];
        f[0] = 1.0;
        f[1] = -2.0 * q[first];
        for i in 2..=half {
            let b = -2.0 * q[first + 2 * (i - 1)];
            f[i] = b * f[i - 1] + 2.0 * f[i - 2];
            for j in (2..i).rev() {
                f[j] += b * f[j - 1] + f[j - 2];
            }
            f[1] += b;
        }
        f
    };
    let (p1, p2) = (poly(0), poly(1));
    // formula (61): multiply by (1 + z^-1) and (1 - z^-1)
    let mut f1 = [0f64; 9];
    let mut f2 = [0f64; 9];
    f1[0] = 1.0;
    f2[0] = 1.0;
    for i in 1..=half {
        f1[i] = p1[i] + p1[i - 1];
        f2[i] = p2[i] - p2[i - 1];
    }
    // formula (62)
    let mut a = [0f32; LPC_ORDER + 1];
    a[0] = 1.0;
    for i in 1..=half {
        a[i] = (0.5 * (f1[i] + f2[i])) as f32;
        a[LPC_ORDER + 1 - i] = (0.5 * (f1[i] - f2[i])) as f32;
    }
    Ok(a)
}

/// LPC to LSF (3GPP TS 26.445 clause 5.1.9.5), test-only (the decoder needs the other direction): the roots of
/// `F1'` / `F2'` are searched on 100 equally spaced points of `[0, pi]` with a 4-fold interval halving; returns
/// the angular frequencies in Hz on the 24 kHz scale, or `None` if fewer than 16 roots are found.
#[cfg(test)]
pub(crate) fn lpc_to_lsf(a: &[f32; LPC_ORDER + 1]) -> Option<[f32; LPC_ORDER]> {
    use std::f64::consts::PI;
    let a: Vec<f64> = a.iter().map(|&v| f64::from(v)).collect();
    let half = LPC_ORDER / 2;
    // formula (51), with a_(17-i) (see `lsf_to_lpc`)
    let (mut f1, mut f2) = ([0f64; 9], [0f64; 9]);
    f1[0] = 1.0;
    f2[0] = 1.0;
    for i in 1..=half {
        f1[i] = a[i] + a[LPC_ORDER + 1 - i] - f1[i - 1];
        f2[i] = a[i] - a[LPC_ORDER + 1 - i] + f2[i - 1];
    }
    // formula (52): 2 cos 8w + 2 f(1) cos 7w + ... + 2 f(7) cos w + f(8)
    let eval = |f: &[f64; 9], w: f64| -> f64 {
        let mut y = f[8];
        for k in 0..8 {
            y += 2.0 * f[k] * ((8 - k) as f64 * w).cos();
        }
        y
    };
    let mut out = Vec::new();
    let mut w = 0.0f64;
    let step = PI / 100.0;
    // alternate F1 and F2 starting with F1 (the roots interlace)
    let mut which = 0;
    let mut prev = eval(&f1, 0.0);
    while out.len() < LPC_ORDER {
        let f = if which == 0 { &f1 } else { &f2 };
        let hi = w + step;
        if hi > PI + 1e-9 {
            return None;
        }
        let cur = eval(f, hi);
        if prev * cur <= 0.0 {
            let (mut lo, mut up) = (w, hi);
            let mut flo = prev;
            for _ in 0..4 {
                let mid = 0.5 * (lo + up);
                let fm = eval(f, mid);
                if flo * fm <= 0.0 {
                    up = mid;
                } else {
                    lo = mid;
                    flo = fm;
                }
            }
            out.push((0.5 * (lo + up)) as f32);
            which ^= 1;
            // continue from the root with the other polynomial
            w = 0.5 * (lo + up);
            prev = eval(if which == 0 { &f1 } else { &f2 }, w);
        } else {
            w = hi;
            prev = cur;
        }
    }
    let mut lsf = [0f32; LPC_ORDER];
    for (o, v) in lsf.iter_mut().zip(out) {
        *o = (f64::from(v) / PI * LSF_SCALE_HZ) as f32;
    }
    Some(lsf)
}

/// LPC spectral envelope of 1024 frequencies from `lpc[0..=16]` (`lpc[0]` = 1), 7.11.3.4 a) 1) to 3).
pub fn lpc_envelope(lpc: &[f32; LPC_ORDER + 1]) -> Vec<f32> {
    let mut weight = 1.0f64;
    let mut weighted = [0f64; LPC_ORDER + 1];
    for (w, &a) in weighted.iter_mut().zip(lpc) {
        *w = f64::from(a) * weight;
        weight *= f64::from(GAMMA_LPC);
    }
    // 512-point FFT of the pre-rotated coefficients, first 256 bins: sum w_i e^{-j pi i (2 m + 1) / 512}
    let raw: Vec<f64> = (0..256)
        .map(|m| {
            let (mut re, mut im) = (0f64, 0f64);
            for (i, &w) in weighted.iter().enumerate() {
                let ang = std::f64::consts::PI * i as f64 * (2 * m + 1) as f64 / 512.0;
                re += w * ang.cos();
                im -= w * ang.sin();
            }
            1.0 / re.hypot(im).max(1e-12)
        })
        .collect();
    (0..1024)
        .map(|k| {
            let (m, j) = (k / 4, (k % 4) as f64);
            let next = raw.get(m + 1).copied().unwrap_or(raw[m]);
            (raw[m] + (next - raw[m]) * j / 4.0) as f32
        })
        .collect()
}

/// Multiplies the MDCT spectrum by the sub-band mean of the LPC envelope (table B.47 bands).
pub fn inverse_fdns(mdct: &mut [f32], lpc: &[f32; LPC_ORDER + 1]) -> Result<()> {
    if mdct.len() != 1024 {
        return Err(Error::Malformed("spectrum is not 1024 coefficients"));
    }
    let env = lpc_envelope(lpc);
    for w in t::FDNS_EDGES.windows(2) {
        let (a, b) = (usize::from(w[0]), usize::from(w[1]));
        let mean = env[a..b].iter().sum::<f32>() / (b - a) as f32;
        mdct[a..b].iter_mut().for_each(|v| *v *= mean);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_bits_and_dequantization() {
        let mut w = cfa4_bitstream::BitWriter::new();
        for (v, n) in [(1u32, 8), (2, 8), (3, 7), (4, 7), (5, 6), (6, 5), (7, 5)] {
            w.write_bits(v, n);
        }
        let v = w.finish();
        let idx = parse_fd_shaping_side_bits(&mut BitReader::new(&v), false).expect("indices");
        assert_eq!(idx, vec![1, 2, 3, 4, 5, 6, 7]);
        let lsf = dequantize_lsf(&idx, false).expect("lsf");
        assert!((lsf[0] - (t::B46[0] + t::B34[9] + t::B36[3 * 3])).abs() < 1e-3);
        assert!((lsf[15] - (t::B46[15] + t::B35[2 * 7 + 6] + t::B40[7 * 4 + 3])).abs() < 1e-3);
        let lbr = parse_fd_shaping_side_bits(&mut BitReader::new(&v), true).expect("indices");
        assert_eq!(lbr.len(), 5);
        assert!(dequantize_lsf(&lbr, true).is_ok());
        assert!(dequantize_lsf(&lbr, false).is_err());
        assert!(dequantize_lsf(&[256, 0, 0, 0, 0], true).is_err());
        assert!(lsf_to_lpc(&lsf).is_ok());
    }

    #[test]
    fn flat_lpc_gives_a_flat_envelope() {
        let mut lpc = [0f32; LPC_ORDER + 1];
        lpc[0] = 1.0;
        let env = lpc_envelope(&lpc);
        assert_eq!(env.len(), 1024);
        assert!(env.iter().all(|&v| (v - 1.0).abs() < 1e-5));
        let mut spec = vec![2.0f32; 1024];
        inverse_fdns(&mut spec, &lpc).expect("shaping");
        assert!(spec.iter().all(|&v| (v - 2.0).abs() < 1e-4));
        assert!(inverse_fdns(&mut [0.0; 4], &lpc).is_err());
    }

    #[test]
    fn a_low_pass_lpc_boosts_low_frequencies() {
        let mut lpc = [0f32; LPC_ORDER + 1];
        lpc[0] = 1.0;
        lpc[1] = -0.8;
        let env = lpc_envelope(&lpc);
        assert!(env[0] > env[1000] && env.iter().all(|v| v.is_finite()));
    }

    /// The LSP polynomials vanish at the LSFs: `A(w) + e^{-j17w} A(-w)` at the even and the difference at the
    /// odd (0-based) LSFs; independent of the root search.
    fn lsp_residual(a: &[f32; LPC_ORDER + 1], w: f64, sum: bool) -> f64 {
        let ev = |ang: f64| -> (f64, f64) {
            a.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, &c)| (re + f64::from(c) * (ang * i as f64).cos(), im - f64::from(c) * (ang * i as f64).sin()))
        };
        let (re, im) = ev(w);
        let (cr, ci) = ev(-w);
        // e^{-j 17 w}
        let (er, ei) = ((17.0 * w).cos(), -(17.0 * w).sin());
        let (pr, pi) = (cr * er - ci * ei, cr * ei + ci * er);
        let s = if sum { 1.0 } else { -1.0 };
        (re + s * pr).hypot(im + s * pi)
    }

    fn sample_lsf() -> [f32; LPC_ORDER] {
        let mut lsf = [0f32; LPC_ORDER];
        for (i, v) in lsf.iter_mut().enumerate() {
            *v = 800.0 + 1415.0 * i as f32 + 60.0 * ((i * i) % 5) as f32;
        }
        lsf
    }

    #[test]
    fn lsf_to_lpc_places_the_line_spectrum_roots() {
        let lsf = sample_lsf();
        let lpc = lsf_to_lpc(&lsf).expect("lpc");
        assert_eq!(lpc[0], 1.0);
        for (k, &f) in lsf.iter().enumerate() {
            let w = std::f64::consts::PI * f64::from(f) / LSF_SCALE_HZ;
            assert!(lsp_residual(&lpc, w, k % 2 == 0) < 1e-3, "lsf {k}: {}", lsp_residual(&lpc, w, k % 2 == 0));
            // and not on the other polynomial
            assert!(lsp_residual(&lpc, w, k % 2 != 0) > 1e-3);
        }
    }

    #[test]
    fn lsf_lpc_lsf_round_trip_with_the_text_root_search() {
        let lsf = sample_lsf();
        let lpc = lsf_to_lpc(&lsf).expect("lpc");
        let back = lpc_to_lsf(&lpc).expect("lsf");
        // 100 grid points and 4 halvings: the interval is pi / 1600 rad = 47 Hz on the 24 kHz scale
        for (a, b) in lsf.iter().zip(&back) {
            assert!((a - b).abs() < 50.0, "{a} vs {b}");
        }
        // LPC -> LSF -> LPC: the second LPC gives nearly the same envelope
        let again = lsf_to_lpc(&back).expect("lpc");
        let (e1, e2) = (lpc_envelope(&lpc), lpc_envelope(&again));
        let worst = e1.iter().zip(&e2).map(|(a, b)| ((a - b) / a).abs()).fold(0f32, f32::max);
        assert!(worst < 0.5, "{worst}");
    }

    #[test]
    fn lsf_to_lpc_is_stable_for_a_decoded_vector() {
        // the mean vector plus a zero residual: an ordered set, so the filter is minimum phase
        let lpc = lsf_to_lpc(&t::B46).expect("lpc");
        assert!(lpc.iter().all(|v| v.is_finite()));
        let env = lpc_envelope(&lpc);
        assert!(env.iter().all(|v| v.is_finite() && *v > 0.0));
        let mut bad = t::B46;
        bad[3] = f32::NAN;
        assert!(lsf_to_lpc(&bad).is_err());
        // hostile (unordered, out of range) values still give finite coefficients
        let wild = [1e9f32; LPC_ORDER];
        assert!(lsf_to_lpc(&wild).expect("lpc").iter().all(|v| v.is_finite()));
    }
}
