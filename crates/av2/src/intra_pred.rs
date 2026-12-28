//! Intra prediction sample generation (spec 7.13.2 to 7.13.5): the edge preparation, the
//! DC, smooth, Paeth, directional (with the intra edge filter, IDIF, IBP and MRLS), DIP, palette
//! and chroma-from-luma (without MHCCP) predictions as pure sample functions.
//!
//! Nothing here reads a frame buffer or the mode info arrays: the caller passes the frame as
//! a read closure `Fn(y, x) -> sample` (the `CurrFrame[ plane ]` of the spec) and every decoded
//! syntax element or neighbour flag as a parameter. A block is a row-major `Vec<u16>` of
//! `w * h` samples. The MHCCP chroma prediction (`cfl_index == CFL_MULTI`, spec 7.13.6 to 7.13.8)
//! is not part of this module.

use crate::intra_mode::{D45_PRED, D203_PRED, DC_PRED, SMOOTH_H_PRED, SMOOTH_V_PRED, is_directional_mode};
use crate::intra_tables::{DIP_WEIGHTS, DR_INTRA_DERIVATIVE};
use crate::{Error, Result};

/// `ANGLE_STEP`.
pub const ANGLE_STEP: i32 = 3;
const BLEND_WEIGHT_MAX: i32 = 32;
const DIV_LUT_BITS: u32 = 7;
const DIV_LUT_PREC_BITS: u32 = 9;
const IBP_WEIGHT_MAX: i32 = 128;
const IBP_WEIGHT_SHIFT: u32 = 7;
const IBP_WEIGHT_SIZE: usize = 16;
const IBP_WEIGHT_SIZE_LOG2: u32 = 4;
const NUM_REF_SAM_CFL: usize = 8;
const WAIP_WH_RATIO_THRES: [i32; 4] = [61, 73, 82, 86];

/// `Mode_To_Angle[ INTRA_MODES ]`.
const MODE_TO_ANGLE: [i32; 13] = [0, 90, 180, 45, 135, 113, 157, 203, 67, 0, 0, 0, 0];
/// `Mrl_Index_To_Delta[ 4 ]`.
const MRL_INDEX_TO_DELTA: [i32; 4] = [0, 1, -1, 0];

