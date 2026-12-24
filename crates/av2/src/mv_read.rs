//! Motion vector reading for intra block copy: `read_mv` with the shell coding (spec §5.20.7.20),
//! `lower_mv_precision` and `mv_clamp_to_integer` (§5.20.7.13), and the `assign_mv` arithmetic
//! for a single list.
//!
//! Only the shell coding is implemented (`IsAdaptiveMvd == 0`); that is the only coding intra
//! block copy uses. The adaptive coding (`mv_joint`, `amvd_index`) belongs to inter blocks.
//!
//! The MV CDFs have a leading `MvCtx` dimension in the [`CdfSet`] (context 0 for inter blocks,
//! [`MV_INTRABC_CONTEXT`] for intra block copy).

use crate::cdf_default::{
    CdfTable, DEFAULT_COL_MV_GREATER_CDF, DEFAULT_COL_MV_INDEX_CDF, DEFAULT_JOINT_SHELL_LAST_TWO_CLASSES_CDF, DEFAULT_JOINT_SHELL_SET_CDF,
    DEFAULT_JOINT_SHELL0_CLASS0_CDF, DEFAULT_JOINT_SHELL0_CLASS1_CDF, DEFAULT_JOINT_SHELL1_CLASS0_CDF, DEFAULT_JOINT_SHELL1_CLASS1_CDF,
    DEFAULT_JOINT_SHELL3_CLASS0_CDF, DEFAULT_JOINT_SHELL3_CLASS1_CDF, DEFAULT_JOINT_SHELL4_CLASS0_CDF, DEFAULT_JOINT_SHELL4_CLASS1_CDF,
    DEFAULT_JOINT_SHELL5_CLASS0_CDF, DEFAULT_JOINT_SHELL5_CLASS1_CDF, DEFAULT_JOINT_SHELL6_CLASS0_CDF, DEFAULT_JOINT_SHELL6_CLASS1_CDF,
    DEFAULT_SHELL_OFFSET_CLASS2_CDF, DEFAULT_SHELL_OFFSET_LOW_CLASS_CDF, DEFAULT_SHELL_OFFSET_OTHER_CLASS_CDF,
};
use crate::cdf_set::CdfSet;
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

/// `MV_PRECISION_*` (Table 6.19).
pub const MV_PRECISION_ONE_PEL: u32 = 3;
pub const MV_PRECISION_HALF_PEL: u32 = 4;
pub const MV_PRECISION_QUARTER_PEL: u32 = 5;
pub const MV_PRECISION_EIGHTH_PEL: u32 = 6;
/// `MV_INTRABC_CONTEXT`.
pub const MV_INTRABC_CONTEXT: usize = 1;

const MV_IN_USE_BITS: u32 = 16;
/// `MV_LOW` and `MV_UPP`: exclusive bounds of a motion vector component.
pub const MV_LOW: i64 = -(1 << MV_IN_USE_BITS);
pub const MV_UPP: i64 = 1 << MV_IN_USE_BITS;
/// `MAX_COL_TRUNCATED_UNARY_VAL`.
const MAX_COL_TRUNCATED_UNARY_VAL: u32 = 2;
/// `NUM_CTX_COL_MV_INDEX`.
const NUM_CTX_COL_MV_INDEX: u32 = 4;

/// `Round2( x, n )`.
fn round2(x: i64, n: u32) -> i64 {
    if n == 0 { x } else { (x + (1i64 << (n - 1))) >> n }
}

/// The `shell_class` CDF: `JointShell{ P }Class{ Q }Cdf` with `P = MvPrecision`, `Q = shell_set`.
/// `P == 2` (`MV_PRECISION_TWO_PEL`) and everything above 6 are not reachable.
fn joint_shell_table(precision: u32, shell_set: u32) -> Result<&'static CdfTable> {
    Ok(match (precision, shell_set) {
        (0, 0) => &DEFAULT_JOINT_SHELL0_CLASS0_CDF,
        (0, 1) => &DEFAULT_JOINT_SHELL0_CLASS1_CDF,
        (1, 0) => &DEFAULT_JOINT_SHELL1_CLASS0_CDF,
        (1, 1) => &DEFAULT_JOINT_SHELL1_CLASS1_CDF,
        (3, 0) => &DEFAULT_JOINT_SHELL3_CLASS0_CDF,
        (3, 1) => &DEFAULT_JOINT_SHELL3_CLASS1_CDF,
        (4, 0) => &DEFAULT_JOINT_SHELL4_CLASS0_CDF,
        (4, 1) => &DEFAULT_JOINT_SHELL4_CLASS1_CDF,
        (5, 0) => &DEFAULT_JOINT_SHELL5_CLASS0_CDF,
        (5, 1) => &DEFAULT_JOINT_SHELL5_CLASS1_CDF,
        (6, 0) => &DEFAULT_JOINT_SHELL6_CLASS0_CDF,
        (6, 1) => &DEFAULT_JOINT_SHELL6_CLASS1_CDF,
        _ => return Err(Error::Invalid("mv precision")),
    })
}

