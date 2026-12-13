// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//! Sample-level tools of the EVC Baseline decoder: dequantisation and inverse
//! transform (`xevd_itdq.c`), intra prediction (`xevd_ipred.c`), motion
//! compensation (`xevd_mc.c`), reconstruction (`xevd_recon.c`) and the
//! deblocking filter kernels (`xevd_df.c`).

use crate::tables::{DQ_SCALE_B, DQ_SCALE_MAIN, TM2, TM4, TM8, TM16, TM32, TM64};

/// Transform matrix entry `tm[row][col]` of the `n`-point DCT.
fn tm(n: usize, row: usize, col: usize) -> i64 {
    let v = match n {
        2 => TM2.get(row).and_then(|r| r.get(col)),
        4 => TM4.get(row).and_then(|r| r.get(col)),
        8 => TM8.get(row).and_then(|r| r.get(col)),
        16 => TM16.get(row).and_then(|r| r.get(col)),
        32 => TM32.get(row).and_then(|r| r.get(col)),
        _ => TM64.get(row).and_then(|r| r.get(col)),
    };
    i64::from(v.copied().unwrap_or(0))
}

/// Partial butterfly of `xevd_itx_pb*b`: even/odd decomposition with exact
/// 64-bit sums. `s[i]` is the coefficient of matrix row `i * stride`.
fn butterfly(n: usize, size: usize, stride: usize, s: &[i64], out: &mut [i64]) {
    if n == 2 {
        let (s0, s1) = (s.first().copied().unwrap_or(0), s.get(1).copied().unwrap_or(0));
        for (j, o) in out.iter_mut().enumerate().take(2) {
            *o = tm(size, 0, j) * s0 + tm(size, stride, j) * s1;
        }
        return;
    }
    let half = n / 2;
    let even: Vec<i64> = s.iter().step_by(2).copied().collect();
    let mut e = vec![0i64; half];
    butterfly(half, size, stride * 2, &even, &mut e);
    for k in 0..half {
        let mut o = 0i64;
        for i in (1..n).step_by(2) {
            o += tm(size, i * stride, k) * s.get(i).copied().unwrap_or(0);
        }
        let ek = e.get(k).copied().unwrap_or(0);
        if let Some(d) = out.get_mut(k) {
            *d = ek + o;
        }
        if let Some(d) = out.get_mut(n - 1 - k) {
            *d = ek - o;
        }
    }
}

/// `xevd_itrans`: column transform without rounding, then the row transform
/// with the final shift and 16-bit clipping. `coef` is `w × h`, row-major.
fn itrans(coef: &mut [i16], w: usize, h: usize, bit_depth: u32) {
    let shift = 7 + 12 - (bit_depth as i64 - 8);
    let add = 1i64 << (shift - 1);
    let mut tb = vec![0i32; w * h];
    let mut s = vec![0i64; h.max(w)];
    let mut out = vec![0i64; h.max(w)];
    for j in 0..w {
        for k in 0..h {
            s[k] = i64::from(coef.get(k * w + j).copied().unwrap_or(0));
        }
        butterfly(h, h, 1, &s[..h], &mut out[..h]);
        for k in 0..h {
            if let Some(t) = tb.get_mut(j * h + k) {
                *t = out[k] as i32;
            }
        }
    }
    for j in 0..h {
        for k in 0..w {
            s[k] = i64::from(tb.get(k * h + j).copied().unwrap_or(0));
        }
        butterfly(w, w, 1, &s[..w], &mut out[..w]);
        for k in 0..w {
            if let Some(c) = coef.get_mut(j * w + k) {
                *c = ((out[k] + add) >> shift).clamp(-32768, 32767) as i16;
            }
        }
    }
}

/// `xevd_itdq`: dequantise and inverse-transform one `w × h` block in place.
pub(crate) fn itdq(coef: &mut [i16], log2_w: u32, log2_h: u32, qp: i32, bit_depth: u32, iqt: bool, ats: Option<u8>) {
    let qp = qp.max(0);
    let scale = i64::from(if iqt { DQ_SCALE_MAIN } else { DQ_SCALE_B }[(qp % 6) as usize]) << (qp / 6).min(20);
    let log2_size = ((log2_w + log2_h) >> 1) as i64;
    let odd = (log2_w + log2_h) & 1 == 1;
    let tr_shift = 15 - bit_depth as i64 - log2_size;
    let shift = 20 - 14 - tr_shift + if odd { 8 } else { 0 };
    let ns_scale: i64 = if odd { 181 } else { 1 };
    let offset = if shift <= 0 { 0 } else { 1i64 << (shift - 1) };
    let n = 1usize << (log2_w + log2_h);
    for c in coef.iter_mut().take(n) {
        let lev = (i64::from(*c) * (scale * ns_scale) + offset) >> shift.max(0);
        *c = lev.clamp(-32768, 32767) as i16;
    }
    if let Some(mode) = ats {
        itrans_ats(coef, 1 << log2_w, 1 << log2_h, mode, bit_depth);
    } else if iqt {
        itrans_iqt(coef, 1 << log2_w, 1 << log2_h, bit_depth);
    } else {
        itrans(coef, 1 << log2_w, 1 << log2_h, bit_depth);
    }
}

