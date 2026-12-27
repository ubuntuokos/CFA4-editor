//! Residual coefficient syntax (spec §5.20.7.27 `coeffs`, §5.20.7.28 `read_quant`,
//! §5.20.7.29 `compute_tx_type`, §5.20.7.30 `get_scan`, §5.20.8.2 `transform_type`,
//! §5.20.8.3 `get_tx_set`) with the §8.3.2 CDF selection of every symbol they read.
//!
//! The spec keeps the level and DC contexts, `TxTypes`, `EobU` and `cctx_type` in frame or
//! tile arrays. They are held here by [`CoefState`]; the block decoder owns one per tile and
//! passes the block and frame facts the syntax depends on ([`FrameTools`], [`BlockInfo`],
//! [`TxbArgs`]). The decoded `Quant` array, the transform type and the secondary transform
//! syntax elements come back in [`CoeffOut`]. Dequantisation and the inverse transform are
//! other modules.

use crate::block_tables::{TX_HEIGHT, TX_WIDTH};
use crate::cdf_default::{
    DEFAULT_CCTX_TYPE_CDF, DEFAULT_COEFF_BASE_BOB_CDF, DEFAULT_COEFF_BASE_CDF, DEFAULT_COEFF_BASE_EOB_CDF, DEFAULT_COEFF_BASE_EOB_UV_CDF,
    DEFAULT_COEFF_BASE_IDTX_CDF, DEFAULT_COEFF_BASE_LF_CDF, DEFAULT_COEFF_BASE_LF_EOB_CDF, DEFAULT_COEFF_BASE_LF_EOB_UV_CDF, DEFAULT_COEFF_BASE_LF_UV_CDF,
    DEFAULT_COEFF_BASE_PH_CDF, DEFAULT_COEFF_BASE_UV_CDF, DEFAULT_COEFF_BR_CDF, DEFAULT_COEFF_BR_IDTX_CDF, DEFAULT_COEFF_BR_LF_CDF, DEFAULT_COEFF_BR_UV_CDF,
    DEFAULT_DC_SIGN_CDF, DEFAULT_EOB_EXTRA_CDF, DEFAULT_EOB_PT_16_CDF, DEFAULT_EOB_PT_32_CDF, DEFAULT_EOB_PT_64_CDF, DEFAULT_EOB_PT_128_CDF,
    DEFAULT_EOB_PT_256_CDF, DEFAULT_EOB_PT_512_CDF, DEFAULT_EOB_PT_1024_CDF, DEFAULT_IDTX_SIGN_CDF, DEFAULT_INTER_TX_TYPE_INDEX_SET1_CDF,
    DEFAULT_INTER_TX_TYPE_INDEX_SET2_CDF, DEFAULT_INTER_TX_TYPE_LONG_CDF, DEFAULT_INTER_TX_TYPE_OFFSET_SET1_CDF, DEFAULT_INTER_TX_TYPE_OFFSET_SET2_CDF,
    DEFAULT_INTER_TX_TYPE_SET1_CDF, DEFAULT_INTER_TX_TYPE_SET2_CDF, DEFAULT_INTER_TX_TYPE_SET3_CDF, DEFAULT_INTER_TX_TYPE_SET4_CDF,
    DEFAULT_INTRA_TX_TYPE_LONG_CDF, DEFAULT_INTRA_TX_TYPE_SET1_CDF, DEFAULT_INTRA_TX_TYPE_SET2_CDF, DEFAULT_IS_LONG_SIDE_DCT_CDF,
    DEFAULT_LOSSLESS_INTER_TX_TYPE_CDF, DEFAULT_MOST_PROBABLE_STX_SET_ADST_CDF, DEFAULT_MOST_PROBABLE_STX_SET_CDF, DEFAULT_SEC_TX_TYPE_CDF,
    DEFAULT_TXB_SKIP_CDF, DEFAULT_V_TXB_SKIP_CDF,
};
use crate::cdf_set::CdfSet;
use crate::intra_mode::{D45_PRED, D203_PRED, PAETH_PRED, is_directional_mode};
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

// ---- constants (spec §3) -------------------------------------------------------------------

pub const NUM_BASE_LEVELS: u32 = 2;
pub const LF_NUM_BASE_LEVELS: u32 = 4;
pub const COEFF_BASE_RANGE: u32 = 3;
/// `NUM_BASE_LEVELS + COEFF_BASE_RANGE + 1`.
const MAX_LEVEL: u32 = NUM_BASE_LEVELS + COEFF_BASE_RANGE + 1;
/// `MAX_BASE_BR_RANGE`.
const MAX_BASE_BR_RANGE: u32 = COEFF_BASE_RANGE + NUM_BASE_LEVELS + 1;
pub const PHTHRESH: u32 = 4;
const SIG_COEF_CONTEXTS_EOB: usize = 4;
const LF_SIG_COEF_CONTEXTS_2D: usize = 21;
const LF_SIG_COEF_CONTEXTS_2D_UV: usize = 8;
const SIG_REF_DIFF_OFFSET_NUM: usize = 5;
const TXB_SKIP_CONTEXTS: usize = 10;
const IST_4X4_HEIGHT: u32 = 8;
const IST_8X8_HEIGHT: u32 = 32;
const IST_8X8_HEIGHT_RED: u32 = 20;
const WAIP_WH_RATIO_2_THRES: i32 = 61;
const WAIP_WH_RATIO_4_THRES: i32 = 73;
const WAIP_WH_RATIO_8_THRES: i32 = 82;
const WAIP_WH_RATIO_16_THRES: i32 = 86;
const ANGLE_STEP: i32 = 3;
/// Largest number of coefficients of one transform block (a 32x32 area).
pub const MAX_SEG_EOB: usize = 1024;
/// Upper bound of the Golomb length (`length` of `read_quant`) accepted before the stream is
/// rejected: `Quant` must stay far inside `i32`.
const MAX_GOLOMB_LENGTH: u32 = 26;

pub const TX_CLASS_2D: u8 = 0;
pub const TX_CLASS_HORIZ: u8 = 1;
pub const TX_CLASS_VERT: u8 = 2;

// Transform types (spec Table 6.xx; `IDTX` is also exported by `inv_transform`).
pub const DCT_DCT: u8 = 0;
pub const ADST_DCT: u8 = 1;
pub const DCT_ADST: u8 = 2;
pub const ADST_ADST: u8 = 3;
pub const FLIPADST_DCT: u8 = 4;
pub const DCT_FLIPADST: u8 = 5;
pub const FLIPADST_FLIPADST: u8 = 6;
pub const ADST_FLIPADST: u8 = 7;
pub const FLIPADST_ADST: u8 = 8;
pub const IDTX: u8 = crate::inv_transform::IDTX;
pub const V_DCT: u8 = 10;
pub const H_DCT: u8 = 11;
pub const V_ADST: u8 = 12;
pub const H_ADST: u8 = 13;
pub const V_FLIPADST: u8 = 14;
pub const H_FLIPADST: u8 = 15;

// Transform sets (spec §6.19.8.2).
pub const TX_SET_DCTONLY: u8 = 0;
pub const TX_SET_WIDE_64: u8 = 1;
pub const TX_SET_HIGH_64: u8 = 2;
pub const TX_SET_WIDE_32: u8 = 3;
pub const TX_SET_HIGH_32: u8 = 4;
pub const TX_SET_INTRA_1: u8 = 5;
pub const TX_SET_INTRA_2: u8 = 6;
pub const TX_SET_INTER_1: u8 = 5;
pub const TX_SET_INTER_2: u8 = 6;
pub const TX_SET_DCT_IDTX: u8 = 7;
pub const TX_SET_DCT_IDTX_IDDCT: u8 = 8;

// ---- tables (spec §9.2 and the headers it names) --------------------------------------------

const TX_4X4: u8 = 0;
const TX_16X16: u8 = 2;
const TX_32X32: u8 = 3;
const TX_8X8: u8 = 1;

/// `Adjusted_Tx_Size`.
pub const ADJUSTED_TX_SIZE: [u8; 25] = [0, 1, 2, 3, 3, 5, 6, 7, 8, 9, 10, 3, 3, 13, 14, 15, 16, 9, 10, 19, 20, 15, 16, 19, 20];
/// `Tx_Size_Sqr`.
pub const TX_SIZE_SQR: [u8; 25] = [0, 1, 2, 3, 4, 0, 0, 1, 1, 2, 2, 3, 3, 0, 0, 1, 1, 2, 2, 0, 0, 1, 1, 0, 0];
/// `Tx_Size_Sqr_Up`.
pub const TX_SIZE_SQR_UP: [u8; 25] = [0, 1, 2, 3, 4, 1, 1, 2, 2, 3, 3, 4, 4, 2, 2, 3, 3, 4, 4, 3, 3, 4, 4, 4, 4];
/// `Size_Class`.
const SIZE_CLASS: [u8; 25] = [0, 1, 2, 3, 3, 0, 0, 1, 1, 3, 3, 3, 3, 1, 1, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3];
/// `Mode_To_Angle`.
const MODE_TO_ANGLE: [i32; 13] = [0, 90, 180, 45, 135, 113, 157, 203, 67, 0, 0, 0, 0];
/// `Mode_To_Txfm` (the CFL entry included).
const MODE_TO_TXFM: [u8; 14] =
    [DCT_DCT, ADST_DCT, DCT_ADST, DCT_DCT, ADST_ADST, ADST_DCT, DCT_ADST, DCT_ADST, ADST_DCT, ADST_ADST, ADST_DCT, DCT_ADST, ADST_ADST, DCT_DCT];
