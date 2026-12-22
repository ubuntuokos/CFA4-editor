//! Decoder-side motion vector refinement (DMVR) of the Main profile, ported from the reference
//! decoder (`processDMVR` and its helpers in `xevdm_mc.c`, BSD-3-Clause, see `NOTICE`).
//!
//! The refinement searches, per 16×16 sub-block, around the two motion vectors of a bi-predicted
//! merge unit with bilinear predictions; the final prediction then comes from a padded block
//! buffer exactly as the reference decoder builds it (`prefetch_for_mc`, `final_paddedMC_forDMVR`).

use crate::dpb::Pic;
use crate::dsp::{self, RefPlane};

/// `PAD_BUFFER_STRIDE`: the block buffer is square.
const PAD: usize = 128 + 7 + 4;
/// `DMVR_ITER_COUNT`.
const ITER: usize = 2;
const SUB: usize = 16;
const MAX_CU: i32 = 128;

/// A clipped motion vector and whether clipping changed it (`mv_clip_only_one_ref_dmvr`).
fn clip_one(x: i32, y: i32, pic_w: i32, pic_h: i32, w: i32, h: i32, mv: [i32; 2]) -> ([i32; 2], bool) {
    let (x, y, w, h) = (x << 2, y << 2, w << 2, h << 2);
    let (min_x, min_y) = (-(MAX_CU << 2), -(MAX_CU << 2));
    let (max_x, max_y) = ((pic_w - 1 + MAX_CU) << 2, (pic_h - 1 + MAX_CU) << 2);
    let mut t = mv;
    let mut flag = false;
    if x + mv[0] < min_x {
        flag = true;
        t[0] = min_x - x;
    }
    if y + mv[1] < min_y {
        flag = true;
        t[1] = min_y - y;
    }
    if x + mv[0] + w - 4 > max_x {
        flag = true;
        t[0] = max_x - x - w + 4;
    }
    if y + mv[1] + h - 4 > max_y {
        flag = true;
        t[1] = max_y - y - h + 4;
    }
    (t, flag)
}

fn at(b: &[i32], i: isize) -> i32 {
    usize::try_from(i).ok().and_then(|i| b.get(i)).copied().unwrap_or(0)
}

/// `xevd_DMVR_cost`: the sum of absolute differences of two blocks.
fn cost(p0: &[i32], o0: isize, p1: &[i32], o1: isize, stride: usize, w: usize, h: usize) -> i32 {
    let mut s = 0i32;
    for i in 0..h {
        for j in 0..w {
            let d = (i * stride + j) as isize;
            s = s.wrapping_add((at(p0, o0 + d) - at(p1, o1 + d)).abs());
        }
    }
    s
}

/// `xevd_DMVR_refine`: the five-point search around the centre.
#[allow(clippy::too_many_arguments)]
fn refine(w: usize, h: usize, p0: &[i32], o0: isize, p1: &[i32], o1: isize, stride: usize, min_cost: &mut i32, delta: &mut [i32; 2], arr: &mut [i32; 9]) {
    let mut sx = [0isize, 0, 1, -1, 0];
    let mut sy = [1isize, -1, 0, 0, 0];
    let st = stride as isize;
    for idx in 0..5 {
        let c = cost(p0, o0 + sx[idx] + sy[idx] * st, p1, o1 - sx[idx] - sy[idx] * st, stride, w, h);
        arr[idx] = c;
        if idx == 3 {
            let down = if arr[0] <= arr[1] { 1 } else { -1 };
            let right = if arr[2] <= arr[3] { 1 } else { -1 };
            sx[4] = right;
            sy[4] = down;
        }
        if c < *min_cost {
            *min_cost = c;
            *delta = [sx[idx] as i32, sy[idx] as i32];
        }
    }
}

/// `div_for_maxq7`.
fn div_for_maxq7(n: i64, d: i64) -> i32 {
    let (sign, mut n) = if n < 0 { (true, -n) } else { (false, n) };
    let mut d = d << 3;
    let mut q = 0i32;
    if n >= d {
        n -= d;
        q += 1;
    }
    q <<= 1;
    d >>= 1;
    if n >= d {
        n -= d;
        q += 1;
    }
    q <<= 1;
    if n >= (d >> 1) {
        q += 1;
    }
    if sign { -q } else { q }
}

