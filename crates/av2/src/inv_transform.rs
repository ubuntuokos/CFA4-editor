//! Inverse transforms (spec §7.15): the 1D matrix transforms (§7.15.2.1), the inverse
//! Walsh-Hadamard transform (§7.15.2.2), the inverse identity transform (§7.15.2.3) and the 2D
//! inverse transform with DPCM and size expansion (§7.15.4, §7.15.4.1).
//!
//! The secondary transform (§7.15.3) is not part of this module: it needs the prediction mode
//! state and its own kernel tables, and runs on `Dequant` before [`inverse_transform_2d`].
//!
//! All functions are pure. The kernels are in [`crate::transform_tables`].

use crate::block_tables::{TX_HEIGHT, TX_WIDTH};
use crate::dequant::round2;
use crate::transform_tables::*;
use crate::{Error, Result};

/// 1D transform types (Table 7.1).
pub const DCT: u8 = 0;
pub const IDT: u8 = 1;
pub const ADST: u8 = 2;
pub const FDST: u8 = 3;
pub const DDTX: u8 = 4;
pub const FDDT: u8 = 5;

/// `IDTX`, the identity-identity `PlaneTxType`.
pub const IDTX: u8 = 9;
/// Number of 2D transform types (`TX_TYPES`).
pub const TX_TYPES: usize = 16;

/// `Transform_1d_Type[ TX_TYPES ][ 2 ]`: for each `PlaneTxType` the type of direction 0 (rows)
/// and direction 1 (columns).
pub const TRANSFORM_1D_TYPE: [[u8; 2]; TX_TYPES] = [
    [DCT, DCT],
    [DCT, ADST],
    [ADST, DCT],
    [ADST, ADST],
    [DCT, FDST],
    [FDST, DCT],
    [FDST, FDST],
    [FDST, ADST],
    [ADST, FDST],
    [IDT, IDT],
    [IDT, DCT],
    [DCT, IDT],
    [IDT, ADST],
    [ADST, IDT],
    [IDT, FDST],
    [FDST, IDT],
];

/// `Transform_Shift[ TX_SIZES_ALL ][ 2 ]`: row shift and column shift.
pub const TRANSFORM_SHIFT: [[u8; 2]; 25] = [
    [7, 10],
    [7, 11],
    [6, 13],
    [6, 13],
    [6, 13],
    [7, 10],
    [7, 10],
    [7, 11],
    [7, 11],
    [6, 12],
    [6, 12],
    [6, 12],
    [6, 12],
    [6, 12],
    [6, 12],
    [6, 13],
    [6, 13],
    [6, 13],
    [6, 13],
    [7, 11],
    [7, 11],
    [6, 12],
    [6, 12],
    [6, 13],
    [6, 13],
];

/// `get_identity_scale( log2Sz )`.
pub fn identity_scale(log2_sz: u32) -> i64 {
    match log2_sz {
        2 => 128,
        3 => 181,
        4 => 256,
        _ => 362,
    }
}

fn clip_limit(bit_depth: u32, col_tx: bool) -> i64 {
    1i64 << (bit_depth + if col_tx { 0 } else { 7 })
}

/// The kernel row `[input j][..]` lookup for `sz` and `kind`; `None` when the combination has no
/// table (the spec then falls into the `else` branch of the same size).
fn kernel_entry(kind: u8, sz: usize, j: usize, i: usize) -> i64 {
    let v = match sz {
        4 => match kind {
            DCT => DCT_KERNEL4[j][i],
            ADST => ADST_KERNEL4[j][i],
            _ => FDST_KERNEL4[j][i],
        },
        8 => match kind {
            DCT => DCT_KERNEL8[j][i],
            ADST => ADST_KERNEL8[j][i],
            FDST => FDST_KERNEL8[j][i],
            DDTX => DDTX_KERNEL8[j][i],
            _ => DDTX_KERNEL8[j][7 - i],
        },
        16 => match kind {
            DCT => DCT_KERNEL16[j][i],
            ADST => ADST_KERNEL16[j][i],
            FDST => FDST_KERNEL16[j][i],
            DDTX => DDTX_KERNEL16[j][i],
            _ => DDTX_KERNEL16[j][15 - i],
        },
        _ => DCT_KERNEL32[j][i],
    };
    i64::from(v)
}

/// The 1D inverse transform process (§7.15.2.1) for `src.len()` in {4, 8, 16, 32}.
pub fn inverse_1d(src: &[i32], kind: u8, shift: u32, col_tx: bool, bit_depth: u32, out: &mut [i32]) -> Result<()> {
    let sz = src.len();
    if !matches!(sz, 4 | 8 | 16 | 32) || out.len() < sz || bit_depth == 0 || bit_depth > 16 {
        return Err(Error::Invalid("1d transform size"));
    }
    let lim = clip_limit(bit_depth, col_tx);
    for i in 0..sz {
        let mut s = 0i64;
        for (j, &c) in src.iter().enumerate() {
            s += kernel_entry(kind, sz, j, i) * i64::from(c);
        }
        out[i] = round2(s, shift).clamp(-lim, lim - 1) as i32;
    }
    Ok(())
}