/// `Mrl_Index_To_Delta`.
const MRL_INDEX_TO_DELTA: [i32; 4] = [0, 1, -1, 0];
/// `Sig_Ref_Diff_Offset[ txClass ][ idx ] = (row, col)`.
const SIG_REF_DIFF_OFFSET: [[[u8; 2]; SIG_REF_DIFF_OFFSET_NUM]; 3] =
    [[[0, 1], [1, 0], [1, 1], [0, 2], [2, 0]], [[0, 1], [1, 0], [0, 2], [0, 3], [0, 4]], [[0, 1], [1, 0], [2, 0], [3, 0], [4, 0]]];
/// `Mag_Ref_Offset_With_Tx_Class[ txClass ][ idx ] = (row, col)`.
const MAG_REF_OFFSET: [[[u8; 2]; 3]; 3] = [[[0, 1], [1, 0], [1, 1]], [[0, 1], [1, 0], [0, 2]], [[0, 1], [1, 0], [2, 0]]];
/// `Tcq_Next_State`.
const TCQ_NEXT_STATE: [[u8; 2]; 8] = [[0, 4], [4, 0], [1, 5], [5, 1], [6, 2], [2, 6], [7, 3], [3, 7]];

const TX_TYPE_IN_SET_INTRA: [[u8; 16]; 7] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0],
    [1, 0, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 0],
    [1, 0, 1, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 0, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];
const TX_TYPE_IN_SET_INTER: [[u8; 16]; 9] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0],
    [1, 0, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 0],
    [1, 0, 1, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 0, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
];
const TX_TYPE_INTER_INV_SET1: [u8; 16] = [
    IDTX,
    V_DCT,
    H_DCT,
    V_ADST,
    H_ADST,
    V_FLIPADST,
    H_FLIPADST,
    DCT_DCT,
    ADST_DCT,
    DCT_ADST,
    FLIPADST_DCT,
    DCT_FLIPADST,
    ADST_ADST,
    FLIPADST_FLIPADST,
    ADST_FLIPADST,
    FLIPADST_ADST,
];
const TX_TYPE_INTER_INV_SET2: [u8; 12] =
    [IDTX, V_DCT, H_DCT, DCT_DCT, ADST_DCT, DCT_ADST, FLIPADST_DCT, DCT_FLIPADST, ADST_ADST, FLIPADST_FLIPADST, ADST_FLIPADST, FLIPADST_ADST];
const TX_TYPE_INTER_INV_SET3: [u8; 2] = [IDTX, DCT_DCT];
const TX_TYPE_INTER_INV_SET4: [u8; 4] = [DCT_DCT, V_DCT, H_DCT, IDTX];
/// `Tx_Type_Inv_Long[ isLongSideDct ][ high ][ symbol ]`.
const TX_TYPE_INV_LONG: [[[u8; 4]; 2]; 2] = [
    [[V_DCT, V_ADST, V_FLIPADST, IDTX], [H_DCT, H_ADST, H_FLIPADST, IDTX]],
    [[DCT_DCT, ADST_DCT, FLIPADST_DCT, H_DCT], [DCT_DCT, DCT_ADST, DCT_FLIPADST, V_DCT]],
];
/// `Md_Idx_To_Type[ sizeInfo ][ intraDir ][ intra_tx_type ]`.
const MD_IDX_TO_TYPE: [[[u8; 7]; 13]; 4] = [
    [
        [0, 3, 1, 2, 7, 8, 13],
        [0, 3, 1, 2, 7, 10, 12],
        [0, 3, 1, 2, 8, 11, 13],
        [0, 3, 1, 2, 6, 7, 8],
        [0, 3, 1, 2, 7, 8, 13],
        [0, 3, 1, 2, 7, 12, 14],
        [0, 3, 1, 2, 7, 8, 13],
        [0, 3, 1, 2, 8, 11, 13],
        [0, 3, 1, 2, 7, 10, 12],
        [0, 3, 1, 2, 6, 7, 8],
        [0, 3, 1, 2, 7, 8, 12],
        [0, 3, 1, 2, 7, 8, 13],
        [0, 3, 2, 10, 11, 12, 13],
    ],
    [
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 7, 6, 8],
        [0, 3, 1, 2, 8, 4, 7],
        [0, 3, 1, 2, 6, 7, 8],
        [0, 3, 1, 2, 5, 7, 8],
        [0, 3, 1, 2, 5, 7, 8],
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 4, 8, 7],
        [0, 3, 1, 2, 5, 6, 7],
        [0, 3, 1, 2, 6, 7, 8],
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 5, 7, 8],
        [0, 3, 1, 2, 10, 11, 13],
    ],
    [
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 5, 7, 8],
        [0, 3, 1, 2, 4, 8, 7],
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 5, 7, 8],
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 4, 6, 8],
        [0, 3, 1, 2, 5, 7, 8],
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 4, 7, 8],
        [0, 3, 1, 2, 5, 7, 8],
        [0, 3, 1, 2, 10, 11, 12],
    ],
    [
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
        [0, 3, 1, 2, 4, 5, 6],
    ],
];

fn at<T: Copy>(table: &[T], i: usize, what: &'static str) -> Result<T> {
    table.get(i).copied().ok_or(Error::Invalid(what))
}

fn tx_w(tx: u8) -> Result<u32> {
    at(&TX_WIDTH, usize::from(tx), "transform size").map(u32::from)
}

fn tx_h(tx: u8) -> Result<u32> {
    at(&TX_HEIGHT, usize::from(tx), "transform size").map(u32::from)
}

fn log2(v: u32) -> u32 {
    v.trailing_zeros()
}

// ---- small spec functions --------------------------------------------------------------------

/// `get_tx_class( txType )`.
pub fn get_tx_class(tx_type: u8) -> u8 {
    match tx_type {
        V_DCT | V_ADST | V_FLIPADST => TX_CLASS_VERT,
        H_DCT | H_ADST | H_FLIPADST => TX_CLASS_HORIZ,
        _ => TX_CLASS_2D,
    }
}

/// `get_lf_limits( row, col, txClass, plane )`: is this a low frequency coefficient.
pub fn get_lf_limits(row: u32, col: u32, tx_class: u8, plane: u8) -> bool {
    if tx_class == TX_CLASS_2D {
        if plane == 0 { row + col < 4 } else { row + col < 1 }
    } else if tx_class == TX_CLASS_HORIZ {
        if plane == 0 { col < 2 } else { col < 1 }
    } else if plane == 0 {
        row < 2
    } else {
        row < 1
    }
}

/// `get_tx_set( txSz, plane )` (§5.20.8.3).
pub fn get_tx_set(tx_sz: u8, plane: u8, is_inter: bool, reduced_tx_set: u8, enable_chroma_dctonly: bool) -> Result<u8> {
    let sqr = at(&TX_SIZE_SQR, usize::from(tx_sz), "transform size")?;
    let sqr_up = at(&TX_SIZE_SQR_UP, usize::from(tx_sz), "transform size")?;
    let wide = tx_w(tx_sz)? > tx_h(tx_sz)?;
    if sqr_up > TX_32X32 {
        if sqr >= TX_32X32 {
            return Ok(TX_SET_DCTONLY);
        }
        return Ok(if wide { TX_SET_WIDE_64 } else { TX_SET_HIGH_64 });
    }
    if sqr_up == TX_32X32 && sqr != TX_32X32 {
        return Ok(if wide { TX_SET_WIDE_32 } else { TX_SET_HIGH_32 });
    }
    if !is_inter && sqr_up == TX_32X32 {
        return Ok(TX_SET_DCTONLY);
    }
    let reduced = if plane == 0 { reduced_tx_set } else { u8::from(enable_chroma_dctonly) };
    if sqr_up == TX_32X32 || reduced == 1 {
        return Ok(if is_inter { TX_SET_DCT_IDTX } else { TX_SET_INTRA_2 });
    } else if reduced == 2 {
        return Ok(TX_SET_DCT_IDTX);
    } else if reduced == 3 {
        return Ok(if is_inter { TX_SET_DCT_IDTX_IDDCT } else { TX_SET_INTRA_2 });
    }
    if is_inter {
        return Ok(if sqr == TX_16X16 { TX_SET_INTER_2 } else { TX_SET_INTER_1 });
    }
    Ok(TX_SET_INTRA_1)
}

fn is_tx_type_in_set(set: u8, tx_type: u8, is_inter: bool) -> bool {
    let row: Option<&[u8; 16]> = if is_inter { TX_TYPE_IN_SET_INTER.get(usize::from(set)) } else { TX_TYPE_IN_SET_INTRA.get(usize::from(set)) };
    row.and_then(|r| r.get(usize::from(tx_type))).copied() == Some(1)
}