/// `xevdm_init_multi_tbl`: the DST-VII (0) and DCT-VIII (1) matrices of 4, 8, 16 and 32 points,
/// `tbl[kind][log2 - 2][k * n + j]`.
fn ats_tables() -> &'static [Vec<Vec<i16>>; 2] {
    static T: std::sync::OnceLock<[Vec<Vec<i16>>; 2]> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut out = [Vec::new(), Vec::new()];
        for log2 in 2..=5u32 {
            let c = 1usize << log2;
            let s = (c as f64).sqrt() * 64.0;
            let mut dst = vec![0i16; c * c];
            let mut dct = vec![0i16; c * c];
            let norm = (2.0 / (c as f64 + 0.5)).sqrt();
            let round = |v: f64| (s * v + if v > 0.0 { 0.5 } else { -0.5 }) as i16;
            for k in 0..c {
                for n in 0..c {
                    let (kf, nf, cf) = (k as f64, n as f64, c as f64);
                    let v = (std::f64::consts::PI * (kf + 0.5) * (nf + 0.5) / (cf + 0.5)).cos() * norm;
                    dct[k * c + n] = round(v);
                    let v = (std::f64::consts::PI * (kf + 0.5) * (nf + 1.0) / (cf + 0.5)).sin() * norm;
                    dst[k * c + n] = round(v);
                }
            }
            out[0].push(dst);
            out[1].push(dct);
        }
        out
    })
}

/// `xevdm_it_MxN_ats_intra`: `mode` is `(hor << 1) | ver`, 0 = DST-VII, 1 = DCT-VIII.
fn itrans_ats(coef: &mut [i16], w: usize, h: usize, mode: u8, bit_depth: u32) {
    let tables = ats_tables();
    let pick =
        |kind: u8, n: usize| -> &[i16] { tables.get(usize::from(kind & 1)).and_then(|t| t.get(n.trailing_zeros() as usize - 2)).map_or(&[], |v| v.as_slice()) };
    let (th, tv) = (pick(mode >> 1, w), pick(mode & 1, h));
    let stage = |src: &[i16], dst: &mut [i16], tm: &[i16], n: usize, line: usize, shift: i64| {
        let add = 1i64 << (shift - 1);
        for i in 0..line {
            for j in 0..n {
                let mut sum = 0i64;
                for k in 0..n {
                    sum += i64::from(src.get(k * line + i).copied().unwrap_or(0)) * i64::from(tm.get(k * n + j).copied().unwrap_or(0));
                }
                if let Some(d) = dst.get_mut(i * n + j) {
                    *d = ((sum + add) >> shift).clamp(-32768, 32767) as i16;
                }
            }
        }
    };
    let mut t = vec![0i16; w * h];
    stage(coef, &mut t, tv, h, w, 7);
    stage(&t, coef, th, w, h, 20 - i64::from(bit_depth));
}

/// `xevdm_itrans` with `tool_iqt`: both stages round and clip to 16 bits
/// (`xevdm_itx_pb*`, shifts 7 and `12 - (bit_depth - 8)`).
fn itrans_iqt(coef: &mut [i16], w: usize, h: usize, bit_depth: u32) {
    let stage = |src: &[i16], dst: &mut [i16], n: usize, line: usize, shift: i64| {
        let add = 1i64 << (shift - 1);
        let mut s = vec![0i64; n];
        let mut out = vec![0i64; n];
        for j in 0..line {
            for (k, v) in s.iter_mut().enumerate() {
                *v = i64::from(src.get(k * line + j).copied().unwrap_or(0));
            }
            butterfly(n, n, 1, &s, &mut out);
            for (k, o) in out.iter().enumerate() {
                if let Some(d) = dst.get_mut(j * n + k) {
                    *d = ((o + add) >> shift).clamp(-32768, 32767) as i16;
                }
            }
        }
    };
    let mut t = vec![0i16; w * h];
    stage(coef, &mut t, h, w, 7);
    stage(&t, coef, w, h, 12 - (i64::from(bit_depth) - 8));
}

/// `xevd_recon`: adds the residual (16-bit wrap as in the reference) and clips.
pub(crate) fn recon(coef: Option<&[i16]>, pred: &[i16], w: usize, h: usize, dst: &mut [u16], stride: usize, bit_depth: u32) {
    let max = (1i32 << bit_depth) - 1;
    for i in 0..h {
        for j in 0..w {
            let p = pred.get(i * w + j).copied().unwrap_or(0);
            let v = match coef {
                Some(c) => i32::from(c.get(i * w + j).copied().unwrap_or(0).wrapping_add(p)),
                None => i32::from(p),
            };
            if let Some(d) = dst.get_mut(i * stride + j) {
                *d = v.clamp(0, max) as u16;
            }
        }
    }
}

