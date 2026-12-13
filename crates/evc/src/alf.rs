// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//! Adaptive loop filter of the Main profile: the APS parameters
//! (`xevdm_eco_alf_aps_param`, `xevdm_eco_alf_filter`) and the filter itself
//! (`xevdm_alf.c`, xevd v0.8.0). The reference filters each coding tree unit
//! in its own padded buffer; here one padded copy of the deblocked picture
//! gives every unit the same input samples.

use crate::Error;
use crate::alf_tables::{CLASS_TO_FILTER, FIXED_COEF};
use crate::bits::Bits;
use crate::dpb::Plane;

const NUM_CLASSES: usize = 25;
const LUMA_COEF: usize = 13;
/// Margin of the padded copy (`MAX_ALF_FILTER_LENGTH >> 1`).
const M: usize = 3;

const GOLOMB5: [usize; 6] = [0, 0, 1, 0, 0, 1];
const GOLOMB7: [usize; 12] = [0, 0, 1, 0, 0, 1, 2, 1, 0, 0, 1, 2];
const PATTERN_TO_LARGE5: [usize; 13] = [0, 0, 1, 0, 0, 2, 3, 4, 0, 0, 5, 6, 7];

/// The parameters of one ALF APS (`XEVD_ALF_SLICE_PARAM`).
#[derive(Clone)]
pub(crate) struct AlfAps {
    pub(crate) chroma_present: bool,
    pub(crate) num_luma_filters: usize,
    pub(crate) type7: bool,
    pub(crate) delta_idx: [usize; NUM_CLASSES],
    pub(crate) fixed_idx: [usize; NUM_CLASSES],
    pub(crate) fixed_usage: [bool; NUM_CLASSES],
    pub(crate) coef_delta_pred: bool,
    pub(crate) luma_coef: [i16; NUM_CLASSES * LUMA_COEF],
    pub(crate) chroma_coef: [i16; 7],
}

/// `xevdm_alfGolombDecode`.
fn golomb(bs: &mut Bits<'_>, k: u32, signed: bool) -> Result<i32, Error> {
    let mut lead = 0u32;
    while bs.bit() == 0 {
        lead += 1;
        if lead > 24 || bs.overrun {
            return Err(Error::Malformed("ALF coefficient code too long"));
        }
    }
    let mut sym = ((1i64 << lead) - 1) << k;
    if lead + k > 0 {
        sym += i64::from(bs.bits(lead + k));
    }
    if signed && sym != 0 && bs.bit() == 0 {
        sym = -sym;
    }
    Ok(sym as i32)
}

/// `xevdm_eco_alf_filter`; `coef` is the luma or the chroma coefficient array.
fn filter_coefs(bs: &mut Bits<'_>, a: &mut AlfAps, chroma: bool) -> Result<(), Error> {
    let type7 = !chroma && a.type7;
    let (num_coef, max_golomb) = if type7 { (13usize, 3usize) } else { (7, 2) };
    let table: &[usize] = if type7 { &GOLOMB7 } else { &GOLOMB5 };
    let mut flags = [true; NUM_CLASSES];
    let mut coef_delta_flag = false;
    if !chroma {
        coef_delta_flag = bs.flag();
        a.coef_delta_pred = if !coef_delta_flag && a.num_luma_filters > 1 { bs.flag() } else { false };
    }
    let min = bs.ue();
    if min > 6 {
        return Err(Error::Malformed("alf_luma_min_eg_order_minus1 out of range"));
    }
    let mut k_min = min + 1;
    let mut k_tab = [0u32; 3];
    for t in k_tab.iter_mut().take(max_golomb) {
        *t = k_min + bs.bits(1);
        k_min = *t;
    }
    let n_filters = if chroma { 1 } else { a.num_luma_filters };
    if !chroma && coef_delta_flag {
        for f in flags.iter_mut().take(a.num_luma_filters) {
            *f = bs.flag();
        }
    }
    for ind in 0..n_filters {
        if !flags[ind] {
            continue;
        }
        for i in 0..num_coef - 1 {
            let g = table.get(i).copied().unwrap_or(0);
            let v = golomb(bs, k_tab.get(g).copied().unwrap_or(1), true)? as i16;
            if chroma {
                if let Some(c) = a.chroma_coef.get_mut(i) {
                    *c = v;
                }
            } else if let Some(c) = a.luma_coef.get_mut(ind * LUMA_COEF + i) {
                *c = v;
            }
        }
    }
    Ok(())
}