/// The inverse Walsh-Hadamard transform process (§7.15.2.2), on four values.
pub fn inverse_wht(src: &[i32], shift: u32, out: &mut [i32]) -> Result<()> {
    if src.len() != 4 || out.len() < 4 || shift > 31 {
        return Err(Error::Invalid("wht size"));
    }
    let mut a = src[0] >> shift;
    let mut c = src[1] >> shift;
    let mut d = src[2] >> shift;
    let mut b = src[3] >> shift;
    a = a.wrapping_add(c);
    d = d.wrapping_sub(b);
    let e = a.wrapping_sub(d) >> 1;
    b = e.wrapping_sub(b);
    c = e.wrapping_sub(c);
    a = a.wrapping_sub(b);
    d = d.wrapping_add(c);
    out[..4].copy_from_slice(&[a, b, c, d]);
    Ok(())
}

/// The inverse identity transform process (§7.15.2.3).
pub fn inverse_identity(src: &[i32], scale: i64, shift: u32, col_tx: bool, bit_depth: u32, out: &mut [i32]) -> Result<()> {
    if out.len() < src.len() || bit_depth == 0 || bit_depth > 16 {
        return Err(Error::Invalid("identity transform size"));
    }
    let lim = clip_limit(bit_depth, col_tx);
    for (o, &c) in out.iter_mut().zip(src) {
        *o = round2(i64::from(c) * scale, shift).clamp(-lim, lim - 1) as i32;
    }
    Ok(())
}

/// Inputs of [`inverse_transform_2d`] other than the coefficients.
#[derive(Clone, Copy, Debug)]
pub struct Transform2d {
    /// `txSz` (0..25).
    pub tx_size: u8,
    /// `PlaneTxType` (0..16).
    pub tx_type: u8,
    pub bit_depth: u32,
    pub lossless: bool,
    /// `enable_inter_ddt && !use_intrabc && is_inter`.
    pub use_ddt: bool,
    /// `useDpcm` for the plane.
    pub use_dpcm: bool,
    /// The DPCM direction: true when the mode is `V_PRED` (cumulative sum down the columns).
    pub dpcm_vertical: bool,
}

/// `get_transform_1d_type( dir, sz )`.
fn transform_1d_type(tx_type: u8, dir: usize, sz: usize, use_ddt: bool) -> u8 {
    let t = TRANSFORM_1D_TYPE[usize::from(tx_type)][dir];
    if use_ddt && (t == ADST || t == FDST) && sz != 4 { if t == ADST { DDTX } else { FDDT } } else { t }
}