/// `wide_angle_mapping( mode, w, h, pAngle )`: the mapped mode.
fn wide_angle_mode(mode: u8, w: u32, h: u32, p_angle: i32) -> u8 {
    let (w, h) = (i64::from(w), i64::from(h));
    if (h == 2 * w && p_angle < WAIP_WH_RATIO_2_THRES)
        || (h == 4 * w && p_angle < WAIP_WH_RATIO_4_THRES)
        || (h == 8 * w && p_angle < WAIP_WH_RATIO_8_THRES)
        || (h == 16 * w && p_angle < WAIP_WH_RATIO_16_THRES)
    {
        D203_PRED
    } else if (w == 2 * h && p_angle > 270 - WAIP_WH_RATIO_2_THRES)
        || (w == 4 * h && p_angle > 270 - WAIP_WH_RATIO_4_THRES)
        || (w == 8 * h && p_angle > 270 - WAIP_WH_RATIO_8_THRES)
        || (w == 16 * h && p_angle > 270 - WAIP_WH_RATIO_16_THRES)
    {
        D45_PRED
    } else {
        mode
    }
}

/// `is_cctx_allowed( )` for a block whose chroma residual size is `plane_bw` x `plane_bh`.
pub fn is_cctx_allowed(enable_cctx: bool, lossless: bool, subsampling_x: bool, subsampling_y: bool, plane_bw: u32, plane_bh: u32) -> bool {
    let is420 = subsampling_x && subsampling_y;
    enable_cctx && !lossless && (is420 || plane_bw < 32 || plane_bh < 32)
}

/// `get_scan( txSz, txClass )` for a transform of `Min( Tx_Width, 32 )` x `Min( Tx_Height, 32 )`
/// coefficients: `out[ c ]` is the raster position of scan index `c`.
pub fn get_scan(tx_sz: u8, tx_class: u8) -> Result<Vec<u16>> {
    let w = tx_w(tx_sz)?.min(32) as i32;
    let h = tx_h(tx_sz)?.min(32) as i32;
    let mut out = Vec::with_capacity((w * h) as usize);
    if tx_class == TX_CLASS_VERT {
        for y in 0..h {
            for x in 0..w {
                out.push((y * w + x) as u16);
            }
        }
    } else if tx_class == TX_CLASS_HORIZ {
        for x in 0..w {
            for y in 0..h {
                out.push((y * w + x) as u16);
            }
        }
    } else {
        let (mut x, mut y) = (0i32, 0i32);
        for _ in 0..w * h {
            out.push((y * w + x) as u16);
            x += 1;
            y -= 1;
            if y < 0 || x >= w {
                x += 1;
                let s = x.min(h - 1 - y);
                x -= s;
                y += s;
            }
        }
    }
    Ok(out)
}

// ---- state and parameters ----------------------------------------------------------------------

/// Sequence and frame facts the residual syntax depends on.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameTools {
    pub enable_fsc: bool,
    /// `reduced_tx_set` (0..=3).
    pub reduced_tx_set: u8,
    pub enable_chroma_dctonly: bool,
    pub enable_inter_ist: bool,
    pub enable_intra_ist: bool,
    pub allow_parity_hiding: bool,
    pub allow_tcq: bool,
    pub subsampling_x: bool,
    pub subsampling_y: bool,
}

/// Per-block facts (spec block-level variables).
#[derive(Clone, Copy, Debug, Default)]
pub struct BlockInfo {
    pub is_inter: bool,
    pub lossless: bool,
    pub frame_is_intra: bool,
    /// `fsc_mode` of the block.
    pub fsc_mode: bool,
    /// `FscModes[ ChromaMiRow ][ ChromaMiCol ]`.
    pub chroma_fsc_mode: bool,
    /// `PlaneStart`.
    pub plane_start: u8,
    pub y_mode: u8,
    pub angle_delta_y: i8,
    pub mrl_index: u8,
    pub uv_mode: u8,
    pub angle_delta_uv: i8,
    pub mi_row: u32,
    pub mi_col: u32,
    pub chroma_mi_row: u32,
    pub chroma_mi_col: u32,
    /// Result of [`is_cctx_allowed`] for this block.
    pub cctx_allowed: bool,
}

/// One `coeffs( plane, startX, startY, txSz )` call.
#[derive(Clone, Copy, Debug)]
pub struct TxbArgs<'a> {
    pub plane: u8,
    /// `startX` and `startY`: sample position inside the plane.
    pub start_x: u32,
    pub start_y: u32,
    pub tx_sz: u8,
    /// Width and height of `get_plane_residual_size( ChromaMiSize or MiSize, plane )`.
    pub plane_bw: u32,
    pub plane_bh: u32,
    /// `LumaTxSizes` (one entry per 4x4 luma unit, row-major, stride [`CoefState::mi_cols`]).
    pub luma_tx_sizes: &'a [u8],
}

/// The tile arrays the syntax reads and writes: `AboveLevelContext`, `LeftLevelContext`,
/// `AboveDcContext`, `LeftDcContext`, `TxTypes`, and the scalars `EobU` and `cctx_type`.
#[derive(Clone, Debug)]
pub struct CoefState {
    pub mi_cols: u32,
    pub mi_rows: u32,
    above_level: [Vec<u8>; 3],
    above_dc: [Vec<u8>; 3],
    left_level: [Vec<u8>; 3],
    left_dc: [Vec<u8>; 3],
    tx_types: Vec<u8>,
    /// `EobU`: the end of block of the previous (U) plane.
    pub eob_u: u32,
    /// `cctx_type`.
    pub cctx_type: u8,
}

impl CoefState {
    /// Arrays for a frame (or tile) of `mi_cols` x `mi_rows` 4x4 luma units.
    pub fn new(mi_cols: u32, mi_rows: u32) -> Self {
        let a = || vec![0u8; mi_cols as usize + 32];
        let l = || vec![0u8; mi_rows as usize + 32];
        CoefState {
            mi_cols,
            mi_rows,
            above_level: [a(), a(), a()],
            above_dc: [a(), a(), a()],
            left_level: [l(), l(), l()],
            left_dc: [l(), l(), l()],
            tx_types: vec![DCT_DCT; mi_cols as usize * mi_rows as usize],
            eob_u: 0,
            cctx_type: 0,
        }
    }

    /// `TxTypes[ y4 ][ x4 ]`; [`DCT_DCT`] outside the frame.
    pub fn tx_type(&self, y4: u32, x4: u32) -> u8 {
        if x4 >= self.mi_cols || y4 >= self.mi_rows {
            return DCT_DCT;
        }
        self.tx_types.get(y4 as usize * self.mi_cols as usize + x4 as usize).copied().unwrap_or(DCT_DCT)
    }

    fn set_tx_types(&mut self, x4: u32, y4: u32, w4: u32, h4: u32, t: u8) {
        for j in 0..h4 {
            for i in 0..w4 {
                let (x, y) = (x4.saturating_add(i), y4.saturating_add(j));
                if x < self.mi_cols
                    && y < self.mi_rows
                    && let Some(s) = self.tx_types.get_mut(y as usize * self.mi_cols as usize + x as usize)
                {
                    *s = t;
                }
            }
        }
    }

    fn ctx(v: &[Vec<u8>; 3], plane: u8, i: u32) -> u8 {
        v.get(usize::from(plane)).and_then(|p| p.get(i as usize)).copied().unwrap_or(0)
    }

    fn put(v: &mut [Vec<u8>; 3], plane: u8, i: u32, value: u8) {
        if let Some(s) = v.get_mut(usize::from(plane)).and_then(|p| p.get_mut(i as usize)) {
            *s = value;
        }
    }
}

/// What one `coeffs` call produced.
#[derive(Clone, Debug)]
pub struct CoeffOut {
    /// The return value `eob` (0 when `all_zero`).
    pub eob: u32,
    pub all_zero: bool,
    /// `Quant[ pos ]`, `pos` in raster order of the adjusted (at most 32x32) size; the first
    /// `segEob` entries are valid, the rest are zero.
    pub quant: Vec<i32>,
    /// `PlaneTxType` (valid when not `all_zero`).
    pub plane_tx_type: u8,
    pub tx_class: u8,
    /// `sec_tx_type` and `most_probable_stx_set` (luma, from `transform_type`).
    pub sec_tx_type: u8,
    pub most_probable_stx_set: u8,
}

impl CoeffOut {
    pub fn new() -> Self {
        CoeffOut {
            eob: 0,
            all_zero: true,
            quant: vec![0; MAX_SEG_EOB],
            plane_tx_type: DCT_DCT,
            tx_class: TX_CLASS_2D,
            sec_tx_type: 0,
            most_probable_stx_set: 0,
        }
    }
}

impl Default for CoeffOut {
    fn default() -> Self {
        Self::new()
    }
}

// ---- compute_tx_type ----------------------------------------------------------------------------

