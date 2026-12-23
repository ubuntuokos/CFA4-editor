// SPDX-License-Identifier: GPL-3.0-or-later
//! One channel's 1024 MDCT coefficients from its coded bytes (basic configuration, `numGroups == 1`):
//! context range decoding, context network, base range decoding, noise filling, scale adjustment and
//! the base network (7.3.3). See `range.rs` and `nn.rs` for the unverified conventions.
use crate::error::{Error, Result};
use crate::nn::{base_network, context_network};
use crate::nn_tables::{BASE_CDFS, CONTEXT_CDFS};
use crate::quant::{QcSideInfo, base_table_index};
use crate::range::RangeDecoder;

/// MDCT coefficients per long frame.
pub const FRAME_LEN: usize = 1024;
const CHANNELS: usize = 16;

/// Value of symbol `s` of a table with `n` symbols. Linear scalar quantization with step 1; the zero
/// symbol is where the probability peaks: index `n / 2 - 1` (rows with up to a few hundred symbols).
/// Unverified assumption (see the README).
fn symbol_value(s: usize, n: usize) -> f32 {
    s as f32 - (n / 2).saturating_sub(1) as f32
}

/// Decodes the MDCT spectrum of one channel. `noise` supplies the noise filling values in [-1, 1]
/// (the standard does not specify the generator).
pub fn decode_channel(side: &QcSideInfo<'_>, noise: &mut dyn FnMut() -> f32) -> Result<Vec<f32>> {
    if side.nf_param.len() != 1 {
        return Err(Error::Unsupported("noise filling of a two-group spectrum"));
    }
    // context part: 16 channels x 16 values, channel c coded with table c of B.1
    let mut ctx = RangeDecoder::new(side.context)?;
    let mut q = Vec::with_capacity(CHANNELS * 16);
    for c in 0..CHANNELS {
        let cdf = CONTEXT_CDFS[c];
        for _ in 0..16 {
            q.push(symbol_value(ctx.decode(cdf)?, cdf.len() - 1));
        }
    }
    let stds = context_network(&q)?;
    // base part: one symbol per dimension, table chosen from the context value
    let mut base = RangeDecoder::new(side.base)?;
    let mut coeffs = Vec::with_capacity(CHANNELS * 64);
    for &s in &stds {
        let cdf = BASE_CDFS.get(base_table_index(s)).ok_or(Error::Malformed("base table index"))?;
        let v = symbol_value(base.decode(cdf)?, cdf.len() - 1);
        let v = if v == 0.0 { noise() * side.nf_param[0] } else { v };
        coeffs.push(v / side.feature_scale);
    }
    base_network(&coeffs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quant::parse_qc_bits;
    use crate::range::tests::Encoder;

    #[test]
    fn decodes_a_self_made_channel() {
        // encode: context symbols all "zero" (peak symbol), then base symbols chosen the same way the
        // decoder will select tables, by running the context network on the zero context first
        let mut ec = Encoder::new();
        for c in 0..CHANNELS {
            let cdf = CONTEXT_CDFS[c];
            let zero = (cdf.len() - 1) / 2 - 1;
            for _ in 0..16 {
                ec.encode(cdf, zero);
            }
        }
        let ctx_bytes = ec.finish();
        let stds = context_network(&[0.0; 256]).expect("ctx net");
        let mut eb = Encoder::new();
        for &s in &stds {
            let cdf = BASE_CDFS[base_table_index(s)];
            eb.encode(cdf, (cdf.len() - 1) / 2 - 1);
        }
        let base_bytes = eb.finish();
        let mut w = cfa4_bitstream::BitWriter::new();
        w.write_bits(0, 1);
        w.write_bits(127, 7);
        w.write_bits(3, 3);
        w.write_bits(ctx_bytes.len() as u32, 8);
        let mut data = w.finish();
        data.extend_from_slice(&ctx_bytes);
        data.extend_from_slice(&base_bytes);
        let side = parse_qc_bits(&data, 0, 1).expect("side");
        let mut n = 0u32;
        let mut noise = || {
            n += 1;
            if n.is_multiple_of(2) { 1.0 } else { -1.0 }
        };
        let out = decode_channel(&side, &mut noise).expect("spectrum");
        assert_eq!(out.len(), FRAME_LEN);
        assert!(out.iter().all(|v| v.is_finite()));
        assert!(parse_qc_bits(&data[..4], 0, 1).is_err());
        let cut = QcSideInfo { base: &side.base[..2], ..side.clone() };
        assert!(decode_channel(&cut, &mut noise).is_err());
    }

    #[test]
    fn two_groups_are_unsupported() {
        let side = QcSideInfo { feature_scale: 1.0, nf_param: vec![0.0, 0.0], context: &[], base: &[] };
        assert!(matches!(decode_channel(&side, &mut || 0.0), Err(Error::Unsupported(_))));
    }
}