/// `xevdm_recon` with `ats_inter_info`: the residual `coef` covers one part of the block only.
pub(crate) fn recon_ats(coef: &[i16], pred: &[i16], w: usize, h: usize, dst: &mut [u16], stride: usize, bit_depth: u32, info: u8) {
    let max = (1i32 << bit_depth) - 1;
    let idx = info & 0xf;
    let pos = (info >> 4) & 0xf;
    let horizontal = idx == 2 || idx == 4;
    let quad = idx == 3 || idx == 4;
    let dim = if horizontal { h } else { w };
    let part = if quad { dim / 4 } else { dim / 2 };
    let first = if pos == 0 { part } else { dim - part };
    for i in 0..h {
        for j in 0..w {
            let r = if horizontal {
                if (pos == 0 && i < first) || (pos == 1 && i >= first) {
                    coef.get((if pos == 0 { i } else { i - first }) * w + j).copied().unwrap_or(0)
                } else {
                    0
                }
            } else if (pos == 0 && j < first) || (pos == 1 && j >= first) {
                coef.get(i * part + if pos == 0 { j } else { j - first }).copied().unwrap_or(0)
            } else {
                0
            };
            let v = i32::from(r.wrapping_add(pred.get(i * w + j).copied().unwrap_or(0)));
            if let Some(d) = dst.get_mut(i * stride + j) {
                *d = v.clamp(0, max) as u16;
            }
        }
    }
}

// ---------------------------------------------------------------- intra

pub(crate) const IPD_DC: u8 = 0;
pub(crate) const IPD_HOR: u8 = 1;
pub(crate) const IPD_VER: u8 = 2;
pub(crate) const IPD_UL: u8 = 3;
pub(crate) const IPD_UR: u8 = 4;

/// Neighbouring samples of a block: `left[k]` is the sample at row `k - 1`
/// left of the block (so `left[0]` is the top-left corner), `up[k]` the sample
/// at column `k - 1` above it.
pub(crate) struct Nbr {
    pub(crate) left: Vec<i32>,
    pub(crate) up: Vec<i32>,
    /// Samples right of the block (`right[0]` is the corner `right[-1]`); empty without split unit coding order.
    pub(crate) right: Vec<i32>,
}