fn compute_tx_type(f: &FrameTools, b: &BlockInfo, st: &CoefState, a: &TxbArgs<'_>, tx_sz: u8, block_x: u32, block_y: u32) -> Result<u8> {
    let plane = a.plane;
    if b.lossless && plane == 0 && b.fsc_mode {
        return Ok(IDTX);
    }
    if b.lossless {
        if !b.is_inter {
            let fsc = if b.plane_start == 0 { b.fsc_mode } else { b.chroma_fsc_mode };
            return Ok(if fsc { IDTX } else { DCT_DCT });
        }
        if tx_sz != TX_4X4 {
            return Ok(IDTX);
        }
        if plane > 0 {
            let x4 = b.mi_col.max(block_x << u32::from(f.subsampling_x));
            let y4 = b.mi_row.max(block_y << u32::from(f.subsampling_y));
            let luma = a.luma_tx_sizes.get(y4 as usize * st.mi_cols as usize + x4 as usize).copied().unwrap_or(TX_4X4);
            if luma != TX_4X4 {
                return Ok(IDTX);
            }
            if !b.frame_is_intra && b.mi_row == b.chroma_mi_row && b.mi_col == b.chroma_mi_col {
                return Ok(st.tx_type(y4, x4));
            }
            return Ok(st.tx_type(b.mi_row, b.mi_col));
        }
    }
    let set = get_tx_set(tx_sz, plane, b.is_inter, f.reduced_tx_set, f.enable_chroma_dctonly)?;
    if plane == 0 {
        return Ok(st.tx_type(block_y, block_x));
    }
    if f.enable_chroma_dctonly {
        return Ok(DCT_DCT);
    }
    if b.is_inter {
        let x4 = b.mi_col.max(block_x << u32::from(f.subsampling_x));
        let y4 = b.mi_row.max(block_y << u32::from(f.subsampling_y));
        let t = st.tx_type(y4, x4);
        return Ok(if is_tx_type_in_set(set, t, true) { t } else { DCT_DCT });
    }
    let uv = b.uv_mode;
    let t = if is_directional_mode(uv) {
        let p_angle = at(&MODE_TO_ANGLE, usize::from(uv), "uv mode")? + i32::from(b.angle_delta_uv) * ANGLE_STEP;
        let mode = wide_angle_mode(uv, tx_w(tx_sz)?, tx_h(tx_sz)?, p_angle);
        at(&MODE_TO_TXFM, usize::from(mode), "uv mode")?
    } else {
        at(&MODE_TO_TXFM, usize::from(uv), "uv mode")?
    };
    Ok(if is_tx_type_in_set(set, t, false) { t } else { DCT_DCT })
}

// ---- transform_type -----------------------------------------------------------------------------

struct TxTypeRead {
    sec_tx_type: u8,
    most_probable_stx_set: u8,
}

/// `transform_type( x4, y4, txSz, eob )` (§5.20.8.2): reads the luma transform type and the
/// secondary transform syntax elements and stores the type in `TxTypes`.
#[allow(clippy::too_many_arguments)]
fn transform_type(
    sym: &mut SymbolDecoder<'_>,
    cdfs: &mut CdfSet,
    st: &mut CoefState,
    f: &FrameTools,
    b: &BlockInfo,
    x4: u32,
    y4: u32,
    tx_sz: u8,
    eob: u32,
) -> Result<TxTypeRead> {
    let set = get_tx_set(tx_sz, 0, b.is_inter, f.reduced_tx_set, f.enable_chroma_dctonly)?;
    let sqr = usize::from(at(&TX_SIZE_SQR, usize::from(tx_sz), "transform size")?);
    let (w, h) = (tx_w(tx_sz)?, tx_h(tx_sz)?);
    let inter = usize::from(b.is_inter);
    let tx_type: u8;
    if b.fsc_mode {
        tx_type = IDTX;
    } else if !b.is_inter && eob == 1 {
        tx_type = DCT_DCT;
    } else if b.lossless && b.is_inter {
        if tx_sz == TX_4X4 {
            let s = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_LOSSLESS_INTER_TX_TYPE_CDF, &[])?)?;
            tx_type = if s != 0 { IDTX } else { DCT_DCT };
        } else {
            tx_type = IDTX;
        }
    } else if set > 0 && !b.lossless && !(f.reduced_tx_set == 2 && !b.is_inter) {
        let long_set = matches!(set, TX_SET_WIDE_64 | TX_SET_HIGH_64 | TX_SET_WIDE_32 | TX_SET_HIGH_32);
        let wide = matches!(set, TX_SET_WIDE_64 | TX_SET_WIDE_32);
        let is_long_side_dct =
            if set == TX_SET_WIDE_32 || set == TX_SET_HIGH_32 { sym.read_symbol(cdfs.cdf_mut(&DEFAULT_IS_LONG_SIDE_DCT_CDF, &[inter])?)? as usize } else { 1 };
        let long_row = |s: u32| -> Result<u8> {
            let row = at(&TX_TYPE_INV_LONG, is_long_side_dct, "long side")?;
            let row = at(&row, usize::from(!wide), "long side")?;
            at(&row, s as usize, "transform type symbol")
        };
        if b.is_inter {
            // ctx of inter_tx_type and of inter_tx_type_offset.
            let bwl = log2(w).min(5);
            let eob_m1 = eob.saturating_sub(1);
            let eoby = eob_m1 >> bwl;
            let eobx = eob_m1 - (eoby << bwl);
            let diag = eobx + eoby;
            let ctx_of = |lim: u32| -> usize {
                if diag < 2 {
                    1
                } else if diag + 4 > lim {
                    2
                } else {
                    0
                }
            };
            let ctx = ctx_of(w.min(32) + h.min(32));
            let ctx_off = ctx_of(w + h);
            if long_set {
                let s = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_LONG_CDF, &[ctx, sqr])?)?;
                tx_type = long_row(s)?;
            } else if set == TX_SET_INTER_1 {
                let t = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_SET1_CDF, &[ctx, sqr])?)?;
                let off = if t == 0 {
                    sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_INDEX_SET1_CDF, &[ctx_off])?)?
                } else {
                    sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_OFFSET_SET1_CDF, &[ctx_off])?)?
                };
                tx_type = at(&TX_TYPE_INTER_INV_SET1, (t * 8 + off) as usize, "transform type symbol")?;
            } else if set == TX_SET_INTER_2 {
                let t = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_SET2_CDF, &[ctx])?)?;
                let off = if t == 0 {
                    sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_INDEX_SET2_CDF, &[ctx_off])?)?
                } else {
                    sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_OFFSET_SET2_CDF, &[ctx_off])?)?
                };
                tx_type = at(&TX_TYPE_INTER_INV_SET2, (t * 8 + off) as usize, "transform type symbol")?;
            } else if set == TX_SET_DCT_IDTX {
                let t = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_SET3_CDF, &[ctx, sqr])?)?;
                tx_type = at(&TX_TYPE_INTER_INV_SET3, t as usize, "transform type symbol")?;
            } else {
                let t = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTER_TX_TYPE_SET4_CDF, &[ctx, sqr])?)?;
                tx_type = at(&TX_TYPE_INTER_INV_SET4, t as usize, "transform type symbol")?;
            }
        } else if long_set {
            let s = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTRA_TX_TYPE_LONG_CDF, &[sqr])?)?;
            tx_type = long_row(s)?;
        } else {
            let s = if set == TX_SET_INTRA_1 {
                sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTRA_TX_TYPE_SET1_CDF, &[sqr])?)?
            } else {
                sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTRA_TX_TYPE_SET2_CDF, &[sqr])?)?
            };
            let size_info = usize::from(at(&SIZE_CLASS, usize::from(tx_sz), "transform size")?);
            let mut intra_dir = b.y_mode;
            if is_directional_mode(intra_dir) {
                let p_angle = at(&MODE_TO_ANGLE, usize::from(intra_dir), "y mode")?
                    + i32::from(b.angle_delta_y) * ANGLE_STEP
                    + at(&MRL_INDEX_TO_DELTA, usize::from(b.mrl_index), "mrl index")?;
                intra_dir = wide_angle_mode(intra_dir, w, h, p_angle);
            }
            let row = at(&MD_IDX_TO_TYPE, size_info, "size class")?;
            let row = at(&row, usize::from(intra_dir), "y mode")?;
            tx_type = at(&row, s as usize, "transform type symbol")?;
        }
    } else {
        tx_type = DCT_DCT;
    }

    let large = w >= 8 && h >= 8;
    let eob_lim = if !large {
        IST_4X4_HEIGHT
    } else if tx_sz == TX_8X8 || tx_type == ADST_ADST {
        IST_8X8_HEIGHT_RED
    } else {
        IST_8X8_HEIGHT
    };
    let ist = if b.is_inter { f.enable_inter_ist && eob > 3 && tx_type == DCT_DCT && w >= 16 && h >= 16 } else { f.enable_intra_ist && eob != 1 };
    let (mut sec_tx_type, mut mpm) = (0u8, 0u8);
    if ist && !b.lossless && (tx_type == ADST_ADST || tx_type == DCT_DCT) && b.y_mode != PAETH_PRED && eob <= eob_lim {
        sec_tx_type = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_SEC_TX_TYPE_CDF, &[inter, sqr])?)? as u8;
        if sec_tx_type != 0 && !b.is_inter {
            let s = if tx_type == ADST_ADST && w >= 8 && h >= 8 {
                sym.read_symbol(cdfs.cdf_mut(&DEFAULT_MOST_PROBABLE_STX_SET_ADST_CDF, &[])?)?
            } else {
                sym.read_symbol(cdfs.cdf_mut(&DEFAULT_MOST_PROBABLE_STX_SET_CDF, &[])?)?
            };
            mpm = s as u8;
        }
    }
    st.set_tx_types(x4, y4, w >> 2, h >> 2, tx_type);
    Ok(TxTypeRead { sec_tx_type, most_probable_stx_set: mpm })
}

