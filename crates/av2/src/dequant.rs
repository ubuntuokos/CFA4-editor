//! Dequantization (spec §7.14.2, §7.14.4, §7.14.6): the quantizer lookup, `get_q`, `get_qindex`,
//! the coefficient dequantization of one transform block and the cross-component rotation of
//! `get_dequant`.
//!
//! These are pure functions. The block decoder owns the state the spec reads implicitly
//! (segmentation, `CurrentQIndex`, the quantizer matrices) and passes the derived values in; the
//! quantizer matrix is passed as the already selected multiplier array `m` of §7.14.4.

use crate::{Error, Result};

/// `QUANT_TABLE_BITS`.
pub const QUANT_TABLE_BITS: u32 = 3;
/// `CCTX_PREC_BITS` (the `Cctx_Mtx` entries are scaled by 2^8, see the table values).
pub const CCTX_PREC_BITS: u32 = 8;

/// `Ac_Qlookup[ 25 ]`.
pub const AC_QLOOKUP: [i32; 25] = [64, 40, 41, 43, 44, 45, 47, 48, 49, 51, 52, 54, 55, 57, 59, 60, 62, 64, 66, 68, 70, 72, 74, 76, 78];

/// `Cctx_Mtx[ CCTX_TYPES - 1 ][ 2 ]`.
pub const CCTX_MTX: [[i32; 2]; 6] = [[181, 181], [222, 128], [128, 222], [181, -181], [222, -128], [128, -222]];

/// `Round2( x, n )` for signed values (arithmetic shift).
pub fn round2(x: i64, n: u32) -> i64 {
    if n == 0 { x } else { (x + (1i64 << (n - 1))) >> n }
}

/// `Round2Signed( x, n )`.
pub fn round2_signed(x: i64, n: u32) -> i64 {
    if x >= 0 { round2(x, n) } else { -round2(-x, n) }
}

/// `qlookup( q )`. `q` is a quantizer index, at most `MaxQ`.
pub fn qlookup(q: u32) -> i32 {
    if q < 25 {
        AC_QLOOKUP[q as usize]
    } else {
        // (q - 1) % 24 + 1 is in 1..=24; the shift is bounded for every q a u32 can hold
        // by the saturating shift below (a conformant stream has q <= MaxQ < 400).
        let base = AC_QLOOKUP[((q - 1) % 24 + 1) as usize];
        base.checked_shl((q - 1) / 24).unwrap_or(i32::MAX)
    }
}

/// `get_q( qindex, delta )` with `MaxQ` given as `max_q`.
pub fn get_q(qindex: i32, delta: i32, max_q: i32) -> i32 {
    if qindex == 0 && delta <= 0 {
        return AC_QLOOKUP[0];
    }
    let clamped = qindex.saturating_add(delta).clamp(1, max_q.max(1));
    qlookup(clamped as u32)
}

/// `get_qindex( ignoreDeltaQ, segmentId )`.
///
/// `seg_alt_q` is `Some( FeatureData[ segmentId ][ SEG_LVL_ALT_Q ] )` when
/// `seg_feature_active_idx( segmentId, SEG_LVL_ALT_Q )` is 1, otherwise `None`.
pub fn get_qindex(ignore_delta_q: bool, seg_alt_q: Option<i32>, base_q_idx: i32, delta_q_present: bool, current_q_index: i32, max_q: i32) -> i32 {
    let use_delta = !ignore_delta_q && delta_q_present;
    match seg_alt_q {
        Some(data) => {
            let qindex = if use_delta { current_q_index } else { base_q_idx };
            qindex.saturating_add(data).clamp(0, max_q)
        }
        None if use_delta => current_q_index,
        None => base_q_idx,
    }
}

/// The quantizer values of one plane (`get_dc_quant` and `get_ac_quant`, §7.14.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaneQuant {
    pub dc: i32,
    pub ac: i32,
}

/// `shift` of §7.14.4 (the `dqDenom` exponent). `tcq` is the
/// `allow_tcq && plane == 0 && !Lossless && get_tx_class(PlaneTxType) == TX_CLASS_2D && !useFsc` condition.
pub fn dequant_shift(tx_width: u32, tx_height: u32, tcq: bool) -> u32 {
    let pels = tx_width * tx_height;
    u32::from(pels > 256) + u32::from(pels > 1024) + u32::from(tcq)
}