/// `xevd_ipred_b` / `xevd_ipred_uv_b` for the five Baseline modes.
pub(crate) fn ipred(nb: &Nbr, mode: u8, w: usize, h: usize, dst: &mut [i16]) {
    let le = |k: isize| nb.left.get((k + 1) as usize).copied().unwrap_or(0);
    let up = |k: isize| nb.up.get((k + 1) as usize).copied().unwrap_or(0);
    let mut put = |i: usize, j: usize, v: i32| {
        if let Some(d) = dst.get_mut(i * w + j) {
            *d = v as i16;
        }
    };
    match mode {
        IPD_VER => {
            for i in 0..h {
                for j in 0..w {
                    put(i, j, up(j as isize));
                }
            }
        }
        IPD_HOR => {
            for i in 0..h {
                for j in 0..w {
                    put(i, j, le(i as isize));
                }
            }
        }
        IPD_DC => {
            let mut dc: i32 = 0;
            for i in 0..h {
                dc += le(i as isize);
            }
            for j in 0..w {
                dc += up(j as isize);
            }
            let dc = (dc + w as i32) >> (w.trailing_zeros() + 1);
            for i in 0..h {
                for j in 0..w {
                    put(i, j, dc);
                }
            }
        }
        IPD_UL => {
            for i in 0..h {
                for j in 0..w {
                    let diag = i as isize - j as isize;
                    let v = if diag > 0 {
                        le(diag - 1)
                    } else if diag == 0 {
                        up(-1)
                    } else {
                        up(-diag - 1)
                    };
                    put(i, j, v);
                }
            }
        }
        IPD_UR => {
            for i in 0..h {
                for j in 0..w {
                    let k = (i + j + 1) as isize;
                    put(i, j, (up(k) + le(k)) >> 1);
                }
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- motion

const MC_L: [[i32; 8]; 4] = [[0, 0, 0, 64, 0, 0, 0, 0], [0, 1, -5, 52, 20, -5, 1, 0], [0, 2, -10, 40, 40, -10, 2, 0], [0, 1, -5, 20, 52, -5, 1, 0]];
const MC_C: [[i32; 4]; 8] =
    [[0, 64, 0, 0], [-2, 58, 10, -2], [-4, 52, 20, -4], [-6, 46, 30, -6], [-8, 40, 40, -8], [-6, 30, 46, -6], [-4, 20, 52, -4], [-2, 10, 58, -2]];

/// `tbl_mc_l_coeff_main` / `tbl_mc_c_coeff_main`: the interpolation filters of the Main profile with
/// `admvp` (indexed by the 1/16 and 1/32 sample phase).
const MC_L_MAIN: [[i32; 8]; 16] = [
    [0, 0, 0, 64, 0, 0, 0, 0],
    [0, 1, -3, 63, 4, -2, 1, 0],
    [-1, 2, -5, 62, 8, -3, 1, 0],
    [-1, 3, -8, 60, 13, -4, 1, 0],
    [-1, 4, -10, 58, 17, -5, 1, 0],
    [-1, 4, -11, 52, 26, -8, 3, -1],
    [-1, 3, -9, 47, 31, -10, 4, -1],
    [-1, 4, -11, 45, 34, -10, 4, -1],
    [-1, 4, -11, 40, 40, -11, 4, -1],
    [-1, 4, -10, 34, 45, -11, 4, -1],
    [-1, 4, -10, 31, 47, -9, 3, -1],
    [-1, 3, -8, 26, 52, -11, 4, -1],
    [0, 1, -5, 17, 58, -10, 4, -1],
    [0, 1, -4, 13, 60, -8, 3, -1],
    [0, 1, -3, 8, 62, -5, 2, -1],
    [0, 1, -2, 4, 63, -3, 1, 0],
];
const MC_C_MAIN: [[i32; 4]; 32] = [
    [0, 64, 0, 0],
    [-1, 63, 2, 0],
    [-2, 62, 4, 0],
    [-2, 60, 7, -1],
    [-2, 58, 10, -2],
    [-3, 57, 12, -2],
    [-4, 56, 14, -2],
    [-4, 55, 15, -2],
    [-4, 54, 16, -2],
    [-5, 53, 18, -2],
    [-6, 52, 20, -2],
    [-6, 49, 24, -3],
    [-6, 46, 28, -4],
    [-5, 44, 29, -4],
    [-4, 42, 30, -4],
    [-4, 39, 33, -4],
    [-4, 36, 36, -4],
    [-4, 33, 39, -4],
    [-4, 30, 42, -4],
    [-4, 29, 44, -5],
    [-4, 28, 46, -6],
    [-3, 24, 49, -6],
    [-2, 20, 52, -6],
    [-2, 18, 53, -5],
    [-2, 16, 54, -4],
    [-2, 15, 55, -4],
    [-2, 14, 56, -4],
    [-2, 12, 57, -3],
    [-2, 10, 58, -2],
    [-1, 7, 60, -2],
    [0, 4, 62, -2],
    [0, 2, 63, -1],
];

/// A reference plane: samples outside `w × h` repeat the edge, which is what
/// the padded pictures of the reference decoder contain.
pub(crate) struct RefPlane<'a> {
    pub(crate) data: &'a [u16],
    pub(crate) stride: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
}

impl RefPlane<'_> {
    pub(crate) fn sample(&self, x: i64, y: i64) -> u16 {
        self.at(x, y) as u16
    }

    fn at(&self, x: i64, y: i64) -> i32 {
        let x = x.clamp(0, self.w as i64 - 1) as usize;
        let y = y.clamp(0, self.h as i64 - 1) as usize;
        i32::from(self.data.get(y * self.stride + x).copied().unwrap_or(0))
    }
}

/// Interpolates a `w × h` block. `gx`, `gy` are positions in 1/`1 << frac_bits`
/// sample units; `fx`, `fy` select the filtered paths as the reference decoder
/// does (from the unclipped motion vector).
#[allow(clippy::too_many_arguments)]
fn mc(rp: &RefPlane<'_>, gx: i64, gy: i64, frac_bits: u32, fx: bool, fy: bool, w: usize, h: usize, bit_depth: u32, pred: &mut [i16], luma: bool, main: bool) {
    let max = (1i32 << bit_depth) - 1;
    let mask = (1i64 << frac_bits) - 1;
    let (ix, iy) = (gx >> frac_bits, gy >> frac_bits);
    let (dx, dy) = ((gx & mask) as usize, (gy & mask) as usize);
    let taps: usize = if luma { 8 } else { 4 };
    let back = if luma { 3 } else { 1 };
    let coef = |d: usize| -> [i32; 8] {
        let mut c = [0i32; 8];
        if luma {
            let r = if main { MC_L_MAIN.get(d) } else { MC_L.get(d / 4) };
            if let Some(r) = r {
                c = *r;
            }
        } else if let Some(r) = if main { MC_C_MAIN.get(d) } else { MC_C.get(d / 4) } {
            c[..4].copy_from_slice(r);
        }
        c
    };
    let cx = coef(dx);
    let cy = coef(dy);
    let mut put = |i: usize, j: usize, v: i32| {
        if let Some(p) = pred.get_mut(i * w + j) {
            *p = v.clamp(0, max) as i16;
        }
    };
    match (fx, fy) {
        (false, false) => {
            for i in 0..h {
                for j in 0..w {
                    put(i, j, rp.at(ix + j as i64, iy + i as i64));
                }
            }
        }
        (true, false) => {
            for i in 0..h {
                for j in 0..w {
                    let mut s = 0i32;
                    for (t, c) in cx.iter().enumerate().take(taps) {
                        s += c * rp.at(ix - back + (j + t) as i64, iy + i as i64);
                    }
                    put(i, j, s >> 6);
                }
            }
        }
        (false, true) => {
            for i in 0..h {
                for j in 0..w {
                    let mut s = 0i32;
                    for (t, c) in cy.iter().enumerate().take(taps) {
                        s += c * rp.at(ix + j as i64, iy - back + (i + t) as i64);
                    }
                    put(i, j, s >> 6);
                }
            }
        }
        (true, true) => {
            let shift1 = (bit_depth as i32 - 8).min(4);
            let shift2 = (20 - bit_depth as i32).max(8);
            let offset2 = 1i32 << (shift2 - 1);
            let rows = h + taps - 1;
            let mut buf = vec![0i16; rows * w];
            for i in 0..rows {
                for j in 0..w {
                    let mut s = 0i32;
                    for (t, c) in cx.iter().enumerate().take(taps) {
                        s += c * rp.at(ix - back + (j + t) as i64, iy - back + i as i64);
                    }
                    if let Some(b) = buf.get_mut(i * w + j) {
                        *b = (s >> shift1) as i16;
                    }
                }
            }
            for i in 0..h {
                for j in 0..w {
                    let mut s = 0i32;
                    for (t, c) in cy.iter().enumerate().take(taps) {
                        s += c * i32::from(buf.get((i + t) * w + j).copied().unwrap_or(0));
                    }
                    put(i, j, (s + offset2) >> shift2);
                }
            }
        }
    }
}

/// Interpolation at a position in 1/16 (luma) or 1/32 (chroma) sample units with the filtered
/// paths chosen from the fractional part, as the DMVR motion compensation does.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mc_frac(rp: &RefPlane<'_>, gx: i64, gy: i64, luma: bool, w: usize, h: usize, bit_depth: u32, pred: &mut [i16]) {
    let bits = if luma { 4 } else { 5 };
    let mask = (1i64 << bits) - 1;
    mc(rp, gx, gy, bits, gx & mask != 0, gy & mask != 0, w, h, bit_depth, pred, luma, true);
}

/// Affine sub-block interpolation (`xevd_mc_l` / `xevd_mc_c` with 1/16 positions): the filtered
/// paths follow the unclipped vector `ori`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mc_affine(rp: &RefPlane<'_>, gx: i64, gy: i64, ori: [i32; 2], luma: bool, w: usize, h: usize, bit_depth: u32, pred: &mut [i16]) {
    let bits = if luma { 4 } else { 5 };
    let mask = (1i32 << bits) - 1;
    mc(rp, gx, gy, bits, ori[0] & mask != 0, ori[1] & mask != 0, w, h, bit_depth, pred, luma, true);
}