// ---- read_quant ---------------------------------------------------------------------------------

/// `read_quant( level, pos, isHidden, maxLevel, hrLevelAvg, allowTcq )`: the quantised value
/// and the new `hrLevelAvg`.
fn read_quant(sym: &mut SymbolDecoder<'_>, level: u32, pos: usize, is_hidden: bool, max_level: u32, hr_level_avg: u32, allow_tcq: bool) -> Result<(u32, u32)> {
    let mut quant = level;
    let tcq = u32::from(allow_tcq);
    if quant + tcq >= max_level {
        let lvl_shift = u32::from(pos == 0 && is_hidden);
        let pred_level = hr_level_avg >> lvl_shift;
        let msb = if pred_level == 0 { 0 } else { 31 - pred_level.leading_zeros() };
        let m = msb.clamp(1, 6);
        let k = m + 1;
        let c_max = (m + 4).min(6);
        let mut q = 0;
        while q < c_max {
            if sym.read_literal(1) != 0 {
                break;
            }
            q += 1;
        }
        let (length, x_base);
        if q == c_max {
            let mut len = 0u32;
            while sym.read_literal(1) == 0 {
                len += 1;
                if len + k > MAX_GOLOMB_LENGTH {
                    return Err(Error::Invalid("coefficient Golomb length"));
                }
            }
            length = len + k;
            x_base = (q << m) + (1u32 << length) - (1u32 << k);
        } else {
            length = m;
            x_base = q << m;
        }
        let x = x_base + sym.read_literal(length);
        let new_avg = ((x << lvl_shift) + hr_level_avg) >> 1;
        quant += x << tcq;
        return Ok((quant, new_avg));
    }
    Ok((quant, hr_level_avg))
}

// ---- coeffs --------------------------------------------------------------------------------------

fn tx_sz_ctx(tx_sz: u8) -> Result<usize> {
    let s = u32::from(at(&TX_SIZE_SQR, usize::from(tx_sz), "transform size")?);
    let u = u32::from(at(&TX_SIZE_SQR_UP, usize::from(tx_sz), "transform size")?);
    Ok(((s + u + 1) >> 1) as usize)
}

