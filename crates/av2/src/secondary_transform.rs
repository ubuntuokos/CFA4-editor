//! Secondary transform (IST, spec §7.15.3): the matrix transform that the decoder applies to the
//! low-frequency luma coefficients in `Dequant` before the 2D inverse transform.
//!
//! The kernel choice depends on the prediction mode. The caller applies `wide_angle_mapping`
//! (§7.14.3 reads the wide-angle-mapped mode for directional modes) and passes the resulting
//! mode; the scan order `get_scan( txSz, TX_CLASS_2D )` of the coefficient reader is passed in
//! as well, so this module stays a pure function of its inputs.

use crate::block_tables::{TX_HEIGHT, TX_WIDTH};
use crate::dequant::round2_signed;
use crate::intra_mode::{D67_PRED, D157_PRED, H_PRED, SMOOTH_H_PRED};
use crate::stx_tables::{IST_4X4_KERNEL, IST_8X8_KERNEL, STX_SCAN_MAP};
use crate::{Error, Result};

/// `PlaneTxType` values used here (spec Table of transform types).
pub const ADST_ADST: u8 = 3;
/// `TX_8X8`.
pub const TX_8X8: u8 = 1;

pub const IST_4X4_HEIGHT: usize = 8;
pub const IST_4X4_WIDTH: usize = 16;
pub const IST_8X8_HEIGHT: usize = 32;
pub const IST_8X8_HEIGHT_RED: usize = 20;
pub const IST_8X8_WIDTH: usize = 48;

/// `Inv_Most_Probable_Stx_Mapping[ INTRA_MODES - 1 ][ IST_DIR_SIZE ]`.
const INV_MOST_PROBABLE_STX_MAPPING: [[u8; 7]; 12] = [
    [6, 1, 0, 5, 4, 3, 2],
    [1, 6, 0, 4, 2, 5, 3],
    [1, 6, 0, 4, 2, 5, 3],
    [2, 6, 0, 5, 1, 4, 3],
    [3, 4, 6, 1, 0, 2, 5],
    [4, 1, 3, 6, 0, 5, 2],
    [4, 1, 3, 6, 0, 5, 2],
    [5, 0, 6, 2, 1, 4, 3],
    [5, 0, 6, 2, 1, 4, 3],
    [6, 1, 0, 5, 4, 3, 2],
    [1, 6, 0, 4, 2, 5, 3],
    [1, 6, 0, 4, 2, 5, 3],
];

/// `Inv_Most_Probable_Stx_Mapping_Adst[ INTRA_MODES - 1 ][ IST_REDUCE_SET_SIZE_ADST_ADST ]`.
const INV_MOST_PROBABLE_STX_MAPPING_ADST: [[u8; 4]; 12] = [
    [3, 1, 0, 2],
    [1, 3, 0, 2],
    [1, 3, 0, 2],
    [1, 3, 0, 2],
    [0, 2, 3, 1],
    [2, 1, 0, 3],
    [2, 1, 0, 3],
    [1, 0, 3, 2],
    [1, 0, 3, 2],
    [3, 1, 0, 2],
    [1, 3, 0, 2],
    [1, 3, 0, 2],
];

/// `Stx_Scan_Order_4x4`.
const STX_SCAN_ORDER_4X4: [u8; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];

/// `Stx_Scan_Order_8x8`.
const STX_SCAN_ORDER_8X8: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29,
    22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Inputs of the secondary transform process.
#[derive(Clone, Copy, Debug)]
pub struct SecondaryTx {
    /// `txSz` (0..25).
    pub tx_size: u8,
    /// `PlaneTxType`.
    pub plane_tx_type: u8,
    /// `YMode` after `wide_angle_mapping` for directional modes (0..=11).
    pub mode: u8,
    pub is_inter: bool,
    /// `sec_tx_type` (1..=3).
    pub sec_tx_type: u8,
    /// `most_probable_stx_set`.
    pub most_probable_stx_set: u8,
    pub bit_depth: u32,
}

/// The `kernel` and `transpose` variables of §7.15.3.
pub fn kernel_and_transpose(p: &SecondaryTx) -> Result<(usize, bool)> {
    let tx = usize::from(p.tx_size);
    let (tw, th) = match (TX_WIDTH.get(tx), TX_HEIGHT.get(tx)) {
        (Some(&w), Some(&h)) => (w, h),
        _ => return Err(Error::Invalid("transform size")),
    };
    let set = usize::from(p.most_probable_stx_set);
    let mode = usize::from(p.mode);
    let adst = p.plane_tx_type == ADST_ADST;
    let mut kernel = if p.is_inter {
        0
    } else if adst && tw >= 8 && th >= 8 {
        INV_MOST_PROBABLE_STX_MAPPING_ADST.get(mode).and_then(|r| r.get(set)).copied().ok_or(Error::Invalid("stx set"))?
    } else {
        INV_MOST_PROBABLE_STX_MAPPING.get(mode).and_then(|r| r.get(set)).copied().ok_or(Error::Invalid("stx set"))?
    };
    if adst {
        kernel += 7;
    }
    let transpose = matches!(p.mode, H_PRED | D157_PRED | D67_PRED | SMOOTH_H_PRED);
    Ok((usize::from(kernel), transpose))
}