/// Bilinear luma interpolation (`xevdm_bl_mc_l`) at a position in 1/16 sample units.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bl_luma(rp: &RefPlane<'_>, gx: i64, gy: i64, w: usize, h: usize, bit_depth: u32, out: &mut [i32]) {
    let max = (1i32 << bit_depth) - 1;
    let (ix, iy) = (gx >> 4, gy >> 4);
    let (dx, dy) = ((gx & 15) as i32, (gy & 15) as i32);
    // Phase `n` of 16 of the reference decoder's table is `{64 - 4 n, 4 n}`.
    let (cx, cy) = ([64 - 4 * dx, 4 * dx], [64 - 4 * dy, 4 * dy]);
    let fx = dx != 0;
    let fy = dy != 0;
    let shift1 = (bit_depth as i32 - 8).min(4);
    let shift2 = (20 - bit_depth as i32).max(8);
    let offset2 = 1i32 << (shift2 - 1);
    for i in 0..h {
        for j in 0..w {
            let (px, py) = (ix + j as i64, iy + i as i64);
            let v = match (fx, fy) {
                (false, false) => rp.at(px, py),
                (true, false) => ((cx[0] * rp.at(px, py) + cx[1] * rp.at(px + 1, py)) >> 6).clamp(0, max),
                (false, true) => ((cy[0] * rp.at(px, py) + cy[1] * rp.at(px, py + 1)) >> 6).clamp(0, max),
                (true, true) => {
                    let row = |yy: i64| (cx[0] * rp.at(px, yy) + cx[1] * rp.at(px + 1, yy)) >> shift1;
                    ((cy[0] * row(py) + cy[1] * row(py + 1) + offset2) >> shift2).clamp(0, max)
                }
            };
            if let Some(o) = out.get_mut(i * w + j) {
                *o = v;
            }
        }
    }
}

/// Luma motion compensation (`xevd_mc_l`): `qx`, `qy` is the clipped block
/// position in quarter samples, `mv` the unclipped motion vector.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mc_luma(rp: &RefPlane<'_>, qx: i64, qy: i64, mv: [i16; 2], w: usize, h: usize, bit_depth: u32, main: bool, pred: &mut [i16]) {
    let fx = mv[0] & 3 != 0;
    let fy = mv[1] & 3 != 0;
    mc(rp, qx << 2, qy << 2, 4, fx, fy, w, h, bit_depth, pred, true, main);
}

/// 4:2:0 chroma motion compensation (`xevd_mc_c`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn mc_chroma(rp: &RefPlane<'_>, qx: i64, qy: i64, mv: [i16; 2], w: usize, h: usize, bit_depth: u32, main: bool, pred: &mut [i16]) {
    let fx = mv[0] & 7 != 0;
    let fy = mv[1] & 7 != 0;
    mc(rp, qx << 2, qy << 2, 5, fx, fy, w, h, bit_depth, pred, false, main);
}

// ---------------------------------------------------------------- deblocking

/// One luma edge segment of four samples (`deblock_scu_hor/ver`). `at(k, i)`
/// addresses sample `k` (−2..=1 across the edge) of line `i`.
pub(crate) fn deblock_luma(plane: &mut [u16], idx: impl Fn(isize, usize) -> Option<usize>, st: i32, bd: u32) {
    let max = (1i32 << bd) - 1;
    for i in 0..4 {
        let (Some(ia), Some(ib), Some(ic), Some(id)) = (idx(-2, i), idx(-1, i), idx(0, i), idx(1, i)) else {
            continue;
        };
        let get = |k: usize| i32::from(plane.get(k).copied().unwrap_or(0));
        let (a, b, c, d) = (get(ia), get(ib), get(ic), get(id));
        let dd = i32::from(((a - (b << 2) + (c << 2) - d) / 8) as i16);
        let abs_d = dd.abs();
        let t16 = ((abs_d - st) << 1).max(0);
        let clip = (abs_d - t16).max(0);
        let d1 = if dd < 0 { -clip } else { clip };
        let clip2 = clip >> 1;
        let d2 = ((a - d) / 4).clamp(-clip2, clip2);
        let vals = [(ia, a - d2), (ib, b + d1), (ic, c - d1), (id, d + d2)];
        for (k, v) in vals {
            if let Some(p) = plane.get_mut(k) {
                *p = (i32::from(v as i16)).clamp(0, max) as u16;
            }
        }
    }
}