/// `coeffs( plane, startX, startY, txSz )` (§5.20.7.27): reads the coefficients of one transform
/// block into `out` and updates the level and DC contexts of `st`.
pub fn coeffs(
    sym: &mut SymbolDecoder<'_>,
    cdfs: &mut CdfSet,
    st: &mut CoefState,
    f: &FrameTools,
    b: &BlockInfo,
    a: &TxbArgs<'_>,
    out: &mut CoeffOut,
) -> Result<()> {
    let plane = a.plane;
    if plane > 2 {
        return Err(Error::Invalid("plane"));
    }
    let tx_sz = a.tx_sz;
    let x4 = a.start_x >> 2;
    let y4 = a.start_y >> 2;
    let (tw, th) = (tx_w(tx_sz)?, tx_h(tx_sz)?);
    let (w4, h4) = (tw >> 2, th >> 2);
    let tx_sz_ctx = tx_sz_ctx(tx_sz)?;
    let ptype = usize::from(plane > 0);
    let seg_eob = (tw.min(32) * th.min(32)) as usize;
    let adj = at(&ADJUSTED_TX_SIZE, usize::from(tx_sz), "transform size")?;
    let (aw, ah) = (tx_w(adj)? as usize, tx_h(adj)? as usize);
    let bwl = log2(aw as u32);

    out.quant.resize(MAX_SEG_EOB, 0);
    out.quant.iter_mut().for_each(|q| *q = 0);
    out.eob = 0;
    out.sec_tx_type = 0;
    out.most_probable_stx_set = 0;
    out.plane_tx_type = DCT_DCT;
    out.tx_class = TX_CLASS_2D;
    let mut quant_sign = [0i8; MAX_SEG_EOB];
    let mut level_arr = [0u8; MAX_SEG_EOB];
    let mut eob = 0u32;
    let mut cul_level = 0u32;
    let mut dc_category = 0u8;

    // ---- all_zero (ctx of §8.3.2)
    let max_x4 = if plane > 0 { st.mi_cols >> u32::from(f.subsampling_x) } else { st.mi_cols };
    let max_y4 = if plane > 0 { st.mi_rows >> u32::from(f.subsampling_y) } else { st.mi_rows };
    let all_zero = {
        let ctx = if plane == 0 {
            let (mut top, mut left) = (0u8, 0u8);
            for k in 0..w4 {
                if x4 + k < max_x4 {
                    top |= CoefState::ctx(&st.above_level, plane, x4 + k);
                }
            }
            for k in 0..h4 {
                if y4 + k < max_y4 {
                    left |= CoefState::ctx(&st.left_level, plane, y4 + k);
                }
            }
            let (top, left) = (usize::from(top.min(4)), usize::from(left.min(4)));
            if b.fsc_mode && f.enable_fsc {
                TXB_SKIP_CONTEXTS - 1
            } else if a.plane_bw == tw && a.plane_bh == th {
                0
            } else {
                (top + left + 3) >> 1
            }
        } else {
            let (mut above, mut left) = (0u8, 0u8);
            for i in 0..w4 {
                if x4 + i < max_x4 {
                    above |= CoefState::ctx(&st.above_level, plane, x4 + i) | CoefState::ctx(&st.above_dc, plane, x4 + i);
                }
            }
            for i in 0..h4 {
                if y4 + i < max_y4 {
                    left |= CoefState::ctx(&st.left_level, plane, y4 + i) | CoefState::ctx(&st.left_dc, plane, y4 + i);
                }
            }
            let mut c = usize::from(above != 0) + usize::from(left != 0);
            if plane == 2 {
                if a.plane_bw * a.plane_bh > tw * th {
                    c += 3;
                }
                if st.eob_u != 0 {
                    c += 6;
                }
            } else {
                c += 6;
            }
            c
        };
        let s = if plane == 2 {
            sym.read_symbol(cdfs.cdf_mut(&DEFAULT_V_TXB_SKIP_CDF, &[ctx])?)?
        } else {
            sym.read_symbol(cdfs.cdf_mut(&DEFAULT_TXB_SKIP_CDF, &[usize::from(b.is_inter || b.fsc_mode), tx_sz_ctx, ctx])?)?
        };
        s != 0
    };
    out.all_zero = all_zero;

    if all_zero {
        if plane == 1 {
            st.eob_u = 0;
            st.cctx_type = 0;
        }
        if plane == 0 {
            st.set_tx_types(x4, y4, w4, h4, DCT_DCT);
        }
    } else {
        // ---- eob
        let eob_multisize = log2(tw).min(5) + log2(th).min(5) - 4;
        let eob_ctx = if plane > 0 { 2 } else { usize::from(b.is_inter) };
        let eob_pt: u32 = match eob_multisize {
            0 => sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_PT_16_CDF, &[eob_ctx])?)? + 1,
            1 => sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_PT_32_CDF, &[eob_ctx])?)? + 1,
            2 => sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_PT_64_CDF, &[eob_ctx])?)? + 1,
            3 => sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_PT_128_CDF, &[eob_ctx])?)? + 1,
            4 => {
                let s = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_PT_256_CDF, &[eob_ctx])?)?;
                if s == 7 { 8 + sym.read_literal(1) } else { s + 1 }
            }
            5 => {
                let s = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_PT_512_CDF, &[eob_ctx])?)?;
                if s == 7 { 8 + sym.read_literal(2) } else { s + 1 }
            }
            _ => {
                let s = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_PT_1024_CDF, &[eob_ctx])?)?;
                if s == 7 { 8 + sym.read_literal(2) } else { s + 1 }
            }
        };
        eob = if eob_pt < 2 { eob_pt } else { (1 << (eob_pt - 2)) + 1 };
        if eob_pt >= 3 {
            if sym.read_symbol(cdfs.cdf_mut(&DEFAULT_EOB_EXTRA_CDF, &[])?)? != 0 {
                eob += 1 << (eob_pt - 3);
            }
            for i in (0..=(eob_pt - 4) as i32).rev() {
                if sym.read_literal(1) != 0 {
                    eob += 1 << i;
                }
            }
        }
        if eob as usize > seg_eob {
            return Err(Error::Invalid("end of block"));
        }

        // ---- transform type / cctx
        if plane == 0 {
            let r = transform_type(sym, cdfs, st, f, b, x4, y4, tx_sz, eob)?;
            out.sec_tx_type = r.sec_tx_type;
            out.most_probable_stx_set = r.most_probable_stx_set;
        } else if plane == 1 {
            if (b.is_inter || eob != 1) && b.cctx_allowed {
                st.cctx_type = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_CCTX_TYPE_CDF, &[])?)? as u8;
            } else {
                st.cctx_type = 0;
            }
        }
        let plane_tx_type = compute_tx_type(f, b, st, a, tx_sz, x4, y4)?;
        let tx_class = get_tx_class(plane_tx_type);
        out.plane_tx_type = plane_tx_type;
        out.tx_class = tx_class;
        let scan = get_scan(tx_sz, tx_class)?;
        let use_fsc = f.enable_fsc && plane_tx_type == IDTX && plane == 0 && (b.fsc_mode || b.is_inter);
        if plane == 1 {
            st.eob_u = eob;
        }
        let parity_hiding = f.allow_parity_hiding && !b.lossless && plane == 0 && plane_tx_type != IDTX;
        let (mut num_nz, mut sum_abs1, mut is_hidden) = (0u32, 0u32, false);
        let use_tcq = f.allow_tcq && plane == 0 && !b.lossless && tx_class == TX_CLASS_2D && !use_fsc;
        let mut tcq_state = 0usize;
        let mut hr_level_avg = 0u32;
        let rc = |pos: usize| (pos >> bwl, pos & (aw - 1));

        if use_fsc {
            let bob = seg_eob - eob as usize;
            eob = seg_eob as u32;
            for c in bob..eob as usize {
                let pos = usize::from(at(&scan, c, "scan")?);
                let (row, col) = rc(pos);
                let mut level;
                if c == bob {
                    let ctx = if bob <= seg_eob >> 3 {
                        0
                    } else if bob <= seg_eob >> 2 {
                        1
                    } else {
                        2
                    };
                    level = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_BOB_CDF, &[tx_sz_ctx.min(usize::from(TX_16X16)), ctx])?)? + 1;
                } else {
                    let mut mag = 0u32;
                    if col > 0 {
                        mag += u32::from(level_arr[row * aw + col - 1]).min(3);
                    }
                    if row > 0 {
                        mag += u32::from(level_arr[(row - 1) * aw + col]).min(3);
                    }
                    level = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_IDTX_CDF, &[tx_sz_ctx.min(usize::from(TX_16X16)), mag as usize])?)?;
                }
                if level > NUM_BASE_LEVELS {
                    let mut mag = 0u32;
                    if col > 0 {
                        mag += u32::from(level_arr[row * aw + col - 1]).min(MAX_BASE_BR_RANGE - 1);
                    }
                    if row > 0 {
                        mag += u32::from(level_arr[(row - 1) * aw + col]).min(MAX_BASE_BR_RANGE - 1);
                    }
                    let mag = mag.min(6);
                    level += sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BR_IDTX_CDF, &[tx_sz_ctx.min(usize::from(TX_16X16)), mag as usize])?)?;
                }
                *level_arr.get_mut(row * aw + col).ok_or(Error::Invalid("coefficient position"))? = level as u8;
            }
            for c in 0..eob as usize {
                let pos = usize::from(at(&scan, c, "scan")?);
                let (row, col) = rc(pos);
                let level = u32::from(at(&level_arr, row * aw + col, "coefficient position")?);
                let mut sign = false;
                if level != 0 {
                    let mut signc = 0i32;
                    if col > 0 {
                        signc += i32::from(quant_sign[row * aw + col - 1]);
                    }
                    if row > 0 {
                        signc += i32::from(quant_sign[(row - 1) * aw + col]);
                    }
                    if col > 0 && row > 0 {
                        signc += i32::from(quant_sign[(row - 1) * aw + col - 1]);
                    }
                    let mut ctx = if signc > 2 {
                        5
                    } else if signc < -2 {
                        6
                    } else if signc > 0 {
                        1
                    } else if signc < 0 {
                        2
                    } else {
                        0
                    };
                    if level > COEFF_BASE_RANGE && ctx != 0 {
                        ctx += 2;
                    }
                    sign = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_IDTX_SIGN_CDF, &[tx_sz_ctx.min(usize::from(TX_16X16)), ctx])?)? != 0;
                }
                let (quant, avg) = read_quant(sym, level, pos, false, MAX_LEVEL, hr_level_avg, false)?;
                hr_level_avg = avg;
                if pos == 0 && quant > 0 {
                    dc_category = if sign { 1 } else { 2 };
                }
                cul_level = (cul_level + quant).min(4);
                let q = quant as i32;
                *out.quant.get_mut(pos).ok_or(Error::Invalid("coefficient position"))? = if sign { -q } else { q };
                if level != 0 {
                    *quant_sign.get_mut(pos).ok_or(Error::Invalid("coefficient position"))? = if sign { -1 } else { 1 };
                }
            }
        } else {
            for c in (0..eob as usize).rev() {
                let pos = usize::from(at(&scan, c, "scan")?);
                let (row, col) = rc(pos);
                let (row32, col32) = (row as u32, col as u32);
                let is_lf = get_lf_limits(row32, col32, tx_class, plane);
                let hidden_c0 = is_hidden && c == 0;
                let mut level;
                if c == eob as usize - 1 {
                    let ctx = if c == 0 {
                        SIG_COEF_CONTEXTS_EOB - 4
                    } else if c <= (ah << bwl) / 8 {
                        SIG_COEF_CONTEXTS_EOB - 3
                    } else if c <= (ah << bwl) / 4 {
                        SIG_COEF_CONTEXTS_EOB - 2
                    } else {
                        SIG_COEF_CONTEXTS_EOB - 1
                    };
                    let s = if plane != 0 && is_lf {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_LF_EOB_UV_CDF, &[ctx])?)?
                    } else if plane != 0 {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_EOB_UV_CDF, &[ctx])?)?
                    } else if is_lf {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_LF_EOB_CDF, &[tx_sz_ctx, ctx])?)?
                    } else {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_EOB_CDF, &[tx_sz_ctx, ctx])?)?
                    };
                    level = s + 1;
                } else {
                    // coeff_base context (§8.3.2).
                    let mut mag = 0u32;
                    let num = if plane > 0 { if tx_class == TX_CLASS_2D { 3 } else { 2 } } else { SIG_REF_DIFF_OFFSET_NUM };
                    let offs = at(&SIG_REF_DIFF_OFFSET, usize::from(tx_class), "transform class")?;
                    for (idx, o) in offs.iter().take(num).enumerate() {
                        let (rr, cc) = (row + usize::from(o[0]), col + usize::from(o[1]));
                        let mag_limit = if is_lf && (tx_class == TX_CLASS_2D || idx < 2) && !hidden_c0 { 5 } else { 3 };
                        if rr < ah && cc < aw {
                            mag += u32::from(level_arr[rr * aw + cc]).min(mag_limit);
                        }
                    }
                    let ctx = ((mag + 1) >> 1) as usize;
                    let tcq_bit = (tcq_state >> 1) & 1;
                    let s = if hidden_c0 {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_PH_CDF, &[ctx.min(4)])?)?
                    } else if plane != 0 {
                        let ctx2 = ctx.min(3);
                        let uv_ctx = if tx_class != TX_CLASS_2D {
                            ctx2 + LF_SIG_COEF_CONTEXTS_2D_UV
                        } else if plane == 1 {
                            ctx2
                        } else {
                            ctx2 + 4
                        };
                        if is_lf {
                            sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_LF_UV_CDF, &[uv_ctx])?)?
                        } else {
                            sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_UV_CDF, &[uv_ctx])?)?
                        }
                    } else if is_lf {
                        let lf_ctx = if tx_class == TX_CLASS_2D {
                            if c == 0 {
                                ctx.min(8)
                            } else if row + col < 2 {
                                ctx.min(6) + 9
                            } else {
                                ctx.min(4) + 16
                            }
                        } else {
                            let i = if tx_class == TX_CLASS_HORIZ { col } else { row };
                            if i == 0 { LF_SIG_COEF_CONTEXTS_2D + ctx.min(6) } else { LF_SIG_COEF_CONTEXTS_2D + 7 + ctx.min(4) }
                        };
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_LF_CDF, &[tx_sz_ctx, lf_ctx, tcq_bit])?)?
                    } else {
                        let ctx2 = ctx.min(4);
                        let hf_ctx = if tx_class == TX_CLASS_2D {
                            if row + col < 6 {
                                ctx2
                            } else if row + col < 8 {
                                ctx2 + 5
                            } else {
                                ctx2 + 10
                            }
                        } else {
                            ctx2 + 15
                        };
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BASE_CDF, &[tx_sz_ctx, hf_ctx, tcq_bit])?)?
                    };
                    level = s;
                }
                let base_levels = if is_lf { LF_NUM_BASE_LEVELS } else { NUM_BASE_LEVELS };
                if level > base_levels && !(is_lf && plane > 0) {
                    // coeff_br context (§8.3.2).
                    let mut mag = 0u32;
                    let num = if tx_class != TX_CLASS_2D && plane > 0 { 2 } else { 3 };
                    let offs = at(&MAG_REF_OFFSET, usize::from(tx_class), "transform class")?;
                    for o in offs.iter().take(num) {
                        let (rr, cc) = (row + usize::from(o[0]), col + usize::from(o[1]));
                        if rr < ah && cc < aw {
                            mag += u32::from(level_arr[rr * aw + cc]).min(MAX_BASE_BR_RANGE - 1);
                        }
                    }
                    let mag = ((mag + 1) >> 1).min(6) as usize;
                    let ctx = if plane > 0 {
                        mag.min(3)
                    } else if pos == 0 {
                        if tx_class != 0 { mag + 7 } else { mag }
                    } else if is_lf {
                        mag + 7
                    } else {
                        mag
                    };
                    let s = if plane != 0 {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BR_UV_CDF, &[ctx])?)?
                    } else if is_lf {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BR_LF_CDF, &[ctx])?)?
                    } else {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_COEFF_BR_CDF, &[ctx])?)?
                    };
                    level += s;
                }
                if use_tcq {
                    tcq_state = usize::from(TCQ_NEXT_STATE[tcq_state][(level & 1) as usize]);
                }
                if parity_hiding && c > 0 {
                    sum_abs1 ^= level.min(MAX_LEVEL) & 1;
                    if level != 0 {
                        num_nz += 1;
                        is_hidden = num_nz >= PHTHRESH;
                    }
                }
                *level_arr.get_mut(row * aw + col).ok_or(Error::Invalid("coefficient position"))? = level as u8;
            }

            tcq_state = 0;
            for c in (0..eob as usize).rev() {
                let pos = usize::from(at(&scan, c, "scan")?);
                let (row, col) = rc(pos);
                let (row32, col32) = (row as u32, col as u32);
                let level = u32::from(level_arr[row * aw + col]);
                let mut sign = false;
                if level != 0 || (is_hidden && c == 0 && sum_abs1 > 0) {
                    let dc_ctx = |st: &CoefState| -> usize {
                        let mut dc_sign = 0i32;
                        for k in 0..w4 {
                            if x4 + k < max_x4 {
                                match CoefState::ctx(&st.above_dc, plane, x4 + k) {
                                    1 => dc_sign -= 1,
                                    2 => dc_sign += 1,
                                    _ => {}
                                }
                            }
                        }
                        for k in 0..h4 {
                            if y4 + k < max_y4 {
                                match CoefState::ctx(&st.left_dc, plane, y4 + k) {
                                    1 => dc_sign -= 1,
                                    2 => dc_sign += 1,
                                    _ => {}
                                }
                            }
                        }
                        if dc_sign < 0 {
                            1
                        } else if dc_sign > 0 {
                            2
                        } else {
                            0
                        }
                    };
                    let hid = usize::from(is_hidden);
                    sign = if row == 0 && col == 0 && plane == 0 {
                        let ctx = dc_ctx(st);
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_DC_SIGN_CDF, &[ptype, hid, ctx])?)? != 0
                    } else if (tx_class == TX_CLASS_HORIZ && col == 0 && plane == 0) || (tx_class == TX_CLASS_VERT && row == 0 && plane == 0) {
                        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_DC_SIGN_CDF, &[ptype, hid, 0])?)? != 0
                    } else {
                        sym.read_literal(1) != 0
                    };
                }
                let mut max_level = if get_lf_limits(row32, col32, tx_class, plane) {
                    if plane == 0 { LF_NUM_BASE_LEVELS + COEFF_BASE_RANGE + 1 } else { LF_NUM_BASE_LEVELS + 1 }
                } else {
                    MAX_LEVEL
                };
                if is_hidden && c == 0 {
                    max_level = NUM_BASE_LEVELS + 1;
                }
                let (mut quant, avg) = read_quant(sym, level, pos, is_hidden, max_level, hr_level_avg, use_tcq)?;
                hr_level_avg = avg;
                if c == 0 && is_hidden {
                    quant = 2 * quant + sum_abs1;
                }
                if pos == 0 && quant > 0 {
                    dc_category = if sign { 1 } else { 2 };
                }
                cul_level = (cul_level + quant).min(4);
                let mut q = quant as i32;
                if !b.lossless && use_tcq {
                    let q0 = ((tcq_state >> 1) & 1) as i32;
                    tcq_state = usize::from(TCQ_NEXT_STATE[tcq_state][(quant & 1) as usize]);
                    if q > 0 {
                        q = q * 2 - q0;
                    }
                }
                *out.quant.get_mut(pos).ok_or(Error::Invalid("coefficient position"))? = if sign { -q } else { q };
            }
        }
    }

    for i in 0..w4 {
        CoefState::put(&mut st.above_level, plane, x4 + i, cul_level as u8);
        CoefState::put(&mut st.above_dc, plane, x4 + i, dc_category);
    }
    for i in 0..h4 {
        CoefState::put(&mut st.left_level, plane, y4 + i, cul_level as u8);
        CoefState::put(&mut st.left_dc, plane, y4 + i, dc_category);
    }
    out.eob = eob;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(seed: u32) -> Vec<u8> {
        let mut x = seed.wrapping_mul(2_654_435_761).wrapping_add(12345);
        (0..4096)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect()
    }

    #[test]
    fn scans_are_permutations() {
        for tx in 0..25u8 {
            for class in [TX_CLASS_2D, TX_CLASS_HORIZ, TX_CLASS_VERT] {
                let s = get_scan(tx, class).unwrap();
                let n = (tx_w(tx).unwrap().min(32) * tx_h(tx).unwrap().min(32)) as usize;
                assert_eq!(s.len(), n);
                let mut seen = vec![false; n];
                for &p in &s {
                    assert!(!seen[usize::from(p)], "tx {tx} class {class}");
                    seen[usize::from(p)] = true;
                }
            }
        }
    }

    #[test]
    fn scan_orders_of_a_4x4_block() {
        assert_eq!(&get_scan(0, TX_CLASS_2D).unwrap()[..6], &[0, 4, 1, 8, 5, 2]);
        assert_eq!(get_scan(0, TX_CLASS_VERT).unwrap(), (0..16).collect::<Vec<u16>>());
        assert_eq!(&get_scan(0, TX_CLASS_HORIZ).unwrap()[..5], &[0, 4, 8, 12, 1]);
        // A 64x16 transform scans its 32x16 coded area.
        assert_eq!(get_scan(18, TX_CLASS_2D).unwrap().len(), 32 * 16);
    }

    #[test]
    fn adjusted_size_is_the_coded_area() {
        for tx in 0..25usize {
            let adj = usize::from(ADJUSTED_TX_SIZE[tx]);
            assert_eq!(TX_WIDTH[adj], TX_WIDTH[tx].min(32), "tx {tx}");
            assert_eq!(TX_HEIGHT[adj], TX_HEIGHT[tx].min(32), "tx {tx}");
            assert_eq!(TX_WIDTH[usize::from(TX_SIZE_SQR[tx])], TX_WIDTH[tx].min(TX_HEIGHT[tx]));
            assert_eq!(TX_WIDTH[usize::from(TX_SIZE_SQR_UP[tx])], TX_WIDTH[tx].max(TX_HEIGHT[tx]));
        }
    }

    #[test]
    fn tx_sets() {
        // 64x64 and 32x64: DCT only; 16x64: long-side sets; 16x32: long-side set of 32.
        assert_eq!(get_tx_set(4, 0, false, 0, false).unwrap(), TX_SET_DCTONLY);
        assert_eq!(get_tx_set(11, 0, true, 0, false).unwrap(), TX_SET_DCTONLY);
        assert_eq!(get_tx_set(17, 0, false, 0, false).unwrap(), TX_SET_HIGH_64);
        assert_eq!(get_tx_set(18, 0, false, 0, false).unwrap(), TX_SET_WIDE_64);
        assert_eq!(get_tx_set(9, 0, true, 0, false).unwrap(), TX_SET_HIGH_32);
        assert_eq!(get_tx_set(10, 0, true, 0, false).unwrap(), TX_SET_WIDE_32);
        // Square 32x32: intra DCT only, inter DCT/IDTX.
        assert_eq!(get_tx_set(3, 0, false, 0, false).unwrap(), TX_SET_DCTONLY);
        assert_eq!(get_tx_set(3, 0, true, 0, false).unwrap(), TX_SET_DCT_IDTX);
        assert_eq!(get_tx_set(0, 0, false, 0, false).unwrap(), TX_SET_INTRA_1);
        assert_eq!(get_tx_set(0, 0, false, 1, false).unwrap(), TX_SET_INTRA_2);
        assert_eq!(get_tx_set(0, 0, true, 0, false).unwrap(), TX_SET_INTER_1);
        assert_eq!(get_tx_set(2, 0, true, 0, false).unwrap(), TX_SET_INTER_2);
        assert_eq!(get_tx_set(0, 0, true, 2, false).unwrap(), TX_SET_DCT_IDTX);
        assert_eq!(get_tx_set(0, 0, true, 3, false).unwrap(), TX_SET_DCT_IDTX_IDDCT);
        // Chroma follows enable_chroma_dctonly instead of reduced_tx_set.
        assert_eq!(get_tx_set(0, 1, false, 0, true).unwrap(), TX_SET_INTRA_2);
        assert!(get_tx_set(25, 0, false, 0, false).is_err());
    }

    #[test]
    fn classes_and_low_frequency_limits() {
        assert_eq!(get_tx_class(V_ADST), TX_CLASS_VERT);
        assert_eq!(get_tx_class(H_FLIPADST), TX_CLASS_HORIZ);
        assert_eq!(get_tx_class(IDTX), TX_CLASS_2D);
        assert!(get_lf_limits(1, 2, TX_CLASS_2D, 0));
        assert!(!get_lf_limits(2, 2, TX_CLASS_2D, 0));
        assert!(get_lf_limits(0, 0, TX_CLASS_2D, 1));
        assert!(!get_lf_limits(0, 1, TX_CLASS_2D, 1));
        assert!(get_lf_limits(9, 1, TX_CLASS_HORIZ, 0));
        assert!(get_lf_limits(1, 9, TX_CLASS_VERT, 0));
        assert!(!get_lf_limits(2, 0, TX_CLASS_VERT, 0));
    }

    #[test]
    fn every_inverse_table_entry_is_allowed_by_its_set() {
        // The symbol-to-type tables only produce types of the matching set.
        for (i, t) in TX_TYPE_INTER_INV_SET1.iter().enumerate() {
            assert!(is_tx_type_in_set(TX_SET_INTER_1, *t, true), "set1 {i}");
        }
        for (i, t) in TX_TYPE_INTER_INV_SET2.iter().enumerate() {
            assert!(is_tx_type_in_set(TX_SET_INTER_2, *t, true), "set2 {i}");
        }
        for t in TX_TYPE_INTER_INV_SET3 {
            assert!(is_tx_type_in_set(TX_SET_DCT_IDTX, t, true));
        }
        for t in TX_TYPE_INTER_INV_SET4 {
            assert!(is_tx_type_in_set(TX_SET_DCT_IDTX_IDDCT, t, true));
        }
        for class in &MD_IDX_TO_TYPE {
            for row in class {
                for &t in row {
                    assert!(t < 16);
                }
            }
        }
    }

    fn tools(i: u32) -> FrameTools {
        FrameTools {
            enable_fsc: i & 1 != 0,
            reduced_tx_set: ((i >> 1) & 3) as u8,
            enable_chroma_dctonly: i & 8 != 0,
            enable_inter_ist: i & 16 != 0,
            enable_intra_ist: i & 32 != 0,
            allow_parity_hiding: i & 64 != 0,
            allow_tcq: i & 128 != 0,
            subsampling_x: true,
            subsampling_y: true,
        }
    }

    /// Random data is a hostile stream: every tool combination, transform size and plane must
    /// finish with `Ok` or a clean error, never a panic, and keep its invariants.
    #[test]
    fn hostile_data_never_panics_and_keeps_invariants() {
        let luma_sizes = vec![0u8; 64 * 64];
        let mut out = CoeffOut::new();
        let mut ok_blocks = 0u32;
        let mut zero_blocks = 0u32;
        for seed in 0..6u32 {
            let d = data(seed);
            for tools_i in [0u32, 1, 2, 4, 6, 8, 16 | 32, 64 | 128, 255, 33, 192] {
                let f = tools(tools_i);
                for (is_inter, lossless, fsc_mode) in
                    [(false, false, false), (true, false, false), (false, false, true), (true, true, false), (false, true, false)]
                {
                    let b = BlockInfo {
                        is_inter,
                        lossless,
                        frame_is_intra: !is_inter,
                        fsc_mode,
                        plane_start: 0,
                        y_mode: (seed % 13) as u8,
                        angle_delta_y: (seed % 7) as i8 - 3,
                        uv_mode: (seed % 14) as u8,
                        cctx_allowed: seed % 2 == 0,
                        ..Default::default()
                    };
                    let mut sym = SymbolDecoder::new(&d, false).unwrap();
                    let mut cdfs = CdfSet::new(60 * seed);
                    let mut st = CoefState::new(64, 64);
                    for tx in 0..25u8 {
                        for plane in 0..3u8 {
                            let a = TxbArgs { plane, start_x: 0, start_y: 0, tx_sz: tx, plane_bw: 64, plane_bh: 64, luma_tx_sizes: &luma_sizes };
                            match coeffs(&mut sym, &mut cdfs, &mut st, &f, &b, &a, &mut out) {
                                Ok(()) => {
                                    ok_blocks += 1;
                                    let seg = (tx_w(tx).unwrap().min(32) * tx_h(tx).unwrap().min(32)) as usize;
                                    assert!(out.eob as usize <= seg);
                                    assert_eq!(out.all_zero, out.eob == 0);
                                    assert!(out.quant[seg..].iter().all(|&q| q == 0));
                                    if out.all_zero {
                                        zero_blocks += 1;
                                        assert!(out.quant.iter().all(|&q| q == 0));
                                    } else {
                                        assert!(out.plane_tx_type < 16);
                                        assert_eq!(out.tx_class, get_tx_class(out.plane_tx_type));
                                    }
                                }
                                Err(Error::Invalid(_)) => {}
                                Err(e) => panic!("unexpected error {e:?}"),
                            }
                        }
                    }
                }
            }
        }
        assert!(ok_blocks > 1000, "only {ok_blocks} blocks decoded");
        assert!(zero_blocks > 0 && zero_blocks < ok_blocks);
    }

    /// Drive `coeffs` with the transform blocks of an intra key frame block, as the block
    /// decoder does: partition first, then the luma blocks in layout order.
    #[test]
    fn follows_the_intra_key_frame_transform_partition() {
        use crate::block_tables::{BLOCK_16X16, BLOCK_32X32};
        use crate::tx_size::{BlockTxSize, TxSizeParams, read_block_tx_size};
        let luma_sizes = vec![0u8; 64 * 64];
        let mut out = CoeffOut::new();
        let mut blocks_read = 0u32;
        for seed in 0..12u32 {
            let d = data(100 + seed);
            let mut sym = SymbolDecoder::new(&d, false).unwrap();
            let mut cdfs = CdfSet::new(100);
            let mut st = CoefState::new(64, 64);
            let f = tools(0);
            for mi_size in [BLOCK_16X16, BLOCK_32X32] {
                let p = TxSizeParams {
                    mi_size,
                    mi_row: 0,
                    mi_col: 0,
                    mi_rows: 64,
                    mi_cols: 64,
                    is_inter: false,
                    fsc_mode: false,
                    skip_flag: false,
                    lossless: false,
                    tx_mode_select: true,
                    reduced_tx_part_set: false,
                };
                let Ok(r) = read_block_tx_size(&mut sym, &mut cdfs, &p) else { continue };
                let layouts: Vec<_> = match r {
                    BlockTxSize::Partitioned { layouts, .. } => layouts,
                    _ => continue,
                };
                let b = BlockInfo { frame_is_intra: true, ..Default::default() };
                for l in &layouts {
                    for t in l.blocks() {
                        let a = TxbArgs {
                            plane: 0,
                            start_x: t.col * 4,
                            start_y: t.row * 4,
                            tx_sz: t.tx_size,
                            plane_bw: u32::from(crate::block_tables::NUM_4X4_WIDE[usize::from(mi_size)]) * 4,
                            plane_bh: u32::from(crate::block_tables::NUM_4X4_HIGH[usize::from(mi_size)]) * 4,
                            luma_tx_sizes: &luma_sizes,
                        };
                        if coeffs(&mut sym, &mut cdfs, &mut st, &f, &b, &a, &mut out).is_ok() {
                            blocks_read += 1;
                            // The contexts cover exactly the transform block.
                            let x4 = t.col;
                            let lvl = CoefState::ctx(&st.above_level, 0, x4);
                            assert!(lvl <= 4);
                            assert_eq!(lvl, CoefState::ctx(&st.above_level, 0, x4 + t.w4 - 1));
                            assert!(CoefState::ctx(&st.left_dc, 0, t.row) <= 2);
                            if !out.all_zero {
                                assert_eq!(st.tx_type(t.row, t.col), out.plane_tx_type);
                            }
                        }
                    }
                }
            }
        }
        assert!(blocks_read > 0);
    }

    #[test]
    fn cctx_allowed_rule() {
        assert!(is_cctx_allowed(true, false, true, true, 64, 64));
        assert!(!is_cctx_allowed(true, false, false, false, 32, 32));
        assert!(is_cctx_allowed(true, false, false, false, 16, 32));
        assert!(!is_cctx_allowed(true, true, true, true, 8, 8));
        assert!(!is_cctx_allowed(false, false, true, true, 8, 8));
    }
}
