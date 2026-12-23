// SPDX-License-Identifier: GPL-3.0-or-later
//! Inverse frequency-domain noise shaping (7.11): `DecodeFdShapingSideBits()` (table 45), LSF vector
//! dequantization (tables B.34 to B.46) and the LPC spectral envelope / inverse shaping of 7.11.3.4.
//!
//! **Not implemented: the LSF-to-LPC conversion** (7.11.3.3 defers to 3GPP TS 26.445 clause 5.1.9, which is
//! not part of the standard text, and the frequency scale of the LSF values is not stated: table B.46
//! spans 816 to 22046). `lsf_to_lpc` returns `Unsupported`; the envelope and shaping take an LPC vector
//! from the caller. Assumed (unverified): the LPC polynomial is `A(z) = sum lpc[i] z^-i` with `lpc[0] = 1`
//! (formula (24) prints `1 - sum a_i e^{j 2 pi i k / N}`, so `lpc[i] = -a_i`), `rawLpcGain` is the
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

/// LSF to LPC conversion (7.11.3.3): not available, see the module documentation.
pub fn lsf_to_lpc(_lsf: &[f32; LPC_ORDER]) -> Result<[f32; LPC_ORDER + 1]> {
    Err(Error::Unsupported("LSF to LPC conversion (3GPP TS 26.445 clause 5.1.9, LSF scale not given)"))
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
        assert!(matches!(lsf_to_lpc(&lsf), Err(Error::Unsupported(_))));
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
}