/// The ALF APS (`aps_type_id == 0`) after its id and type: `xevdm_eco_alf_aps_param`.
pub(crate) fn parse_alf_aps(bs: &mut Bits<'_>) -> Result<AlfAps, Error> {
    let mut a = AlfAps {
        chroma_present: false,
        num_luma_filters: 1,
        type7: false,
        delta_idx: [0; NUM_CLASSES],
        fixed_idx: [0; NUM_CLASSES],
        fixed_usage: [false; NUM_CLASSES],
        coef_delta_pred: false,
        luma_coef: [0; NUM_CLASSES * LUMA_COEF],
        chroma_coef: [0; 7],
    };
    let luma = bs.flag();
    a.chroma_present = bs.flag();
    if luma {
        let n_minus1 = bs.ue() as usize;
        if n_minus1 >= NUM_CLASSES {
            return Err(Error::Malformed("alf_luma_num_filters_signalled_minus1 out of range"));
        }
        a.type7 = bs.flag();
        a.num_luma_filters = n_minus1 + 1;
        if n_minus1 > 0 {
            let bits = usize::BITS - n_minus1.leading_zeros(); // floor(log2(n)) + 1
            for i in 0..NUM_CLASSES {
                a.delta_idx[i] = bs.bits(bits) as usize;
                if a.delta_idx[i] >= NUM_CLASSES {
                    return Err(Error::Malformed("alf_luma_coeff_delta_idx out of range"));
                }
            }
        }
        let pattern = golomb(bs, 0, false)?;
        if pattern == 2 {
            for i in 0..NUM_CLASSES {
                a.fixed_usage[i] = bs.flag();
            }
        } else if pattern == 1 {
            a.fixed_usage = [true; NUM_CLASSES];
        }
        if pattern > 0 {
            for i in 0..NUM_CLASSES {
                if a.fixed_usage[i] {
                    a.fixed_idx[i] = bs.bits(4) as usize;
                }
            }
        }
        filter_coefs(bs, &mut a, false)?;
    }
    if a.chroma_present {
        filter_coefs(bs, &mut a, true)?;
    }
    if bs.overrun {
        return Err(Error::Malformed("ALF parameter set ends early"));
    }
    Ok(a)
}

/// Final luma coefficients (`alf_recon_coef`, luma).
fn recon_luma(a: &AlfAps) -> Vec<[i32; LUMA_COEF]> {
    let num_coef = if a.type7 { 13 } else { 7 };
    let mut coeff = a.luma_coef;
    if a.coef_delta_pred {
        for i in 1..a.num_luma_filters {
            for j in 0..num_coef - 1 {
                let prev = coeff[(i - 1) * LUMA_COEF + j];
                coeff[i * LUMA_COEF + j] = coeff[i * LUMA_COEF + j].wrapping_add(prev);
            }
        }
    }
    let mut out = vec![[0i32; LUMA_COEF]; NUM_CLASSES];
    for (class, o) in out.iter_mut().enumerate() {
        let filter_idx = a.delta_idx[class];
        let fixed = if a.fixed_usage[class] { CLASS_TO_FILTER[class][a.fixed_idx[class].min(15)] as usize } else { 0 };
        for i in 0..LUMA_COEF - 1 {
            let mut cur = if a.fixed_usage[class] { FIXED_COEF[fixed][i] } else { 0 };
            let plf = if a.type7 { i + 1 } else { PATTERN_TO_LARGE5[i] };
            if plf > 0 {
                cur += i32::from(coeff[filter_idx * LUMA_COEF + plf - 1]);
            }
            o[i] = cur;
        }
        let sum: i32 = o[..LUMA_COEF - 1].iter().map(|&c| c << 1).sum();
        o[LUMA_COEF - 1] = (1 << 9) - sum;
    }
    out
}

fn recon_chroma(a: &AlfAps) -> [i32; 7] {
    let mut c = [0i32; 7];
    for i in 0..6 {
        c[i] = i32::from(a.chroma_coef[i]);
    }
    let sum: i32 = c[..6].iter().map(|&v| v << 1).sum();
    c[6] = (1 << 9) - sum;
    c
}