/// `xevd_SubPelErrorSrfc`: the sub-sample correction from the five costs `[centre, left, top, right, bottom]`.
fn sub_pel(sad: &[i32; 5], delta: &mut [i32; 2]) {
    let s = |i: usize| i64::from(sad[i]);
    let num = (s(1) - s(3)) << 4;
    let den = s(1) + s(3) - (s(0) << 1);
    if den != 0 {
        delta[0] = if sad[1] != sad[0] && sad[3] != sad[0] {
            div_for_maxq7(num, den)
        } else if sad[1] == sad[0] {
            -8
        } else {
            8
        };
    }
    let num = (s(2) - s(4)) << 4;
    let den = s(2) + s(4) - (s(0) << 1);
    if den != 0 {
        delta[1] = if sad[2] != sad[0] && sad[4] != sad[0] {
            div_for_maxq7(num, den)
        } else if sad[2] == sad[0] {
            -8
        } else {
            8
        };
    }
}

/// `padding`: replicates the border of a block inside the buffer.
fn padding(b: &mut [u16], o: usize, w: usize, h: usize, l: usize, r: usize, t: usize, bo: usize) {
    for i in 0..h {
        let row = o + PAD * i;
        let v = b.get(row).copied().unwrap_or(0);
        for j in 1..=l {
            if let Some(p) = b.get_mut(row - j) {
                *p = v;
            }
        }
        let v = b.get(row + w - 1).copied().unwrap_or(0);
        for j in 1..=r {
            if let Some(p) = b.get_mut(row + w - 1 + j) {
                *p = v;
            }
        }
    }
    let n = w + l + r;
    let top = o - l;
    let src: Vec<u16> = b.get(top..top + n).map(<[u16]>::to_vec).unwrap_or_default();
    for i in 1..=t {
        if let Some(d) = b.get_mut(top - i * PAD..top - i * PAD + n) {
            d.copy_from_slice(&src);
        }
    }
    let base = o + PAD * (h - 1) - l;
    let src: Vec<u16> = b.get(base..base + n).map(<[u16]>::to_vec).unwrap_or_default();
    for i in 1..=bo {
        if let Some(d) = b.get_mut(base + i * PAD..base + i * PAD + n) {
            d.copy_from_slice(&src);
        }
    }
}

/// The geometry and motion of one refined coding unit.
pub(crate) struct Unit {
    pub(crate) x: usize,
    pub(crate) y: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) pic_w: usize,
    pub(crate) pic_h: usize,
    /// The clipped motion vectors in quarter samples (`starting_mv`).
    pub(crate) start: [[i32; 2]; 2],
    pub(crate) bd_luma: u32,
    pub(crate) bd_chroma: u32,
}

fn plane<'a>(pic: &'a Pic, c: usize) -> Option<RefPlane<'a>> {
    pic.planes.get(c).map(|p| RefPlane { data: &p.data, stride: p.stride, w: p.w, h: p.h })
}

