// SPDX-License-Identifier: GPL-3.0-or-later
//! Dual-channel stereo side information, bit allocation and M/S upmixing (7.5).
//!
//! Implemented from the text: `DecodeStereoSideBits()` (table 18), the available-bits rule and formulas
//! (5) to (7), M/S upmixing (8), (9) and the inverse ILD processing (10). **MCR** (`useMcr == 1`,
//! bit rates up to 32 kbit/s) is parsed but its upmixing is `Unsupported`: it defers to
//! `couple_channel_element()` of GB/T 33475.3-2018 and the code tables B.154 / B.155 of that standard.
//! Printed ambiguity, resolved as printed: formula (10) is read as `(16 / IldQIdx) - 1`, and `IldQIdx == 0`
//! (division by zero) is rejected.
use crate::error::{Error, Result};
use cfa4_bitstream::BitReader;

/// Parsed `DecodeStereoSideBits()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StereoSide {
    /// `useMcr == 0`.
    Ms {
        /// `isMs`.
        is_ms: bool,
        /// `IldQIdx` (present when `isMs == 1`).
        ild_q_idx: Option<u8>,
        /// `bitsRatio`.
        bits_ratio: u8,
    },
    /// `useMcr == 1`: the vector quantization indices `vqIdx[0][i]` and `vqIdx[1][i]` (6 sub-vectors).
    Mcr {
        /// Even-spectrum indices.
        even: Vec<u16>,
        /// Odd-spectrum indices.
        odd: Vec<u16>,
    },
}

/// Reads `DecodeStereoSideBits()`. `use_mcr` is derived from the bit rate (at most 32 kbit/s per
/// 7.5.2) by the caller; `is_short_win` selects 8 or 9 bits per MCR index.
pub fn parse_stereo_side_bits(r: &mut BitReader<'_>, use_mcr: bool, is_short_win: bool) -> Result<StereoSide> {
    if !use_mcr {
        let is_ms = r.read_bit()?;
        let ild_q_idx = if is_ms { Some(r.read_bits(4)? as u8) } else { None };
        let bits_ratio = r.read_bits(3)? as u8;
        return Ok(StereoSide::Ms { is_ms, ild_q_idx, bits_ratio });
    }
    let bits = if is_short_win { 8 } else { 9 };
    let (mut even, mut odd) = (Vec::new(), Vec::new());
    for _ in 0..6 {
        even.push(r.read_bits(bits)? as u16);
        odd.push(r.read_bits(bits)? as u16);
    }
    Ok(StereoSide::Mcr { even, odd })
}

/// `availableBits` of 7.5.3.4. `num_groups` has one entry per channel.
pub fn available_bits(bits_per_frame: u32, bits_used: u32, nn_type: u8, num_groups: &[u8]) -> Result<u32> {
    let n = num_groups.len() as u32;
    let per_channel = match nn_type {
        0 => 1 + 7 + 8,
        1 => 8 + 8,
        _ => return Err(Error::Malformed("nn_type has no bit allocation rule")),
    };
    let mut bits = i64::from(bits_per_frame) - i64::from(bits_used) - i64::from(n * per_channel);
    for &g in num_groups {
        bits -= match g {
            1 => 3,
            2 => 6,
            _ => return Err(Error::Malformed("numGroups must be 1 or 2")),
        };
    }
    u32::try_from(bits).map_err(|_| Error::Malformed("side information exceeds the frame"))
}

/// `channelBytes[0..2]` from formulas (5) to (7).
pub fn stereo_channel_bytes(available_bits: u32, bits_ratio: u8) -> Result<[u32; 2]> {
    let available_bytes = available_bits / 8;
    let first = u32::from(bits_ratio) * (available_bytes / (1 << 3));
    if first > available_bytes {
        return Err(Error::Malformed("bitsRatio allocates more than the available bytes"));
    }
    Ok([first, available_bytes - first])
}

