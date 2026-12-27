// SPDX-License-Identifier: GPL-3.0-or-later
//! Quantization side information (`DecodeQcBits()`, table 14) and the scalar rules of 7.3.3.
use crate::error::{Error, Result};
use crate::nn_tables::B8;
use cfa4_bitstream::BitReader;

/// Parsed `DecodeQcBits()` of one channel (basic configuration or low-complexity configuration).
#[derive(Debug, Clone, PartialEq)]
pub struct QcSideInfo<'a> {
    /// `featureScale` (formulas in 7.3.3.9).
    pub feature_scale: f32,
    /// `nfParamQ` of each group (formula (3)); one entry for `numGroups == 1`, two for 2.
    pub nf_param: Vec<f32>,
    /// `contextBitstream`.
    pub context: &'a [u8],
    /// `baseBitstream`.
    pub base: &'a [u8],
}

/// `featureScale` of the basic configuration (7.3.3.9 a).
pub fn feature_scale(is_feat_amplified: bool, scale_q_idx: u32) -> f32 {
    let i = scale_q_idx as f32;
    if is_feat_amplified { 10f32.powf(i / 86.0) } else { i / 127.0 }
}

/// `featureScale` of the low-complexity configuration, formula (4).
pub fn feature_scale_lc(scale_q_idx_lc: u32) -> f32 {
    10f32.powf((scale_q_idx_lc as f32 - 255.0) / 31.875)
}

/// `nfParamQ`, formula (3).
pub fn nf_param(nf_param_q_idx: u32) -> f32 {
    nf_param_q_idx as f32 / 23.34
}

/// Parses `DecodeQcBits()` from the `channel_bytes` of one channel. `nn_type` is 0 (basic) or 1
/// (low complexity) and `num_groups` 1 or 2 (7.4.1).
pub fn parse_qc_bits(data: &[u8], nn_type: u8, num_groups: u8) -> Result<QcSideInfo<'_>> {
    let mut r = BitReader::new(data);
    let feature_scale = match nn_type {
        0 => {
            let amp = r.read_bit()?;
            feature_scale(amp, r.read_bits(7)?)
        }
        1 => feature_scale_lc(r.read_bits(8)?),
        _ => return Err(Error::Malformed("nn_type has no DecodeQcBits() syntax")),
    };
    let nf_param = match num_groups {
        1 => vec![nf_param(r.read_bits(3)?)],
        2 => {
            let a = nf_param(r.read_bits(3)?);
            vec![a, nf_param(r.read_bits(3)?)]
        }
        _ => return Err(Error::Malformed("numGroups must be 1 or 2")),
    };
    let context_bytes = r.read_bits(8)? as usize;
    // the fields above are 1 + 7 + 3(+3) + 8 = 19 or 22 bits (basic) or 8 + ... bits: not byte aligned,
    // so the streams start at the next byte
    r.byte_align();
    let start = r.byte_pos();
    let rest = data.get(start..).ok_or(Error::Truncated)?;
    if context_bytes > rest.len() {
        return Err(Error::Malformed("contextNumBytes exceeds the channel"));
    }
    let (context, base) = rest.split_at(context_bytes);
    Ok(QcSideInfo { feature_scale, nf_param, context, base })
}

/// Index (0-based) of the base range coding table for a decoded context value (7.3.3.5): the first
/// entry of table B.8 that is greater than or equal to `context_value`; the last entry when none is.
pub fn base_table_index(context_value: f32) -> usize {
    B8.iter().position(|&s| s >= context_value).unwrap_or(B8.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales() {
        assert!((feature_scale(false, 127) - 1.0).abs() < 1e-6);
        assert!((feature_scale(true, 86) - 10.0).abs() < 1e-4);
        assert!((feature_scale_lc(255) - 1.0).abs() < 1e-6);
        assert!((nf_param(7) - 7.0 / 23.34).abs() < 1e-6);
    }

    #[test]
    fn table_selection_follows_the_example_of_the_standard() {
        // 7.3.3.5: 0.45 selects the 13th table of the 1-based numbering
        assert_eq!(base_table_index(0.45), 12);
        assert_eq!(base_table_index(0.0), 0);
        assert_eq!(base_table_index(1e9), 63);
        assert_eq!(base_table_index(f32::NAN), 63);
    }

    #[test]
    fn side_info_parse_and_limits() {
        // basic, one group: amp=1 scale=86 (7 bits) nf=7 (3 bits) contextNumBytes=2 (8 bits) = 19 bits
        let mut w = cfa4_bitstream::BitWriter::new();
        w.write_bits(1, 1);
        w.write_bits(86, 7);
        w.write_bits(7, 3);
        w.write_bits(2, 8);
        let mut v = w.finish();
        v.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
        let q = parse_qc_bits(&v, 0, 1).expect("side info");
        assert!((q.feature_scale - 10.0).abs() < 1e-4);
        assert_eq!((q.context, q.base), (&[0xAA, 0xBB][..], &[0xCC][..]));
        assert!(parse_qc_bits(&v[..3], 0, 1).is_err());
        assert!(parse_qc_bits(&v, 2, 1).is_err());
        assert!(parse_qc_bits(&v, 0, 3).is_err());
        let mut w = cfa4_bitstream::BitWriter::new();
        w.write_bits(0, 1);
        w.write_bits(0, 7);
        w.write_bits(0, 3);
        w.write_bits(200, 8);
        assert!(parse_qc_bits(&w.finish(), 0, 1).is_err());
    }
}