/// The deblocked picture as the reference copies it for filtering: reads
/// outside the picture repeat the nearest sample.
struct Tmp<'a> {
    d: &'a [u16],
    stride: usize,
    /// The tile this copy stands for: the sides repeat its edge samples (`alf_copy_and_extend_tile`).
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Tmp<'_> {
    fn get(&self, x: isize, y: isize) -> i32 {
        let xx = x.clamp(self.x0 as isize, self.x1 as isize - 1) as usize;
        let yy = y.clamp(self.y0 as isize, self.y1 as isize - 1) as usize;
        i32::from(self.d.get(yy * self.stride + xx).copied().unwrap_or(0))
    }
}

/// The padded buffer of one coding tree unit (`p_buffer` of `alf_process_tile`):
/// `M` samples around it. A side without a neighbour (`av` = left, right,
/// top, bottom) mirrors the unit; the top and bottom rows of a unit that has
/// neighbours there come from the picture copy, whose sides repeat the edge.
struct Local {
    d: Vec<i32>,
    stride: usize,
}

impl Local {
    fn build(t: &Tmp<'_>, x0: usize, y0: usize, bw: usize, bh: usize, av: [bool; 4]) -> Self {
        let stride = bw + 2 * M;
        let mut d = vec![0i32; stride * (bh + 2 * M)];
        let (x0i, y0i) = (x0 as isize, y0 as isize);
        for i in 0..bh {
            let y = y0i + i as isize;
            let row = (i + M) * stride;
            for j in 0..bw {
                d[row + M + j] = t.get(x0i + j as isize, y);
            }
            for j in 0..M {
                d[row + j] = if av[0] { t.get(x0i - M as isize + j as isize, y) } else { t.get(x0i + (M - j) as isize, y) };
                d[row + M + bw + j] = if av[1] { t.get(x0i + (bw + j) as isize, y) } else { t.get(x0i + bw as isize - j as isize - 2, y) };
            }
        }
        for i in 0..M {
            let row = i * stride;
            if av[2] {
                for k in 0..stride {
                    d[row + k] = t.get(x0i - M as isize + k as isize, y0i - (M - i) as isize);
                }
            } else {
                let src = (2 * M - i) * stride;
                for k in 0..stride {
                    d[row + k] = d.get(src + k).copied().unwrap_or(0);
                }
            }
        }
        for i in bh + M..bh + 2 * M {
            let row = i * stride;
            if av[3] {
                for k in 0..stride {
                    d[row + k] = t.get(x0i - M as isize + k as isize, y0i + i as isize - M as isize);
                }
            } else {
                let src = (i - (2 * (i - bh - M) + 2)) * stride;
                for k in 0..stride {
                    d[row + k] = d.get(src + k).copied().unwrap_or(0);
                }
            }
        }
        Self { d, stride }
    }

    /// The sample at `(x, y)` relative to the unit.
    fn at(&self, x: isize, y: isize) -> i32 {
        let (px, py) = ((x + M as isize) as usize, (y + M as isize) as usize);
        self.d.get(py * self.stride + px).copied().unwrap_or(0)
    }
}

/// `tile_boundary_check`: which sides of the unit have neighbours. Without filtering across tiles the
/// bounds are those of the tile; with it they are the picture's (the right and bottom ones one short, as in xevd).
fn availability(x: usize, y: usize, bw: usize, bh: usize, w: usize, h: usize, across: bool, tile: [usize; 4]) -> [bool; 4] {
    let (x_l, y_l, x_r, y_r) =
        if across { (0, 0, w as isize - 1, h as isize - 1) } else { (tile[0] as isize, tile[1] as isize, tile[2] as isize, tile[3] as isize) };
    [x as isize != x_l, (x + bw) as isize != x_r, y as isize != y_l, (y + bh) as isize != y_r]
}