/// M/S upmixing, formulas (8) and (9); `m` and `s` are replaced by the left and right spectra.
pub fn ms_upmix(m: &mut [f32], s: &mut [f32]) -> Result<()> {
    if m.len() != s.len() {
        return Err(Error::Malformed("channel spectra differ in length"));
    }
    let k = std::f32::consts::FRAC_1_SQRT_2;
    for (a, b) in m.iter_mut().zip(s.iter_mut()) {
        let (l, r) = (k * (*a + *b), k * (*a - *b));
        (*a, *b) = (l, r);
    }
    Ok(())
}

/// Inverse ILD processing, formula (10) and the pseudocode after it.
pub fn inverse_ild(left: &mut [f32], right: &mut [f32], ild_q_idx: u8) -> Result<()> {
    if ild_q_idx == 0 || ild_q_idx > 15 {
        return Err(Error::Malformed("IldQIdx out of range"));
    }
    let level_ratio = 16.0 / f32::from(ild_q_idx) - 1.0;
    if level_ratio > 1.0 {
        right.iter_mut().for_each(|v| *v *= level_ratio);
    } else if level_ratio != 0.0 {
        left.iter_mut().for_each(|v| *v *= 1.0 / level_ratio);
    } else {
        return Err(Error::Malformed("IldQIdx gives a zero level ratio"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_bits() {
        let mut w = cfa4_bitstream::BitWriter::new();
        w.write_bits(1, 1);
        w.write_bits(9, 4);
        w.write_bits(5, 3);
        let v = w.finish();
        assert_eq!(
            parse_stereo_side_bits(&mut BitReader::new(&v), false, false).expect("ms"),
            StereoSide::Ms { is_ms: true, ild_q_idx: Some(9), bits_ratio: 5 }
        );
        let v = [0u8; 20];
        match parse_stereo_side_bits(&mut BitReader::new(&v), true, true).expect("mcr") {
            StereoSide::Mcr { even, odd } => assert_eq!((even.len(), odd.len()), (6, 6)),
            other => panic!("{other:?}"),
        }
        assert!(parse_stereo_side_bits(&mut BitReader::new(&[0u8; 3]), true, false).is_err());
    }

    #[test]
    fn bit_allocation() {
        // 1000 bits - 100 used - 2 * 16 - (3 + 6) = 859 -> 107 bytes -> ratio 3 * floor(107 / 8) = 39
        let a = available_bits(1000, 100, 0, &[1, 2]).expect("bits");
        assert_eq!(a, 859);
        assert_eq!(stereo_channel_bytes(a, 3).expect("bytes"), [39, 68]);
        assert!(available_bits(10, 100, 0, &[1, 1]).is_err());
        assert!(available_bits(1000, 0, 2, &[1]).is_err());
        assert_eq!(stereo_channel_bytes(80, 7).expect("bytes"), [7, 3]);
    }

    #[test]
    fn ms_and_ild() {
        let (mut m, mut s) = ([1.0f32, 2.0], [1.0f32, 0.0]);
        ms_upmix(&mut m, &mut s).expect("ms");
        assert!((m[0] - 2.0 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6 && s[0].abs() < 1e-6);
        let (mut l, mut r) = ([1.0f32], [1.0f32]);
        inverse_ild(&mut l, &mut r, 4).expect("ild"); // 16 / 4 - 1 = 3
        assert_eq!((l[0], r[0]), (1.0, 3.0));
        let (mut l, mut r) = ([1.0f32], [1.0f32]);
        inverse_ild(&mut l, &mut r, 12).expect("ild"); // 16 / 12 - 1 = 1/3
        assert!((l[0] - 3.0).abs() < 1e-5 && r[0] == 1.0);
        assert!(inverse_ild(&mut l, &mut r, 0).is_err() && inverse_ild(&mut l, &mut r, 16).is_err());
        assert!(ms_upmix(&mut [0.0], &mut []).is_err());
    }
}