/// Inputs of [`dequant_block`] other than the coefficients.
#[derive(Clone, Copy, Debug)]
pub struct DequantParams<'a> {
    /// `Min( 32, Tx_Width[ txSz ] )`.
    pub tw: usize,
    /// `Min( 32, Tx_Height[ txSz ] )`.
    pub th: usize,
    pub quant: PlaneQuant,
    /// The `shift` from [`dequant_shift`].
    pub shift: u32,
    pub bit_depth: u32,
    /// The quantizer matrix multipliers `m` for each position (`i * tw + j`) when `useQm` is 1.
    pub qm: Option<&'a [u8]>,
}

/// The dequantization process (§7.14.4): `quant` is `Quant[ i * tw + j ]`, `out` receives
/// `Dequant[ i ][ j ]` as `out[ i * tw + j ]`.
pub fn dequant_block(p: &DequantParams<'_>, quant: &[i32], out: &mut [i32]) -> Result<()> {
    let n = p.tw.checked_mul(p.th).ok_or(Error::Invalid("dequant size"))?;
    if p.tw == 0 || p.th == 0 || p.tw > 32 || p.th > 32 || quant.len() < n || out.len() < n || p.bit_depth == 0 || p.bit_depth > 16 {
        return Err(Error::Invalid("dequant block"));
    }
    if p.qm.is_some_and(|qm| qm.len() < n) {
        return Err(Error::Invalid("quantizer matrix"));
    }
    if p.shift > 8 {
        return Err(Error::Invalid("dequant shift"));
    }
    let lim = 1i64 << (7 + p.bit_depth);
    for pos in 0..n {
        let q = i64::from(if pos == 0 { p.quant.dc } else { p.quant.ac });
        let q2 = match p.qm {
            Some(qm) => round2(q * i64::from(qm[pos]), 5),
            None => q,
        };
        let qc = i64::from(quant[pos]);
        let dq_high = qc.abs() * q2;
        let dq = round2(dq_high & 0xFF_FFFF, QUANT_TABLE_BITS);
        // Division of a non-negative value, then the sign: truncation toward zero.
        let dq2 = if qc < 0 { -(dq >> p.shift) } else { dq >> p.shift };
        out[pos] = dq2.clamp(-lim, lim - 1) as i32;
    }
    Ok(())
}