/// `alf_derive_classification_blk` for the 4x4 block at `(bx, by)`.
fn classify(g: &Local, bx: usize, by: usize, bit_depth: u32) -> u8 {
    const TH: [i32; 16] = [0, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 4];
    let (mut sv, mut sh, mut sd0, mut sd1) = (0i32, 0i32, 0i32, 0i32);
    for k in 0..4isize {
        for l in 0..4isize {
            let r = by as isize + 2 * k - 2;
            let c = bx as isize + 2 * l - 2;
            let p = |dx: isize, dy: isize| g.at(c + dx, r + dy);
            let (y0, y1) = (p(0, 0) << 1, p(1, 0) << 1);
            let (u0, u1) = (p(0, 1) << 1, p(1, 1) << 1);
            sv += (y0 - p(0, -1) - p(0, 1)).abs() + (y1 - p(1, -1) - p(1, 1)).abs() + (u0 - p(0, 0) - p(0, 2)).abs() + (u1 - p(1, 0) - p(1, 2)).abs();
            sh += (y0 - p(1, 0) - p(-1, 0)).abs() + (y1 - p(2, 0) - p(0, 0)).abs() + (u0 - p(1, 1) - p(-1, 1)).abs() + (u1 - p(2, 1) - p(0, 1)).abs();
            sd0 += (y0 - p(-1, -1) - p(1, 1)).abs() + (y1 - p(0, -1) - p(2, 1)).abs() + (u0 - p(-1, 0) - p(1, 2)).abs() + (u1 - p(0, 0) - p(2, 2)).abs();
            sd1 += (y0 - p(-1, 1) - p(1, -1)).abs() + (y1 - p(0, 1) - p(2, -1)).abs() + (u0 - p(-1, 2) - p(1, 0)).abs() + (u1 - p(0, 2) - p(2, 0)).abs();
        }
    }
    let act = ((sv + sh) >> (bit_depth - 2)).clamp(0, 15);
    let mut class_idx = TH[act as usize];
    let (hv1, hv0, dir_hv) = if sv > sh { (sv, sh, 1) } else { (sh, sv, 3) };
    let (d1, d0, dir_d) = if sd0 > sd1 { (sd0, sd1, 0) } else { (sd1, sd0, 2) };
    let (hvd1, hvd0, main_dir, sec_dir) =
        if i64::from(d1) * i64::from(hv0) > i64::from(hv1) * i64::from(d0) { (d1, d0, dir_d, dir_hv) } else { (hv1, hv0, dir_hv, dir_d) };
    let mut strength = 0;
    if hvd1 > 2 * hvd0 {
        strength = 1;
    }
    if i64::from(hvd1) * 2 > 9 * i64::from(hvd0) {
        strength = 2;
    }
    if strength != 0 {
        class_idx += (((main_dir & 1) << 1) + strength) * 5;
    }
    const TRANS: [i32; 8] = [0, 1, 0, 2, 2, 3, 1, 3];
    let trans = TRANS[(main_dir * 2 + (sec_dir >> 1)) as usize];
    (((class_idx << 2) + trans) & 0xFF) as u8
}

/// What the filter needs from a slice.
pub(crate) struct AlfSlice<'a> {
    pub(crate) luma: &'a AlfAps,
    /// APS of the chroma filter and the `alf_chroma_idc` bits (Cb, Cr).
    pub(crate) chroma: Option<(&'a AlfAps, [bool; 2])>,
    /// `alf_ctu_enable_flag` of every coding tree unit.
    pub(crate) ctu_flags: &'a [u8],
    pub(crate) ctu_log2: u32,
    pub(crate) bit_depth: u32,
    /// `loop_filter_across_tiles_enabled_flag`.
    pub(crate) across: bool,
    /// The tiles as sample rectangles `[x_left, y_top, x_right, y_bottom]`, right and bottom clipped to the 4-aligned picture.
    pub(crate) tiles: &'a [[usize; 4]],
}