const IBP_WEIGHTS: [[i32; 16]; 5] = [
    [96, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [86, 107, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [77, 90, 102, 115, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [71, 78, 86, 92, 100, 107, 114, 121, 0, 0, 0, 0, 0, 0, 0, 0],
    [68, 72, 76, 79, 83, 87, 90, 94, 98, 102, 106, 109, 113, 117, 121, 124],
];

const INTRA_EDGE_KERNEL: [[i32; 5]; 3] = [[0, 4, 8, 4, 0], [0, 5, 6, 5, 0], [2, 4, 4, 4, 2]];

const DR_INTERP_FILTER: [[i32; 4]; 32] = [
    [0, 128, 0, 0],
    [-2, 127, 4, -1],
    [-3, 125, 8, -2],
    [-5, 123, 13, -3],
    [-6, 121, 17, -4],
    [-7, 118, 22, -5],
    [-9, 116, 27, -6],
    [-9, 112, 32, -7],
    [-10, 109, 37, -8],
    [-11, 106, 41, -8],
    [-11, 102, 46, -9],
    [-12, 98, 52, -10],
    [-12, 94, 56, -10],
    [-12, 90, 61, -11],
    [-12, 85, 66, -11],
    [-12, 81, 71, -12],
    [-12, 76, 76, -12],
    [-12, 71, 81, -12],
    [-11, 66, 85, -12],
    [-11, 61, 90, -12],
    [-10, 56, 94, -12],
    [-10, 52, 98, -12],
    [-9, 46, 102, -11],
    [-8, 41, 106, -11],
    [-8, 37, 109, -10],
    [-7, 32, 112, -9],
    [-6, 27, 116, -9],
    [-5, 22, 118, -7],
    [-4, 17, 121, -6],
    [-3, 13, 123, -5],
    [-2, 8, 125, -3],
    [-1, 4, 127, -2],
];

const CFL_FILTERS_420: [[[i32; 3]; 3]; 3] = [[[0, 0, 0], [0, 2, 2], [0, 2, 2]], [[0, 0, 0], [1, 2, 1], [1, 2, 1]], [[0, 1, 0], [1, 4, 1], [0, 1, 0]]];
const CFL_FILTERS_422: [[i32; 3]; 3] = [[0, 4, 4], [2, 4, 2], [0, 8, 0]];

/// `Div_Lut[ DIV_LUT_NUM ]`.
const DIV_LUT: [i64; 129] = [
    512, 508, 504, 500, 496, 493, 489, 485, 482, 478, 475, 471, 468, 465, 462, 458, 455, 452, 449, 446, 443, 440, 437, 434, 431, 428, 426, 423, 420, 417, 415,
    412, 410, 407, 405, 402, 400, 397, 395, 392, 390, 388, 386, 383, 381, 379, 377, 374, 372, 370, 368, 366, 364, 362, 360, 358, 356, 354, 352, 350, 349, 347,
    345, 343, 341, 340, 338, 336, 334, 333, 331, 329, 328, 326, 324, 323, 321, 320, 318, 317, 315, 314, 312, 311, 309, 308, 306, 305, 303, 302, 301, 299, 298,
    297, 295, 294, 293, 291, 290, 289, 287, 286, 285, 284, 282, 281, 280, 279, 278, 277, 275, 274, 273, 272, 271, 270, 269, 267, 266, 265, 264, 263, 262, 261,
    260, 259, 258, 257, 256,
];

// ---------------------------------------------------------------------------------------------
// Arithmetic helpers of spec section 4 and 7.13.3.22
// ---------------------------------------------------------------------------------------------

fn round2(x: i64, n: u32) -> i64 {
    if n == 0 { x } else { (x + (1i64 << (n - 1))) >> n }
}

fn round2_signed(x: i64, n: u32) -> i64 {
    if x >= 0 { round2(x, n) } else { -round2(-x, n) }
}

fn floor_log2(x: u64) -> u32 {
    63u32.saturating_sub(x.max(1).leading_zeros())
}

fn max_sample(bit_depth: u32) -> i64 {
    (1i64 << bit_depth.clamp(1, 16)) - 1
}

fn clip1(x: i64, bit_depth: u32) -> u16 {
    x.clamp(0, max_sample(bit_depth)) as u16
}

/// `resolve_divisor` (spec 7.13.3.22): `(divShift, divFactor)` for an approximate division by `d`.
pub fn resolve_divisor(d: i64) -> (u32, i64) {
    let a = d.unsigned_abs().max(1);
    let n = floor_log2(a);
    let e = a - (1u64 << n);
    let f = if n > DIV_LUT_BITS { round2(e as i64, n - DIV_LUT_BITS) } else { (e as i64) << (DIV_LUT_BITS - n) };
    let lut = DIV_LUT.get(f as usize).copied().unwrap_or(256);
    (n + DIV_LUT_PREC_BITS, if d < 0 { -lut } else { lut })
}

/// `approx_divide( num, den )`.
pub fn approx_divide(num: i64, den: i64) -> i64 {
    let (shift, scale) = resolve_divisor(den);
    round2(num * scale, shift)
}

/// `resolve_division( N, D, shift )`: approximates `(N << shift) / D`.
fn resolve_division(n: i64, d: i64, shift: u32) -> i64 {
    if n == 0 || d <= 0 {
        return 0;
    }
    let sign_n = n < 0;
    let n = n.unsigned_abs();
    let shift_n = floor_log2(n);
    let shift_d = floor_log2(d as u64);
    let e_d = d as u64 - (1u64 << shift_d);
    let f_d = if shift_d > DIV_LUT_BITS { round2(e_d as i64, shift_d - DIV_LUT_BITS) } else { (e_d as i64) << (DIV_LUT_BITS - shift_d) };
    let f_n = if shift_n > DIV_LUT_BITS { round2(n as i64, shift_n - DIV_LUT_BITS) } else { (n as i64) << (DIV_LUT_BITS - shift_n) };
    let shift_add = i64::from(shift_d) - i64::from(shift_n) - i64::from(shift);
    let top = (2i64 << shift) - 1;
    let mut ret = if shift_add <= 1 {
        let shift0 = i64::from(DIV_LUT_PREC_BITS + DIV_LUT_BITS) + shift_add;
        if (0..63).contains(&shift0) { (DIV_LUT.get(f_d as usize).copied().unwrap_or(256) * f_n) >> shift0 } else { top }
    } else {
        0
    };
    ret = ret.min(top);
    if sign_n { -ret } else { ret }
}

// ---------------------------------------------------------------------------------------------
// Edge arrays (AboveRow, LeftCol and their secondary versions)
// ---------------------------------------------------------------------------------------------

const EDGE_OFF: i32 = 8;
const EDGE_LEN: usize = 192;

/// One edge array with the negative indices the spec uses (`AboveRow[ -1 ]` and so on).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge([i32; EDGE_LEN]);

impl Default for Edge {
    fn default() -> Self {
        Edge([0; EDGE_LEN])
    }
}

impl Edge {
    /// The sample at index `i` (may be negative); out of range reads give 0.
    pub fn get(&self, i: i32) -> i32 {
        usize::try_from(i + EDGE_OFF).ok().and_then(|k| self.0.get(k)).copied().unwrap_or(0)
    }

    pub fn set(&mut self, i: i32, v: i32) {
        if let Some(slot) = usize::try_from(i + EDGE_OFF).ok().and_then(|k| self.0.get_mut(k)) {
            *slot = v;
        }
    }
}

/// `AboveRow`, `LeftCol`, `AboveSecRow` and `LeftSecCol`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    pub above: Edge,
    pub left: Edge,
    pub above_sec: Edge,
    pub left_sec: Edge,
}

/// Inputs of the edge preparation at the start of spec 7.13.2.1.
#[derive(Clone, Copy, Debug)]
pub struct EdgeParams {
    pub plane: u8,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub have_left: bool,
    pub have_above: bool,
    pub num4_above_right: i32,
    pub num4_below_left: i32,
    /// `maxX` and `maxY` of the plane (`(MiCols * MI_SIZE >> SubsamplingX) - 1` for chroma).
    pub max_x: i32,
    pub max_y: i32,
    /// `mrl_index` (ignored for chroma).
    pub mrl_index: i32,
    /// `Block_Height[ SbSize ]`.
    pub sb_height: i32,
    /// `use_dip` (ignored for chroma).
    pub use_dip: bool,
    pub bit_depth: u32,
}

/// Builds the edge arrays of one transform block from `frame( y, x )` = `CurrFrame[ plane ]`.
pub fn prepare_edges(p: &EdgeParams, frame: &dyn Fn(i32, i32) -> i32) -> Edges {
    let mut e = Edges::default();
    let (x, y, w, h) = (p.x, p.y, p.w, p.h);
    let mut num4_above_right = p.num4_above_right;
    let mut num4_below_left = p.num4_below_left;
    if p.plane > 0 && w > 32 {
        num4_above_right = 0;
    }
    if p.plane > 0 && h > 32 {
        num4_below_left = 0;
    }
    let mrl = if p.plane == 0 { p.mrl_index.clamp(0, 3) } else { 0 };
    let sb_boundary = p.sb_height > 0 && (y & (p.sb_height - 1)) == 0;
    let above_mrl = if sb_boundary { 0 } else { mrl };
    let use_dip = p.plane == 0 && p.use_dip;
    let (num_above, num_left) = if use_dip { (w + (w >> 2), h + (h >> 2)) } else { (w + h + (mrl << 1), w + h + (mrl << 1)) };
    let mid = 1i32 << (p.bit_depth.clamp(1, 16) - 1);
    for i in 0..num_left {
        if !p.have_left && p.have_above {
            e.left.set(i, frame(y - 1 - above_mrl, x));
            e.left_sec.set(i, frame(y - 1, x));
        } else if !p.have_left {
            e.left.set(i, mid + 1);
            e.left_sec.set(i, mid + 1);
        } else {
            let limit = p.max_y.min(y + h + 4 * num4_below_left - 1);
            e.left.set(i, frame(limit.min(y + i), x - 1 - mrl));
            e.left_sec.set(i, frame(limit.min(y + i), x - 1));
        }
    }
    for i in 0..num_above {
        if !p.have_above && p.have_left {
            e.above.set(i, frame(y, x - 1 - mrl));
            e.above_sec.set(i, frame(y, x - 1));
        } else if !p.have_above {
            e.above.set(i, mid - 1);
            e.above_sec.set(i, mid - 1);
        } else {
            let limit = p.max_x.min(x + w + 4 * num4_above_right - 1);
            e.above.set(i, frame(y - 1 - above_mrl, limit.min(x + i)));
            e.above_sec.set(i, frame(y - 1, limit.min(x + i)));
        }
    }
    for i in 1..=1 + mrl {
        if p.have_above && p.have_left {
            e.above.set(-i, frame(y - 1 - above_mrl, x - i));
            e.left.set(-i, frame(y - i.min(1 + above_mrl), x - 1 - mrl));
            e.above_sec.set(-i, frame(y - 1, x - i));
            e.left_sec.set(-i, frame(y - 1, x - 1));
        } else if p.have_above {
            let a = frame(y - 1 - above_mrl, x);
            e.above.set(-i, a);
            e.left.set(-i, a);
            let s = frame(y - 1, x);
            e.above_sec.set(-i, s);
            e.left_sec.set(-i, s);
        } else if p.have_left {
            let a = frame(y, x - 1 - mrl);
            e.above.set(-i, a);
            e.left.set(-i, a);
            let s = frame(y, x - 1);
            e.above_sec.set(-i, s);
            e.left_sec.set(-i, s);
        } else {
            e.above.set(-i, mid);
            e.left.set(-i, mid);
            e.above_sec.set(-i, mid);
            e.left_sec.set(-i, mid);
        }
    }
    e
}

fn block_dims(w: usize, h: usize) -> Result<(usize, usize)> {
    if (1..=64).contains(&w) && (1..=64).contains(&h) { Ok((w, h)) } else { Err(Error::Invalid("intra block size")) }
}

fn log2_of(n: usize) -> Result<u32> {
    if n.is_power_of_two() { Ok(n.trailing_zeros()) } else { Err(Error::Invalid("intra block size")) }
}

// ---------------------------------------------------------------------------------------------
// Basic (Paeth), DC and smooth prediction
// ---------------------------------------------------------------------------------------------

/// Basic intra prediction process (spec 7.13.2.2), the `PAETH_PRED` mode.
pub fn paeth(e: &Edges, w: usize, h: usize) -> Result<Vec<u16>> {
    let (w, h) = block_dims(w, h)?;
    let corner = e.above.get(-1);
    let mut pred = Vec::with_capacity(w * h);
    for i in 0..h as i32 {
        for j in 0..w as i32 {
            let (a, l) = (e.above.get(j), e.left.get(i));
            let base = a + l - corner;
            let (p_left, p_top, p_top_left) = ((base - l).abs(), (base - a).abs(), (base - corner).abs());
            let v = if p_left <= p_top && p_left <= p_top_left {
                l
            } else if p_top <= p_top_left {
                a
            } else {
                corner
            };
            pred.push(v.clamp(0, i32::from(u16::MAX)) as u16);
        }
    }
    Ok(pred)
}

/// DC intra prediction process (spec 7.13.2.10).
pub fn dc(e: &Edges, have_left: bool, have_above: bool, w: usize, h: usize, bit_depth: u32) -> Result<Vec<u16>> {
    let (w, h) = block_dims(w, h)?;
    let (log2_w, log2_h) = (log2_of(w)?, log2_of(h)?);
    let sum_left: i64 = (0..h as i32).map(|k| i64::from(e.left.get(k))).sum();
    let sum_above: i64 = (0..w as i32).map(|k| i64::from(e.above.get(k))).sum();
    let v = match (have_left, have_above) {
        (true, true) => clip1(approx_divide(sum_left + sum_above, (w + h) as i64), bit_depth),
        (true, false) => round2(sum_left, log2_h) as u16,
        (false, true) => round2(sum_above, log2_w) as u16,
        (false, false) => 1u16 << (bit_depth.clamp(1, 16) - 1),
    };
    Ok(vec![v; w * h])
}

/// DC intra prediction subsampled process (spec 7.13.2.11), used for large chroma blocks that
/// are predicted with `UV_CFL_PRED`.
pub fn dc_subsampled(e: &Edges, have_left: bool, have_above: bool, w: usize, h: usize, bit_depth: u32) -> Result<Vec<u16>> {
    let (w, h) = block_dims(w, h)?;
    let (mut sum, mut count) = (0i64, 0i64);
    if have_left {
        for k in (0..h as i32).step_by(if h > 32 { 2 } else { 1 }) {
            sum += i64::from(e.left.get(k));
            count += 1;
        }
    }
    if have_above {
        for k in (0..w as i32).step_by(if w > 32 { 2 } else { 1 }) {
            sum += i64::from(e.above.get(k));
            count += 1;
        }
    }
    let avg = if count == 0 { 1u16 << (bit_depth.clamp(1, 16) - 1) } else { clip1(approx_divide(sum, count), bit_depth) };
    Ok(vec![avg; w * h])
}

/// IBP DC process (spec 7.13.2.12): blends the DC prediction towards the edges. `pred` is the
/// `w * h` DC prediction and is modified in place.
pub fn ibp_dc(pred: &mut [u16], e: &Edges, have_left: bool, have_above: bool, w: usize, h: usize) -> Result<()> {
    let (w, h) = block_dims(w, h)?;
    if pred.len() != w * h || w < 4 || h < 4 {
        return Err(Error::Invalid("intra block size"));
    }
    let (log2_w, log2_h) = (log2_of(w)?, log2_of(h)?);
    let weight = |log2: u32, k: usize| IBP_WEIGHTS.get((log2 - 2) as usize).and_then(|r| r.get(k)).copied().unwrap_or(0);
    if have_above {
        let c0 = if w < h && have_left { w >> 2 } else { 0 };
        for r in 0..h >> 2 {
            for c in c0..w {
                let s = i64::from(weight(log2_h, r));
                let v = round2(i64::from(e.above.get(c as i32)) * (i64::from(IBP_WEIGHT_MAX) - s) + i64::from(pred[r * w + c]) * s, IBP_WEIGHT_SHIFT);
                pred[r * w + c] = v.clamp(0, i64::from(u16::MAX)) as u16;
            }
        }
    }
    if have_left {
        let r0 = if w >= h && have_above { h >> 2 } else { 0 };
        for r in r0..h {
            for c in 0..w >> 2 {
                let s = i64::from(weight(log2_w, c));
                let v = round2(i64::from(e.left.get(r as i32)) * (i64::from(IBP_WEIGHT_MAX) - s) + i64::from(pred[r * w + c]) * s, IBP_WEIGHT_SHIFT);
                pred[r * w + c] = v.clamp(0, i64::from(u16::MAX)) as u16;
            }
        }
    }
    Ok(())
}

/// Smooth intra prediction process (spec 7.13.2.13) for `SMOOTH_PRED`, `SMOOTH_V_PRED` and
/// `SMOOTH_H_PRED`.
pub fn smooth(e: &Edges, mode: u8, w: usize, h: usize) -> Result<Vec<u16>> {
    let (w, h) = block_dims(w, h)?;
    let (log2_w, log2_h) = (log2_of(w)?, log2_of(h)?);
    let bl = i64::from(e.left.get(h as i32));
    let tr = i64::from(e.above.get(w as i32));
    let scale = round2(i64::from(log2_w + log2_h) - 4, 2).max(0) as u32;
    let mut pred = Vec::with_capacity(w * h);
    for i in 0..h {
        for j in 0..w {
            let s_top = i64::from(BLEND_WEIGHT_MAX >> (((i << 1) >> scale).min(6)));
            let s_left = i64::from(BLEND_WEIGHT_MAX >> (((j << 1) >> scale).min(6)));
            let top = i64::from(e.above.get(j as i32));
            let left = i64::from(e.left.get(i as i32));
            let pred_h = tr + round2((left - tr) * (w - 1 - j) as i64, log2_w);
            let pred_v = bl + round2((top - bl) * (h - 1 - i) as i64, log2_h);
            let pred_h2 = pred_h + round2((left - pred_h) * s_left, 6);
            let pred_v2 = pred_v + round2((top - pred_v) * s_top, 6);
            let v = if mode == SMOOTH_H_PRED {
                pred_h2
            } else if mode == SMOOTH_V_PRED {
                pred_v2
            } else {
                round2(pred_v2 + pred_h2, 1)
            };
            pred.push(v.clamp(0, i64::from(u16::MAX)) as u16);
        }
    }
    Ok(pred)
}

// ---------------------------------------------------------------------------------------------
// Directional prediction
// ---------------------------------------------------------------------------------------------

/// `wide_angle_mapping` (spec 5.20.7.29): `(mode, pAngle)` after the wide-angle remapping.
pub fn wide_angle_mapping(mode: u8, w: i32, h: i32, p_angle: i32) -> (u8, i32) {
    let t = WAIP_WH_RATIO_THRES;
    let ratios = [2, 4, 8, 16];
    for (r, th) in ratios.into_iter().zip(t) {
        if h == r * w && p_angle < th {
            return (D203_PRED, 180 + p_angle);
        }
    }
    for (r, th) in ratios.into_iter().zip(t) {
        if w == r * h && p_angle > 270 - th {
            return (D45_PRED, p_angle - 180);
        }
    }
    (mode, p_angle)
}

fn dr_derivative(angle: i32) -> i32 {
    usize::try_from(angle).ok().and_then(|a| DR_INTRA_DERIVATIVE.get(a)).copied().unwrap_or(0)
}

/// Intra edge filter strength selection process (spec 7.13.2.17).
pub fn intra_edge_filter_strength(w: i32, h: i32, filter_type: bool, delta: i32) -> usize {
    let d = delta.abs();
    let blk_wh = w + h;
    if !filter_type {
        if blk_wh <= 8 {
            usize::from(d >= 56)
        } else if blk_wh <= 16 {
            usize::from(d >= 40)
        } else if blk_wh <= 24 {
            if d >= 32 {
                3
            } else if d >= 16 {
                2
            } else {
                usize::from(d >= 8)
            }
        } else if blk_wh <= 32 {
            if d >= 32 {
                3
            } else if d >= 4 {
                2
            } else {
                1
            }
        } else {
            3
        }
    } else if blk_wh <= 8 {
        if d >= 64 { 2 } else { usize::from(d >= 40) }
    } else if blk_wh <= 16 {
        if d >= 48 { 2 } else { usize::from(d >= 20) }
    } else if blk_wh <= 24 {
        if d >= 4 { 3 } else { 0 }
    } else {
        3
    }
}

/// Intra edge filter process (spec 7.13.2.18) on one edge array.
pub fn intra_edge_filter(edge: &mut Edge, size: i32, strength: usize) {
    if strength == 0 || !(1..=129).contains(&size) {
        return;
    }
    let Some(kernel) = INTRA_EDGE_KERNEL.get(strength - 1) else { return };
    let sz = size as usize;
    let copy: Vec<i32> = (0..size).map(|i| edge.get(i - 1)).collect();
    for i in 1..sz {
        let mut s = 0;
        for (j, kv) in kernel.iter().enumerate() {
            let k = (i as i32 - 2 + j as i32).clamp(0, size - 1) as usize;
            s += kv * copy[k];
        }
        edge.set(i as i32 - 1, (s + 8) >> 4);
    }
}

/// IBP weights process (spec 7.13.2.9).
fn ibp_weights(p_angle: i32) -> [[i32; IBP_WEIGHT_SIZE]; IBP_WEIGHT_SIZE] {
    let p_angle = p_angle.max(39);
    let dy = i64::from(dr_derivative(90 - p_angle));
    let mut weights = [[0i32; IBP_WEIGHT_SIZE]; IBP_WEIGHT_SIZE];
    for (r, row) in weights.iter_mut().enumerate() {
        let mut y = dy;
        for cell in row.iter_mut() {
            let dist = (((r + 1) << 6) as i64) + y;
            let (shift, div) = resolve_divisor(dist);
            *cell = round2(y * div, shift.saturating_sub(DIV_LUT_BITS)) as i32;
            y += dy;
        }
    }
    weights
}

/// Inputs of the directional prediction process (spec 7.13.2.7) that are not edge samples.
#[derive(Clone, Copy, Debug)]
pub struct DirectionalParams {
    pub plane: u8,
    pub mode: u8,
    /// `AngleDeltaY` (plane 0) or `AngleDeltaUV`.
    pub angle_delta: i32,
    /// `MrlIndex` (0 for chroma).
    pub mrl_index: i32,
    pub mrl_sec_index: bool,
    pub w: usize,
    pub h: usize,
    pub have_left: bool,
    pub have_above: bool,
    /// `maxX - x + 1` and `maxY - y + 1`: the samples left of the frame edge in the block's row and column.
    pub avail_w: i32,
    pub avail_h: i32,
    pub enable_intra_edge_filter: bool,
    pub enable_ibp: bool,
    /// `is_inter` (inter-intra: no wide-angle remapping).
    pub is_inter: bool,
    /// `get_filter_type_above( plane )` and `get_filter_type_left( plane )`: the neighbour uses a smooth mode.
    pub filter_type_above: bool,
    pub filter_type_left: bool,
    pub bit_depth: u32,
}

/// Single directional prediction process (spec 7.13.2.8). Modifies the edge arrays when IDIF applies.
fn single_directional(e: &mut Edges, p_angle: i32, w: usize, h: usize, mrl: i32, plane: u8, bit_depth: u32) -> Vec<u16> {
    let idif = plane == 0;
    let (wi, hi) = (w as i32, h as i32);
    if idif {
        let min_base = -(1 + mrl);
        let max_base = wi + hi - 1 + (mrl << 1);
        if p_angle > 90 && p_angle < 180 {
            let (l, a) = (e.left.get(hi - 1), e.above.get(wi - 1));
            e.left.set(hi, l);
            e.above.set(wi, a);
            e.left.set(hi + 1, l);
            e.above.set(wi + 1, a);
        } else {
            let (l, a) = (e.left.get(max_base), e.above.get(max_base));
            e.left.set(max_base + 1, l);
            e.above.set(max_base + 1, a);
            e.left.set(max_base + 2, l);
            e.above.set(max_base + 2, a);
        }
        let (l, a) = (e.left.get(min_base), e.above.get(min_base));
        e.left.set(min_base - 1, l);
        e.above.set(min_base - 1, a);
    }
    let interp = |edge: &Edge, base: i32, shift: i32| -> i32 {
        if idif {
            let taps = usize::try_from(shift).ok().and_then(|s| DR_INTERP_FILTER.get(s)).copied().unwrap_or([0, 128, 0, 0]);
            let s: i64 = taps.iter().enumerate().map(|(t, c)| i64::from(*c) * i64::from(edge.get(base + t as i32 - 1))).sum();
            i32::from(clip1(round2(s, 7), bit_depth))
        } else {
            ((edge.get(base) * (32 - shift) + edge.get(base + 1) * shift) + 16) >> 5
        }
    };
    let idif_i = i32::from(idif);
    let mut pred = Vec::with_capacity(w * h);
    for i in 0..hi {
        for j in 0..wi {
            let v = if p_angle < 90 {
                let dx = dr_derivative(p_angle);
                let idx = (i + 1 + mrl) * dx;
                let base = (idx >> 6) + j;
                let shift = (idx >> 1) & 0x1F;
                let max_base_x = wi + hi - 1 + (mrl << 1);
                if base < max_base_x + idif_i { interp(&e.above, base, shift) } else { e.above.get(max_base_x) }
            } else if p_angle > 90 && p_angle < 180 {
                let dx = dr_derivative(180 - p_angle);
                let dy = dr_derivative(p_angle - 90);
                let idx = (j << 6) - (i + 1 + mrl) * dx;
                let base = idx >> 6;
                if base >= -(1 + mrl) {
                    interp(&e.above, base, (idx >> 1) & 0x1F)
                } else {
                    let idx = (i << 6) - (j + 1 + mrl) * dy;
                    interp(&e.left, idx >> 6, (idx >> 1) & 0x1F)
                }
            } else if p_angle > 180 {
                let dy = dr_derivative(270 - p_angle);
                let idx = (j + 1 + mrl) * dy;
                let base = (idx >> 6) + i;
                let shift = (idx >> 1) & 0x1F;
                let max_base_y = wi + hi - 1 + (mrl << 1);
                if base < max_base_y + idif_i { interp(&e.left, base, shift) } else { e.left.get(max_base_y) }
            } else if p_angle == 90 {
                e.above.get(j)
            } else {
                e.left.get(i)
            };
            pred.push(v.clamp(0, i32::from(u16::MAX)) as u16);
        }
    }
    pred
}

/// Directional intra prediction process (spec 7.13.2.7). `e` is modified (corner and edge
/// filtering, IDIF padding), as the spec modifies `AboveRow` and `LeftCol`.
pub fn directional(e: &mut Edges, p: &DirectionalParams) -> Result<Vec<u16>> {
    let (w, h) = block_dims(p.w, p.h)?;
    let (wi, hi) = (w as i32, h as i32);
    let mrl = p.mrl_index.clamp(0, 3);
    let mode_angle = *MODE_TO_ANGLE.get(usize::from(p.mode)).ok_or(Error::Invalid("intra mode"))?;
    if !is_directional_mode(p.mode) {
        return Err(Error::Invalid("intra mode"));
    }
    let mut p_angle = mode_angle + p.angle_delta * ANGLE_STEP + MRL_INDEX_TO_DELTA[mrl as usize];
    if !p.is_inter {
        p_angle = wide_angle_mapping(p.mode, wi, hi, p_angle).1;
    }
    if !(3..=267).contains(&p_angle) {
        return Err(Error::Invalid("intra angle"));
    }
    let not4x4 = w != 4 || h != 4;
    let apply_ibp = p.enable_ibp && not4x4;
    if p.enable_intra_edge_filter && mrl == 0 {
        let mut ft_above = p.filter_type_above;
        let mut ft_left = p.filter_type_left;
        let mut angle_above = p_angle - 90;
        let mut angle_left = p_angle - 180;
        let mut need_right = p_angle < 90;
        let mut need_bottom = p_angle > 180;
        if p_angle != 90 && p_angle != 180 {
            if apply_ibp {
                need_right |= p_angle > 180;
                need_bottom |= p_angle < 90;
                if angle_above > 90 {
                    angle_above -= 180;
                }
                if angle_left < -90 {
                    angle_left += 180;
                }
            } else {
                let both = ft_above | ft_left;
                ft_above = both;
                ft_left = both;
            }
            if (apply_ibp || (p_angle > 90 && p_angle < 180)) && wi + hi >= 24 {
                let s = e.left.get(0) * 5 + e.above.get(-1) * 6 + e.above.get(0) * 5;
                let v = (s + 8) >> 4;
                e.left.set(-1, v);
                e.above.set(-1, v);
            }
            if p.have_above {
                let strength = intra_edge_filter_strength(wi, hi, ft_above, angle_above);
                let num_px = wi.min(p.avail_w) + if need_right { hi } else { 0 } + 1;
                intra_edge_filter(&mut e.above, num_px, strength);
            }
            if p.have_left {
                let strength = intra_edge_filter_strength(wi, hi, ft_left, angle_left);
                let num_px = hi.min(p.avail_h) + if need_bottom { wi } else { 0 } + 1;
                intra_edge_filter(&mut e.left, num_px, strength);
            }
        }
    }
    let mut pred = single_directional(e, p_angle, w, h, mrl, p.plane, p.bit_depth);
    if mrl > 0 && p.mrl_sec_index && not4x4 {
        e.left = e.left_sec.clone();
        e.above = e.above_sec.clone();
        let pred2 = single_directional(e, p_angle, w, h, 0, p.plane, p.bit_depth);
        for (a, b) in pred.iter_mut().zip(&pred2) {
            *a = ((u32::from(*a) + u32::from(*b) + 1) >> 1) as u16;
        }
        return Ok(pred);
    }
    let use_ibp = apply_ibp && p.angle_delta % 2 == 0 && p.plane == 0 && !(90..=180).contains(&p_angle) && mrl == 0;
    if !use_ibp {
        return Ok(pred);
    }
    let (weights, second_angle) = if p_angle < 90 { (ibp_weights(p_angle), p_angle + 180) } else { (ibp_weights(270 - p_angle), p_angle - 180) };
    let second = single_directional(e, second_angle, w, h, mrl, p.plane, p.bit_depth);
    let c_shift = w >> (IBP_WEIGHT_SIZE_LOG2 + 1);
    let r_shift = h >> (IBP_WEIGHT_SIZE_LOG2 + 1);
    for r in 0..h {
        for c in 0..w {
            let (a, b) = if p_angle < 90 { (r >> r_shift, c >> c_shift) } else { (c >> c_shift, r >> r_shift) };
            let s = i64::from(weights.get(a).and_then(|row| row.get(b)).copied().unwrap_or(0));
            let v = round2(i64::from(pred[r * w + c]) * s + i64::from(second[r * w + c]) * (i64::from(IBP_WEIGHT_MAX) - s), IBP_WEIGHT_SHIFT);
            pred[r * w + c] = v.clamp(0, i64::from(u16::MAX)) as u16;
        }
    }
    Ok(pred)
}

// ---------------------------------------------------------------------------------------------
// Data driven intra prediction (DIP)
// ---------------------------------------------------------------------------------------------

/// DIP features process (spec 7.13.2.4): the 11 features of the block.
pub fn dip_features(e: &Edges, w: usize, h: usize, transpose: bool) -> Result<[i32; 11]> {
    let (w, h) = block_dims(w, h)?;
    if w < 4 || h < 4 || !w.is_power_of_two() || !h.is_power_of_two() {
        return Err(Error::Invalid("DIP block size"));
    }
    let avg = |left: bool, n: usize| -> [i32; 5] {
        let down = (n >> 2) as i32;
        let mut f = [0i32; 5];
        for (i, slot) in f.iter_mut().enumerate() {
            let t: i32 = (0..down).map(|j| if left { e.left.get(i as i32 * down + j) } else { e.above.get(i as i32 * down + j) }).sum();
            *slot = (t + (down >> 1)) / down;
        }
        f
    };
    let (f_above, f_left) = (avg(false, w), avg(true, h));
    let mut f = [0i32; 11];
    f[0] = e.above.get(-1);
    for i in 0..4 {
        f[i + 1] = if transpose { f_left[i] } else { f_above[i] };
        f[i + 5] = if transpose { f_above[i] } else { f_left[i] };
    }
    f[9] = if transpose { f_left[4] } else { f_above[4] };
    f[10] = if transpose { f_above[4] } else { f_left[4] };
    Ok(f)
}

/// DIP transform process (spec 7.13.2.5): the 8 by 8 prediction (row-major) from the features.
pub fn dip_transform(f: &[i32; 11], dip_mode: u8, transpose: bool, bit_depth: u32) -> Result<[u16; 64]> {
    if dip_mode >= 6 {
        return Err(Error::Invalid("dip_mode"));
    }
    let mut pred = [0u16; 64];
    for i in 0..8usize {
        for j in 0..8usize {
            let base = (usize::from(dip_mode) * 64 + i * 8 + j) * 11;
            let c: i64 = (0..11).map(|k| i64::from(DIP_WEIGHTS.get(base + k).copied().unwrap_or(0)) * i64::from(f[k])).sum();
            let v = clip1(round2(c, 10), bit_depth);
            pred[if transpose { j * 8 + i } else { i * 8 + j }] = v;
        }
    }
    Ok(pred)
}

/// DIP resample process (spec 7.13.2.6): resamples the 8 by 8 prediction to `w` by `h`.
pub fn dip_resample(e: &Edges, w: usize, h: usize, dip_pred: &[u16; 64]) -> Result<Vec<u16>> {
    let (w, h) = block_dims(w, h)?;
    let (upx, upy) = ((w / 8).max(1), (h / 8).max(1));
    let (downx, downy) = ((8 / w).max(1), (8 / h).max(1));
    let (mh, mw) = (h.min(8), w.min(8));
    let mut horz = vec![0i32; 8 * w];
    for i in 0..mh {
        let y = (i + 1) * upy - 1;
        for j in 0..mw {
            let p0 = if j == 0 { e.left.get(y as i32) } else { i32::from(dip_pred[i * downy * 8 + (j - 1) * downx]) };
            let p1 = i32::from(dip_pred[i * downy * 8 + j * downx]);
            for k in 0..upx {
                let w1 = (k + 1) as i32;
                horz[i * w + j * upx + k] = ((upx as i32 - w1) * p0 + w1 * p1) / upx as i32;
            }
        }
    }
    let mut pred = vec![0u16; w * h];
    for x in 0..w {
        for i in 0..mh {
            let p0 = if i == 0 { e.above.get(x as i32) } else { horz[(i - 1) * w + x] };
            let p1 = horz[i * w + x];
            for k in 0..upy {
                let w1 = (k + 1) as i32;
                let v = ((upy as i32 - w1) * p0 + w1 * p1) / upy as i32;
                pred[(i * upy + k) * w + x] = v.clamp(0, i32::from(u16::MAX)) as u16;
            }
        }
    }
    Ok(pred)
}

/// Data driven intra prediction process (spec 7.13.2.3). The edges must have been prepared with
/// `use_dip` set.
pub fn dip(e: &Edges, w: usize, h: usize, dip_mode: u8, transpose: bool, bit_depth: u32) -> Result<Vec<u16>> {
    let f = dip_features(e, w, h, transpose)?;
    let t = dip_transform(&f, dip_mode, transpose, bit_depth)?;
    dip_resample(e, w, h, &t)
}

// ---------------------------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------------------------

/// Palette prediction process (spec 7.13.4) for the luma plane: the block is
/// `palette_colors_y[ ColorMapY[ origin_y + i ][ origin_x + j ] ]`. `color_map` is row-major
/// with `map_stride` entries per row.
pub fn palette(colors: &[u16], color_map: &[u8], map_stride: usize, origin_x: usize, origin_y: usize, w: usize, h: usize) -> Result<Vec<u16>> {
    let (w, h) = block_dims(w, h)?;
    let mut pred = Vec::with_capacity(w * h);
    for i in 0..h {
        for j in 0..w {
            let idx = color_map.get((origin_y + i) * map_stride + origin_x + j).ok_or(Error::Invalid("palette color map"))?;
            pred.push(*colors.get(usize::from(*idx)).ok_or(Error::Invalid("palette index"))?);
        }
    }
    Ok(pred)
}

// ---------------------------------------------------------------------------------------------
// Chroma from luma (without MHCCP)
// ---------------------------------------------------------------------------------------------

/// Inputs of the predict chroma from luma process (spec 7.13.5) for `cfl_index != CFL_MULTI`.
#[derive(Clone, Copy, Debug)]
pub struct CflParams {
    /// 1 or 2.
    pub plane: u8,
    pub start_x: i32,
    pub start_y: i32,
    pub w: usize,
    pub h: usize,
    pub sub_x: u32,
    pub sub_y: u32,
    pub bit_depth: u32,
    /// `cfl_ds_filter_index` (3 is treated as 0).
    pub ds_filter_index: usize,
    /// `cfl_index == CFL_DERIVED_ALPHA`.
    pub derived_alpha: bool,
    /// `CflAlphaU * 32` or `CflAlphaV * 32`, used when `derived_alpha` is false.
    pub alpha: i32,
    pub avail_u_chroma: bool,
    pub avail_l_chroma: bool,
    /// `MiCols * MI_SIZE` and `MiRows * MI_SIZE`.
    pub frame_w: i32,
    pub frame_h: i32,
    /// `( MiRow >> log2SbH ) << ( log2SbH + MI_SIZE_LOG2 )`: the luma row of the superblock top.
    pub sb_top: i32,
}

fn cfl_filter(f: usize, sub_x: u32, sub_y: u32, dy: i32, dx: i32) -> i32 {
    let (iy, ix) = ((dy + sub_y as i32) as usize, (dx + sub_x as i32) as usize);
    if sub_x == 1 && sub_y == 1 {
        CFL_FILTERS_420.get(f).and_then(|a| a.get(iy)).and_then(|r| r.get(ix)).copied().unwrap_or(0)
    } else if sub_x == 1 {
        CFL_FILTERS_422.get(f).and_then(|r| r.get(ix)).copied().unwrap_or(0)
    } else {
        8
    }
}

/// Predicts the chroma samples from luma. `luma( y, x )` and `chroma( y, x )` read the
/// reconstructed luma plane and the current chroma plane; `pred` holds the DC prediction of the
/// block (`w * h`, row-major) on input and the CfL prediction on output.
pub fn cfl(pred: &mut [u16], p: &CflParams, luma: &dyn Fn(i32, i32) -> i32, chroma: &dyn Fn(i32, i32) -> i32) -> Result<()> {
    let (w, h) = block_dims(p.w, p.h)?;
    if pred.len() != w * h || p.sub_x > 1 || p.sub_y > 1 || (p.sub_y == 1 && p.sub_x == 0) || p.plane == 0 {
        return Err(Error::Invalid("CfL parameters"));
    }
    let (sub_x, sub_y) = (p.sub_x, p.sub_y);
    let (sxi, syi) = (sub_x as i32, sub_y as i32);
    let f = if p.ds_filter_index == 3 { 0 } else { p.ds_filter_index };
    let mid = 1i64 << (p.bit_depth.clamp(1, 16) - 1);
    let (step_w, step_h) = (if w > 32 { 2 } else { 1 }, if h > 32 { 2 } else { 1 });
    let (x, y) = (p.start_x << sub_x, p.start_y << sub_y);
    let (mut luma_sum, mut luma_count) = (0i64, 0i64);
    let mut luma_above = vec![0i64; w];
    let mut luma_left = vec![0i64; h];
    if p.avail_u_chroma {
        let mut prev = mid;
        for i in 0..w {
            let t = if (i as i32) >= (p.frame_w - x) >> sub_x {
                prev
            } else {
                let mut t = 0i64;
                for dy in -syi..=syi {
                    for dx in -sxi..=sxi {
                        let v = luma((p.sb_top - 1).max(y - 1 - syi + dy), x + (((i as i32) << sub_x) + dx).max(0));
                        t += i64::from(cfl_filter(f, sub_x, sub_y, dy, dx)) * i64::from(v);
                    }
                }
                t
            };
            if i % step_w == 0 {
                luma_sum += t;
                luma_above[i] = t >> 3;
            }
            prev = t;
        }
        luma_count += (w / step_w) as i64;
    }
    if p.avail_l_chroma {
        let mut prev = mid;
        for j in 0..h {
            let t = if (j as i32) >= (p.frame_h - y) >> sub_y {
                prev
            } else {
                let mut t = 0i64;
                for dy in -syi..=syi {
                    for dx in -sxi..=sxi {
                        let v = luma(y + (((j as i32) << sub_y) + dy).max(0), x - 1 - sxi + dx);
                        t += i64::from(cfl_filter(f, sub_x, sub_y, dy, dx)) * i64::from(v);
                    }
                }
                t
            };
            if j % step_h == 0 {
                luma_sum += t;
                luma_left[j] = t >> 3;
            }
            prev = t;
        }
        luma_count += (h / step_h) as i64;
    }
    let mut luma_avg = 8 * mid;
    if luma_count > 0 {
        luma_avg = ((8i64 << p.bit_depth.clamp(1, 16)) - 1).min(approx_divide(luma_sum, luma_count));
    }

    let mut alpha = i64::from(p.alpha);
    if p.derived_alpha {
        alpha = 0;
        let (mut count, mut sum_x, mut sum_y, mut sum_xy, mut sum_xx) = (0i64, 0i64, 0i64, 0i64, 0i64);
        let (mut num_above, mut num_left);
        if p.avail_u_chroma && p.avail_l_chroma {
            if w > h * 2 {
                (num_left, num_above) = (0, NUM_REF_SAM_CFL);
            } else if h > w * 2 {
                (num_above, num_left) = (0, NUM_REF_SAM_CFL);
            } else {
                (num_above, num_left) = (NUM_REF_SAM_CFL >> 1, NUM_REF_SAM_CFL >> 1);
            }
        } else {
            num_above = if p.avail_u_chroma { NUM_REF_SAM_CFL } else { 0 };
            num_left = if p.avail_l_chroma { NUM_REF_SAM_CFL } else { 0 };
        }
        num_above = num_above.min(w);
        num_left = num_left.min(h);
        if let Some(step) = w.checked_div(num_above) {
            let mut prev = mid;
            let mut samples = vec![0i64; w];
            for (i, s) in samples.iter_mut().enumerate() {
                let mut sample = prev;
                if p.start_x + (i as i32) < (p.frame_w >> sub_x) {
                    sample = i64::from(chroma(p.start_y - 1, p.start_x + i as i32));
                }
                *s = sample;
                prev = sample;
            }
            let mut i = step >> 1;
            while i < w {
                let (lx, sy) = (luma_above[i], samples[i]);
                sum_x += lx;
                sum_y += sy;
                sum_xy += lx * sy;
                sum_xx += lx * lx;
                count += 1;
                i += step;
            }
        }
        if let Some(step) = h.checked_div(num_left) {
            let mut prev = mid;
            let mut samples = vec![0i64; h];
            for (j, s) in samples.iter_mut().enumerate() {
                let mut sample = prev;
                if (j as i32) + p.start_y < (p.frame_h >> sub_y) {
                    sample = i64::from(chroma(p.start_y + j as i32, p.start_x - 1));
                }
                *s = sample;
                prev = sample;
            }
            let mut j = step >> 1;
            while j < h {
                let (lx, sy) = (luma_left[j], samples[j]);
                sum_x += lx;
                sum_y += sy;
                sum_xy += lx * sy;
                sum_xx += lx * lx;
                count += 1;
                j += step;
            }
        }
        if count > 0 {
            let der = sum_xx - (sum_x * sum_x) / count;
            let nor = sum_xy - (sum_x * sum_y) / count;
            if der != 0 && nor != 0 {
                alpha = resolve_division(nor, der, 8);
            }
        }
    }

    for i in 0..h {
        let luma_y = (p.start_y + i as i32) << sub_y;
        let clamp_y = i == 0 || luma_y % 64 == 0;
        for j in 0..w {
            let luma_x = (p.start_x + j as i32) << sub_x;
            let clamp_x = j == 0 || luma_x % 64 == 0;
            let mut t = 0i64;
            for dy in -syi..=syi {
                for dx in -sxi..=sxi {
                    let v = i64::from(luma(luma_y + if clamp_y { dy.max(0) } else { dy }, luma_x + if clamp_x { dx.max(0) } else { dx }));
                    if sub_x == 0 {
                        t = 8 * v;
                    } else {
                        t += i64::from(cfl_filter(f, sub_x, sub_y, dy, dx)) * v;
                    }
                }
            }
            let scaled = round2_signed(alpha * (t - luma_avg), 11);
            let dc = i64::from(pred[i * w + j]);
            pred[i * w + j] = clip1(dc + scaled, p.bit_depth);
        }
    }
    Ok(())
}

/// Mode dispatch of spec 7.13.2.1 for the non-directional, non-DIP modes: Paeth, DC, smooth.
/// Directional modes go through [`directional`], DIP through [`dip`], CfL through [`cfl`].
pub fn predict_basic(e: &Edges, mode: u8, have_left: bool, have_above: bool, w: usize, h: usize, bit_depth: u32) -> Result<Vec<u16>> {
    match mode {
        DC_PRED => dc(e, have_left, have_above, w, h, bit_depth),
        crate::intra_mode::SMOOTH_PRED | SMOOTH_V_PRED | SMOOTH_H_PRED => smooth(e, mode, w, h),
        crate::intra_mode::PAETH_PRED => paeth(e, w, h),
        _ => Err(Error::Invalid("intra mode")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intra_mode::{D67_PRED, D135_PRED, H_PRED, PAETH_PRED, SMOOTH_PRED, V_PRED};

    fn flat_edges(v: i32) -> Edges {
        let mut e = Edges::default();
        for i in -4..140 {
            for edge in [&mut e.above, &mut e.left, &mut e.above_sec, &mut e.left_sec] {
                edge.set(i, v);
            }
        }
        e
    }

    fn ramp_edges() -> Edges {
        let mut e = Edges::default();
        for i in -4..140 {
            e.above.set(i, 100 + 3 * i);
            e.left.set(i, 400 + 5 * i);
        }
        e.left.set(-1, 77);
        e.above.set(-1, 77);
        e
    }

    fn dir(mode: u8, w: usize, h: usize) -> DirectionalParams {
        DirectionalParams {
            plane: 0,
            mode,
            angle_delta: 0,
            mrl_index: 0,
            mrl_sec_index: false,
            w,
            h,
            have_left: true,
            have_above: true,
            avail_w: 1000,
            avail_h: 1000,
            enable_intra_edge_filter: false,
            enable_ibp: false,
            is_inter: false,
            filter_type_above: false,
            filter_type_left: false,
            bit_depth: 10,
        }
    }

    #[test]
    fn resolve_divisor_divides() {
        for d in [1i64, 2, 3, 7, 8, 16, 100, 255, 1000, 4096] {
            let exact = 100_000i64 / d;
            let got = approx_divide(100_000, d);
            assert!((got - exact).abs() <= exact / 100 + 1, "d={d} got={got} exact={exact}");
        }
        assert_eq!(approx_divide(800, 8), 100);
        assert_eq!(resolve_divisor(-4).1, -512);
    }

    #[test]
    fn resolve_division_matches_quotient() {
        let q = resolve_division(150, 100, 8);
        assert!((q - 384).abs() <= 4, "{q}");
        assert_eq!(resolve_division(-150, 100, 8), -q);
        assert_eq!(resolve_division(0, 100, 8), 0);
    }

    #[test]
    fn dr_table_shape() {
        assert_eq!(dr_derivative(45), 64);
        assert_eq!((dr_derivative(3), dr_derivative(87), dr_derivative(89)), (1365, 3, 1));
        assert_eq!(DIP_WEIGHTS.len(), 6 * 64 * 11);
    }

    #[test]
    fn paeth_picks_the_closest_neighbour() {
        let mut e = Edges::default();
        e.above.set(-1, 50);
        for i in 0..8 {
            e.above.set(i, 60);
            e.left.set(i, 50);
        }
        // base = 60 + 50 - 50 = 60: pTop = 0 is the smallest, so every sample is AboveRow[ j ].
        assert!(paeth(&e, 4, 4).unwrap().iter().all(|&v| v == 60));
        let e = flat_edges(321);
        assert!(paeth(&e, 8, 4).unwrap().iter().all(|&v| v == 321));
        assert!(paeth(&e, 0, 4).is_err());
        assert!(paeth(&e, 4, 65).is_err());
        assert_eq!(predict_basic(&e, PAETH_PRED, true, true, 4, 4, 10).unwrap(), vec![321; 16]);
    }

    #[test]
    fn dc_cases() {
        let mut e = Edges::default();
        for i in 0..16 {
            e.above.set(i, 100);
            e.left.set(i, 200);
        }
        assert_eq!(dc(&e, true, true, 8, 8, 10).unwrap(), vec![150; 64]);
        assert_eq!(dc(&e, true, false, 8, 8, 10).unwrap(), vec![200; 64]);
        assert_eq!(dc(&e, false, true, 8, 8, 10).unwrap(), vec![100; 64]);
        assert_eq!(dc(&e, false, false, 8, 8, 10).unwrap(), vec![512; 64]);
        assert_eq!(dc(&e, true, true, 16, 4, 10).unwrap().len(), 64);
        for i in 16..64 {
            e.above.set(i, 100);
            e.left.set(i, 200);
        }
        assert_eq!(dc_subsampled(&e, true, true, 64, 64, 10).unwrap(), vec![150; 4096]);
        assert_eq!(dc_subsampled(&e, false, false, 8, 8, 8).unwrap(), vec![128; 64]);
    }

    #[test]
    fn ibp_dc_leaves_flat_blocks_flat_and_pulls_towards_edges() {
        let e = flat_edges(500);
        let mut pred = vec![500u16; 64];
        ibp_dc(&mut pred, &e, true, true, 8, 8).unwrap();
        assert!(pred.iter().all(|&v| v == 500));
        let mut e = flat_edges(500);
        for i in 0..8 {
            e.above.set(i, 900);
        }
        let mut pred = vec![500u16; 64];
        ibp_dc(&mut pred, &e, true, true, 8, 8).unwrap();
        assert!(pred[0] > 500 && pred[0] < 900);
        assert_eq!(pred[7 * 8 + 7], 500);
    }

    #[test]
    fn smooth_flat_and_gradient() {
        let e = flat_edges(300);
        for mode in [SMOOTH_PRED, SMOOTH_V_PRED, SMOOTH_H_PRED] {
            assert!(smooth(&e, mode, 16, 8).unwrap().iter().all(|&v| v == 300), "{mode}");
        }
        let mut e = Edges::default();
        for i in 0..40 {
            e.above.set(i, 100);
            e.left.set(i, 900);
        }
        let v = smooth(&e, SMOOTH_V_PRED, 8, 8).unwrap();
        // Vertical smoothing runs from the above sample (100) towards the bottom-left sample (900).
        // Row 0 is blended half way (weight 32 of 64) from the vertical interpolation to AboveRow.
        assert_eq!(v[0], 150);
        assert!(v[7 * 8] > v[8] && v[8] > v[0]);
    }

    #[test]
    fn directional_vertical_horizontal_and_diagonals() {
        let mut e = ramp_edges();
        let v = directional(&mut e, &dir(V_PRED, 8, 8)).unwrap();
        for i in 0..8 {
            for j in 0..8 {
                assert_eq!(i32::from(v[i * 8 + j]), 100 + 3 * j as i32);
            }
        }
        let mut e = ramp_edges();
        let h = directional(&mut e, &dir(H_PRED, 8, 8)).unwrap();
        for i in 0..8 {
            assert!((0..8).all(|j| i32::from(h[i * 8 + j]) == 400 + 5 * i as i32));
        }
        // D45 with a zero fractional part: pred[ i ][ j ] = AboveRow[ i + j + 1 ].
        let mut e = ramp_edges();
        let d = directional(&mut e, &dir(D45_PRED, 8, 8)).unwrap();
        for i in 0..8 {
            for j in 0..8 {
                assert_eq!(i32::from(d[i * 8 + j]), 100 + 3 * (i + j + 1) as i32, "{i},{j}");
            }
        }
        // D135: AboveRow[ j - i - 1 ] above the diagonal, LeftCol[ i - j - 1 ] below it.
        let mut e = ramp_edges();
        let d = directional(&mut e, &dir(D135_PRED, 8, 8)).unwrap();
        for i in 0..8i32 {
            for j in 0..8i32 {
                let want = if j >= i {
                    100 + 3 * (j - i - 1)
                } else if i > j {
                    400 + 5 * (i - j - 1)
                } else {
                    77
                };
                let want = if j == i { 77 } else { want };
                assert_eq!(i32::from(d[(i * 8 + j) as usize]), want, "{i},{j}");
            }
        }
    }

    #[test]
    fn directional_flat_edges_stay_flat_for_every_mode_and_filter() {
        for mode in V_PRED..=D67_PRED {
            for delta in -3..=3 {
                for (w, h) in [(4, 4), (8, 8), (16, 8), (8, 32), (64, 64), (4, 16), (16, 4)] {
                    for (filter, ibp, mrl) in [(false, false, 0), (true, false, 0), (true, true, 0), (false, false, 2)] {
                        let mut e = flat_edges(640);
                        let mut p = dir(mode, w, h);
                        p.angle_delta = delta;
                        p.enable_intra_edge_filter = filter;
                        p.enable_ibp = ibp;
                        p.mrl_index = mrl;
                        p.mrl_sec_index = mrl > 0;
                        let pred = directional(&mut e, &p).unwrap();
                        assert!(pred.iter().all(|&v| v == 640), "mode {mode} delta {delta} {w}x{h} filter {filter} ibp {ibp} mrl {mrl}");
                    }
                }
            }
        }
    }

    #[test]
    fn directional_chroma_uses_linear_interpolation() {
        let mut e = ramp_edges();
        e.above.set(-1, 97);
        let mut p = dir(D67_PRED, 8, 8);
        p.plane = 1;
        let a = directional(&mut e, &p).unwrap();
        let mut e = ramp_edges();
        e.above.set(-1, 97);
        p.plane = 0;
        let b = directional(&mut e, &p).unwrap();
        // On a linear ramp both interpolators agree up to rounding.
        assert!(a.iter().zip(&b).all(|(x, y)| (i32::from(*x) - i32::from(*y)).abs() <= 1));
    }

    #[test]
    fn wide_angle_mapping_cases() {
        assert_eq!(wide_angle_mapping(D45_PRED, 8, 16, 45), (D203_PRED, 225));
        assert_eq!(wide_angle_mapping(D203_PRED, 16, 8, 210), (D45_PRED, 30));
        assert_eq!(wide_angle_mapping(V_PRED, 8, 8, 90), (V_PRED, 90));
        assert_eq!(wide_angle_mapping(D45_PRED, 8, 16, 70), (D45_PRED, 70));
    }

    #[test]
    fn edge_filter_strength_and_kernel() {
        assert_eq!(intra_edge_filter_strength(4, 4, false, 10), 0);
        assert_eq!(intra_edge_filter_strength(4, 4, false, 56), 1);
        assert_eq!(intra_edge_filter_strength(8, 12, false, 20), 2);
        assert_eq!(intra_edge_filter_strength(32, 32, false, 0), 3);
        assert_eq!(intra_edge_filter_strength(4, 4, true, 64), 2);
        assert_eq!(intra_edge_filter_strength(8, 16, true, 4), 3);
        let mut e = flat_edges(77);
        intra_edge_filter(&mut e.above, 20, 3);
        assert!((-1..19).all(|i| e.above.get(i) == 77));
        // A single spike is smoothed; the edge sample at index -1 (edge[ 0 ]) is not rewritten.
        let mut e = Edges::default();
        e.above.set(3, 160);
        intra_edge_filter(&mut e.above, 10, 1);
        assert_eq!(e.above.get(-1), 0);
        assert_eq!((e.above.get(2), e.above.get(3), e.above.get(4)), (40, 80, 40));
    }

    #[test]
    fn ibp_weights_are_in_range_and_decrease() {
        let w = ibp_weights(45);
        assert!(w.iter().flatten().all(|&v| (0..=128).contains(&v)));
        assert!(w[0][0] >= w[15][0]);
    }

    #[test]
    fn dip_resample_is_identity_for_8x8() {
        let mut e = Edges::default();
        for i in 0..20 {
            e.above.set(i, 300 + 7 * i);
            e.left.set(i, 600 - 9 * i);
        }
        e.above.set(-1, 450);
        for transpose in [false, true] {
            for mode in 0..6 {
                let f = dip_features(&e, 8, 8, transpose).unwrap();
                let t = dip_transform(&f, mode, transpose, 10).unwrap();
                assert_eq!(dip(&e, 8, 8, mode, transpose, 10).unwrap(), t.to_vec());
            }
        }
        assert_eq!(dip_features(&e, 8, 8, false).unwrap()[0], 450);
        let big = dip(&e, 32, 16, 0, false, 10).unwrap();
        assert_eq!(big.len(), 32 * 16);
        assert!(big.iter().all(|&v| v < 1024));
        assert!(dip(&e, 8, 8, 6, false, 10).is_err());
        assert!(dip(&e, 2, 8, 0, false, 10).is_err());
    }

    #[test]
    fn dip_transposition_swaps_roles() {
        let mut e = Edges::default();
        for i in 0..20 {
            e.above.set(i, 300 + 7 * i);
            e.left.set(i, 300 + 7 * i);
        }
        e.above.set(-1, 450);
        // With identical above and left edges the transposed prediction is the transpose.
        let a = dip(&e, 8, 8, 2, false, 10).unwrap();
        let b = dip(&e, 8, 8, 2, true, 10).unwrap();
        for i in 0..8 {
            for j in 0..8 {
                assert_eq!(a[i * 8 + j], b[j * 8 + i]);
            }
        }
    }

    #[test]
    fn palette_maps_colors() {
        let map = [0u8, 1, 2, 3, 3, 2, 1, 0, 1, 1, 1, 1, 0, 0, 0, 0];
        let colors = [10u16, 20, 30, 40];
        assert_eq!(palette(&colors, &map, 4, 0, 0, 4, 2).unwrap(), vec![10, 20, 30, 40, 40, 30, 20, 10]);
        assert_eq!(palette(&colors, &map, 4, 2, 2, 2, 2).unwrap(), [1usize, 1, 0, 0].iter().map(|&k| colors[k]).collect::<Vec<_>>());
        assert!(palette(&colors[..2], &map, 4, 0, 0, 4, 1).is_err());
        assert!(palette(&colors, &map, 4, 0, 3, 4, 2).is_err());
    }

    fn cfl_params(sub_x: u32, sub_y: u32) -> CflParams {
        CflParams {
            plane: 1,
            start_x: 8,
            start_y: 8,
            w: 8,
            h: 8,
            sub_x,
            sub_y,
            bit_depth: 10,
            ds_filter_index: 1,
            derived_alpha: false,
            alpha: 0,
            avail_u_chroma: true,
            avail_l_chroma: true,
            frame_w: 256,
            frame_h: 256,
            sb_top: 0,
        }
    }

    #[test]
    fn cfl_flat_luma_keeps_dc_and_gradient_follows_alpha() {
        for (sx, sy) in [(1, 1), (1, 0), (0, 0)] {
            let mut p = cfl_params(sx, sy);
            p.alpha = 64;
            let flat = |_: i32, _: i32| 300;
            let chroma = |_: i32, _: i32| 512;
            let mut pred = vec![512u16; 64];
            cfl(&mut pred, &p, &flat, &chroma).unwrap();
            assert!(pred.iter().all(|&v| v == 512), "{sx}{sy}");
            let ramp = |_: i32, x: i32| 100 + 2 * x;
            let mut pred = vec![512u16; 64];
            cfl(&mut pred, &p, &ramp, &chroma).unwrap();
            assert!(pred[7] > pred[0], "{sx}{sy}");
            p.alpha = -64;
            let mut neg = vec![512u16; 64];
            cfl(&mut neg, &p, &ramp, &chroma).unwrap();
            assert!(neg[7] < neg[0]);
        }
    }

    #[test]
    fn cfl_derived_alpha_tracks_a_linear_relation() {
        // 4:4:4, chroma = luma / 2 + 100 on the neighbours: the derived alpha is about 0.5.
        let luma = |_: i32, x: i32| 200 + 4 * x;
        let chroma = |_: i32, x: i32| 200 + 2 * x;
        let mut p = cfl_params(0, 0);
        p.derived_alpha = true;
        let mut pred = vec![300u16; 64];
        cfl(&mut pred, &p, &luma, &chroma).unwrap();
        assert!(pred[7] > pred[0]);
        let mut p = cfl_params(0, 0);
        p.avail_u_chroma = false;
        p.avail_l_chroma = false;
        p.derived_alpha = true;
        let mut pred = vec![300u16; 64];
        cfl(&mut pred, &p, &luma, &chroma).unwrap();
        // No neighbours: no correlation (alpha 0), the DC prediction is unchanged.
        assert!(pred.iter().all(|&v| v == 300));
        let mut bad = vec![0u16; 3];
        assert!(cfl(&mut bad, &cfl_params(1, 1), &luma, &chroma).is_err());
    }

    #[test]
    fn prepare_edges_cases() {
        let frame = |y: i32, x: i32| 10 * y + x;
        let mut p = EdgeParams {
            plane: 0,
            x: 16,
            y: 16,
            w: 8,
            h: 8,
            have_left: true,
            have_above: true,
            num4_above_right: 1,
            num4_below_left: 0,
            max_x: 1000,
            max_y: 1000,
            mrl_index: 0,
            sb_height: 64,
            use_dip: false,
            bit_depth: 10,
        };
        let e = prepare_edges(&p, &frame);
        assert_eq!(e.above.get(0), 10 * 15 + 16);
        assert_eq!(e.above.get(11), 10 * 15 + 27);
        // Above-right runs out after w + 4 * num4AboveRight samples: it repeats the last one.
        assert_eq!(e.above.get(12), e.above.get(11));
        assert_eq!(e.left.get(0), 10 * 16 + 15);
        assert_eq!(e.left.get(7), 10 * 23 + 15);
        assert_eq!(e.left.get(8), e.left.get(7));
        assert_eq!(e.above.get(-1), 10 * 15 + 15);
        p.have_left = false;
        let e = prepare_edges(&p, &frame);
        assert_eq!(e.left.get(0), frame(15, 16));
        assert_eq!(e.above.get(-1), frame(15, 16));
        p.have_above = false;
        let e = prepare_edges(&p, &frame);
        assert_eq!((e.left.get(3), e.above.get(3), e.above.get(-1)), (513, 511, 512));
        p.have_left = true;
        let e = prepare_edges(&p, &frame);
        assert_eq!(e.above.get(0), frame(16, 15));
        // MRL 2 reads two lines further out and widens the edge arrays.
        p.have_above = true;
        p.mrl_index = 2;
        p.y = 20;
        let e = prepare_edges(&p, &frame);
        assert_eq!(e.above.get(0), frame(20 - 1 - 2, 16));
        assert_eq!(e.above_sec.get(0), frame(19, 16));
        assert_eq!(e.left.get(0), frame(20, 16 - 1 - 2));
        // DIP reads only w + w / 4 samples.
        p.mrl_index = 0;
        p.use_dip = true;
        p.y = 16;
        let e = prepare_edges(&p, &frame);
        assert_eq!(e.above.get(9), frame(15, 25));
        assert_eq!(e.above.get(10), 0);
    }

    #[test]
    fn hostile_sizes_and_modes_never_panic() {
        let e = ramp_edges();
        for w in 0..=70usize {
            for h in [0usize, 1, 3, 4, 7, 8, 16, 33, 64, 65] {
                let _ = paeth(&e, w, h);
                let _ = dc(&e, true, true, w, h, 10);
                let _ = dc_subsampled(&e, true, false, w, h, 8);
                let _ = smooth(&e, SMOOTH_PRED, w, h);
                let _ = dip(&e, w, h, 5, true, 10);
                let mut pred = vec![0u16; 5];
                let _ = ibp_dc(&mut pred, &e, true, true, w, h);
                for mode in 0..=14u8 {
                    for delta in [-9, 0, 9] {
                        let mut p = dir(mode, w, h);
                        p.angle_delta = delta;
                        p.mrl_index = delta;
                        p.enable_intra_edge_filter = true;
                        p.enable_ibp = true;
                        p.mrl_sec_index = true;
                        let _ = directional(&mut e.clone(), &p);
                    }
                }
            }
        }
        let mut pred = vec![0u16; 64];
        let mut p = cfl_params(1, 1);
        p.start_x = -20;
        p.frame_w = 8;
        assert!(cfl(&mut pred, &p, &|_, _| 1 << 20, &|_, _| -5).is_ok());
        assert!(pred.iter().all(|&v| v < 1024));
    }
}
