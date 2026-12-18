// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
// Port of the affine tools of xevd v0.8.0 (BSD-3-Clause, Samsung Electronics): the control point
// motion vector derivation (`xevdm_get_affine_motion_scaling`, `xevdm_get_affine_merge_candidate`),
// the sub-block motion vector storage (`xevdm_set_affine_mvf`) and the affine motion compensation
// with the enhanced interpolation filter (`xevdm_affine_mc`, `xevdm_eif_mc`).
//! Affine motion compensation of the Main profile (admvp with `affine`).

use super::{COD, Ctx, HistoryEntry, IBC, IF, MAX_CU_SIZE, MIN_CU_LOG2, MODE_SKIP, PRED_DIR, SLICE_B};
use crate::Error;
use crate::dsp::{self, RefPlane};

const AFF_MAX_CAND: usize = 5;
const AFF_MAX_NUM_MVP: usize = 2;
const EIF_SUBBLOCK_SIZE: i32 = 4;
const EIF_FETCHED_LINES: i32 = 3;
const MAX_MEMORY_ACCESS_BI: i32 = 72;
const ADAPT_EIF_SIZE: usize = 8;
/// `MAX_CU_LOG2`, the extra precision of the affine model parameters.
const BIT: u32 = 7;
/// `g_aff_mvDevBB2_125`.
const MV_DEV_BB2: [i32; 5] = [128, 256, 544, 1120, 2272];

/// Control point motion vectors of one reference list (at most three).
type Cp = [[i16; 2]; 3];

/// One affine merge candidate.
#[derive(Clone, Copy, Default)]
struct AffCand {
    refi: [i8; 2],
    mv: [Cp; 2],
    num: usize,
}

/// `xevdm_mv_rounding_s32` for one component (no left shift).
fn rnd(v: i32, shift: u32) -> i32 {
    let off = if shift > 0 { 1i32 << (shift - 1) } else { 0 };
    v.wrapping_add(off).wrapping_sub(i32::from(v >= 0)) >> shift
}

fn clip16(v: i32) -> i16 {
    v.clamp(-32768, 32767) as i16
}

fn lg(n: usize) -> u32 {
    n.trailing_zeros()
}

/// The model parameters `(dmv_hor, dmv_ver)` as `[x, y]` pairs at `bit` extra bits.
fn model(ac: &Cp, cuw: usize, cuh: usize, vn: usize, bit: u32) -> ([i32; 2], [i32; 2]) {
    let d = |a: usize, b: usize, c: usize| (i32::from(ac[a][c]) - i32::from(ac[b][c])) << bit;
    let hor = [d(1, 0, 0) >> lg(cuw), d(1, 0, 1) >> lg(cuw)];
    let ver = if vn == 3 { [d(2, 0, 0) >> lg(cuh), d(2, 0, 1) >> lg(cuh)] } else { [-hor[1], hor[0]] };
    (hor, ver)
}

/// `xevdm_check_eif_applicability_uni`: `(applicable, memory band satisfied)`.
fn eif_uni(ac: &Cp, cuw: usize, cuh: usize, vn: usize) -> (bool, bool) {
    let prec = 2 + BIT;
    let (hor, ver) = model(ac, cuw, cuh, vn, BIT);
    // calculate_bounding_box_size(4, 4)
    let (w, h) = (EIF_SUBBLOCK_SIZE + 1, EIF_SUBBLOCK_SIZE + 1);
    let cx = [0, w * (hor[0] + (1 << prec)), h * ver[0], w * (hor[0] + (1 << prec)) + h * ver[0]];
    let cy = [0, w * hor[1], h * (ver[1] + (1 << prec)), w * hor[1] + h * (ver[1] + (1 << prec))];
    let span = |c: &[i32; 4]| {
        let mx = c.iter().copied().max().unwrap_or(0);
        let mn = c.iter().copied().min().unwrap_or(0);
        ((mx - mn + (1 << prec) - 1) >> prec) + 2
    };
    let mem_ok = span(&cx) * span(&cy) <= MAX_MEMORY_ACCESS_BI;
    if ver[1] < -(1 << prec) {
        return (false, mem_ok);
    }
    if (ver[1].max(0) + hor[1].abs()) * (1 + EIF_SUBBLOCK_SIZE) > (EIF_FETCHED_LINES - 2) << prec {
        return (false, mem_ok);
    }
    (true, mem_ok)
}

/// `xevdm_derive_affine_subblock_size_bi`: the sub-block size and whether the memory band condition of the EIF holds.
fn subblock_size(ac: &[Cp; 2], refi: [i8; 2], cuw: usize, cuh: usize, vn: usize) -> (usize, usize, bool) {
    let (mut sw, mut sh) = (cuw, cuh);
    let lut = [32usize, 16, 8, 8];
    let pick = |m: i32, full: usize| -> usize {
        if m > 4 {
            4
        } else if m == 0 {
            full
        } else {
            lut.get(m as usize - 1).copied().unwrap_or(4)
        }
    };
    for l in 0..2 {
        if refi[l] >= 0 {
            let (hor, ver) = model(&ac[l], cuw, cuh, vn, BIT);
            let (wx, wy) = (hor[0].abs().max(hor[1].abs()), ver[0].abs().max(ver[1].abs()));
            sw = sw.min(pick(wx, cuw));
            sh = sh.min(pick(wy, cuh));
        }
    }
    let mut apply = true;
    let mut mem = true;
    for l in 0..2 {
        if refi[l] >= 0 {
            let (ok, m) = eif_uni(&ac[l], cuw, cuh, vn);
            mem &= m;
            if !ok {
                apply = false;
                break;
            }
        }
    }
    if !apply {
        sw = sw.max(ADAPT_EIF_SIZE);
        sh = sh.max(ADAPT_EIF_SIZE);
    }
    (sw, sh, mem)
}