/// Refines the motion of `u` against the two reference pictures, writes the predictions of both
/// lists into `pred` (`[list][component]`, block-sized planes) and returns the refined motion
/// vector (quarter samples) of every 4×4 unit of the block.
pub(crate) fn run(u: &Unit, refs: [&Pic; 2], pred: &mut [[Vec<i16>; 3]; 2]) -> Vec<[[i16; 2]; 2]> {
    let (x, y, w, h) = (u.x as i32, u.y as i32, u.w as i32, u.h as i32);
    let (pw, ph) = (u.pic_w as i32, u.pic_h as i32);
    let stride = u.w + 2 * ITER;
    // Bilinear predictions with two extra samples on every side.
    let mut bl: [Vec<i32>; 2] = [vec![0; stride * (u.h + 2 * ITER)], vec![0; stride * (u.h + 2 * ITER)]];
    for l in 0..2 {
        if let Some(rp) = plane(refs[l], 0) {
            let gx = i64::from(((x << 2) + u.start[l][0] - ((ITER as i32) << 2)) << 2);
            let gy = i64::from(((y << 2) + u.start[l][1] - ((ITER as i32) << 2)) << 2);
            dsp::bl_luma(&rp, gx, gy, stride, u.h + 2 * ITER, u.bd_luma, &mut bl[l]);
        }
    }
    let centre = (stride * ITER + ITER) as isize;
    let (dx, dy) = (u.w.min(SUB), u.h.min(SUB));
    let nw = u.w >> 2;
    let mut out = vec![[[0i16; 2]; 2]; nw * (u.h >> 2)];
    let mut subs: Vec<[[i32; 2]; 2]> = Vec::new();
    let mut start_y = 0usize;
    while start_y < u.h {
        let mut start_x = 0usize;
        while start_x < u.w {
            let mut total = [0i32; 2];
            let mut not_zero = true;
            let mut min_cost = i32::MAX;
            let mut arr = [i32::MAX; 9];
            let sub0 = centre + (start_x + start_y * stride) as isize;
            for i in 0..ITER {
                let mut delta = [0i32; 2];
                let shift = (total[0] as isize) + (total[1] as isize) * stride as isize;
                let (a0, a1) = (sub0 + shift, sub0 - shift);
                arr = [i32::MAX; 9];
                if i == 0 {
                    min_cost = cost(&bl[0], a0, &bl[1], a1, stride, dx, dy);
                }
                if (i > 0 && min_cost == 0) || (i == 0 && (min_cost as i64) < (dy * dx) as i64) {
                    not_zero = false;
                    break;
                }
                arr[8] = min_cost;
                refine(dx, dy, &bl[0], a0, &bl[1], a1, stride, &mut min_cost, &mut delta, &mut arr);
                if delta == [0, 0] {
                    break;
                }
                total[0] += delta[0];
                total[1] += delta[1];
            }
            total = [total[0] << 4, total[1] << 4];
            if not_zero && min_cost == arr[8] {
                let sad = [arr[8], arr[3], arr[1], arr[2], arr[0]];
                let mut d = [0i32; 2];
                sub_pel(&sad, &mut d);
                total[0] += d[0];
                total[1] += d[1];
            }
            let r0 = [(u.start[0][0] << 2) + total[0], (u.start[0][1] << 2) + total[1]];
            let r1 = [(u.start[1][0] << 2) - total[0], (u.start[1][1] << 2) - total[1]];
            subs.push([r0, r1]);
            for j in 0..dy >> 2 {
                for i in 0..dx >> 2 {
                    if let Some(o) = out.get_mut((start_x >> 2) + i + ((start_y >> 2) + j) * nw) {
                        *o = [[(r0[0] >> 2) as i16, (r0[1] >> 2) as i16], [(r1[0] >> 2) as i16, (r1[1] >> 2) as i16]];
                    }
                }
            }
            start_x += dx;
        }
        start_y += dy;
    }

    // Padded blocks and the exact motion compensation.
    let mut bufs: [[Vec<u16>; 3]; 2] = std::array::from_fn(|_| std::array::from_fn(|_| vec![0u16; PAD * PAD]));
    let mut num = 0usize;
    let mut start_y = 0usize;
    while start_y < u.h {
        let mut start_x = 0usize;
        while start_x < u.w {
            let Some(refined) = subs.get(num).copied() else { return out };
            num += 1;
            let (pu_x, pu_y) = (x + start_x as i32, y + start_y as i32);
            for l in 0..2 {
                let (mvt, _) = clip_one(x, y, pw, ph, w, h, u.start[l]);
                let qx = i64::from(((pu_x << 2) + mvt[0]) << 2);
                let qy = i64::from(((pu_y << 2) + mvt[1]) << 2);
                for c in 0..3usize {
                    let Some(rp) = plane(refs[l], c) else { continue };
                    let (shift, taps, pad, bw, bh) = if c == 0 { (0, 8usize, 2usize, dx, dy) } else { (1, 4, 1, dx >> 1, dy >> 1) };
                    let (sx, sy) = ((qx >> (4 + shift)) - (taps as i64 / 2 - 1), (qy >> (4 + shift)) - (taps as i64 / 2 - 1));
                    let o = (ITER + (start_y >> shift)) * PAD + (start_x >> shift) + ITER;
                    let Some(buf) = bufs.get_mut(l).and_then(|b| b.get_mut(c)) else { continue };
                    for i in 0..bh + taps {
                        for j in 0..bw + taps {
                            let v = rp.sample(sx + j as i64, sy + i as i64);
                            if let Some(p) = buf.get_mut(o + i * PAD + j) {
                                *p = v;
                            }
                        }
                    }
                    padding(buf, o, bw + taps - 1, bh + taps - 1, pad, pad, pad, pad);
                }
            }
            for l in 0..2 {
                final_mc(u, refs, &bufs[l], l, pu_x, pu_y, (start_x, start_y), (dx, dy), refined[l], pred);
            }
            start_x += dx;
        }
        start_y += dy;
    }
    out
}