/// The 2D inverse transform process (§7.15.4) including the DPCM sum and the expansion of
/// 64-sample sides.
///
/// `dequant` is `Dequant[ i ][ j ]` for the adjusted size (`Min( 32, side )` per side) in row
/// major order; `residual` receives `Residual[ i ][ j ]` for the full `Tx_Width * Tx_Height` in
/// row major order.
pub fn inverse_transform_2d(p: &Transform2d, dequant: &[i32], residual: &mut [i32]) -> Result<()> {
    let tx = usize::from(p.tx_size);
    let (full_w, full_h) = match (TX_WIDTH.get(tx), TX_HEIGHT.get(tx)) {
        (Some(&w), Some(&h)) => (usize::from(w), usize::from(h)),
        _ => return Err(Error::Invalid("transform size")),
    };
    if usize::from(p.tx_type) >= TX_TYPES || p.bit_depth == 0 || p.bit_depth > 16 {
        return Err(Error::Invalid("transform parameters"));
    }
    // Adjusted_Tx_Size limits each side to 32.
    let (w, h) = (full_w.min(32), full_h.min(32));
    if dequant.len() < w * h || residual.len() < full_w * full_h {
        return Err(Error::Invalid("transform buffer"));
    }
    let (log2_w, log2_h) = (full_w.trailing_zeros(), full_h.trailing_zeros());
    let pels = w * h;
    let shift = u32::from(pels > 256) + u32::from(pels > 1024);
    let mut res = vec![0i32; w * h];

    if p.lossless && p.tx_type == IDTX {
        for (r, &d) in res.iter_mut().zip(dequant) {
            *r = d >> (3 - shift);
        }
    } else {
        let [row_shift, col_shift] = TRANSFORM_SHIFT[tx];
        let row_type = transform_1d_type(p.tx_type, 0, w, p.use_ddt);
        let col_type = transform_1d_type(p.tx_type, 1, h, p.use_ddt);
        let odd = log2_w.abs_diff(log2_h) % 2 == 1;
        let mut row_in = vec![0i32; w];
        let mut row_out = vec![0i32; w];
        let mut col_in = vec![0i32; h];
        let mut col_out = vec![0i32; h];
        let mut inter = vec![0i32; w * h];
        for i in 0..h {
            for j in 0..w {
                let d = dequant[i * w + j];
                row_in[j] = if odd { round2(i64::from(d) * 2896, 12) as i32 } else { d };
            }
            if p.lossless {
                inverse_wht(&row_in, 3, &mut row_out)?;
            } else if row_type == IDT {
                inverse_identity(&row_in, identity_scale(log2_w), u32::from(row_shift), false, p.bit_depth, &mut row_out)?;
            } else {
                inverse_1d(&row_in, row_type, u32::from(row_shift), false, p.bit_depth, &mut row_out)?;
            }
            inter[i * w..(i + 1) * w].copy_from_slice(&row_out);
        }
        for j in 0..w {
            for i in 0..h {
                col_in[i] = inter[i * w + j];
            }
            if p.lossless {
                inverse_wht(&col_in, 0, &mut col_out)?;
            } else if col_type == IDT {
                inverse_identity(&col_in, identity_scale(log2_h), u32::from(col_shift), true, p.bit_depth, &mut col_out)?;
            } else {
                inverse_1d(&col_in, col_type, u32::from(col_shift), true, p.bit_depth, &mut col_out)?;
            }
            for i in 0..h {
                res[i * w + j] = col_out[i];
            }
        }
    }

    if p.use_dpcm {
        if p.dpcm_vertical {
            for j in 0..w {
                for i in 1..h {
                    res[i * w + j] = res[i * w + j].wrapping_add(res[(i - 1) * w + j]);
                }
            }
        } else {
            for i in 0..h {
                for j in 1..w {
                    res[i * w + j] = res[i * w + j].wrapping_add(res[i * w + j - 1]);
                }
            }
        }
    }

    // Expansion of a 64-sample side by sample duplication.
    let (xs, ys) = (full_w / w, full_h / h);
    for i in 0..full_h {
        for j in 0..full_w {
            residual[i * full_w + j] = res[(i / ys) * w + j / xs];
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(tx_size: u8, tx_type: u8) -> Transform2d {
        Transform2d { tx_size, tx_type, bit_depth: 8, lossless: false, use_ddt: false, use_dpcm: false, dpcm_vertical: false }
    }

    #[test]
    fn dc_only_dct_4x4_is_flat() {
        // Row: Round2(64 * 256, 7) = 128; column: Round2(64 * 128, 10) = 8 (hand computed).
        let mut d = [0i32; 16];
        d[0] = 256;
        let mut r = [0i32; 16];
        inverse_transform_2d(&p(0, 0), &d, &mut r).unwrap();
        assert_eq!(r, [8; 16]);
    }

    #[test]
    fn dc_only_dct_is_flat_for_every_size() {
        for tx in 0..25u8 {
            let (w, h) = (usize::from(TX_WIDTH[usize::from(tx)]), usize::from(TX_HEIGHT[usize::from(tx)]));
            let mut d = vec![0i32; w.min(32) * h.min(32)];
            d[0] = 4096;
            let mut r = vec![0i32; w * h];
            inverse_transform_2d(&p(tx, 0), &d, &mut r).unwrap();
            assert!(r.iter().all(|&v| v == r[0]), "tx {tx}");
            assert!(r[0] > 0, "tx {tx}");
        }
    }

    #[test]
    fn dct_kernels_are_nearly_orthogonal() {
        fn check<const N: usize>(k: &[[i16; N]; N], norm_sq: i64) {
            for a in 0..N {
                for b in 0..N {
                    let dot: i64 = (0..N).map(|i| i64::from(k[a][i]) * i64::from(k[b][i])).sum();
                    if a == b {
                        assert!((dot - norm_sq).abs() * 50 < norm_sq, "N={N} row {a}: {dot}");
                    } else {
                        assert!(dot.abs() * 50 < norm_sq, "N={N} rows {a},{b}: {dot}");
                    }
                }
            }
        }
        check(&DCT_KERNEL4, 64 * 64 * 4);
        check(&DCT_KERNEL8, 64 * 64 * 8);
        check(&DCT_KERNEL16, 64 * 64 * 16);
        check(&DCT_KERNEL32, 64 * 64 * 32);
    }

    #[test]
    fn wht_known_vector() {
        let mut o = [0i32; 4];
        inverse_wht(&[8, 0, 0, 0], 3, &mut o).unwrap();
        assert_eq!(o, [1, 0, 0, 0]);
        // Lossless 4x4 with only the DC: 2D WHT gives a single sample.
        let mut d = [0i32; 16];
        d[0] = 8;
        let mut r = [0i32; 16];
        let lp = Transform2d { lossless: true, ..p(0, 0) };
        inverse_transform_2d(&lp, &d, &mut r).unwrap();
        let mut expect = [0i32; 16];
        expect[0] = 1;
        assert_eq!(r, expect);
    }

    #[test]
    fn lossless_identity_shifts_right() {
        let d = [16i32; 16];
        let mut r = [0i32; 16];
        let lp = Transform2d { lossless: true, ..p(0, IDTX) };
        inverse_transform_2d(&lp, &d, &mut r).unwrap();
        assert_eq!(r, [2; 16]);
    }

    #[test]
    fn identity_scales_match_the_table() {
        let mut o = [0i32; 4];
        inverse_identity(&[256, -256, 0, 1], 128, 7, false, 8, &mut o).unwrap();
        assert_eq!(o, [256, -256, 0, 1]);
        assert_eq!(identity_scale(2), 128);
        assert_eq!(identity_scale(3), 181);
        assert_eq!(identity_scale(4), 256);
        assert_eq!(identity_scale(5), 362);
        // Clipping to BitDepth + 7 bits for rows.
        inverse_identity(&[i32::MAX], 362, 0, false, 8, &mut o).unwrap();
        assert_eq!(o[0], (1 << 15) - 1);
    }

    #[test]
    fn dpcm_accumulates_in_the_given_direction() {
        let mut d = [0i32; 16];
        let mut r = [0i32; 16];
        // Identity 4x4 residual: Round2(Round2(x * 128, 7) * 128, 10) = x / 8 per sample (x = 1024 -> 1024 then 128).
        d.iter_mut().for_each(|v| *v = 1024);
        let base = Transform2d { use_dpcm: true, ..p(0, IDTX) };
        inverse_transform_2d(&base, &d, &mut r).unwrap();
        assert_eq!(&r[..4], &[128, 256, 384, 512]);
        let v = Transform2d { dpcm_vertical: true, ..base };
        inverse_transform_2d(&v, &d, &mut r).unwrap();
        assert_eq!([r[0], r[4], r[8], r[12]], [128, 256, 384, 512]);
    }

    #[test]
    fn size_64_is_expanded_by_duplication() {
        let mut d = vec![0i32; 32 * 32];
        d[0] = 8192;
        d[1] = 4096;
        let mut r = vec![0i32; 64 * 64];
        inverse_transform_2d(&p(4, 0), &d, &mut r).unwrap();
        for i in 0..64 {
            for j in 0..64 {
                assert_eq!(r[i * 64 + j], r[(i & !1) * 64 + (j & !1)]);
            }
        }
        assert_ne!(r[0], r[2 * 64 + 32]);
    }

    #[test]
    fn ddt_switches_adst_to_ddtx_except_at_size_4() {
        assert_eq!(transform_1d_type(3, 0, 8, true), DDTX);
        assert_eq!(transform_1d_type(3, 0, 4, true), ADST);
        assert_eq!(transform_1d_type(6, 0, 16, true), FDDT);
        assert_eq!(transform_1d_type(3, 0, 8, false), ADST);
        assert_eq!(transform_1d_type(0, 0, 8, true), DCT);
    }

    #[test]
    fn hostile_input_is_an_error_or_bounded() {
        let mut r = vec![0i32; 64 * 64];
        assert!(inverse_transform_2d(&p(25, 0), &[0; 16], &mut r).is_err());
        assert!(inverse_transform_2d(&p(0, 16), &[0; 16], &mut r).is_err());
        assert!(inverse_transform_2d(&p(0, 0), &[0; 3], &mut r).is_err());
        assert!(inverse_transform_2d(&p(0, 0), &[0; 16], &mut [0; 3]).is_err());
        assert!(inverse_1d(&[0; 5], DCT, 7, false, 8, &mut [0; 8]).is_err());
        // Extreme coefficients in every type and size must not panic and must stay clipped.
        for tx in 0..25u8 {
            for ty in 0..16u8 {
                for ddt in [false, true] {
                    let (w, h) = (usize::from(TX_WIDTH[usize::from(tx)]).min(32), usize::from(TX_HEIGHT[usize::from(tx)]).min(32));
                    let d: Vec<i32> = (0..w * h).map(|i| if i % 2 == 0 { i32::MAX } else { i32::MIN }).collect();
                    let q = Transform2d { use_ddt: ddt, use_dpcm: ddt, ..p(tx, ty) };
                    inverse_transform_2d(&q, &d, &mut r).unwrap();
                }
            }
        }
    }
}