/// The `get_dequant` rotation of §7.14.6 for one coefficient pair. `cctx_type` is 1..=6
/// (`CCTX_NONE` needs no call); `plane` is 1 or 2; `u` and `v` are the saved U and V values.
pub fn cctx_rotate(plane: u8, cctx_type: u8, u: i32, v: i32, bit_depth: u32) -> Result<i32> {
    let angle = usize::from(cctx_type).checked_sub(1).ok_or(Error::Invalid("cctx type"))?;
    let m = CCTX_MTX.get(angle).ok_or(Error::Invalid("cctx type"))?;
    let (c_u, c_v) = match plane {
        1 => (m[0], -m[1]),
        2 => (m[1], m[0]),
        _ => return Err(Error::Invalid("cctx plane")),
    };
    let r = round2_signed(i64::from(u) * i64::from(c_u) + i64::from(v) * i64::from(c_v), CCTX_PREC_BITS);
    let lim = 1i64 << (bit_depth + 7);
    Ok(r.clamp(-lim, lim - 1) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qlookup_matches_spec_formula() {
        assert_eq!(qlookup(0), 64);
        assert_eq!(qlookup(1), 40);
        assert_eq!(qlookup(24), 78);
        // q = 25: Ac_Qlookup[1] << 1; q = 49: Ac_Qlookup[1] << 2; q = 48: Ac_Qlookup[24] << 1.
        assert_eq!(qlookup(25), 80);
        assert_eq!(qlookup(48), 156);
        assert_eq!(qlookup(49), 160);
        assert_eq!(qlookup(u32::MAX), i32::MAX);
    }

    #[test]
    fn get_q_clamps_like_the_spec() {
        assert_eq!(get_q(0, 0, 255), 64);
        assert_eq!(get_q(0, -5, 255), 64);
        assert_eq!(get_q(0, 3, 255), qlookup(3));
        assert_eq!(get_q(250, 100, 255), qlookup(255));
        assert_eq!(get_q(5, -100, 255), qlookup(1));
    }

    #[test]
    fn get_qindex_follows_the_three_cases() {
        assert_eq!(get_qindex(false, None, 100, false, 7, 255), 100);
        assert_eq!(get_qindex(false, None, 100, true, 7, 255), 7);
        assert_eq!(get_qindex(true, None, 100, true, 7, 255), 100);
        assert_eq!(get_qindex(false, Some(-255), 100, false, 7, 255), 0);
        assert_eq!(get_qindex(false, Some(10), 100, true, 7, 255), 17);
        assert_eq!(get_qindex(true, Some(300), 100, true, 7, 255), 255);
    }

    fn params(shift: u32, bit_depth: u32) -> DequantParams<'static> {
        DequantParams { tw: 4, th: 4, quant: PlaneQuant { dc: 80, ac: 40 }, shift, bit_depth, qm: None }
    }

    #[test]
    fn dequant_dc_and_ac_with_rounding_and_sign() {
        let mut q = [0i32; 16];
        q[0] = 3;
        q[1] = -3;
        q[2] = 1;
        let mut out = [0i32; 16];
        dequant_block(&params(0, 8), &q, &mut out).unwrap();
        // dc: 3 * 80 = 240, Round2(240, 3) = 30; ac: 3 * 40 = 120 -> 15; 1 * 40 -> 5.
        assert_eq!(&out[..3], &[30, -15, 5]);
        // shift 1 halves toward zero: 15 / 2 = 7.
        dequant_block(&params(1, 8), &q, &mut out).unwrap();
        assert_eq!(&out[..3], &[15, -7, 2]);
    }

    #[test]
    fn dequant_masks_to_24_bits_and_clips() {
        let mut q = [0i32; 16];
        q[0] = i32::MAX;
        q[1] = i32::MIN + 1;
        let mut out = [0i32; 16];
        dequant_block(&params(0, 8), &q, &mut out).unwrap();
        let lim = 1 << 15;
        assert!(out[0] >= -lim && out[0] < lim);
        assert!(out[1] >= -lim && out[1] < lim);
        // (0x7fffffff * 80) & 0xFFFFFF, rounded by 3 bits, hand-computed.
        let expect = round2((i64::from(i32::MAX) * 80) & 0xFF_FFFF, 3).clamp(-lim as i64, lim as i64 - 1);
        assert_eq!(i64::from(out[0]), expect);
    }

    #[test]
    fn dequant_quantizer_matrix_scales_by_m_over_32() {
        let m = [64u8; 16];
        let p = DequantParams { qm: Some(&m), ..params(0, 8) };
        let mut q = [0i32; 16];
        q[1] = 2;
        let mut out = [0i32; 16];
        dequant_block(&p, &q, &mut out).unwrap();
        // q2 = Round2(40 * 64, 5) = 80; 2 * 80 = 160; Round2(160, 3) = 20.
        assert_eq!(out[1], 20);
    }

    #[test]
    fn dequant_rejects_bad_sizes() {
        let q = [0i32; 16];
        let mut out = [0i32; 8];
        assert!(dequant_block(&params(0, 8), &q, &mut out).is_err());
        assert!(dequant_block(&DequantParams { tw: 64, ..params(0, 8) }, &q, &mut [0; 16]).is_err());
        assert!(dequant_block(&params(0, 0), &q, &mut [0; 16]).is_err());
        assert!(dequant_block(&params(9, 8), &q, &mut [0; 16]).is_err());
    }

    #[test]
    fn shift_follows_block_area_and_tcq() {
        assert_eq!(dequant_shift(16, 16, false), 0);
        assert_eq!(dequant_shift(32, 16, false), 1);
        assert_eq!(dequant_shift(32, 32, false), 1);
        assert_eq!(dequant_shift(64, 64, false), 2);
        assert_eq!(dequant_shift(8, 8, true), 1);
    }

    #[test]
    fn cctx_rotation_uses_the_cosine_sine_table() {
        // Type 1 (45 degrees): cU = cV(abs) = 181. Plane 1: (u * 181 - v * 181) >> 8 with rounding.
        assert_eq!(cctx_rotate(1, 1, 256, 0, 10).unwrap(), 181);
        assert_eq!(cctx_rotate(2, 1, 256, 0, 10).unwrap(), 181);
        assert_eq!(cctx_rotate(1, 1, 0, 256, 10).unwrap(), -181);
        assert_eq!(cctx_rotate(2, 1, 0, 256, 10).unwrap(), 181);
        assert!(cctx_rotate(0, 1, 0, 0, 10).is_err());
        assert!(cctx_rotate(1, 0, 0, 0, 10).is_err());
        assert!(cctx_rotate(1, 7, 0, 0, 10).is_err());
        assert_eq!(cctx_rotate(2, 2, i32::MAX, i32::MAX, 8).unwrap(), (1 << 15) - 1);
    }
}