/// `final_paddedMC_forDMVR` for one list and sub-block.
#[allow(clippy::too_many_arguments)]
fn final_mc(
    u: &Unit,
    _refs: [&Pic; 2],
    bufs: &[Vec<u16>; 3],
    l: usize,
    pu_x: i32,
    pu_y: i32,
    off: (usize, usize),
    size: (usize, usize),
    refined: [i32; 2],
    pred: &mut [[Vec<i16>; 3]; 2],
) {
    let init = u.start[l];
    let tmp = [i32::from((refined[0] >> 2) as i16), i32::from((refined[1] >> 2) as i16)];
    let (mvt, clip) = clip_one(pu_x, pu_y, u.pic_w as i32, u.pic_h as i32, size.0 as i32, size.1 as i32, tmp);
    let g = |k: usize| -> i64 {
        if clip {
            i64::from(((if k == 0 { pu_x } else { pu_y }) << 4) + (mvt[k] << 2))
        } else {
            i64::from(((if k == 0 { pu_x } else { pu_y }) << 4) + refined[k])
        }
    };
    let (gx, gy) = (g(0), g(1));
    let dl = |k: usize| if clip { (mvt[k] >> 2) - (init[k] >> 2) } else { (refined[k] >> 4) - (init[k] >> 2) };
    let dc = |k: usize| if clip { (mvt[k] >> 3) - (init[k] >> 3) } else { (refined[k] >> 5) - (init[k] >> 3) };
    for c in 0..3usize {
        let luma = c == 0;
        let (shift, origin, d) = if luma { (0usize, ITER as i64 + 3, [dl(0), dl(1)]) } else { (1, ITER as i64 + 1, [dc(0), dc(1)]) };
        let (bw, bh) = (size.0 >> shift, size.1 >> shift);
        let col = origin + i64::from(d[0]) + (off.0 >> shift) as i64;
        let row = origin + i64::from(d[1]) + (off.1 >> shift) as i64;
        let (fb, fm) = if luma { (4, 15i64) } else { (5, 31i64) };
        let _ = fb;
        let (px, py) = ((col << if luma { 4 } else { 5 }) | (gx & fm), (row << if luma { 4 } else { 5 }) | (gy & fm));
        let rp = RefPlane { data: &bufs[c], stride: PAD, w: PAD, h: PAD };
        let mut t = vec![0i16; bw * bh];
        let bd = if luma { u.bd_luma } else { u.bd_chroma };
        dsp::mc_frac(&rp, px, py, luma, bw, bh, bd, &mut t);
        let cw = u.w >> shift;
        for i in 0..bh {
            for j in 0..bw {
                let k = ((off.1 >> shift) + i) * cw + (off.0 >> shift) + j;
                if let (Some(p), Some(v)) = (pred.get_mut(l).and_then(|p| p.get_mut(c)).and_then(|p| p.get_mut(k)), t.get(i * bw + j)) {
                    *p = *v;
                }
            }
        }
    }
}
