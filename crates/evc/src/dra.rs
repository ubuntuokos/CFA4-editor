// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//! Dynamic range adjustment of the Main profile: the DRA APS
//! (`xevdm_eco_dra_aps_param`) and the inverse mapping that xevd applies to
//! every output picture (`xevdm_dra.c`, xevd v0.8.0, BSD-3-Clause). The
//! mapping only touches the output copy; reference pictures stay as decoded.
//! Index and division hazards of the reference (look-up tables read with
//! out-of-range samples, scales of zero) are errors or clamps here.

use crate::Error;
use crate::bits::Bits;

const LUT: usize = 1024;
const SCALE_BITS: i32 = 9;
const INV_SCALE_BITS: i32 = 9;
const MAX_RANGES: usize = 32;

/// `g_dra_chroma_qp_offset_tbl`: approximation of a log function.
const CHROMA_QP_OFFSET: [i32; 55] = [
    0, 1, 1, 1, 1, 1, 2, 2, 3, 4, 4, 6, 7, 9, 11, 14, 18, 23, 29, 36, 45, 57, 72, 91, 114, 144, 181, 228, 287, 362, 456, 575, 724, 912, 1149, 1448, 1825, 2299,
    2896, 3649, 4598, 5793, 7298, 9195, 11585, 14596, 18390, 23170, 29193, 36781, 46341, 58386, 73562, 92682, 116772,
];

/// `g_dra_exp_nom_v2`: approximation of an exp function.
const EXP_NOM: [i32; 25] = [128, 144, 161, 181, 203, 228, 256, 287, 322, 362, 406, 456, 512, 574, 645, 724, 812, 912, 1024, 1149, 1290, 1448, 1625, 1825, 2048];

/// The signalled parameters of one DRA APS (`SIG_PARAM_DRA`).
#[derive(Clone, Debug)]
pub(crate) struct DraParams {
    num_ranges: usize,
    in_ranges: [i32; MAX_RANGES + 1],
    scales: [i32; MAX_RANGES],
    cb_scale: i32,
    cr_scale: i32,
    table_idx: i32,
    desc2: i32,
}

/// `xevdm_eco_dra_aps_param`; the 5-bit id and the 3-bit type are read already.
pub(crate) fn parse_aps(bs: &mut Bits<'_>, bit_depth: u8) -> Result<DraParams, Error> {
    let desc1 = bs.bits(4) as i32;
    let desc2 = bs.bits(4) as i32;
    if desc1 != 4 || desc2 != 9 {
        return Err(Error::Unsupported("DRA scale descriptors other than 4 and 9"));
    }
    let num_bits = (desc1 + desc2) as u32;
    let n_minus1 = bs.ue() as usize;
    if n_minus1 >= MAX_RANGES {
        return Err(Error::Malformed("DRA number of ranges"));
    }
    let n = n_minus1 + 1;
    let equal = bs.flag();
    let global_offset = bs.bits(10) as i32;
    let max_val = 1023.min((1i32 << bit_depth) - 1);
    if global_offset < 1 || global_offset > max_val {
        return Err(Error::Malformed("DRA global offset"));
    }
    let mut delta = [0i32; MAX_RANGES];
    if equal {
        delta[0] = bs.bits(10) as i32;
    } else {
        for d in delta.iter_mut().take(n) {
            *d = bs.bits(10) as i32;
            if *d < 1 || *d > max_val {
                return Err(Error::Malformed("DRA range delta"));
            }
        }
    }
    let mut p = DraParams { num_ranges: n, in_ranges: [0; MAX_RANGES + 1], scales: [0; MAX_RANGES], cb_scale: 0, cr_scale: 0, table_idx: 0, desc2 };
    for s in p.scales.iter_mut().take(n) {
        *s = bs.bits(num_bits) as i32;
        if *s < 1 || *s >= (4 << desc2) {
            return Err(Error::Malformed("DRA scale value"));
        }
    }
    p.cb_scale = bs.bits(num_bits) as i32;
    p.cr_scale = bs.bits(num_bits) as i32;
    if p.cb_scale >= (4 << desc2) || p.cr_scale >= (4 << desc2) {
        return Err(Error::Malformed("DRA chroma scale value"));
    }
    p.table_idx = bs.ue().min(i32::MAX as u32) as i32;
    if p.table_idx > 58 {
        return Err(Error::Malformed("DRA table index"));
    }
    // The reference's extension flag is asserted to be zero; trailing bits follow.
    if bs.overrun {
        return Err(Error::Truncated);
    }
    let shift = (i32::from(bit_depth) - 10).max(0);
    p.in_ranges[0] = global_offset << shift;
    for i in 1..=n {
        let d = if equal { delta[0] } else { delta[i - 1] };
        p.in_ranges[i] = p.in_ranges[i - 1].wrapping_add(d << shift);
    }
    Ok(p)
}