impl Ctx<'_> {
    fn scu_at(&self, a: isize) -> u32 {
        self.seq.scu(a)
    }

    /// The decoded inter unit at `a`, when `ok`.
    fn inter_nb(&self, a: isize, ok: bool) -> Option<usize> {
        if !ok || a < 0 {
            return None;
        }
        let m = self.scu_at(a);
        (m & COD != 0 && m & (IF | IBC) == 0).then_some(a as usize)
    }

    fn refi_of(&self, k: usize) -> [i8; 2] {
        self.cur.map_refi.get(k).copied().unwrap_or([-1, -1])
    }

    /// The (unrefined) motion vector of unit `k` for list `l`.
    fn mv_of(&self, k: usize, l: usize) -> [i16; 2] {
        self.cur.map_umv.get(k).map_or([0, 0], |m| m[l])
    }

    /// `xevdm_derive_affine_model_mv`: the control point vectors of the current unit from an affine neighbour.
    fn model_mv(&self, scup: usize, scun: usize, lidx: usize, cuw: usize, cuh: usize, cur_cp: usize) -> Cp {
        let w = self.seq.w_scu;
        let a = self.seq.map_aff.get(scun).copied().unwrap_or(0);
        let (lw, lh, xo, yo) = ((a & 0xFF).min(7), ((a >> 8) & 0xFF).min(7), (a >> 16) & 0xFF, a >> 24);
        let (nw, nh) = (1i32 << lw, 1i32 << lh);
        let base = scun.wrapping_sub(xo as usize).wrapping_sub(w * yo as usize);
        let addr = [base, base.wrapping_add((nw >> 2) as usize - 1), 0, 0];
        let a2 = base.wrapping_add(((nh >> 2) as usize - 1) * w);
        let addr = [addr[0], addr[1], a2, a2.wrapping_add((nw >> 2) as usize - 1)];
        let neb_x = ((base % w) << MIN_CU_LOG2) as i32;
        let mut neb_y = ((base / w) << MIN_CU_LOG2) as i32;
        let cur_x = ((scup % w) << MIN_CU_LOG2) as i32;
        let cur_y = ((scup / w) << MIN_CU_LOG2) as i32;
        let mut mv = [[0i32; 2]; 4];
        for (i, &ad) in addr.iter().enumerate() {
            let m = self.mv_of(ad, lidx);
            mv[i] = [i32::from(m[0]), i32::from(m[1])];
        }
        let (diff_w, diff_h) = (7 - lw, 7 - lh);
        let mut top_boundary = false;
        if (neb_y + nh) % (1 << self.seq.log2_ctu) == 0 && neb_y + nh == cur_y {
            top_boundary = true;
            neb_y += nh;
            mv[0] = mv[2];
            mv[1] = mv[3];
        }
        let hx = (mv[1][0] - mv[0][0]) << diff_w;
        let hy = (mv[1][1] - mv[0][1]) << diff_w;
        let (vx, vy) = if cur_cp == 3 && !top_boundary { ((mv[2][0] - mv[0][0]) << diff_h, (mv[2][1] - mv[0][1]) << diff_h) } else { (-hy, hx) };
        let (bx, by) = (mv[0][0] << BIT, mv[0][1] << BIT);
        let at = |dx: i32, dy: i32| -> [i16; 2] {
            let tx = hx.wrapping_mul(dx).wrapping_add(vx.wrapping_mul(dy)).wrapping_add(bx);
            let ty = hy.wrapping_mul(dx).wrapping_add(vy.wrapping_mul(dy)).wrapping_add(by);
            [clip16(rnd(tx, BIT)), clip16(rnd(ty, BIT))]
        };
        let (dx, dy) = (cur_x - neb_x, cur_y - neb_y);
        let mut out = [[0i16; 2]; 3];
        out[0] = at(dx, dy);
        out[1] = at(dx + cuw as i32, dy);
        if cur_cp == 3 {
            out[2] = at(dx, dy + cuh as i32);
        }
        out
    }

    /// The neighbouring positions of a corner `(address, inside the picture)` that are decoded inter units.
    fn corner(&self, cands: &[(isize, bool)]) -> Vec<usize> {
        cands.iter().filter_map(|&(a, ok)| self.inter_nb(a, ok)).collect()
    }

    /// The first unit of `list` whose reference index on list `lidx` is `cur_refi` (`Some(mv)`), as in the AMVP candidates.
    fn corner_mv(&self, list: &[usize], lidx: usize, cur_refi: i8) -> Option<[i16; 2]> {
        list.iter()
            .find(|&&k| {
                let r = self.refi_of(k)[lidx];
                r >= 0 && r == cur_refi
            })
            .map(|&k| self.mv_of(k, lidx))
    }

    /// The first unit of each corner group that is an affine unit (the inherited candidates).
    fn affine_nbs(&self, cands: &[(isize, bool)]) -> Vec<usize> {
        self.corner(cands).into_iter().filter(|&k| (self.scu_at(k as isize) >> 8) & 3 != 0).collect()
    }

    /// `xevdm_get_affine_motion_scaling`: the two predictors of the control point vectors.
    fn affine_amvp(&self, scup: usize, lidx: usize, cur_refi: i8, cuw: usize, cuh: usize, vn: usize) -> [Cp; AFF_MAX_NUM_MVP] {
        let mut out = [[[0i16; 2]; 3]; AFF_MAX_NUM_MVP];
        let mut cnt = 0usize;
        let w = self.seq.w_scu as isize;
        let (x_scu, y_scu) = (scup % self.seq.w_scu, scup / self.seq.w_scu);
        let (scuw, scuh) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let (sw, sh) = (scuw as isize, scuh as isize);
        let p = scup as isize;
        let (w_scu, h_scu) = (self.seq.w_scu, self.seq.h_scu);
        let right = x_scu + scuw < w_scu;
        let below = y_scu + scuh < h_scu;
        let groups: [Vec<(isize, bool)>; 3] = [
            vec![(p + w * sh - 1, x_scu > 0 && below), (p + w * (sh - 1) - 1, x_scu > 0)],
            vec![(p - w + sw, y_scu > 0 && right), (p - w + sw - 1, y_scu > 0), (p - w - 1, x_scu > 0 && y_scu > 0)],
            vec![(p + w * sh + sw, right && below), (p + w * (sh - 1) + sw, right)],
        ];
        for g in &groups {
            for k in self.affine_nbs(g) {
                let r = self.refi_of(k)[lidx];
                if r >= 0 && r == cur_refi {
                    if let Some(o) = out.get_mut(cnt) {
                        *o = self.model_mv(scup, k, lidx, cuw, cuh, vn);
                    }
                    cnt += 1;
                    break;
                }
            }
            if cnt >= AFF_MAX_NUM_MVP {
                return out;
            }
        }
        let lt = self.corner(&[(p - w - 1, x_scu > 0 && y_scu > 0), (p - w, y_scu > 0), (p - 1, x_scu > 0)]);
        let rt = self.corner(&[(p - w + sw, y_scu > 0 && right), (p - w + sw - 1, y_scu > 0), (p + sw, right)]);
        let lb = self.corner(&[(p + w * sh - 1, x_scu > 0 && below), (p + w * (sh - 1) - 1, x_scu > 0)]);
        let rb = self.corner(&[(p + w * sh + sw, right && below), (p + w * (sh - 1) + sw, right)]);
        let lt = self.corner_mv(&lt, lidx, cur_refi);
        let rt = self.corner_mv(&rt, lidx, cur_refi);
        let lb = self.corner_mv(&lb, lidx, cur_refi);
        let rb = self.corner_mv(&rb, lidx, cur_refi);
        let z = [0i16; 2];
        if let (Some(a), Some(b), true) = (lt, rt, vn == 2 || lb.is_some() || rb.is_some()) {
            {
                let mut c = [a, b, lb.unwrap_or(z)];
                if let (None, Some(r)) = (lb, rb) {
                    c[2] = [clip16(i32::from(r[0]) + i32::from(a[0]) - i32::from(b[0])), clip16(i32::from(r[1]) + i32::from(a[1]) - i32::from(b[1]))];
                }
                if let Some(o) = out.get_mut(cnt) {
                    *o = c;
                }
                cnt += 1;
            }
        }
        if cnt == AFF_MAX_NUM_MVP {
            return out;
        }
        for t in [lb.or(rb), rt, lt] {
            // Translation candidates: left (or else right), above, above left.
            if let Some(m) = t {
                if let Some(o) = out.get_mut(cnt) {
                    *o = [m, m, m];
                }
                cnt += 1;
            }
            if cnt == AFF_MAX_NUM_MVP {
                return out;
            }
        }
        out
    }

    /// `xevdm_derive_affine_constructed_candidate`.
    #[allow(clippy::too_many_arguments)]
    fn constructed(
        &self,
        cuw: usize,
        cuh: usize,
        cp_valid: &[bool; 4],
        cp_mv: &[[[i32; 2]; 4]; 2],
        cp_refi: &[[i32; 4]; 2],
        model_idx: usize,
        list: &mut Vec<AffCand>,
    ) {
        const MODEL: [&[usize]; 6] = [&[0, 1, 2], &[0, 1, 3], &[0, 2, 3], &[1, 2, 3], &[0, 1], &[0, 2]];
        if list.len() >= AFF_MAX_CAND {
            return;
        }
        let idx = MODEL.get(model_idx).copied().unwrap_or(&[]);
        let n = idx.len();
        if idx.iter().any(|&i| !cp_valid.get(i).copied().unwrap_or(false)) {
            return;
        }
        let shift_h_to_w = 7 + lg(cuw) as i32 - lg(cuh) as i32;
        let mut valid = [false; 2];
        for l in 0..2 {
            let r0 = cp_refi[l][idx[0]];
            valid[l] = r0 >= 0 && idx.iter().all(|&i| cp_refi[l][i] == r0);
        }
        if !valid[0] && !valid[1] {
            return;
        }
        let mut cand = AffCand { refi: [-1, -1], mv: [[[0; 2]; 3]; 2], num: n };
        for l in 0..2 {
            if !valid[l] {
                continue;
            }
            cand.refi[l] = cp_refi[l][idx[0]] as i8;
            let mut t = [[0i32; 2]; 4];
            for &i in idx {
                t[i] = cp_mv[l][i];
            }
            match model_idx {
                1 => {
                    t[2] = [t[3][0] + t[0][0] - t[1][0], t[3][1] + t[0][1] - t[1][1]];
                }
                2 => {
                    t[1] = [t[3][0] + t[0][0] - t[2][0], t[3][1] + t[0][1] - t[2][1]];
                }
                3 => {
                    t[0] = [t[1][0] + t[2][0] - t[3][0], t[1][1] + t[2][1] - t[3][1]];
                }
                5 => {
                    let sh = shift_h_to_w.clamp(0, 31) as u32;
                    let th = ((t[2][1] - t[0][1]) << sh).wrapping_add(t[0][0] << 7);
                    let tv = (-((t[2][0] - t[0][0]) << sh)).wrapping_add(t[0][1] << 7);
                    t[1] = [rnd(th, 7), rnd(tv, 7)];
                }
                _ => {}
            }
            for i in 0..n {
                cand.mv[l][i] = [clip16(t[i][0]), clip16(t[i][1])];
            }
        }
        list.push(cand);
    }

    /// `xevdm_get_affine_merge_candidate`: the five candidates of the affine merge list.
    fn affine_merge_list(&self, scup: usize, cuw: usize, cuh: usize) -> Result<[AffCand; AFF_MAX_CAND], Error> {
        let w = self.seq.w_scu as isize;
        let (w_scu, h_scu) = (self.seq.w_scu, self.seq.h_scu);
        let (x_scu, y_scu) = (scup % w_scu, scup / w_scu);
        let (scuw, scuh) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let (sw, sh) = (scuw as isize, scuh as isize);
        let p = scup as isize;
        let lr = self.nbr_lr(x_scu, y_scu, scup, scuw);
        let right = x_scu + scuw < w_scu;
        let below = y_scu + scuh < h_scu;
        let mut list: Vec<AffCand> = Vec::with_capacity(AFF_MAX_CAND);
        // Model based candidates.
        let nb: [(isize, bool); 5] = if lr == 2 {
            [
                (p + w * (sh - 1) + sw, right),
                (p - w, y_scu > 0),
                (p - w - 1, x_scu > 0 && y_scu > 0),
                (p + w * sh + sw, right && below),
                (p - w + sw, y_scu > 0 && right),
            ]
        } else {
            [
                (p + w * (sh - 1) - 1, x_scu > 0),
                (p - w + sw - 1, y_scu > 0),
                (p - w + sw, y_scu > 0 && right),
                (p + w * sh - 1, x_scu > 0 && below),
                (p - w - 1, x_scu > 0 && y_scu > 0),
            ]
        };
        let mut addr = [None::<usize>; 5];
        for (k, &(a, ok)) in nb.iter().enumerate() {
            addr[k] = self.inter_nb(a, ok).filter(|&u| (self.scu_at(u as isize) >> 8) & 3 != 0);
        }
        let tl: Vec<Option<usize>> = (0..5)
            .map(|k| {
                let u = addr[k]?;
                let a = self.seq.map_aff.get(u).copied().unwrap_or(0);
                u.checked_sub(((a >> 16) & 0xFF) as usize)?.checked_sub(self.seq.w_scu * (a >> 24) as usize)
            })
            .collect();
        let same = |i: usize, j: usize| addr[i].is_some() && addr[j].is_some() && tl[i] == tl[j];
        let (c2, c3, c4) = (same(2, 1), same(3, 0), same(4, 0) || same(4, 1));
        if c2 {
            addr[2] = None;
        }
        if c3 {
            addr[3] = None;
        }
        if c4 {
            addr[4] = None;
        }
        for k in 0..5 {
            if let Some(u) = addr[k] {
                let num = if (self.scu_at(u as isize) >> 8) & 3 == 1 { 2 } else { 3 };
                let mut c = AffCand { refi: [-1, -1], mv: [[[0; 2]; 3]; 2], num };
                for l in 0..2 {
                    let r = self.refi_of(u)[l];
                    if r >= 0 {
                        c.refi[l] = r;
                        c.mv[l] = self.model_mv(scup, u, l, cuw, cuh, num);
                    }
                }
                list.push(c);
            }
            if list.len() >= AFF_MAX_CAND {
                break;
            }
        }
        // Control point based candidates.
        let mut cp_mv = [[[0i32; 2]; 4]; 2];
        let mut cp_refi = [[-1i32; 4]; 2];
        let mut cp_valid = [false; 4];
        let mut take = |s: &Self, k: usize, u: usize| {
            let r = s.refi_of(u);
            for l in 0..2 {
                cp_refi[l][k] = i32::from(r[l]);
                let m = s.mv_of(u, l);
                cp_mv[l][k] = [i32::from(m[0]), i32::from(m[1])];
            }
            cp_valid[k] = true;
        };
        if let Some(&u) = self.corner(&[(p - w - 1, x_scu > 0 && y_scu > 0), (p - w, y_scu > 0), (p - 1, x_scu > 0)]).first() {
            take(self, 0, u);
        }
        if let Some(&u) = self.corner(&[(p - w + sw, y_scu > 0 && right), (p - w + sw - 1, y_scu > 0), (p + sw, right)]).first() {
            take(self, 1, u);
        }
        let ctu = self.seq.log2_ctu;
        let same_row = ((y_scu + scuh) << MIN_CU_LOG2 >> ctu) == (y_scu << MIN_CU_LOG2 >> ctu);
        let temporal = |s: &Self, scu: usize, cp_refi: &mut [[i32; 4]; 2], cp_mv: &mut [[[i32; 2]; 4]; 2], k: usize| -> Result<(), Error> {
            let (flags, tmvp) = s.mv_collocated(scu, scup)?;
            for l in 0..2 {
                if flags & (1 << l) != 0 && (l == 0 || s.slice_type == SLICE_B) {
                    cp_refi[l][k] = 0;
                    cp_mv[l][k] = [i32::from(tmvp[l][0]), i32::from(tmvp[l][1])];
                } else {
                    cp_refi[l][k] = -1;
                    cp_mv[l][k] = [0, 0];
                }
            }
            Ok(())
        };
        if lr & 1 != 0 {
            if let Some(&u) = self.corner(&[(p + w * sh - 1, x_scu > 0 && below), (p + w * (sh - 1) - 1, x_scu > 0)]).first() {
                take(self, 2, u);
            }
        } else {
            if x_scu > 0 && below && same_row {
                let scu = ((x_scu - 1) >> 1 << 1) + ((y_scu + scuh) >> 1 << 1) * w_scu;
                temporal(self, scu, &mut cp_refi, &mut cp_mv, 2)?;
            }
            cp_valid[2] = cp_refi[0][2] >= 0 || cp_refi[1][2] >= 0;
        }
        if lr & 2 != 0 {
            if let Some(&u) = self.corner(&[(p + w * sh + sw, right && below), (p + w * (sh - 1) + sw, right)]).first() {
                let r = self.refi_of(u);
                for l in 0..2 {
                    cp_refi[l][3] = i32::from(r[l]);
                    let m = self.mv_of(u, l);
                    cp_mv[l][3] = [i32::from(m[0]), i32::from(m[1])];
                }
            }
        } else if right && below && same_row {
            let scu = ((x_scu + scuw) >> 1 << 1) + ((y_scu + scuh) >> 1 << 1) * w_scu;
            temporal(self, scu, &mut cp_refi, &mut cp_mv, 3)?;
        }
        cp_valid[3] = cp_refi[0][3] >= 0 || cp_refi[1][3] >= 0;
        for m in 0..6 {
            self.constructed(cuw, cuh, &cp_valid, &cp_mv, &cp_refi, m, &mut list);
        }
        let mut out = [AffCand::default(); AFF_MAX_CAND];
        for (i, o) in out.iter_mut().enumerate() {
            *o = list.get(i).copied().unwrap_or(AffCand { refi: [0, if self.slice_type == SLICE_B { 0 } else { -1 }], mv: [[[0; 2]; 3]; 2], num: 2 });
        }
        Ok(out)
    }

    /// `xevd_get_affine_motion`: the control point vectors of the current unit.
    pub(super) fn affine_motion(&mut self, scup: usize, cuw: usize, cuh: usize) -> Result<(), Error> {
        if self.core.pred_mode == MODE_SKIP || self.core.inter_dir == PRED_DIR {
            let list = self.affine_merge_list(scup, cuw, cuh)?;
            let c = list.get(usize::from(self.core.mvp_idx[0]).min(AFF_MAX_CAND - 1)).copied().unwrap_or_default();
            self.core.affine = (c.num.max(2) - 1) as u8;
            for l in 0..2 {
                if c.refi[l] >= 0 {
                    self.core.refi[l] = c.refi[l];
                    self.core.aff_mv[l] = c.mv[l];
                } else {
                    self.core.refi[l] = -1;
                    self.core.mv[l] = [0, 0];
                }
            }
        } else {
            let vn = usize::from(self.core.affine) + 1;
            for l in 0..2 {
                if ((self.core.inter_dir + 1) >> l) & 1 == 1 {
                    let mut mvp = self.affine_amvp(scup, l, self.core.refi[l], cuw, cuh, vn);
                    let Some(m) = mvp.get_mut(usize::from(self.core.mvp_idx[l]).min(AFF_MAX_NUM_MVP - 1)) else { continue };
                    let d = self.core.aff_mvd[l];
                    for v in 0..vn {
                        self.core.aff_mv[l][v] = [m[v][0].wrapping_add(d[v][0]), m[v][1].wrapping_add(d[v][1])];
                        if v == 0 {
                            for t in 1..3 {
                                m[t] = [m[t][0].wrapping_add(d[0][0]), m[t][1].wrapping_add(d[0][1])];
                            }
                        }
                    }
                } else {
                    self.core.refi[l] = -1;
                    self.core.aff_mv[l] = [[0; 2]; 3];
                    self.core.mv[l] = [0, 0];
                }
            }
        }
        Ok(())
    }

    /// The history entry of an affine unit: the motion at the centre of the unit (`update_history_buffer_parse_affine`).
    pub(super) fn affine_history(&self, cuw: usize, cuh: usize) -> HistoryEntry {
        let c = &self.core;
        let (lw, lh) = (lg(cuw), lg(cuh));
        let mut e = HistoryEntry { refi: [-1, -1], mv: [[0; 2]; 2] };
        for l in 0..2 {
            if c.refi[l] < 0 {
                continue;
            }
            let ac = &c.aff_mv[l];
            let sx = i32::from(ac[0][0]) << 7;
            let sy = i32::from(ac[0][1]) << 7;
            let hx = (i32::from(ac[1][0]) - i32::from(ac[0][0])) << (7 - lw);
            let hy = (i32::from(ac[1][1]) - i32::from(ac[0][1])) << (7 - lw);
            let (vx, vy) = if c.affine == 2 {
                ((i32::from(ac[2][0]) - i32::from(ac[0][0])) << (7 - lh), (i32::from(ac[2][1]) - i32::from(ac[0][1])) << (7 - lh))
            } else {
                (-hy, hx)
            };
            let (px, py) = (1i32 << (lw - 1), 1i32 << (lh - 1));
            let tx = sx.wrapping_add(hx.wrapping_mul(px)).wrapping_add(vx.wrapping_mul(py));
            let ty = sy.wrapping_add(hy.wrapping_mul(px)).wrapping_add(vy.wrapping_mul(py));
            e.mv[l] = [clip16(rnd(tx, 7)), clip16(rnd(ty, 7))];
            e.refi[l] = c.refi[l];
        }
        e
    }

    /// `xevdm_set_affine_mvf`: the motion vector of every 4x4 unit of the affine coding unit.
    pub(super) fn affine_set_mvf(&mut self, scup: usize, cuw: usize, cuh: usize) {
        let c = &self.core;
        let vn = usize::from(c.affine) + 1;
        let (w_cu, h_cu) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let w_scu = self.seq.w_scu;
        let (sw, sh, _) = subblock_size(&c.aff_mv, c.refi, cuw, cuh, vn);
        let (sw_u, sh_u) = ((sw >> MIN_CU_LOG2).max(1), (sh >> MIN_CU_LOG2).max(1));
        let (half_w, half_h) = ((sw >> 1) as i32, (sh >> 1) as i32);
        let mut out: Vec<(usize, usize, [i16; 2])> = Vec::new();
        for l in 0..2 {
            if c.refi[l] < 0 {
                continue;
            }
            let ac = &c.aff_mv[l];
            let (sx, sy) = (i32::from(ac[0][0]) << 7, i32::from(ac[0][1]) << 7);
            let d = |a: usize, b: usize, k: usize, sh: u32| (i32::from(ac[a][k]) - i32::from(ac[b][k])) << (7 - sh);
            let (lw, lh) = (lg(cuw), lg(cuh));
            let (hx, hy) = (d(1, 0, 0, lw), d(1, 0, 1, lw));
            let (vx, vy) = if vn == 3 { (d(2, 0, 0, lh), d(2, 0, 1, lh)) } else { (-hy, hx) };
            let mut h = 0;
            while h < h_cu {
                let mut w = 0;
                while w < w_cu {
                    let mv = if w == 0 && h == 0 {
                        ac[0]
                    } else if w + sw_u == w_cu && h == 0 {
                        ac[1]
                    } else if w == 0 && h + sh_u == h_cu && vn == 3 {
                        ac[2]
                    } else {
                        let px = ((w << MIN_CU_LOG2) as i32) + half_w;
                        let py = ((h << MIN_CU_LOG2) as i32) + half_h;
                        let tx = sx.wrapping_add(hx.wrapping_mul(px)).wrapping_add(vx.wrapping_mul(py));
                        let ty = sy.wrapping_add(hy.wrapping_mul(px)).wrapping_add(vy.wrapping_mul(py));
                        let (tx, ty) = (rnd(tx, 5).clamp(-(1 << 17), (1 << 17) - 1), rnd(ty, 5).clamp(-(1 << 17), (1 << 17) - 1));
                        [(tx >> 2) as i16, (ty >> 2) as i16]
                    };
                    for y in h..(h + sh_u).min(h_cu) {
                        for x in w..(w + sw_u).min(w_cu) {
                            out.push((l, scup + x + y * w_scu, mv));
                        }
                    }
                    w += sw_u;
                }
                h += sh_u;
            }
        }
        for (l, k, mv) in out {
            if let Some(m) = self.cur.map_mv.get_mut(k) {
                m[l] = mv;
            }
            if let Some(m) = self.cur.map_umv.get_mut(k) {
                m[l] = mv;
            }
        }
    }

    /// `xevdm_affine_mc`: the prediction of an affine unit (both lists averaged).
    pub(super) fn affine_mc(&self, x: usize, y: usize, cuw: usize, cuh: usize, pred: &mut [Vec<i16>; 3], pred1: &mut [Vec<i16>; 3]) -> Result<(), Error> {
        let c = &self.core;
        let vn = usize::from(c.affine) + 1;
        let (sw, sh, mem_ok) = subblock_size(&c.aff_mv, c.refi, cuw, cuh, vn);
        let mut bidx = 0;
        for l in 0..2 {
            if c.refi[l] < 0 {
                continue;
            }
            let pic = self.ref_pic(c.refi[l], l)?;
            let out = if bidx == 0 { &mut *pred } else { &mut *pred1 };
            self.affine_mc_list(x, y, cuw, cuh, &c.aff_mv[l], pic, vn, sw, sh, mem_ok, out);
            bidx += 1;
        }
        if bidx == 2 {
            for (a, b) in pred.iter_mut().zip(pred1.iter()) {
                for (p, q) in a.iter_mut().zip(b.iter()) {
                    *p = ((i32::from(*p) + i32::from(*q) + 1) >> 1) as i16;
                }
            }
        }
        Ok(())
    }

    /// `xevdm_affine_mc_lc`: one reference list.
    #[allow(clippy::too_many_arguments)]
    fn affine_mc_list(
        &self,
        x: usize,
        y: usize,
        cuw: usize,
        cuh: usize,
        ac: &Cp,
        pic: &crate::dpb::Pic,
        vn: usize,
        sw: usize,
        sh: usize,
        mem_ok: bool,
        out: &mut [Vec<i16>; 3],
    ) {
        let (pic_w, pic_h) = (self.seq.w as i32, self.seq.h as i32);
        let (xi, yi) = (x as i32, y as i32);
        let (cw, ch) = (cuw as i32, cuh as i32);
        let mc_prec = 4;
        let shift = BIT - 2;
        let (hor_max, ver_max) = ((pic_w + MAX_CU_SIZE as i32 - xi - cw) << mc_prec, (pic_h + MAX_CU_SIZE as i32 - yi - ch) << mc_prec);
        let (hor_min, ver_min) = ((-(MAX_CU_SIZE as i32) - xi) << mc_prec, (-(MAX_CU_SIZE as i32) - yi) << mc_prec);
        let (hor, ver) = model(ac, cuw, cuh, vn, BIT);
        let (sx, sy) = (i32::from(ac[0][0]) << BIT, i32::from(ac[0][1]) << BIT);
        let n_c = if self.seq.chroma { 3 } else { 1 };
        let bd = |comp: usize| if comp == 0 { self.bdl() } else { self.bdc() };
        let plane = |comp: usize| pic.planes.get(comp).map(|p| RefPlane { data: &p.data, stride: p.stride, w: p.w, h: p.h });
        if sw < ADAPT_EIF_SIZE || sh < ADAPT_EIF_SIZE {
            let (max_mv, min_mv) = eif_clip_range(xi, yi, cw, ch, hor, ver, [sx, sy], pic_w, pic_h, !mem_ok);
            for comp in 0..n_c {
                let Some(rp) = plane(comp) else { continue };
                let Some(o) = out.get_mut(comp) else { continue };
                eif_mc(&rp, cuw, cuh, x, y, [sx, sy], hor, ver, max_mv, min_mv, comp != 0, bd(comp), o);
            }
            return;
        }
        let (half_w, half_h) = ((sw >> 1) as i32, (sh >> 1) as i32);
        let mut h = 0;
        while h < cuh {
            let mut w = 0;
            while w < cuw {
                let tx = sx.wrapping_add(hor[0].wrapping_mul(half_w + w as i32)).wrapping_add(ver[0].wrapping_mul(half_h + h as i32));
                let ty = sy.wrapping_add(hor[1].wrapping_mul(half_w + w as i32)).wrapping_add(ver[1].wrapping_mul(half_h + h as i32));
                let ori = [rnd(tx, shift).clamp(-(1 << 17), (1 << 17) - 1), rnd(ty, shift).clamp(-(1 << 17), (1 << 17) - 1)];
                let cl = [ori[0].clamp(hor_min, hor_max), ori[1].clamp(ver_min, ver_max)];
                let gx = (((xi + w as i32) << mc_prec) + cl[0]) as i64;
                let gy = (((yi + h as i32) << mc_prec) + cl[1]) as i64;
                for comp in 0..n_c {
                    let Some(rp) = plane(comp) else { continue };
                    let (bw, bh, ox, oy, stride) = if comp == 0 { (sw, sh, w, h, cuw) } else { (sw >> 1, sh >> 1, w >> 1, h >> 1, cuw >> 1) };
                    let mut blk = vec![0i16; bw * bh];
                    dsp::mc_affine(&rp, gx, gy, ori, comp == 0, bw, bh, bd(comp), &mut blk);
                    let Some(o) = out.get_mut(comp) else { continue };
                    for r in 0..bh {
                        if let (Some(d), Some(s)) = (o.get_mut((oy + r) * stride + ox..(oy + r) * stride + ox + bw), blk.get(r * bw..(r + 1) * bw)) {
                            d.copy_from_slice(s);
                        }
                    }
                }
                w += sw;
            }
            h += sh;
        }
    }
}