/// One chroma edge segment of `n` samples: only the two samples next to the
/// edge change.
pub(crate) fn deblock_chroma(plane: &mut [u16], idx: impl Fn(isize, usize) -> Option<usize>, n: usize, st: i32, bd: u32) {
    let max = (1i32 << bd) - 1;
    for i in 0..n {
        let (Some(ia), Some(ib), Some(ic), Some(id)) = (idx(-2, i), idx(-1, i), idx(0, i), idx(1, i)) else {
            continue;
        };
        let get = |k: usize| i32::from(plane.get(k).copied().unwrap_or(0));
        let (a, b, c, d) = (get(ia), get(ib), get(ic), get(id));
        let dd = i32::from(((a - (b << 2) + (c << 2) - d) / 8) as i16);
        let abs_d = dd.abs();
        let t16 = ((abs_d - st) << 1).max(0);
        let clip = (abs_d - t16).max(0);
        let d1 = if dd < 0 { -clip } else { clip };
        for (k, v) in [(ib, b + d1), (ic, c - d1)] {
            if let Some(p) = plane.get_mut(k) {
                *p = (i32::from(v as i16)).clamp(0, max) as u16;
            }
        }
    }
}

// ------------------------------------------------- extended intra (EIPD)

pub(crate) const MODE_DC: u8 = 0;
pub(crate) const MODE_PLN: u8 = 1;
pub(crate) const MODE_BI: u8 = 2;
pub(crate) const MODE_VER: u8 = 12;
pub(crate) const MODE_HOR: u8 = 24;

const DXDY: [[i32; 2]; 33] = [
    [0, 0],
    [0, 0],
    [0, 0],
    [2816, 372],
    [2048, 512],
    [1408, 744],
    [1024, 1024],
    [744, 1408],
    [512, 2048],
    [372, 2816],
    [256, 4096],
    [128, 8192],
    [0, 0],
    [128, 8192],
    [256, 4096],
    [372, 2816],
    [512, 2048],
    [744, 1408],
    [1024, 1024],
    [1408, 744],
    [2048, 512],
    [2816, 372],
    [4096, 256],
    [8192, 128],
    [0, 0],
    [8192, 128],
    [4096, 256],
    [2816, 372],
    [2048, 512],
    [1408, 744],
    [1024, 1024],
    [744, 1408],
    [512, 2048],
];

/// `xevd_get_dc`.
fn get_dc(numerator: i32, w: usize, h: usize) -> i32 {
    const LUT: [i32; 8] = [2048, 1365, 819, 455, 241, 124, 63, 32];
    let (lw, lh) = (w.trailing_zeros() as i32, h.trailing_zeros() as i32);
    let (basic, asp) = if lw > lh { (lh, lw - lh) } else { (lw, lh - lw) };
    (numerator * LUT.get(asp as usize).copied().unwrap_or(32)) >> (basic + 12)
}