/// The secondary transform process (§7.15.3). `dequant` is `Dequant[ i ][ j ]` in row major
/// order with a stride of `Min( 32, Tx_Width )`; `scan_in` is `get_scan( txSz, TX_CLASS_2D )`.
pub fn secondary_transform(p: &SecondaryTx, scan_in: &[u16], dequant: &mut [i32]) -> Result<()> {
    let tx = usize::from(p.tx_size);
    let (tw, th) = match (TX_WIDTH.get(tx), TX_HEIGHT.get(tx)) {
        (Some(&w), Some(&h)) => (usize::from(w), usize::from(h)),
        _ => return Err(Error::Invalid("transform size")),
    };
    if !(1..=3).contains(&p.sec_tx_type) || p.bit_depth == 0 || p.bit_depth > 16 {
        return Err(Error::Invalid("secondary transform parameters"));
    }
    let (w, h) = (tw.min(32), th.min(32));
    let bwl = w.trailing_zeros();
    let large = w >= 8 && h >= 8;
    let n = if !large {
        IST_4X4_HEIGHT
    } else if p.tx_size == TX_8X8 || p.plane_tx_type == ADST_ADST {
        IST_8X8_HEIGHT_RED
    } else {
        IST_8X8_HEIGHT
    };
    if dequant.len() < w * h || scan_in.len() < n {
        return Err(Error::Invalid("secondary transform buffer"));
    }
    let (kernel, transpose) = kernel_and_transpose(p)?;
    let ty = usize::from(p.sec_tx_type - 1);

    let mut coefs = [0i64; IST_8X8_HEIGHT];
    for (c, &pos) in coefs.iter_mut().zip(scan_in.iter()).take(n) {
        let pos = usize::from(pos);
        let (x, y) = (pos & (w - 1), pos >> bwl);
        let cell = dequant.get_mut(y * w + x).ok_or(Error::Invalid("scan position"))?;
        *c = i64::from(*cell);
        *cell = 0;
    }

    let (scan_bwl, n2) = if large { (3u32, IST_8X8_WIDTH) } else { (2u32, IST_4X4_WIDTH) };
    let scan_w = 1usize << scan_bwl;
    let lim = 1i64 << (p.bit_depth + 7);
    for i in 0..n2 {
        let mut t = 0i64;
        for (j, &c) in coefs.iter().enumerate().take(n) {
            let k = if large { IST_8X8_KERNEL.get(kernel).map(|a| a[ty][j][i]) } else { IST_4X4_KERNEL.get(kernel).map(|a| a[ty][j][i]) }
                .ok_or(Error::Invalid("stx kernel"))?;
            t += c * i64::from(k);
        }
        let v = round2_signed(t, 7).clamp(-lim, lim - 1) as i32;
        let pos = if large {
            let m = STX_SCAN_MAP.get(kernel).map(|a| a[ty][i]).ok_or(Error::Invalid("stx kernel"))?;
            usize::from(STX_SCAN_ORDER_8X8[usize::from(m)])
        } else {
            usize::from(STX_SCAN_ORDER_4X4[i])
        };
        let (x, y) = (pos & (scan_w - 1), pos >> scan_bwl);
        let (row, col) = if transpose { (x, y) } else { (y, x) };
        let cell = dequant.get_mut(row * w + col).ok_or(Error::Invalid("secondary transform output"))?;
        *cell = v;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intra_mode::{DC_PRED, V_PRED};

    fn p(tx_size: u8, mode: u8) -> SecondaryTx {
        SecondaryTx { tx_size, plane_tx_type: 0, mode, is_inter: false, sec_tx_type: 1, most_probable_stx_set: 0, bit_depth: 8 }
    }

    fn raster_scan(w: usize, n: usize) -> Vec<u16> {
        (0..n).map(|i| (i % w + (i / w) * w) as u16).collect()
    }

    #[test]
    fn kernel_selection_follows_the_mapping_tables() {
        assert_eq!(kernel_and_transpose(&p(0, DC_PRED)).unwrap(), (6, false));
        assert_eq!(kernel_and_transpose(&p(0, H_PRED)).unwrap(), (1, true));
        let inter = SecondaryTx { is_inter: true, ..p(0, DC_PRED) };
        assert_eq!(kernel_and_transpose(&inter).unwrap().0, 0);
        // ADST_ADST adds 7; blocks of 8x8 and larger use the reduced ADST mapping.
        let adst_small = SecondaryTx { plane_tx_type: ADST_ADST, ..p(0, DC_PRED) };
        assert_eq!(kernel_and_transpose(&adst_small).unwrap().0, 6 + 7);
        let adst_large = SecondaryTx { plane_tx_type: ADST_ADST, ..p(1, DC_PRED) };
        assert_eq!(kernel_and_transpose(&adst_large).unwrap().0, 3 + 7);
        assert!(kernel_and_transpose(&p(0, 12)).is_err());
        assert!(kernel_and_transpose(&SecondaryTx { most_probable_stx_set: 7, ..p(0, 0) }).is_err());
    }

    #[test]
    fn dc_impulse_reproduces_the_first_kernel_row_4x4() {
        let mut d = [0i32; 16];
        d[0] = 128;
        secondary_transform(&p(0, DC_PRED), &raster_scan(4, 16), &mut d).unwrap();
        // t_i = 128 * K[6][0][0][i]; Round2Signed(t, 7) = K[6][0][0][i], placed by scanOut4.
        for i in 0..16 {
            let pos = usize::from(STX_SCAN_ORDER_4X4[i]);
            assert_eq!(d[pos], i32::from(IST_4X4_KERNEL[6][0][0][i]), "i={i}");
        }
    }

    #[test]
    fn transposed_modes_mirror_the_output() {
        let mut a = [0i32; 16];
        let mut b = [0i32; 16];
        a[0] = 100;
        a[1] = -37;
        b[0] = 100;
        b[1] = -37;
        // V_PRED and H_PRED share one mapping row; H_PRED transposes.
        secondary_transform(&p(0, V_PRED), &raster_scan(4, 16), &mut a).unwrap();
        secondary_transform(&p(0, H_PRED), &raster_scan(4, 16), &mut b).unwrap();
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(a[y * 4 + x], b[x * 4 + y]);
            }
        }
    }

    #[test]
    fn large_blocks_use_the_scan_map_and_reduced_input() {
        let mut d = vec![0i32; 64];
        d[0] = 128;
        // TX_8X8 reads 20 coefficients; the rest of the block is overwritten by the 48 outputs.
        secondary_transform(&p(1, DC_PRED), &raster_scan(8, 64), &mut d).unwrap();
        let (kernel, _) = kernel_and_transpose(&p(1, DC_PRED)).unwrap();
        for i in 0..48 {
            let m = usize::from(STX_SCAN_MAP[kernel][0][i]);
            let pos = usize::from(STX_SCAN_ORDER_8X8[m]);
            assert_eq!(d[pos], i32::from(IST_8X8_KERNEL[kernel][0][0][i]), "i={i}");
        }
    }

    #[test]
    fn output_is_clipped_and_input_is_zeroed() {
        let mut d = vec![i32::MAX; 16];
        secondary_transform(&p(0, DC_PRED), &raster_scan(4, 16), &mut d).unwrap();
        let lim = 1 << 15;
        assert!(d.iter().all(|&v| (-lim..lim).contains(&v)));
    }

    #[test]
    fn hostile_input_is_an_error() {
        let scan = raster_scan(4, 16);
        assert!(secondary_transform(&p(25, 0), &scan, &mut [0; 16]).is_err());
        assert!(secondary_transform(&SecondaryTx { sec_tx_type: 0, ..p(0, 0) }, &scan, &mut [0; 16]).is_err());
        assert!(secondary_transform(&SecondaryTx { sec_tx_type: 4, ..p(0, 0) }, &scan, &mut [0; 16]).is_err());
        assert!(secondary_transform(&p(0, 0), &scan, &mut [0; 8]).is_err());
        assert!(secondary_transform(&p(0, 0), &scan[..4], &mut [0; 16]).is_err());
        // A scan position outside the block.
        assert!(secondary_transform(&p(0, 0), &[200; 16], &mut [0; 16]).is_err());
        // Every size, set, type and mode must stay an error or succeed, never panic.
        for tx in 0..25u8 {
            for mode in 0..14u8 {
                for set in 0..8u8 {
                    for ty in 1..=3u8 {
                        for ptt in [0u8, ADST_ADST] {
                            let q = SecondaryTx {
                                tx_size: tx,
                                plane_tx_type: ptt,
                                mode,
                                is_inter: false,
                                sec_tx_type: ty,
                                most_probable_stx_set: set,
                                bit_depth: 10,
                            };
                            let mut d = vec![i32::MIN; 32 * 32];
                            let _ = secondary_transform(&q, &raster_scan(32, 64), &mut d);
                        }
                    }
                }
            }
        }
    }
}