/// `eif_derive_mv_clip_range`: `(max, min)` per component, in 1/32 sample units.
#[allow(clippy::too_many_arguments)]
fn eif_clip_range(
    x: i32,
    y: i32,
    cuw: i32,
    cuh: i32,
    hor: [i32; 2],
    ver: [i32; 2],
    scale: [i32; 2],
    pic_w: i32,
    pic_h: i32,
    range_clip: bool,
) -> ([i32; 2], [i32; 2]) {
    let cu = MAX_CU_SIZE as i32;
    let max_pic = [(pic_w + cu - x - cuw - 1) << 5, (pic_h + cu - y - cuh - 1) << 5];
    let min_pic = [(-x - cu) << 5, (-y - cu) << 5];
    let (mut mx, mut mn) = ([0i32; 2], [0i32; 2]);
    let pos = [cuw >> 1, cuh >> 1];
    for c in 0..2 {
        if !range_clip {
            mx[c] = max_pic[c];
            mn[c] = min_pic[c];
        } else {
            let center = rnd(scale[c].wrapping_add(hor[c].wrapping_mul(pos[0])).wrapping_add(ver[c].wrapping_mul(pos[1])), 4);
            let dim = if c == 0 { cuw } else { cuh };
            let spread = MV_DEV_BB2.get((dim.trailing_zeros() as usize).wrapping_sub(3)).copied().unwrap_or(0);
            mn[c] = center - spread;
            mx[c] = center + spread;
            if mn[c] < min_pic[c] {
                mn[c] = min_pic[c];
                mx[c] = max_pic[c].min(min_pic[c] + 2 * spread);
            } else if mx[c] > max_pic[c] {
                mx[c] = max_pic[c];
                mn[c] = min_pic[c].max(max_pic[c] - 2 * spread);
            }
        }
        mx[c] = mx[c].clamp(-(1 << 17), (1 << 17) - 1);
        mn[c] = mn[c].clamp(-(1 << 17), (1 << 17) - 1);
    }
    (mx, mn)
}