/// `xevdm_ipred`; `lr` is `avail_lr` (1 = left, 2 = right, 3 = both neighbours coded).
pub(crate) fn ipred_main(nb: &Nbr, mode: u8, w: usize, h: usize, bit_depth: u32, lr: u8, dst: &mut [i16]) {
    const MULTI_W: [i32; 8] = [2048, 1365, 819, 455, 241, 124, 63, 32];
    let le = |k: isize| nb.left.get((k + 1) as usize).copied().unwrap_or(0);
    let up = |k: isize| nb.up.get((k + 1) as usize).copied().unwrap_or(0);
    let ri = |k: isize| nb.right.get((k + 1) as usize).copied().unwrap_or(0);
    let maxv = (1i32 << bit_depth) - 1;
    let mut put = |i: usize, j: usize, v: i32| {
        if let Some(d) = dst.get_mut(i * w + j) {
            *d = v as i16;
        }
    };
    let (lw, lh) = (w.trailing_zeros() as usize, h.trailing_zeros() as usize);
    match mode {
        MODE_VER => {
            for i in 0..h {
                for j in 0..w {
                    put(i, j, up(j as isize));
                }
            }
        }
        MODE_HOR => {
            for i in 0..h {
                for j in 0..w {
                    let v = match lr {
                        3 => ((le(i as isize) * (w - j) as i32 + ri(i as isize) * (j as i32 + 1) + (w >> 1) as i32) * MULTI_W[lw.min(7)]) >> 12,
                        2 => ri(i as isize),
                        _ => le(i as isize),
                    };
                    put(i, j, v);
                }
            }
        }
        MODE_DC => {
            let mut dc = 0i32;
            let dc = match lr {
                3 => {
                    for i in 0..h {
                        dc += le(i as isize) + ri(i as isize);
                    }
                    for j in 0..w {
                        dc += up(j as isize);
                    }
                    get_dc(dc + ((w + h + h) >> 1) as i32, w, h << 1)
                }
                _ => {
                    for i in 0..h {
                        dc += if lr == 2 { ri(i as isize) } else { le(i as isize) };
                    }
                    for j in 0..w {
                        dc += up(j as isize);
                    }
                    get_dc(dc + ((w + h) >> 1) as i32, w, h)
                }
            };
            for i in 0..h {
                for j in 0..w {
                    put(i, j, dc);
                }
            }
        }
        MODE_PLN => {
            const IM: [i32; 6] = [13, 17, 5, 11, 23, 47];
            const IS: [i32; 6] = [7, 10, 11, 15, 19, 23];
            let (w2, h2) = ((w >> 1) as isize, (h >> 1) as isize);
            let iw = lw.saturating_sub(2).min(5);
            let ih = lh.saturating_sub(2).min(5);
            let (mut coef_h, mut coef_v) = (0i32, 0i32);
            if lr & 2 != 0 {
                for x in 1..=w2 {
                    coef_h += x as i32 * (up(w2 - x) - up(w2 + x));
                }
                for y in 1..=h2 {
                    coef_v += y as i32 * (ri(h2 - 1 + y) - ri(h2 - 1 - y));
                }
                let a = (ri(h as isize - 1) + up(0)) << 4;
                let b = ((coef_h << 5) * IM[iw] + (1 << (IS[iw] - 1))) >> IS[iw];
                let c = ((coef_v << 5) * IM[ih] + (1 << (IS[ih] - 1))) >> IS[ih];
                let mut temp = a - (h2 as i32 - 1) * c - (w2 as i32 - 1) * b + 16;
                for y in 0..h {
                    let mut t2 = temp;
                    for x in (0..w).rev() {
                        put(y, x, (t2 >> 5).clamp(0, maxv));
                        t2 += b;
                    }
                    temp += c;
                }
                return;
            }
            for x in 1..=w2 {
                coef_h += x as i32 * (up(w2 - 1 + x) - up(w2 - 1 - x));
            }
            for y in 1..=h2 {
                coef_v += y as i32 * (le(h2 - 1 + y) - le(h2 - 1 - y));
            }
            let a = (le(h as isize - 1) + up(w as isize - 1)) << 4;
            let b = ((coef_h << 5) * IM[iw] + (1 << (IS[iw] - 1))) >> IS[iw];
            let c = ((coef_v << 5) * IM[ih] + (1 << (IS[ih] - 1))) >> IS[ih];
            let mut temp = a - (h2 as i32 - 1) * c - (w2 as i32 - 1) * b + 16;
            for y in 0..h {
                let mut t2 = temp;
                for x in 0..w {
                    put(y, x, (t2 >> 5).clamp(0, maxv));
                    t2 += b;
                }
                temp += c;
            }
        }
        MODE_BI => {
            const WC: [i32; 6] = [-1, 341, 205, 114, 60, 31];
            let (ix, iy) = (lw as i32, lh as i32);
            let ishift = ix.min(iy);
            let ixy = ix + iy + 1;
            let offset = 1i32 << (ix + iy);
            let wc = WC.get((ix - iy).unsigned_abs() as usize).copied().unwrap_or(31);
            if lr == 3 {
                let multi_w = MULTI_W[lw.min(7)];
                let mut tmp_row = vec![0i32; w * h];
                for y in 0..h {
                    for x in 0..w {
                        tmp_row[y * w + x] = ((le(y as isize) * (w - x) as i32 + ri(y as isize) * (x as i32 + 1) + (w >> 1) as i32) * multi_w) >> 12;
                    }
                }
                for x in 0..w {
                    for y in 0..h {
                        let tmp = (up(x as isize) * (h - 1 - y) as i32 + tmp_row[(h - 1) * w + x] * (y as i32 + 1) + (h >> 1) as i32) >> lh;
                        put(y, x, (tmp_row[y * w + x] + tmp + 1) >> 1);
                    }
                }
                return;
            }
            if lr == 2 {
                let a = up(-1);
                let b = ri(h as isize);
                let c = if w == h { (a + b + 1) >> 1 } else { (((a << ix) + (b << iy)) * wc + (1 << (ishift + 9))) >> (ishift + 10) };
                let wt = (c << 1) - a - b;
                let mut ref_up: Vec<i32> = (0..w).map(|x| up(x as isize)).collect();
                let up_d: Vec<i32> = ref_up.iter().map(|&v| b - v).collect();
                for v in &mut ref_up {
                    *v <<= iy;
                }
                for y in 0..h {
                    let r = ri(y as isize);
                    let ri_d = a - r;
                    let mut predx = r << ix;
                    let wy = y as i32 * wt;
                    let mut wxy = 0i32;
                    for x in (0..w).rev() {
                        predx += ri_d;
                        ref_up[x] += up_d[x];
                        put(y, x, (((predx << iy) + (ref_up[x] << ix) + wxy + offset) >> ixy).clamp(0, maxv));
                        wxy += wy;
                    }
                }
                return;
            }
            let a = up(w as isize);
            let b = le(h as isize);
            let c = if w == h { (a + b + 1) >> 1 } else { (((a << ix) + (b << iy)) * wc + (1 << (ishift + 9))) >> (ishift + 10) };
            let wt = (c << 1) - a - b;
            let mut ref_up: Vec<i32> = (0..w).map(|x| up(x as isize)).collect();
            let up_d: Vec<i32> = ref_up.iter().map(|&v| b - v).collect();
            for v in &mut ref_up {
                *v <<= iy;
            }
            for y in 0..h {
                let l = le(y as isize);
                let le_d = a - l;
                let mut predx = l << ix;
                let wy = y as i32 * wt;
                let mut wxy = 0i32;
                for x in 0..w {
                    predx += le_d;
                    ref_up[x] += up_d[x];
                    put(y, x, (((predx << iy) + (ref_up[x] << ix) + wxy + offset) >> ixy).clamp(0, maxv));
                    wxy += wy;
                }
            }
        }
        _ => {
            let mt = DXDY.get(usize::from(mode)).copied().unwrap_or([0, 0]);
            let (pos_min, pos_max) = (-1isize, (w + h) as isize - 1);
            let adi = |off: i32| -> [i32; 4] {
                let o = off;
                [32 - o, 64 - o, 32 + o, o]
            };
            let dxy_pos = (MODE_VER..=MODE_HOR).contains(&mode);
            let lr_r = lr & 2 != 0;
            let wi = w as i32;
            for j in 0..h as i32 {
                for i in 0..wi {
                    let rp = |m: i32, d: i32| -> (i32, i32) {
                        let o = (d * m) >> 10;
                        (o, ((d * m) >> 5) - (o << 5))
                    };
                    // (position along the reference line, offset, reference line: 0 up, 1 left, 2 right)
                    let (pos, off, line) = if mode < MODE_VER {
                        let (t_dx, off) = rp(mt[0], j + 1);
                        if lr_r && i >= wi - t_dx {
                            let (t_dy, off2) = rp(mt[1], wi - i);
                            (j - t_dy, off2, 2)
                        } else {
                            (i + t_dx, off, 0)
                        }
                    } else if mode > MODE_HOR {
                        if lr_r {
                            let (t_dy, off) = rp(mt[1], wi - i);
                            if j < t_dy {
                                let (t_dx, off2) = rp(mt[0], wi - i);
                                (i + t_dx, off2, 0)
                            } else {
                                (j - t_dy, off, 2)
                            }
                        } else {
                            let (t_dy, off) = rp(mt[1], i + 1);
                            (j + t_dy, off, 1)
                        }
                    } else {
                        let (t_dy, off) = rp(mt[1], i + 1);
                        if j < t_dy {
                            let (t_dx, off2) = rp(mt[0], j + 1);
                            (i - t_dx, off2, 0)
                        } else if lr == 2 {
                            let (t_dy2, off2) = rp(mt[1], wi - i);
                            (j + t_dy2, off2, 2)
                        } else {
                            (j - t_dy, off, 1)
                        }
                    };
                    let fwd = if line == 2 { dxy_pos } else { !dxy_pos };
                    let (n1, n, p2) = if fwd { (pos - 1, pos + 1, pos + 2) } else { (pos + 1, pos - 1, pos - 2) };
                    let cl = |v: i32| (v as isize).clamp(pos_min, pos_max);
                    let s = |k: i32| match line {
                        0 => up(cl(k)),
                        1 => le(cl(k)),
                        _ => ri(cl(k)),
                    };
                    let f = adi(off);
                    let v = (s(n1) * f[0] + s(pos) * f[1] + s(n) * f[2] + s(p2) * f[3] + 64) >> 7;
                    put(j as usize, i as usize, v.clamp(0, maxv));
                }
            }
        }
    }
}