/// `xevd_get_dra_range_idx_gen`.
fn range_idx(sample: i32, ranges: &[i32], n: usize) -> usize {
    for i in 0..n {
        if ranges.get(i + 1).is_some_and(|&r| sample < r) {
            return i;
        }
    }
    n.saturating_sub(1)
}

/// The inverse look-up tables of one parameter set.
pub(crate) struct Dra {
    luma: Vec<i32>,
    chroma: [Vec<i32>; 2],
}

/// `xevd_get_scaled_chroma_qp2`: the chroma QP mapping at `qp`.
fn scaled_chroma_qp(map: &[[i32; 94]; 2], base: i32, comp: usize, qp: i32, bit_depth: i32) -> i32 {
    let off = 6 * (bit_depth - 8);
    let q = qp.clamp(-off, 57);
    let k = (q + base).clamp(0, 93) as usize;
    map.get(comp - 1).map_or(0, |t| t[k])
}

/// `xevd_correct_local_chroma_scale`.
fn local_chroma_scale(p: &DraParams, luma_scale: i32, comp: usize, map: &[[i32; 94]; 2], base: i32, bd: i32) -> Result<i32, Error> {
    let bad = Error::Malformed("DRA chroma scale");
    if p.table_idx == 58 {
        return Ok(if comp == 1 { p.cb_scale } else { p.cr_scale });
    }
    let scale_off = 1i32 << SCALE_BITS;
    let table0_shift = (EXP_NOM.len() as i32) >> 1;
    let scale = if comp == 1 { p.cb_scale } else { p.cr_scale }.wrapping_mul(luma_scale);
    let shift1 = p.table_idx - scaled_chroma_qp(map, base, comp, p.table_idx, bd);
    let scale9 = scale.wrapping_add(1 << 8) >> 9;
    let idx = range_idx(scale9, &CHROMA_QP_OFFSET, CHROMA_QP_OFFSET.len() - 1);
    let num = scale9 - CHROMA_QP_OFFSET[idx];
    let denom = CHROMA_QP_OFFSET[idx + 1] - CHROMA_QP_OFFSET[idx];
    let mut qp_int = 2 * idx as i32 - 60;
    let qp_frac = if num == 0 {
        qp_int -= 1;
        0
    } else {
        if denom == 0 {
            return Err(bad);
        }
        let f = scale_off.wrapping_mul(num << 1) / denom;
        qp_int += f / scale_off;
        scale_off - (f % scale_off)
    };
    let local_qpi = p.table_idx - qp_int;
    let lo = -(6 * (bd - 8));
    let qp0 = scaled_chroma_qp(map, base, comp, local_qpi.clamp(lo, 57), bd);
    let qp1 = scaled_chroma_qp(map, base, comp, (local_qpi + 1).clamp(lo, 57), bd);
    let qp_ch_dec = (qp1 - qp0).wrapping_mul(qp_frac);
    let mut frac_adj = qp_ch_dec % (1 << 9);
    let int_adj = qp_ch_dec >> 9;
    frac_adj = qp_frac - frac_adj;
    let shift2 = local_qpi - qp0 - int_adj;
    let mut shift = shift2 - shift1;
    if frac_adj < 0 {
        shift -= 1;
        frac_adj += 1 << 9;
    }
    let at = |s: i32| EXP_NOM[(s.clamp(-12, 12) + table0_shift) as usize];
    let clipped = shift.clamp(-12, 12);
    let scale_shift = at(clipped);
    let shift_frac = if shift >= 0 { at(shift + 1) - at(clipped) } else { at(clipped) - at(shift - 1) };
    let out = scale_shift.wrapping_add(shift_frac.wrapping_mul(frac_adj).wrapping_add(1 << (SCALE_BITS - 1)) >> SCALE_BITS);
    Ok(scale.wrapping_mul(out).wrapping_add(1 << 17) >> 18)
}