/// `xevdm_eif_mc` of one component into `dst` (stride: the block width).
#[allow(clippy::too_many_arguments)]
fn eif_mc(
    rp: &RefPlane<'_>,
    cuw: usize,
    cuh: usize,
    x: usize,
    y: usize,
    scale: [i32; 2],
    hor: [i32; 2],
    ver: [i32; 2],
    max_mv: [i32; 2],
    min_mv: [i32; 2],
    chroma: bool,
    bd: u32,
    dst: &mut [i16],
) {
    let (mut bw, mut bh) = (cuw as i32, cuh as i32);
    let (mut mv0, mut mx, mut mn) = (scale, max_mv, min_mv);
    let (mut px, mut py) = (x as i64, y as i64);
    if chroma {
        mv0 = [mv0[0] >> 1, mv0[1] >> 1];
        mx = [mx[0] >> 1, mx[1] >> 1];
        mn = [mn[0] >> 1, mn[1] >> 1];
        bw >>= 1;
        bh >>= 1;
        px >>= 1;
        py >>= 1;
    }
    // Whether the vector range clipping can occur (`can_mv_clipping_occurs`).
    let start = [mv0[0] - hor[0] - ver[0], mv0[1] - hor[1] - ver[1]];
    let (cw, chh) = (bw + 1, bh + 1);
    let mut clip = false;
    for c in 0..2 {
        let corners = [start[c], start[c] + cw * hor[c], start[c] + chh * ver[c], start[c] + cw * hor[c] + chh * ver[c]];
        if corners.iter().any(|&v| (v >> 4) > mx[c] || (v >> 4) < mn[c]) {
            clip = true;
        }
    }
    let bits = bd as i32;
    let shift1 = (bits - 8).min(4);
    let shift2 = (20 - bits).max(8);
    let offset2 = 1i32 << (shift2 - 1);
    let stride = MAX_CU_SIZE + 2;
    let mut tmp = vec![0i16; stride * (MAX_CU_SIZE + 2)];
    let mut line = start;
    for yy in -1..=bh {
        let mut t = line;
        for xx in -1..=bw {
            let mut mvx = t[0] >> 4;
            let mut mvy = t[1] >> 4;
            if clip {
                mvx = mvx.clamp(mn[0], mx[0]);
                mvy = mvy.clamp(mn[1], mx[1]);
            }
            let xi = i64::from(xx) + i64::from(mvx >> 5);
            let yi = i64::from(yy) + i64::from(mvy >> 5);
            let (fx, fy) = (mvx & 31, mvy & 31);
            let r = |dx: i64, dy: i64| i32::from(rp.sample(px + xi + dx, py + yi + dy));
            let s1 = ((64 - 2 * fx) * r(0, 0) + 2 * fx * r(1, 0)) >> shift1;
            let s2 = ((64 - 2 * fx) * r(0, 1) + 2 * fx * r(1, 1)) >> shift1;
            let (s1, s2) = (i32::from(s1 as i16), i32::from(s2 as i16));
            let v = ((64 - 2 * fy) * s1 + 2 * fy * s2 + offset2) >> shift2;
            if let Some(o) = tmp.get_mut((yy + 1) as usize * stride + (xx + 1) as usize) {
                *o = v as i16;
            }
            t[0] = t[0].wrapping_add(hor[0]);
            t[1] = t[1].wrapping_add(hor[1]);
        }
        line[0] = line[0].wrapping_add(ver[0]);
        line[1] = line[1].wrapping_add(ver[1]);
    }
    // xevdm_eif_filter
    let sh2 = (bits + 5 - 16).max(0);
    let sh3 = 6 - sh2;
    let off2 = if sh2 == 0 { i32::MIN } else { 1 << (sh2 - 1) };
    let off3 = 1i32 << (sh3 - 1);
    for row in 0..(bh + 2) as usize {
        for xx in 1..=bw as usize {
            let g = |k: usize| i32::from(tmp.get(row * stride + k).copied().unwrap_or(0));
            let v = (-g(xx - 1) + g(xx) * 10 - g(xx + 1)).wrapping_add(off2) >> sh2;
            if let Some(o) = tmp.get_mut(row * stride + xx - 1) {
                *o = v as i16;
            }
        }
    }
    let max = (1i32 << bd) - 1;
    for yy in 0..bh as usize {
        for xx in 0..bw as usize {
            let g = |r: usize| i32::from(tmp.get(r * stride + xx).copied().unwrap_or(0));
            let v = ((-g(yy) + g(yy + 1) * 10 - g(yy + 2)).wrapping_add(off3) >> sh3) as i16;
            if let Some(o) = dst.get_mut(yy * bw as usize + xx) {
                *o = i32::from(v).clamp(0, max) as i16;
            }
        }
    }
}