/// `alf_process`: filters the (deblocked) picture in place.
pub(crate) fn apply(planes: &mut [Plane], s: &AlfSlice<'_>) {
    let max = (1i32 << s.bit_depth) - 1;
    let ctu = 1usize << s.ctu_log2;
    let luma_coef = recon_luma(s.luma);
    let copies: Vec<Vec<u16>> = planes.iter().map(|p| p.data.clone()).collect();
    let Some((w, h)) = planes.first().map(|p| (p.w, p.h)) else { return };
    let w_lcu = w.div_ceil(ctu);
    let chroma_coef = s.chroma.as_ref().map(|(a, _)| recon_chroma(a));
    const L: [[usize; 13]; 4] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        [9, 4, 10, 8, 1, 5, 11, 7, 3, 0, 2, 6, 12],
        [0, 3, 2, 1, 8, 7, 6, 5, 4, 9, 10, 11, 12],
        [9, 8, 10, 4, 3, 7, 11, 5, 1, 0, 2, 6, 12],
    ];
    let whole = [[0, 0, w.div_ceil(4) * 4, h.div_ceil(4) * 4]];
    let tiles = if s.tiles.is_empty() { &whole[..] } else { s.tiles };
    for &tile in tiles {
        for cy in (tile[1]..tile[3].min(h)).step_by(ctu) {
            for cx in (tile[0]..tile[2].min(w)).step_by(ctu) {
                let idx = (cy >> s.ctu_log2) * w_lcu + (cx >> s.ctu_log2);
                let (bw, bh) = ((w - cx).min(ctu), (h - cy).min(ctu));
                let av = availability(cx, cy, bw, bh, w, h, s.across, tile);
                if s.ctu_flags.get(idx).copied().unwrap_or(1) != 0
                    && let (Some(pl), Some(src)) = (planes.first_mut(), copies.first())
                {
                    let t = Tmp { d: src, stride: pl.stride, x0: tile[0], y0: tile[1], x1: tile[2].min(pl.w), y1: tile[3].min(pl.h) };
                    let g = Local::build(&t, cx, cy, bw, bh, av);
                    for by in (0..bh).step_by(4) {
                        for bx in (0..bw).step_by(4) {
                            let cl = classify(&g, bx, by, s.bit_depth);
                            let trans = usize::from(cl & 3);
                            let set = &luma_coef[usize::from((cl >> 2) & 0x1F).min(NUM_CLASSES - 1)];
                            let mut f = [0i32; 13];
                            for (i, v) in f.iter_mut().enumerate() {
                                *v = set[L[trans][i]];
                            }
                            for y in by..(by + 4).min(bh) {
                                for x in bx..(bx + 4).min(bw) {
                                    let p = |dx: isize, dy: isize| g.at(x as isize + dx, y as isize + dy);
                                    let mut sum = f[0] * (p(0, 3) + p(0, -3));
                                    sum += f[1] * (p(1, 2) + p(-1, -2));
                                    sum += f[2] * (p(0, 2) + p(0, -2));
                                    sum += f[3] * (p(-1, 2) + p(1, -2));
                                    sum += f[4] * (p(2, 1) + p(-2, -1));
                                    sum += f[5] * (p(1, 1) + p(-1, -1));
                                    sum += f[6] * (p(0, 1) + p(0, -1));
                                    sum += f[7] * (p(-1, 1) + p(1, -1));
                                    sum += f[8] * (p(-2, 1) + p(2, -1));
                                    sum += f[9] * (p(3, 0) + p(-3, 0));
                                    sum += f[10] * (p(2, 0) + p(-2, 0));
                                    sum += f[11] * (p(1, 0) + p(-1, 0));
                                    sum += f[12] * p(0, 0);
                                    let v = ((sum + 256) >> 9).clamp(0, max);
                                    if let Some(d) = pl.data.get_mut((cy + y) * pl.stride + cx + x) {
                                        *d = v as u16;
                                    }
                                }
                            }
                        }
                    }
                }
                if let (Some((_, on)), Some(c)) = (&s.chroma, &chroma_coef) {
                    for (k, enabled) in on.iter().enumerate() {
                        if !enabled {
                            continue;
                        }
                        let (Some(pl), Some(src)) = (planes.get_mut(1 + k), copies.get(1 + k)) else { continue };
                        let t =
                            Tmp { d: src, stride: pl.stride, x0: tile[0] >> 1, y0: tile[1] >> 1, x1: (tile[2] >> 1).min(pl.w), y1: (tile[3] >> 1).min(pl.h) };
                        let (cxx, cyy, cw, ch) = (cx >> 1, cy >> 1, bw >> 1, bh >> 1);
                        let g = Local::build(&t, cxx, cyy, cw, ch, av);
                        for y in 0..ch {
                            for x in 0..cw {
                                let p = |dx: isize, dy: isize| g.at(x as isize + dx, y as isize + dy);
                                let mut sum = c[0] * (p(0, 2) + p(0, -2));
                                sum += c[1] * (p(1, 1) + p(-1, -1));
                                sum += c[2] * (p(0, 1) + p(0, -1));
                                sum += c[3] * (p(-1, 1) + p(1, -1));
                                sum += c[4] * (p(2, 0) + p(-2, 0));
                                sum += c[5] * (p(1, 0) + p(-1, 0));
                                sum += c[6] * p(0, 0);
                                let v = ((sum + 256) >> 9).clamp(0, max);
                                if let Some(d) = pl.data.get_mut((cyy + y) * pl.stride + cxx + x) {
                                    *d = v as u16;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