/// `xevdm_ipred_uv`: chroma modes 0 = DM, 1 = bilinear, 2 = DC, 3 = horizontal, 4 = vertical.
pub(crate) fn ipred_uv_main(nb: &Nbr, mode_c: u8, mode_l: u8, w: usize, h: usize, bit_depth: u32, lr: u8, dst: &mut [i16]) {
    let conv = matches!(mode_l, MODE_VER | MODE_HOR | MODE_DC | MODE_BI);
    let mode_c = if mode_c == 0 && conv { l2c(mode_l) } else { mode_c };
    let m = match mode_c {
        0 => mode_l,
        1 => MODE_BI,
        2 => MODE_DC,
        3 => MODE_HOR,
        _ => MODE_VER,
    };
    ipred_main(nb, m, w, h, bit_depth, lr, dst);
}

/// `XEVD_IPRED_CONV_L2C`.
pub(crate) fn l2c(mode: u8) -> u8 {
    match mode {
        MODE_VER => 4,
        MODE_HOR => 3,
        MODE_DC => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The butterfly equals the plain matrix product, which is what the
    /// Baseline transform is defined as.
    #[test]
    fn butterfly_matches_matrix_product() {
        for n in [2usize, 4, 8, 16, 32, 64] {
            let s: Vec<i64> = (0..n as i64).map(|i| (i * 37 % 23) - 11).collect();
            let mut out = vec![0i64; n];
            butterfly(n, n, 1, &s, &mut out);
            for (j, &o) in out.iter().enumerate() {
                let direct: i64 = (0..n).map(|i| tm(n, i, j) * s[i]).sum();
                assert_eq!(o, direct, "n={n} j={j}");
            }
        }
    }

    #[test]
    fn dc_only_block_is_flat() {
        let mut c = vec![0i16; 16];
        c[0] = 64;
        itdq(&mut c, 2, 2, 22, 8, false, None);
        assert!(c.iter().all(|&v| v == c[0]));
    }
}