impl Dra {
    /// `xevd_init_dra`: signalled parameters to inverse look-up tables.
    /// `map` / `base` are the chroma QP mapping of the sequence.
    pub(crate) fn new(p: &DraParams, bit_depth: u8, map: &[[i32; 94]; 2], base: i32) -> Result<Self, Error> {
        let bd = i32::from(bit_depth);
        let n = p.num_ranges;
        let frac = p.desc2;
        let mult_bits = SCALE_BITS + INV_SCALE_BITS;
        // xevd_construct_dra
        let mut out = [0i32; MAX_RANGES + 1];
        for i in 1..=n {
            out[i] = out[i - 1].wrapping_add((p.in_ranges[i] - p.in_ranges[i - 1]).wrapping_mul(p.scales[i - 1]));
        }
        let mut inv_off = [0i32; MAX_RANGES];
        let mut inv_scale = [0i32; MAX_RANGES];
        for i in 0..n {
            let s = p.scales[i];
            if s <= 0 {
                return Err(Error::Malformed("DRA scale value"));
            }
            let inv = ((1i32 << mult_bits) + (s >> 1)) / s;
            let diff = out[i + 1].wrapping_mul(inv);
            inv_off[i] = (p.in_ranges[i + 1].wrapping_shl(mult_bits as u32).wrapping_sub(diff).wrapping_add(1 << (frac - 1))) >> frac;
            inv_scale[i] = inv;
        }
        for o in out.iter_mut().take(n + 1) {
            *o = o.wrapping_add(1 << (frac - 1)) >> frac;
        }
        // xevd_compensate_chroma_shift_table
        let mut chroma_inv = [[0i32; MAX_RANGES]; 2];
        for (ch, tab) in chroma_inv.iter_mut().enumerate() {
            for i in 0..n {
                let c = local_chroma_scale(p, p.scales[i], ch + 1, map, base, bd)?;
                if c == 0 {
                    return Err(Error::Malformed("DRA chroma scale of zero"));
                }
                tab[i] = ((1i32 << 18) + (c >> 1)) / c;
            }
        }
        // xevd_build_dra_luma_lut
        let mut luma = vec![0i32; LUT];
        for (i, v) in luma.iter_mut().enumerate() {
            let r = range_idx(i as i32, &out, n);
            let value = (i as i32).wrapping_mul(inv_scale[r]);
            *v = (inv_off[r].wrapping_add(value).wrapping_add(1 << 8) >> 9).clamp(0, LUT as i32 - 1);
        }
        // xevd_build_dra_chroma_lut
        let mut chroma = [vec![0i32; LUT], vec![0i32; LUT]];
        for (ch, lut) in chroma.iter_mut().enumerate() {
            let mut ranges2 = [0i32; MAX_RANGES + 2];
            let mut mscale = [0i32; MAX_RANGES + 2];
            let mut moffset = [0i32; MAX_RANGES + 2];
            ranges2[0] = out[0];
            moffset[0] = chroma_inv[ch][0];
            for i in 1..=n {
                ranges2[i] = (out[i - 1] + out[i]) / 2;
            }
            for i in 1..n {
                let delta_range = ranges2[i + 1] - ranges2[i];
                moffset[i] = chroma_inv[ch][i - 1];
                let delta_scale = chroma_inv[ch][i] - moffset[i];
                if delta_range == 0 {
                    return Err(Error::Malformed("DRA chroma range of zero"));
                }
                mscale[i] = (delta_scale.wrapping_mul(1 << bd).wrapping_add(delta_range >> 1)) / delta_range;
            }
            mscale[n] = 0;
            moffset[n] = chroma_inv[ch][n - 1];
            for (i, v) in lut.iter_mut().enumerate() {
                // The reference compares with an unset entry one past the last range; the result is the same.
                let r = range_idx(i as i32, &ranges2, n + 1).min(n);
                let run_i = i as i32 - ranges2[r];
                let run_s = mscale[r].wrapping_mul(run_i).wrapping_add(1 << (bd - 1)) >> bd;
                *v = moffset[r].wrapping_add(run_s);
            }
        }
        Ok(Self { luma, chroma })
    }

    /// `xevd_apply_filter`: inverse mapping of the chroma planes (from the
    /// still unmapped luma), then of the luma plane. Planes are `[Y, Cb, Cr]`
    /// of `w` x `h` luma samples; chroma is `ceil(w/2)` x `ceil(h/2)`.
    pub(crate) fn apply(&self, planes: &mut [Vec<u16>], w: usize, h: usize) {
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        if let Some((luma, chroma)) = planes.split_first_mut() {
            for (c, plane) in chroma.iter_mut().enumerate().take(2) {
                let Some(lut) = self.chroma.get(c) else { continue };
                for y in 0..ch {
                    for x in 0..cw {
                        let r = luma.get(2 * y * w + 2 * x).copied().unwrap_or(0);
                        let scale = lut.get((r as usize).min(LUT - 1)).copied().unwrap_or(0);
                        if let Some(s) = plane.get_mut(y * cw + x) {
                            let v = i32::from(*s as i16) - 512;
                            let mut off = v;
                            if v < 0 {
                                off = -off;
                            }
                            off = off.wrapping_mul(scale).wrapping_add(1 << (INV_SCALE_BITS - 1)) >> INV_SCALE_BITS;
                            if v < 0 {
                                off = -off;
                            }
                            *s = (512 + off) as i16 as u16;
                        }
                    }
                }
            }
            for s in luma.iter_mut() {
                *s = self.luma.get((*s as usize).min(LUT - 1)).copied().unwrap_or(0) as u16;
            }
        }
    }
}