/// `NS( n )` (§4.11.13), `n >= 2`.
fn read_ns(sym: &mut SymbolDecoder<'_>, n: u32) -> Result<u32> {
    if n < 2 {
        return Err(Error::Invalid("ns range"));
    }
    let w = (31 - n.leading_zeros()) + 1;
    let m = (1u32 << w) - n;
    let v = sym.read_literal(w - 1);
    if v < m {
        return Ok(v);
    }
    let extra = sym.read_literal(1);
    Ok((v << 1) - m + extra)
}

/// `read_mv()` (§5.20.7.20) with `IsAdaptiveMvd == 0`: the motion vector difference
/// `[ row, column ]` in 1/8 sample units, before `mv_sign` is applied (the shell coding only
/// produces magnitudes; `assign_mv` reads the signs).
pub fn read_mv_shell(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, mv_ctx: usize, precision: u32) -> Result<[i32; 2]> {
    let shift = MV_PRECISION_EIGHTH_PEL.checked_sub(precision).ok_or(Error::Invalid("mv precision"))?;
    let shell_set = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_JOINT_SHELL_SET_CDF, &[mv_ctx])?)?;
    let shell_class = sym.read_symbol(cdfs.cdf_mut(joint_shell_table(precision, shell_set)?, &[mv_ctx])?)?;
    let mut class = shell_class;
    if shell_set != 0 {
        class += (11 + precision) >> 1;
        if precision == MV_PRECISION_EIGHTH_PEL && shell_class == 7 {
            class += sym.read_symbol(cdfs.cdf_mut(&DEFAULT_JOINT_SHELL_LAST_TWO_CLASSES_CDF, &[mv_ctx])?)?;
        }
    }
    let mut offset = 0u32;
    if class < 2 {
        offset = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_SHELL_OFFSET_LOW_CLASS_CDF, &[mv_ctx, class as usize])?)?;
    } else if class == 2 {
        for i in 0..3u32 {
            offset = if i == 0 { sym.read_symbol(cdfs.cdf_mut(&DEFAULT_SHELL_OFFSET_CLASS2_CDF, &[mv_ctx])?)? } else { sym.read_literal(1) + i };
            if offset == i {
                break;
            }
        }
    } else {
        for i in 0..class {
            let bit = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_SHELL_OFFSET_OTHER_CLASS_CDF, &[mv_ctx, i as usize])?)?;
            offset |= bit << i;
        }
    }
    let base = if class == 0 { 0 } else { 1u32 << class };
    let index = base + offset;
    let mut diff = [0i32; 2];
    if index > 0 {
        let mut col = 0u32;
        let max_pair = index >> 1;
        if max_pair > 0 {
            let max_bits = max_pair.min(MAX_COL_TRUNCATED_UNARY_VAL);
            for i in 0..max_bits {
                let greater = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COL_MV_GREATER_CDF, &[mv_ctx, i as usize])?)?;
                col = i + greater;
                if greater == 0 {
                    break;
                }
            }
            if max_pair > MAX_COL_TRUNCATED_UNARY_VAL && col == MAX_COL_TRUNCATED_UNARY_VAL {
                col = read_ns(sym, max_pair - 1)? + MAX_COL_TRUNCATED_UNARY_VAL;
            }
        }
        let skip_col_bit = col == max_pair && index & 1 == 0;
        let col_value = if skip_col_bit {
            max_pair
        } else {
            let ctx = class.min(NUM_CTX_COL_MV_INDEX - 1) as usize;
            if sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COL_MV_INDEX_CDF, &[mv_ctx, ctx])?)? == 0 {
                col
            } else {
                index.checked_sub(col).ok_or(Error::Invalid("mv index"))?
            }
        };
        let row_value = index.checked_sub(col_value).ok_or(Error::Invalid("mv index"))?;
        // index < 2^17 and shift <= 6: no overflow.
        diff = [(row_value << shift) as i32, (col_value << shift) as i32];
    }
    Ok(diff)
}

/// `lower_mv_precision( precision, candMv )` (§5.20.7.13).
pub fn lower_mv_precision(precision: u32, mv: [i32; 2]) -> [i32; 2] {
    let bits = MV_PRECISION_EIGHTH_PEL.saturating_sub(precision);
    let radix = 1i64 << bits;
    let one = |v: i32| {
        let a = i64::from(v).abs();
        let a_int = round2(a - 1, bits);
        let mut out = if v >= 0 { a_int << bits } else { -(a_int << bits) };
        if (a_int << bits) != a {
            out = out.clamp(MV_LOW + radix, MV_UPP - radix);
        }
        out as i32
    };
    [one(mv[0]), one(mv[1])]
}

