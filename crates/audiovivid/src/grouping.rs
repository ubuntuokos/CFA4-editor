// SPDX-License-Identifier: GPL-3.0-or-later
//! Spectrum inverse grouping (7.4): `DecodeGroupBits()` and the rearrangement of a short frame's spectrum
//! into eight blocks of 128 coefficients.
//!
//! The standard says the two groups are "intra-group de-interleaved" and then placed by `groupIndicator`,
//! but not how the interleave is laid out. Assumed (unverified): the coefficients of the `n` blocks of a
//! group are interleaved coefficient-major, position `k * n + j` holding coefficient `k` of the group's
//! `j`-th block; the transient group (`groupIndicator == 0`) comes first.
use crate::error::{Error, Result};
use cfa4_bitstream::BitReader;

/// Coefficients of a long frame (and of a short frame's eight blocks together).
pub const LONG_LEN: usize = 1024;
/// Coefficients of one short block.
pub const SHORT_LEN: usize = 128;

/// Parsed `DecodeGroupBits()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupInfo {
    /// 1 or 2.
    pub num_groups: u8,
    /// `groupIndicator[i]`: 0 = transient group, 1 = the other group.
    pub indicator: [u8; 8],
}

/// Reads `DecodeGroupBits()` (table 17). `short_frame` is `transformType == 0x1`.
pub fn parse_group_bits(r: &mut BitReader<'_>, short_frame: bool) -> Result<GroupInfo> {
    let mut g = GroupInfo { num_groups: 1, indicator: [0; 8] };
    if short_frame && r.read_bit()? {
        g.num_groups = 2;
        for i in &mut g.indicator {
            *i = u8::from(r.read_bit()?);
        }
    }
    Ok(g)
}

/// Rearranges the decoded 1024-point spectrum of a short frame into eight consecutive blocks.
pub fn inverse_grouping(spectrum: &[f32], g: &GroupInfo) -> Result<Vec<f32>> {
    if spectrum.len() != LONG_LEN {
        return Err(Error::Malformed("spectrum is not 1024 coefficients"));
    }
    let mut out = vec![0f32; LONG_LEN];
    let order: Vec<Vec<usize>> = if g.num_groups == 2 {
        vec![(0..8).filter(|&b| g.indicator[b] == 0).collect(), (0..8).filter(|&b| g.indicator[b] != 0).collect()]
    } else {
        vec![(0..8).collect()]
    };
    let mut base = 0;
    for blocks in &order {
        let n = blocks.len();
        for (j, &b) in blocks.iter().enumerate() {
            for k in 0..SHORT_LEN {
                out[b * SHORT_LEN + k] = spectrum[base + k * n + j];
            }
        }
        base += n * SHORT_LEN;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_matches_table_17() {
        let mut w = cfa4_bitstream::BitWriter::new();
        for b in [1u32, 1, 1, 1, 0, 0, 0, 1, 1] {
            w.write_bits(b, 1);
        }
        let v = w.finish();
        let g = parse_group_bits(&mut BitReader::new(&v), true).expect("groups");
        assert_eq!((g.num_groups, g.indicator), (2, [1, 1, 1, 0, 0, 0, 1, 1]));
        let g = parse_group_bits(&mut BitReader::new(&v), false).expect("long");
        assert_eq!((g.num_groups, g.indicator), (1, [0; 8]));
        assert!(parse_group_bits(&mut BitReader::new(&[]), true).is_err());
    }

    #[test]
    fn standard_example_orders_blocks_4_5_6_1_2_3_7_8() {
        let g = GroupInfo { num_groups: 2, indicator: [1, 1, 1, 0, 0, 0, 1, 1] };
        // block b coefficient k is encoded as b * 1000 + k, interleaved per group as assumed
        let mut spec = vec![0f32; LONG_LEN];
        let (tr, ot) = ([3usize, 4, 5], [0usize, 1, 2, 6, 7]);
        for (base, blocks) in [(0, &tr[..]), (3 * SHORT_LEN, &ot[..])] {
            for (j, &b) in blocks.iter().enumerate() {
                for k in 0..SHORT_LEN {
                    spec[base + k * blocks.len() + j] = (b * 1000 + k) as f32;
                }
            }
        }
        let out = inverse_grouping(&spec, &g).expect("regroup");
        for b in 0..8 {
            for k in 0..SHORT_LEN {
                assert_eq!(out[b * SHORT_LEN + k], (b * 1000 + k) as f32);
            }
        }
        assert!(inverse_grouping(&spec[..10], &g).is_err());
    }
}
