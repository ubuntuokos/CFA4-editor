// SPDX-License-Identifier: GPL-3.0-or-later
//! Inverse temporal noise shaping (7.10): `DecodeTnsSideBits()` (table 44), Huffman decoding of the
//! reflection coefficients (tables B.25 to B.32, codebook B.33) and the lattice filter of 7.10.3.3.
//!
//! From the standard: at most two filters of order 1 to 8, nominally covering 660 Hz to 5400 Hz and
//! 5400 Hz to 20000 Hz, and the filtering pseudocode. Assumed (unverified): the bin range of a filter is
//! `round(f / (fs / 2) * 1024)` clamped to 1024 and applied to long-frame spectra only (short frames
//! return `Unsupported`; the text does not say how the bands map onto 128-coefficient blocks).
use crate::error::{Error, Result};
use crate::nn_tables::{TNS_COEFF, TNS_HUFFMAN};
use cfa4_bitstream::BitReader;

/// One enabled TNS filter.
#[derive(Debug, Clone, PartialEq)]
pub struct TnsFilter {
    /// Reflection coefficients, `tnsOrder` of them.
    pub par_coeff: Vec<f32>,
}

/// Parsed `DecodeTnsSideBits()`: `None` for a disabled filter.
#[derive(Debug, Clone, PartialEq)]
pub struct TnsInfo {
    /// The low band and the high band filter.
    pub filters: [Option<TnsFilter>; 2],
}

/// Decodes one Huffman codeword of the table of dimension `dim` (0 to 7); returns the quantization index.
fn huffman_index(r: &mut BitReader<'_>, dim: usize) -> Result<usize> {
    let table = TNS_HUFFMAN.get(dim).ok_or(Error::Malformed("TNS order above 8"))?;
    let mut code = 0u32;
    for len in 1..=15u8 {
        code = code << 1 | u32::from(r.read_bit()?);
        if let Some(i) = table.iter().position(|&(c, b)| b == len && u32::from(c) == code) {
            return Ok(i);
        }
    }
    Err(Error::Malformed("invalid TNS Huffman codeword"))
}

/// Reads `DecodeTnsSideBits()` and dequantizes the coefficients.
pub fn parse_tns_side_bits(r: &mut BitReader<'_>) -> Result<TnsInfo> {
    let mut filters = [None, None];
    for f in &mut filters {
        if r.read_bit()? {
            let order = r.read_bits(3)? as usize + 1;
            let mut par_coeff = Vec::with_capacity(order);
            for j in 0..order {
                let idx = huffman_index(r, j)?;
                par_coeff.push(*TNS_COEFF.get(idx).ok_or(Error::Malformed("TNS coefficient index"))?);
            }
            *f = Some(TnsFilter { par_coeff });
        }
    }
    Ok(TnsInfo { filters })
}

fn bin_of(freq_hz: f64, fs: u32) -> usize {
    ((freq_hz / (f64::from(fs) / 2.0)) * 1024.0).round().clamp(0.0, 1024.0) as usize
}

/// Applies the inverse TNS filters to a long-frame spectrum in place.
pub fn inverse_tns(mdct: &mut [f32], info: &TnsInfo, sampling_frequency: u32) -> Result<()> {
    if mdct.len() != 1024 {
        return Err(Error::Unsupported("inverse TNS of short-frame spectra"));
    }
    if sampling_frequency == 0 {
        return Err(Error::Malformed("zero sampling frequency"));
    }
    let bands = [(660.0, 5400.0), (5400.0, 20000.0)];
    for (f, &(lo, hi)) in info.filters.iter().zip(&bands) {
        let Some(filter) = f else { continue };
        let order = filter.par_coeff.len();
        if order == 0 {
            continue;
        }
        let (start, end) = (bin_of(lo, sampling_frequency), bin_of(hi, sampling_frequency));
        let mut state = vec![0f32; order];
        for x in mdct.iter_mut().take(end).skip(start) {
            let mut v = *x;
            v -= filter.par_coeff[order - 1] * state[order - 1];
            for i in (0..order.saturating_sub(1)).rev() {
                v -= filter.par_coeff[i] * state[i];
                state[i + 1] = filter.par_coeff[i] * v + state[i];
            }
            state[0] = v;
            *x = v;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huffman_tables_are_prefix_free_and_decode_back() {
        for (d, table) in TNS_HUFFMAN.iter().enumerate() {
            for (i, &(c, b)) in table.iter().enumerate() {
                for (j, &(c2, b2)) in table.iter().enumerate() {
                    if i != j && b <= b2 {
                        assert_ne!(u32::from(c2) >> (b2 - b), u32::from(c), "table {d}: {i} is a prefix of {j}");
                    }
                }
                let mut w = cfa4_bitstream::BitWriter::new();
                w.write_bits(u32::from(c), u32::from(b));
                w.write_bits(0, 16);
                assert_eq!(huffman_index(&mut BitReader::new(&w.finish()), d).expect("code"), i, "table {d} entry {i} = {c}/{b}");
            }
        }
    }

    #[test]
    fn side_bits_parse_and_filter_stays_inside_its_band() {
        // filter 0: order 2 (field 1), index 8 of table 0 (code 2, 2 bits) and index 9 of table 1 (code 3, 2 bits)
        let mut w = cfa4_bitstream::BitWriter::new();
        w.write_bits(1, 1);
        w.write_bits(1, 3);
        w.write_bits(2, 2);
        w.write_bits(3, 2);
        w.write_bits(0, 1);
        let v = w.finish();
        let info = parse_tns_side_bits(&mut BitReader::new(&v)).expect("tns");
        let f = info.filters[0].as_ref().expect("filter");
        assert_eq!(f.par_coeff, vec![TNS_COEFF[8], TNS_COEFF[9]]);
        assert!(info.filters[1].is_none());
        // an impulse in the band rings through the all-pole filter; bins outside the band are untouched
        let (s, e) = (bin_of(660.0, 48_000), bin_of(5400.0, 48_000));
        let mut dec = vec![0f32; 1024];
        dec[s] = 1.0;
        dec[e + 3] = 5.0;
        inverse_tns(&mut dec, &info, 48_000).expect("inverse");
        assert_eq!(dec[s], 1.0);
        assert!(dec[s + 2] != 0.0 && dec[s + 1..e].iter().all(|v| v.is_finite()));
        assert_eq!((dec[..s].iter().all(|&v| v == 0.0), dec[e + 3]), (true, 5.0));
    }

    #[test]
    fn hostile_input() {
        assert!(parse_tns_side_bits(&mut BitReader::new(&[0xFF])).is_err());
        assert!(inverse_tns(&mut [0.0; 10], &TnsInfo { filters: [None, None] }, 48_000).is_err());
        assert!(inverse_tns(&mut [0.0; 1024], &TnsInfo { filters: [None, None] }, 0).is_err());
    }
}