/// `mv_clamp_to_integer( v )` (§5.20.7.13).
pub fn mv_clamp_to_integer(v: i64) -> i32 {
    if v < MV_LOW + 1 {
        (MV_LOW + 8) as i32
    } else if v > MV_UPP - 1 {
        (MV_UPP - 8) as i32
    } else {
        v as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowering_rounds_to_the_precision_grid() {
        // one sample precision: multiples of 8
        assert_eq!(lower_mv_precision(MV_PRECISION_ONE_PEL, [0, 8]), [0, 8]);
        assert_eq!(lower_mv_precision(MV_PRECISION_ONE_PEL, [5, -5]), [8, -8]);
        assert_eq!(lower_mv_precision(MV_PRECISION_ONE_PEL, [4, -4]), [0, 0]);
        assert_eq!(lower_mv_precision(MV_PRECISION_ONE_PEL, [12, -12]), [8, -8]);
        assert_eq!(lower_mv_precision(MV_PRECISION_ONE_PEL, [13, -13]), [16, -16]);
        // quarter sample precision: multiples of 2 (the function is only used below half sample
        // precision for blocks, and for the warp vector below `MV_PRECISION_HALF_PEL`)
        assert_eq!(lower_mv_precision(MV_PRECISION_QUARTER_PEL, [3, -7]), [2, -6]);
        assert_eq!(lower_mv_precision(MV_PRECISION_QUARTER_PEL, [4, -8]), [4, -8]);
        // overflow stays inside the bounds
        assert_eq!(lower_mv_precision(MV_PRECISION_ONE_PEL, [70_001, -70_001]), [65_528, -65_528]);
    }

    #[test]
    fn integer_clamp_only_touches_overflow() {
        assert_eq!(mv_clamp_to_integer(5), 5);
        assert_eq!(mv_clamp_to_integer(-(1 << 16)), -(1 << 16) + 8);
        assert_eq!(mv_clamp_to_integer(1 << 16), (1 << 16) - 8);
        assert_eq!(mv_clamp_to_integer((1 << 16) - 1), (1 << 16) - 1);
        assert_eq!(mv_clamp_to_integer(-(1 << 16) + 1), -(1 << 16) + 1);
    }

    #[test]
    fn ns_matches_the_spec_values() {
        // n = 5: w = 3, m = 3: v = L(2) in 0..3; v < 3 returns v, else (v << 1) - 3 + extra.
        let data = [0u8; 32];
        let mut sym = SymbolDecoder::new(&data, true).unwrap();
        for _ in 0..16 {
            let v = read_ns(&mut sym, 5).unwrap();
            assert!(v < 5);
        }
        assert!(read_ns(&mut sym, 1).is_err());
    }

    #[test]
    fn shell_table_covers_the_reachable_precisions() {
        for p in [0, 1, 3, 4, 5, 6] {
            for q in 0..2 {
                assert!(joint_shell_table(p, q).is_ok());
            }
        }
        assert!(joint_shell_table(2, 0).is_err());
        assert!(joint_shell_table(7, 0).is_err());
        assert!(joint_shell_table(3, 2).is_err());
    }

    #[test]
    fn read_mv_is_bounded_on_arbitrary_data() {
        let data: Vec<u8> = (0..200u32).map(|i| (i * 131 + 7) as u8).collect();
        for precision in [MV_PRECISION_ONE_PEL, MV_PRECISION_QUARTER_PEL, MV_PRECISION_EIGHTH_PEL] {
            for ctx in 0..2 {
                for start in 0..40 {
                    let mut sym = SymbolDecoder::new(&data[start..], false).unwrap();
                    let mut cdfs = CdfSet::new(100);
                    for _ in 0..8 {
                        match read_mv_shell(&mut sym, &mut cdfs, ctx, precision) {
                            Ok(mv) => {
                                let step = 1i32 << (MV_PRECISION_EIGHTH_PEL - precision);
                                assert!(mv.iter().all(|&c| c >= 0 && c % step == 0 && i64::from(c) < MV_UPP * 4));
                            }
                            Err(Error::Invalid(_)) => {}
                            Err(e) => panic!("{e:?}"),
                        }
                    }
                }
            }
        }
        let mut sym = SymbolDecoder::new(&data, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        assert!(read_mv_shell(&mut sym, &mut cdfs, 0, 2).is_err());
        assert!(read_mv_shell(&mut sym, &mut cdfs, 2, MV_PRECISION_ONE_PEL).is_err());
    }
}
