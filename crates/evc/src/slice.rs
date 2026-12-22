// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//! Picture decoding: coding tree, coding unit syntax, reconstruction and the
//! deblocking pass (`xevd.c`, `xevd_eco.c`, `xevd_util.c`, `xevd_df.c`).
//!
//! The reference decoder parses a whole slice before reconstructing it; the
//! port decodes and reconstructs each coding unit in turn, which reads the
//! same neighbour data (reconstruction only looks at coding units that are
//! already reconstructed, parsing only at ones already parsed).

use crate::bits::Bits;
use crate::dpb::{MAX_REFS, Pic, Plane, Refp};
use crate::dsp::{self, Nbr, RefPlane};
use crate::params::{NUT_IDR, NalHeader, SLICE_B, SLICE_I, SLICE_P, Sps};
use crate::sbac::{Cm, Model, Sbac, Unary};
use crate::tables::{DF_ST, MPM};
use crate::{Decoder, Error};

mod aff;

const MIN_CU_LOG2: u32 = 2;

// map_scu bits (MCU_*).
const IF: u32 = 1 << 15;
const SF: u32 = 1 << 23;
const CBFL: u32 = 1 << 24;
const IBC: u32 = 1 << 26;
const COD: u32 = 1 << 31;

const NO_SPLIT: u8 = 0;
const SPLIT_BI_VER: u8 = 1;
const SPLIT_BI_HOR: u8 = 2;
const SPLIT_TRI_VER: u8 = 3;
const SPLIT_TRI_HOR: u8 = 4;
const SPLIT_QUAD: u8 = 5;

/// `xevd_tbl_split_flag_ctx` (entries that are never reached are 0).
const SPLIT_FLAG_CTX: [[u8; 6]; 6] = [[0, 4, 4, 0, 0, 0], [4, 4, 3, 3, 2, 2], [4, 3, 3, 2, 2, 1], [0, 3, 2, 2, 1, 1], [0, 2, 2, 1, 1, 0], [0, 2, 1, 1, 0, 0]];

/// Tree types of a coding unit (`TREE_TYPE`): luma and chroma, luma only or chroma only (local dual tree).
const TREE_LC: u8 = 0;
const TREE_L: u8 = 1;
const TREE_C: u8 = 2;
/// Mode constraints (`MODE_CONS`).
const CONS_ALL: u8 = 0;
const CONS_INTRA: u8 = 1;
const CONS_INTER: u8 = 2;

const MODE_INTRA: u8 = 0;
const MODE_INTER: u8 = 1;
const MODE_SKIP: u8 = 2;
/// Current-picture referencing (`MODE_IBC`).
const MODE_IBC: u8 = 3;

const PRED_L0: u8 = 0;
const PRED_L1: u8 = 1;
const PRED_BI: u8 = 2;
const PRED_DIR: u8 = 4;
const PRED_IBC: u8 = 7;

const MVP_SCALING_PRECISION: u32 = 5;
const MAX_CU_SIZE: usize = 128;

/// The merge candidate list of `xevdm_get_motion_merge_main`: reference indices and motion vectors.
/// One entry of the HMVP history: reference indices and motion vectors of an inter unit.
#[derive(Clone, Copy)]
struct HistoryEntry {
    refi: [i8; 2],
    mv: [[i16; 2]; 2],
}

struct MergeList {
    refi: [[i8; 6]; 2],
    mv: [[[i16; 2]; 6]; 2],
}

impl MergeList {
    /// `xevdm_get_merge_insert_mv` into slot `k`.
    fn insert(&mut self, k: usize, refi: [i8; 2], mv: [[i16; 2]; 2], b: bool, bi_ok: bool) {
        let valid = |r: i8| if r >= 0 { r } else { -1 };
        let (Some(r0), Some(m0)) = (self.refi[0].get_mut(k), self.mv[0].get_mut(k)) else { return };
        *r0 = valid(refi[0]);
        *m0 = mv[0];
        if b {
            let (Some(r1), Some(m1)) = (self.refi[1].get_mut(k), self.mv[1].get_mut(k)) else { return };
            if refi[0] < 0 || bi_ok {
                *r1 = valid(refi[1]);
                *m1 = mv[1];
            } else {
                *r1 = -1;
                *m1 = [0, 0];
            }
        }
    }

    /// `check_redundancy`: drops the candidate at `*cnt` when an earlier one equals it.
    fn redundancy(&self, b: bool, cnt: &mut usize) {
        let c = *cnt;
        for i in (0..c).rev() {
            let same = |l: usize| self.refi[l].get(c) == self.refi[l].get(i) && self.mv[l].get(c) == self.mv[l].get(i);
            if same(0) && (!b || same(1)) {
                *cnt -= 1;
                break;
            }
        }
    }
}

/// `scaling_mv`.
fn scaling_mv(ratio: i32, mv: [i16; 2]) -> [i16; 2] {
    let f = |v: i16| -> i16 {
        let t = i32::from(v).wrapping_mul(ratio);
        let r = if t == 0 {
            0
        } else if t > 0 {
            t.wrapping_add(1 << (MVP_SCALING_PRECISION - 1)) >> MVP_SCALING_PRECISION
        } else {
            -((t.wrapping_neg().wrapping_add(1 << (MVP_SCALING_PRECISION - 1))) >> MVP_SCALING_PRECISION)
        };
        r.clamp(-(1 << 15), (1 << 15) - 1) as i16
    };
    [f(mv[0]), f(mv[1])]
}

// `bi_idx` values.
const BI_FL0: u8 = 2;
const BI_FL1: u8 = 3;

// Availability bits (AVAIL_*).
const AV_UP: u16 = 1 << 0;
const AV_LE: u16 = 1 << 1;
const AV_UP_RI: u16 = 1 << 6;

/// Per-sequence geometry and the maps of the picture being decoded.
pub(crate) struct Seq {
    w: usize,
    h: usize,
    chroma: bool,
    bit_depth: u32,
    log2_ctu: u32,
    w_lcu: usize,
    h_lcu: usize,
    w_scu: usize,
    h_scu: usize,
    map_scu: Vec<u32>,
    /// `map_affine`: log2 size and position inside the coding unit of every unit of an affine coding unit.
    map_aff: Vec<u32>,
    cod_eco: Vec<u8>,
    /// `map_tidx`: the tile of every 4x4 unit.
    map_tidx: Vec<u8>,
    map_ipm: Vec<i8>,
    /// `ats_inter_info` of every 4x4 unit.
    map_ats: Vec<u8>,
    /// `map_cu_mode`: log2 width (bits 24..28) and height (28..32) of the coding unit of every 4x4 unit.
    cu_mode: Vec<u32>,
    /// Scan tables `[log2_w - 1][log2_h - 1]`.
    scan: Vec<Vec<Vec<u16>>>,
    /// Their inverses (raster position to scan position).
    scan_inv: Vec<Vec<Vec<u16>>>,
}

impl Seq {
    pub(crate) fn new(sps: &Sps) -> Self {
        let w = sps.width as usize;
        let h = sps.height as usize;
        let w_scu = w.div_ceil(4);
        let h_scu = h.div_ceil(4);
        let f_scu = w_scu * h_scu;
        let mut scan = Vec::new();
        let mut scan_inv = Vec::new();
        for lx in 1..=6u32 {
            let mut row = Vec::new();
            let mut row_inv = Vec::new();
            for ly in 1..=6u32 {
                let z = zigzag(1 << lx, 1 << ly);
                let mut inv = vec![0u16; z.len()];
                for (i, &p) in z.iter().enumerate() {
                    if let Some(d) = inv.get_mut(usize::from(p)) {
                        *d = i as u16;
                    }
                }
                row.push(z);
                row_inv.push(inv);
            }
            scan.push(row);
            scan_inv.push(row_inv);
        }
        Self {
            w,
            h,
            chroma: sps.chroma_format_idc != 0,
            bit_depth: sps.bit_depth_luma,
            log2_ctu: sps.log2_ctu,
            w_lcu: w.div_ceil(1 << sps.log2_ctu),
            h_lcu: h.div_ceil(1 << sps.log2_ctu),
            w_scu,
            h_scu,
            map_scu: vec![0; f_scu],
            map_aff: vec![0; f_scu],
            cod_eco: vec![0; f_scu],
            map_tidx: vec![0; f_scu],
            map_ipm: vec![-1; f_scu],
            map_ats: vec![0; f_scu],
            cu_mode: vec![0; f_scu],
            scan,
            scan_inv,
        }
    }

    pub(crate) fn matches(&self, sps: &Sps) -> bool {
        self.w == sps.width as usize && self.h == sps.height as usize && self.chroma == (sps.chroma_format_idc != 0) && self.bit_depth == sps.bit_depth_luma
    }

    fn scu(&self, i: isize) -> u32 {
        if i < 0 {
            return 0;
        }
        self.map_scu.get(i as usize).copied().unwrap_or(0)
    }

    /// Whether the 4x4 units `a` and `b` are in the same tile.
    fn same_tile(&self, a: usize, b: usize) -> bool {
        self.map_tidx.get(a) == self.map_tidx.get(b)
    }

    /// `set_tile_info`: the tile of every 4x4 unit.
    fn set_tiles(&mut self, tiles: &[Tile]) {
        let ctu_scu = 1usize << (self.log2_ctu - MIN_CU_LOG2);
        for (i, t) in tiles.iter().enumerate() {
            let (x0, y0) = (t.x * ctu_scu, t.y * ctu_scu);
            let (x1, y1) = (((t.x + t.w) * ctu_scu).min(self.w_scu), ((t.y + t.h) * ctu_scu).min(self.h_scu));
            for y in y0..y1 {
                for x in x0..x1 {
                    if let Some(m) = self.map_tidx.get_mut(y * self.w_scu + x) {
                        *m = i.min(255) as u8;
                    }
                }
            }
        }
    }

    /// A new tile starts: units decoded so far (of other tiles) are no neighbours
    /// (xevd tests `map_tidx`; `clear_tile_cod_map` clears the parsing marks after a tile).
    fn begin_tile(&mut self) {
        for m in &mut self.map_scu {
            *m &= !COD;
        }
        self.cod_eco.fill(0);
    }
}

/// One tile: its first coding tree unit and its size in coding tree units.
#[derive(Clone, Copy)]
struct Tile {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

type CuRec = (usize, usize, usize, usize, u8);

/// A picture that is being decoded slice by slice.
pub(crate) struct PicProg {
    /// Coding tree units that are not decoded yet.
    left: usize,
    /// A leading picture that is not decoded.
    skip: bool,
    done: Vec<bool>,
    /// The coding units of every tile in decoding order (for the deblocking filter).
    cus: Vec<Vec<CuRec>>,
    /// `alf_ctu_enable_flag` of every coding tree unit.
    alf: Vec<u8>,
}

/// The tiles of the picture (`set_tile_info`).
fn tile_layout(pps: &crate::params::Pps, w_lcu: usize, h_lcu: usize) -> Result<Vec<Tile>, Error> {
    let (cols, rows) = (pps.num_tile_columns_minus1 as usize + 1, pps.num_tile_rows_minus1 as usize + 1);
    if cols > w_lcu || rows > h_lcu || cols * rows > 255 {
        return Err(Error::Malformed("more tiles than coding tree units"));
    }
    let sizes = |n: usize, total: usize, minus1: &[u32], uniform: bool| -> Result<Vec<usize>, Error> {
        let mut v = Vec::with_capacity(n);
        if uniform {
            for i in 0..n {
                v.push(((i + 1) * total) / n - (i * total) / n);
            }
        } else {
            let mut sum = 0usize;
            for i in 0..n - 1 {
                let l = minus1.get(i).copied().ok_or(Error::Malformed("tile size missing"))? as usize + 1;
                sum = sum.saturating_add(l);
                v.push(l);
            }
            if sum >= total {
                return Err(Error::Malformed("tiles larger than the picture"));
            }
            v.push(total - sum);
        }
        Ok(v)
    };
    let uniform = pps.uniform_tile_spacing_flag || pps.single_tile_in_pic_flag;
    let col_w = sizes(cols, w_lcu, &pps.tile_column_width_minus1, uniform)?;
    let row_h = sizes(rows, h_lcu, &pps.tile_row_height_minus1, uniform)?;
    let mut tiles = Vec::with_capacity(cols * rows);
    let mut y = 0;
    for &h in &row_h {
        let mut x = 0;
        for &w in &col_w {
            tiles.push(Tile { x, y, w, h });
            x += w;
        }
        y += h;
    }
    if tiles.iter().any(|t| t.w == 0 || t.h == 0) {
        return Err(Error::Malformed("empty tile"));
    }
    Ok(tiles)
}

/// The tiles of a slice in coding order (`tile_in_slice`).
fn tiles_in_slice(sh: &crate::params::Sh, pps: &crate::params::Pps, tile_cnt: usize) -> Result<Vec<usize>, Error> {
    let w_tile = pps.num_tile_columns_minus1 as usize + 1;
    let first = sh.first_tile_id as usize;
    let mut v = Vec::new();
    if sh.single_tile_in_slice_flag {
        v.push(if pps.single_tile_in_pic_flag { 0 } else { first });
    } else if !sh.arbitrary_slice_flag {
        let last = sh.last_tile_id as usize;
        let (fc, lc) = (first % w_tile, last % w_tile);
        let mut delta = last as isize - first as isize;
        if last < first {
            delta += if fc > lc { (tile_cnt + w_tile) as isize } else { tile_cnt as isize };
        } else if fc > lc {
            delta += w_tile as isize;
        }
        let delta = usize::try_from(delta).map_err(|_| Error::Malformed("slice tile range"))?;
        let (ws, hs) = (delta % w_tile + 1, delta / w_tile + 1);
        let (r0, c0) = (first / w_tile, first % w_tile);
        let rows = tile_cnt / w_tile;
        for i in 0..hs {
            for j in 0..ws {
                v.push(((r0 + i) % rows) * w_tile + (c0 + j) % w_tile);
            }
        }
    } else {
        v.push(first);
        for &d in &sh.delta_tile_id_minus1 {
            let prev = v.last().copied().unwrap_or(0);
            v.push(prev.saturating_add(d as usize).saturating_add(1));
        }
    }
    if v.iter().any(|&t| t >= tile_cnt) {
        return Err(Error::Malformed("tile index out of range"));
    }
    Ok(v)
}

/// `xevdm_check_ats_inter_info_coded`.
fn ats_inter_avail(tool_ats: bool, pred_mode: u8, cuw: usize, cuh: usize) -> u8 {
    if !tool_ats || pred_mode == MODE_INTRA || pred_mode == MODE_IBC || cuw > 64 || cuh > 64 {
        return 0;
    }
    u8::from(cuw >= 8) | (u8::from(cuh >= 8) << 1) | (u8::from(cuw >= 16) << 2) | (u8::from(cuh >= 16) << 3)
}

/// `xevdm_get_tu_size`.
fn tu_size(info: u8, lw: u32, lh: u32) -> (u32, u32) {
    let idx = info & 0xf;
    let cap = |v: u32| v.min(6);
    if idx == 0 {
        return (cap(lw), cap(lh));
    }
    let quad = idx == 3 || idx == 4;
    if idx == 2 || idx == 4 { (cap(lw), cap(lh.saturating_sub(if quad { 2 } else { 1 }))) } else { (cap(lw.saturating_sub(if quad { 2 } else { 1 })), cap(lh)) }
}

/// `xevdm_get_ats_inter_trs` for luma: the `(hor << 1) | ver` mode, if ATS applies.
fn ats_inter_trs(info: u8, lw: u32, lh: u32) -> Option<u8> {
    if lw > 5 || lh > 5 {
        return None;
    }
    let idx = info & 0xf;
    let pos0 = (info >> 4) & 0xf == 0;
    let (h, v) = if idx == 2 || idx == 4 { (0, u8::from(pos0)) } else { (u8::from(pos0), 0) };
    Some((h << 1) | v)
}

/// Whether the 4x4 unit `(i, j)` of a `cuw` x `cuh` coding unit lies in the coded ATS transform block.
fn in_ats_tu(info: u8, cuw: usize, cuh: usize, i: usize, j: usize) -> bool {
    let idx = info & 0xf;
    let pos = (info >> 4) & 0xf;
    let (x, y) = (i * 4, j * 4);
    if idx == 2 || idx == 4 {
        let q = if idx == 4 { cuh / 4 } else { cuh / 2 };
        let off = if pos == 0 { 0 } else { cuh - q };
        (off..off + q).contains(&y)
    } else {
        let q = if idx == 3 { cuw / 4 } else { cuw / 2 };
        let off = if pos == 0 { 0 } else { cuw - q };
        (off..off + q).contains(&x)
    }
}

/// `init_scan` (zig-zag).
/// `xevd_is_chroma_split_allowed`: the luma blocks of the split cover at least 64 samples. A quad split has no
/// such rule in xevd and counts as not allowed (the reference decoder's behaviour in release builds).
fn chroma_split_allowed(w: usize, h: usize, split: u8) -> bool {
    let (sw, sh) = match split {
        SPLIT_BI_VER => (w >> 1, h),
        SPLIT_BI_HOR => (w, h >> 1),
        SPLIT_TRI_VER => (w >> 2, h),
        SPLIT_TRI_HOR => (w, h >> 2),
        _ => return false,
    };
    sw * sh >= 16 * 4
}

/// `xevdm_get_mode_cons_by_split`: 4x4 blocks only allow intra prediction.
fn mode_cons_by_split(split: u8, w: usize, h: usize) -> u8 {
    let (sw, sh) = match split {
        SPLIT_BI_VER => (w >> 1, h),
        SPLIT_BI_HOR => (w, h >> 1),
        SPLIT_TRI_VER => (w >> 2, h),
        SPLIT_TRI_HOR => (w, h >> 2),
        _ => (w, h),
    };
    if sw == 4 && sh == 4 { CONS_INTRA } else { CONS_ALL }
}

fn zigzag(sx: usize, sy: usize) -> Vec<u16> {
    let mut scan = Vec::with_capacity(sx * sy);
    scan.push(0u16);
    for l in 1..sx + sy - 1 {
        if l % 2 == 1 {
            let mut x = l.min(sx - 1) as isize;
            let mut y = l.saturating_sub(sx - 1) as isize;
            while x >= 0 && (y as usize) < sy {
                scan.push((y as usize * sx + x as usize) as u16);
                x -= 1;
                y += 1;
            }
        } else {
            let mut y = l.min(sy - 1) as isize;
            let mut x = l.saturating_sub(sy - 1) as isize;
            while y >= 0 && (x as usize) < sx {
                scan.push((y as usize * sx + x as usize) as u16);
                x += 1;
                y -= 1;
            }
        }
    }
    scan
}

/// State of the coding unit being decoded (`XEVD_CORE`). Some fields keep
/// their value from one coding unit to the next, as in the reference.
#[derive(Default)]
struct Core {
    /// Tree type and mode constraint of the unit being decoded.
    tree: u8,
    mode_cons: u8,
    pred_mode: u8,
    inter_dir: u8,
    mvp_idx: [u8; 2],
    mvd: [[i16; 2]; 2],
    /// ADMVP: `bi_idx` (0: none, 1: normal, 2 and 3: first reference list 0 or 1, no motion vector difference for it).
    bi_idx: u8,
    /// AMVR: `mvr_idx` of the inter unit.
    mvr_idx: u8,
    /// MMVD: the unit takes its motion from a merge candidate and an offset (`mmvd_idx`).
    mmvd: bool,
    mmvd_idx: u32,
    refi: [i8; 2],
    mv: [[i16; 2]; 2],
    ipm: [u8; 2],
    qp: i32,
    qp_y: i32,
    qp_u: i32,
    qp_v: i32,
    is_coef: [bool; 3],
    is_coef_sub0: [bool; 3],
    /// Per 64x64 transform block of a coding unit larger than 64: coded flags `[comp][(j << 1) | i]`.
    is_coef_sub: [[bool; 4]; 3],
    qp_prev_eco: i32,
    /// `cu_qp_delta_code` of the coding tree node and `cu_qp_delta_is_coded`.
    dq_code: u8,
    dq_coded: bool,
    /// ATS: intra transform flag and mode `(hor << 1) | ver`, and `ats_inter_info`.
    ats_intra: bool,
    ats_mode: u8,
    ats_inter: u8,
    /// DMVR: the unit was refined, and the refined motion vector of each of its 4x4 units.
    dmvr: bool,
    dmvr_mv: Vec<[[i16; 2]; 2]>,
    /// Affine: 0 (none), 1 (four parameters) or 2 (six parameters), the control point motion vectors and their differences.
    affine: u8,
    aff_mv: [[[i16; 2]; 3]; 2],
    aff_mvd: [[[i16; 2]; 3]; 2],
}

struct Ctx<'a> {
    seq: &'a mut Seq,
    sps: &'a Sps,
    cip: bool,
    cm_init: bool,
    adcc: bool,
    iqt: bool,
    ats: bool,
    eipd: bool,
    htdf: bool,
    addb: bool,
    deblock_alpha: i32,
    deblock_beta: i32,
    cu_qp_delta: bool,
    cu_qp_delta_area: u32,
    /// `xevd_split_tbl`: log2 `[max, min]` of the 1:1, 1:2, 1:4 and ternary splits.
    split_tbl: [[u32; 2]; 4],
    dquant: bool,
    slice_type: u32,
    /// ADMVP: the tool flag and the collocated picture of the slice header.
    admvp: bool,
    amvr: bool,
    /// IBC: the tool flag and the largest log2 unit size.
    ibc: bool,
    ibc_log2: u32,
    dmvr: bool,
    hmvp: bool,
    affine: bool,
    mmvd: bool,
    mmvd_group: bool,
    /// HMVP: the motion of the last coded inter units of the CTU row (`history_buffer`, at most 23).
    history: Vec<HistoryEntry>,
    col_assigned: bool,
    col_from_list: usize,
    col_src_list: usize,
    col_ref: usize,
    sh_qp: i32,
    qp_u_offset: i32,
    qp_v_offset: i32,
    chroma_qp: &'a dyn Fn(usize, i32) -> i32,
    /// Picture being decoded.
    cur: &'a mut Pic,
    /// Reference pictures (all other pictures of the buffer, by id).
    refs: &'a [Option<&'a Pic>],
    refp: &'a [[Refp; 2]; MAX_REFS],
    num_refp: [usize; 2],
    poc: i32,
    /// `loop_filter_across_tiles_enabled_flag`.
    across: bool,
    core: Core,
}

impl Decoder {
    /// Decodes one slice NAL unit (a whole picture in the Baseline profile).
    /// Returns whether a picture was added to the buffer.
    pub(crate) fn decode_picture(&mut self, mut bs: Bits<'_>, hdr: NalHeader) -> Result<bool, Error> {
        let (Some(sps), Some(pps)) = (self.sps.clone(), self.pps.clone()) else {
            return Err(Error::Malformed("slice before the parameter sets"));
        };
        if self.seq.is_none() {
            return Err(Error::Malformed("slice before the parameter sets"));
        }
        let nut = hdr.nal_type;
        let is_idr = nut == NUT_IDR;
        if sps.main {
            crate::params::slice_header_main(&mut bs, &sps, &pps, &mut self.sh, nut)?;
        } else {
            crate::params::slice_header(&mut bs, &sps, &pps, &mut self.sh, nut)?;
        }
        let (w_lcu, h_lcu) = match self.seq.as_ref() {
            Some(q) => (q.w_lcu, q.h_lcu),
            None => return Err(Error::Malformed("slice before the parameter sets")),
        };
        let tiles = if sps.main { tile_layout(&pps, w_lcu, h_lcu)? } else { vec![Tile { x: 0, y: 0, w: w_lcu, h: h_lcu }] };
        let in_slice = if sps.main { tiles_in_slice(&self.sh, &pps, tiles.len())? } else { vec![0] };
        let first_slice = self.prog.is_none();
        let mut prog = match self.prog.take() {
            Some(p) => p,
            None => {
                PicProg { left: w_lcu * h_lcu, skip: false, done: vec![false; tiles.len()], cus: vec![Vec::new(); tiles.len()], alf: vec![1u8; w_lcu * h_lcu] }
            }
        };
        if prog.done.len() != tiles.len() {
            return Err(Error::Malformed("tile layout changed inside a picture"));
        }
        let tid = hdr.temporal_id;
        let slice_ref_flag = if sps.tools.pocs { true } else { tid == 0 || u32::from(tid) < sps.log2_sub_gop_length };
        if first_slice {
            if sps.main {
                self.poc.derive_main(&sps, &self.sh, tid, is_idr)?;
            } else if is_idr {
                self.poc.prev_doc_offset = -1;
                self.poc.prev_poc_val = 0;
                self.poc.poc_val = 0;
            } else {
                self.poc.derive(tid, sps.log2_sub_gop_length)?;
            }
        }
        let poc = self.poc.poc_val;
        let slice_type = self.sh.slice_type;
        if first_slice {
            if !is_idr && slice_type == SLICE_I && self.pic_cnt == 0 {
                self.cra_start_poc = poc;
            } else if is_idr {
                self.cra_start_poc = -1;
            }
            // Leading pictures of a random access point cannot be decoded.
            prog.skip = self.cra_start_poc >= 0 && poc < self.cra_start_poc && !is_idr && slice_type != SLICE_I;
        }
        if prog.skip {
            for &t in &in_slice {
                let n = tiles.get(t).map_or(0, |t| t.w * t.h);
                prog.left = prog.left.saturating_sub(n);
            }
            if prog.left > 0 {
                self.prog = Some(prog);
            }
            return Ok(false);
        }
        if slice_type == SLICE_I {
            self.last_intra_poc = poc;
        }
        if sps.tools.rpl {
            self.dpb.refpic_marking(&self.sh.rpl, slice_type, poc)?;
            self.dpb.refp_rpl_init(&mut self.refp, &self.sh.rpl, slice_type, poc)?;
        } else {
            self.dpb.refp_init(&mut self.refp, sps.max_num_ref_pics as usize, slice_type, poc, tid, self.last_intra_poc)?;
        }
        let Some(seq) = self.seq.as_mut() else {
            return Err(Error::Malformed("slice before the parameter sets"));
        };
        if first_slice {
            seq.map_scu.fill(0);
            seq.map_aff.fill(0);
            seq.cod_eco.fill(0);
            seq.cu_mode.fill(0);
            seq.set_tiles(&tiles);
        }
        let (w, h, chroma, f_scu) = (seq.w, seq.h, seq.chroma, seq.w_scu * seq.h_scu);
        let id = self.dpb.get_empty(|| new_pic(w, h, chroma, f_scu))?;
        // Every reference picture by id; the current one is taken out.
        let (cur, refs) = split_arena(&mut self.dpb.arena, id)?;
        if first_slice {
            cur.map_refi.fill([-1, -1]);
            cur.map_mv.fill([[0; 2]; 2]);
            cur.map_umv.fill([[0; 2]; 2]);
        }
        cur.tag = self.tag;
        if first_slice {
            cur.dra_id = (sps.tools.dra && pps.pic_dra_enabled_flag).then_some(pps.pic_dra_aps_id as u8);
            if cur.dra_id.is_some_and(|d| self.aps_dra.get(d as usize).is_none_or(Option::is_none)) {
                return Err(Error::Malformed("DRA APS missing"));
            }
        }
        let base = self.chroma_qp_base;
        let table = self.chroma_qp;
        let chroma_map = move |i: usize, qp: i32| -> i32 {
            let k = qp + base;
            if (0..94).contains(&k) { table.get(i).map_or(0, |t| t[k as usize]) } else { 0 }
        };
        let bdc_m8 = sps.bit_depth_chroma as i32 - 8;
        let mut cx = Ctx {
            seq,
            sps: &sps,
            cip: pps.constrained_intra_pred_flag,
            cm_init: sps.tools.cm_init,
            adcc: sps.tools.adcc,
            iqt: sps.tools.iqt,
            ats: sps.tools.ats,
            eipd: sps.tools.eipd,
            htdf: sps.tools.htdf,
            addb: sps.tools.addb,
            deblock_alpha: self.sh.deblock_alpha_offset,
            deblock_beta: self.sh.deblock_beta_offset,
            cu_qp_delta: pps.cu_qp_delta_enabled_flag,
            cu_qp_delta_area: pps.cu_qp_delta_area,
            split_tbl: {
                let mn = sps.log2_min_cb;
                let mx = sps.log2_ctu;
                [
                    [mx, mn],
                    [mx, mn + 1],
                    [mx.saturating_sub(sps.log2_diff_ctu_max_14_cb).min(6), mn + 2],
                    [mx.saturating_sub(sps.log2_diff_ctu_max_tt_cb).min(6), mn + sps.log2_diff_min_cb_min_tt_cb_minus2 + 2],
                ]
            },
            dquant: sps.main && sps.tools.dquant,
            slice_type,
            admvp: sps.tools.admvp,
            amvr: sps.tools.amvr,
            ibc: sps.tools.ibc,
            ibc_log2: sps.ibc_log_max_size,
            dmvr: sps.tools.dmvr,
            mmvd: sps.tools.mmvd,
            mmvd_group: self.sh.mmvd_group_enable_flag,
            hmvp: sps.tools.hmvp,
            affine: sps.tools.affine,
            history: Vec::new(),
            col_assigned: self.sh.temporal_mvp_assigned_flag,
            col_from_list: if self.sh.temporal_mvp_assigned_flag { self.sh.collocated_from_list_idx as usize & 1 } else { usize::from(slice_type != SLICE_P) },
            col_src_list: if self.sh.temporal_mvp_assigned_flag { self.sh.collocated_mvp_source_list_idx as usize & 1 } else { 0 },
            col_ref: if self.sh.temporal_mvp_assigned_flag { self.sh.collocated_from_ref_idx as usize & 1 } else { 0 },
            sh_qp: self.sh.qp,
            qp_u_offset: self.sh.qp_u_offset,
            qp_v_offset: self.sh.qp_v_offset,
            chroma_qp: &chroma_map,
            cur,
            refs: &refs,
            refp: &self.refp,
            num_refp: self.dpb.num_refp,
            poc,
            across: pps.loop_filter_across_tiles_enabled_flag,
            core: Core {
                qp_y: self.sh.qp + 6 * (sps.bit_depth_luma as i32 - 8),
                qp_u: chroma_map(0, self.sh.qp_u) + 6 * bdc_m8,
                qp_v: chroma_map(1, self.sh.qp_v) + 6 * bdc_m8,
                qp_prev_eco: self.sh.qp,
                dq_code: 0,
                dq_coded: false,
                ats_intra: false,
                ats_mode: 0,
                ats_inter: 0,
                ..Core::default()
            },
        };
        let log2_ctu = cx.seq.log2_ctu;
        let base = bs.clone();
        let mut offset = 0usize;
        for (k, &ti) in in_slice.iter().enumerate() {
            let Some(&tile) = tiles.get(ti) else { return Err(Error::Malformed("tile index out of range")) };
            if prog.done.get(ti).copied().unwrap_or(true) {
                return Err(Error::Malformed("tile coded twice"));
            }
            if let Some(d) = prog.done.get_mut(ti) {
                *d = true;
            }
            if k > 0 {
                let e = self.sh.entry_point_offset_minus1.get(k - 1).copied().ok_or(Error::Malformed("missing tile entry point"))?;
                offset = offset.saturating_add(e as usize).saturating_add(1);
            }
            // A tile is coded on its own: fresh contexts, QP prediction and availability.
            cx.core.qp_prev_eco = self.sh.qp;
            cx.seq.begin_tile();
            let mut sbac = Sbac::new(base.offset(offset), slice_type, self.sh.qp, sps.tools.cm_init);
            for cy in tile.y..tile.y + tile.h {
                for cxx in tile.x..tile.x + tile.w {
                    let lcu = cy * w_lcu + cxx;
                    if self.sh.alf_on && self.sh.is_ctb_alf_on {
                        let f = sbac.bin_ctx(Model::AlfCtb) as u8;
                        if let Some(a) = prog.alf.get_mut(lcu) {
                            *a = f;
                        }
                    }
                    if cx.hmvp && cxx == tile.x {
                        cx.history.clear();
                    }
                    let (x, y) = (cxx << log2_ctu, cy << log2_ctu);
                    let cus = prog.cus.get_mut(ti).ok_or(Error::Malformed("tile index out of range"))?;
                    cx.tree(&mut sbac, x, y, log2_ctu, log2_ctu, 0, false, CONS_ALL, cus)?;
                    sbac.check()?;
                }
            }
            if sbac.bin_trm()? != 1 {
                return Err(Error::Malformed("missing end of tile"));
            }
            if k + 1 == in_slice.len() {
                // cabac_zero_words: the rest must be zero.
                while sbac.bs.left() >= 16 {
                    if sbac.bs.bits(16) != 0 {
                        return Err(Error::Malformed("data after the end of the tile"));
                    }
                }
            }
            prog.left = prog.left.saturating_sub(tile.w * tile.h);
        }
        if prog.left > 0 {
            self.prog = Some(prog);
            return Ok(false);
        }
        let cus: Vec<(usize, usize, usize, usize, u8)> = std::mem::take(&mut prog.cus).into_iter().flatten().collect();
        let alf_flags = std::mem::take(&mut prog.alf);
        let (aw, ah) = (cx.seq.w_scu * 4, cx.seq.h_scu * 4);
        let alf_tiles: Vec<[usize; 4]> =
            tiles.iter().map(|t| [t.x << log2_ctu, t.y << log2_ctu, ((t.x + t.w) << log2_ctu).min(aw), ((t.y + t.h) << log2_ctu).min(ah)]).collect();
        if self.sh.deblocking_filter_on {
            cx.deblock(&cus, false);
            cx.deblock(&cus, true);
        }
        if self.sh.alf_on {
            let luma = self.aps_alf.get(self.sh.aps_id_y).and_then(Option::as_ref).ok_or(Error::Malformed("ALF slice without its parameter set"))?;
            let chroma = if self.sh.alf_chroma_idc != 0 && cx.seq.chroma {
                let a = self
                    .aps_alf
                    .get(self.sh.aps_id_ch)
                    .and_then(Option::as_ref)
                    .filter(|a| a.chroma_present)
                    .ok_or(Error::Malformed("ALF chroma parameter set missing"))?;
                Some((a, [self.sh.alf_chroma_idc & 1 != 0, self.sh.alf_chroma_idc & 2 != 0]))
            } else {
                None
            };
            let s = crate::alf::AlfSlice {
                luma,
                chroma,
                ctu_flags: &alf_flags,
                ctu_log2: sps.log2_ctu,
                bit_depth: sps.bit_depth_luma,
                across: pps.loop_filter_across_tiles_enabled_flag,
                tiles: &alf_tiles,
            };
            crate::alf::apply(&mut cx.cur.planes, &s);
        }
        for p in &mut cx.cur.planes {
            p.expand();
        }
        let is_rap = is_idr || self.cra_start_poc == poc;
        self.dpb.put(id, is_rap, poc, tid, &self.refp, slice_ref_flag, self.ref_pic_gap_length, sps.tools.rpl);
        if self.cra_start_poc == poc {
            self.dpb.set_next_output(poc);
        }
        self.pic_cnt = self.pic_cnt.wrapping_add(1);
        Ok(true)
    }
}

fn new_pic(w: usize, h: usize, chroma: bool, f_scu: usize) -> Pic {
    let mut planes = vec![Plane::new(w, h, 4)];
    if chroma {
        planes.push(Plane::new(w.div_ceil(2), h.div_ceil(2), 2));
        planes.push(Plane::new(w.div_ceil(2), h.div_ceil(2), 2));
    }
    Pic {
        planes,
        poc: 0,
        temporal_id: 0,
        is_ref: false,
        need_for_out: false,
        list_poc: [0; MAX_REFS],
        map_mv: vec![[[0; 2]; 2]; f_scu],
        map_umv: vec![[[0; 2]; 2]; f_scu],
        map_refi: vec![[-1; 2]; f_scu],
        tag: 0,
        dra_id: None,
    }
}

/// Splits the picture arena into the picture `id` (mutable) and shared
/// references to all the others, indexed by id.
fn split_arena(arena: &mut [Pic], id: usize) -> Result<(&mut Pic, Vec<Option<&Pic>>), Error> {
    if id >= arena.len() {
        return Err(Error::Malformed("picture buffer out of sync"));
    }
    let (before, rest) = arena.split_at_mut(id);
    let (cur, after) = rest.split_first_mut().ok_or(Error::Malformed("picture buffer out of sync"))?;
    let mut refs: Vec<Option<&Pic>> = before.iter().map(Some).collect();
    refs.push(None);
    refs.extend(after.iter().map(Some));
    Ok((cur, refs))
}

impl Ctx<'_> {
    fn bdl(&self) -> u32 {
        self.sps.bit_depth_luma
    }

    fn bdc(&self) -> u32 {
        self.sps.bit_depth_chroma
    }

    /// `xevdm_check_split_mode`: which splits of a `lw` x `lh` block (log2) are allowed.
    fn split_allow(&self, lw: u32, lh: u32, boundary: (bool, bool, bool), x: usize, y: usize, mode_cons: u8) -> [bool; 6] {
        let mut a = [false; 6];
        if !self.sps.tools.btt {
            a[SPLIT_QUAD as usize] = true;
            return a;
        }
        let t = &self.split_tbl;
        // ALLOW_SPLIT_RATIO(long_side, ratio): ratio 0..=2 index the table.
        let ratio = |long: u32, r: u32| -> bool { r <= 2 && long <= t[r as usize][0] && long >= t[r as usize][1] };
        let tri = |long: u32| -> bool { long <= t[3][0] && long >= t[3][1] };
        let cu_max = 1usize << (self.sps.log2_ctu - 1);
        let (w, h) = (self.seq.w, self.seq.h);
        let from_boundary_b = y >= h - h % cu_max && x < w - w % cu_max;
        let (tv, th) = (tri(lw), tri(lh));
        if lw == lh {
            a[SPLIT_BI_HOR as usize] = ratio(lw, 1);
            a[SPLIT_BI_VER as usize] = ratio(lw, 1);
            a[SPLIT_TRI_VER as usize] = tv && ratio(lw, 2);
            a[SPLIT_TRI_HOR as usize] = th && ratio(lh, 2);
        } else if lw > lh {
            a[SPLIT_BI_HOR as usize] = ratio(lw, lw - lh + 1);
            let (sw, sh) = (lw - 1, lh);
            let (long, r) = (sw.max(sh), sw.abs_diff(sh));
            a[SPLIT_BI_VER as usize] = ratio(long, r);
            if from_boundary_b && (r == 3 || r == 4) {
                a[SPLIT_BI_VER as usize] = true;
            }
            a[SPLIT_TRI_VER as usize] = tv;
            a[SPLIT_TRI_HOR as usize] = false;
        } else {
            let (sw, sh) = (lw, lh - 1);
            let (long, r) = (sw.max(sh), sw.abs_diff(sh));
            a[SPLIT_BI_HOR as usize] = ratio(long, r);
            a[SPLIT_BI_VER as usize] = ratio(lh, lh - lw + 1);
            a[SPLIT_TRI_VER as usize] = false;
            a[SPLIT_TRI_HOR as usize] = th;
        }
        let (boundary, boundary_r, _boundary_b) = boundary;
        if boundary {
            a[SPLIT_TRI_VER as usize] = false;
            a[SPLIT_TRI_HOR as usize] = false;
            a[SPLIT_QUAD as usize] = false;
            if boundary_r {
                a[SPLIT_BI_HOR as usize] = !a[SPLIT_BI_VER as usize];
            } else {
                a[SPLIT_BI_VER as usize] = !a[SPLIT_BI_HOR as usize];
            }
        }
        if mode_cons == CONS_INTER {
            for m in SPLIT_BI_VER..SPLIT_QUAD {
                a[usize::from(m)] &= mode_cons_by_split(m, 1 << lw, 1 << lh) == CONS_ALL;
            }
        }
        a
    }

    /// `xevdm_eco_split_mode`.
    fn eco_split_mode(&mut self, sb: &mut Sbac<'_>, x: usize, y: usize, lw: u32, lh: u32, mode_cons: u8) -> u8 {
        let (cuw, cuh) = (1usize << lw, 1usize << lh);
        if cuw < 8 && cuh < 8 {
            return NO_SPLIT;
        }
        if !self.sps.tools.btt {
            return if sb.bin_ctx(Model::SplitCu) != 0 { SPLIT_QUAD } else { NO_SPLIT };
        }
        let allow = self.split_allow(lw, lh, (false, false, false), x, y, mode_cons);
        let any = |m: &[u8]| m.iter().any(|&k| allow[usize::from(k)]);
        if !any(&[SPLIT_BI_VER, SPLIT_BI_HOR, SPLIT_TRI_VER, SPLIT_TRI_HOR]) {
            return NO_SPLIT;
        }
        let mut ctx = 0usize;
        if self.cm_init {
            let s = &*self.seq;
            let (x_scu, y_scu, scuw) = (x >> MIN_CU_LOG2, y >> MIN_CU_LOG2, cuw >> MIN_CU_LOG2);
            let scup = y_scu * s.w_scu + x_scu;
            let nb = [
                (y_scu > 0 && s.same_tile(scup, scup - s.w_scu)).then(|| scup - s.w_scu),
                (x_scu > 0 && s.cod_eco.get(scup - 1).is_some_and(|&c| c != 0)).then(|| scup - 1),
                (x_scu + scuw < s.w_scu && s.cod_eco.get(scup + scuw).is_some_and(|&c| c != 0)).then(|| scup + scuw),
            ];
            let mut smaller = 0usize;
            for (i, k) in nb.iter().enumerate() {
                if let Some(k) = k {
                    let m = s.cu_mode.get(*k).copied().unwrap_or(0);
                    let (nw, nh) = (1usize << ((m >> 24) & 0xF), 1usize << ((m >> 28) & 0xF));
                    if (i == 0 && nw < cuw) || (i > 0 && nh < cuh) {
                        smaller += 1;
                    }
                }
            }
            ctx = smaller.min(2) + 3 * usize::from(SPLIT_FLAG_CTX[lw as usize - 2][lh as usize - 2]);
        }
        if sb.bin_ctx(Model::BttFlag(ctx.min(14) as u8)) == 0 {
            return NO_SPLIT;
        }
        let ctx_dir = if self.cm_init { (lw + 2).saturating_sub(lh) } else { 0 };
        let ver = allow[usize::from(SPLIT_BI_VER)] || allow[usize::from(SPLIT_TRI_VER)];
        let hor = allow[usize::from(SPLIT_BI_HOR)] || allow[usize::from(SPLIT_TRI_HOR)];
        let dir = if ver && hor { sb.bin_ctx(Model::BttDir(ctx_dir.min(4) as u8)) != 0 } else { ver };
        let (bi, tri) = if dir { (SPLIT_BI_VER, SPLIT_TRI_VER) } else { (SPLIT_BI_HOR, SPLIT_TRI_HOR) };
        let typ = if allow[usize::from(bi)] && allow[usize::from(tri)] { sb.bin_ctx(Model::BttType) != 0 } else { allow[usize::from(tri)] };
        if typ { tri } else { bi }
    }

    /// `xevdm_eco_suco_flag` with `xevdm_check_suco_cond`.
    fn eco_suco_flag(&self, sb: &mut Sbac<'_>, cuw: usize, cuh: usize, split: u8, bound: bool, parent: bool) -> bool {
        if !self.sps.tools.suco || bound {
            return parent;
        }
        let max = (self.sps.log2_ctu.saturating_sub(self.sps.log2_diff_ctu_max_suco_cb)).min(6);
        let min = max.saturating_sub(self.sps.log2_diff_max_suco_min_suco_cb).max(4.max(self.sps.log2_min_cb));
        if cuw.min(cuh) < (1usize << min) || cuw.max(cuh) > (1usize << max) {
            return parent;
        }
        if split == NO_SPLIT || split == SPLIT_BI_HOR || split == SPLIT_TRI_HOR || (split != SPLIT_QUAD && cuw <= cuh) {
            return parent;
        }
        let mut ctx = 0usize;
        if self.cm_init {
            let c = (cuw.max(cuh).trailing_zeros() as usize).saturating_sub(2);
            ctx = if cuw == cuh { c * 2 } else { c * 2 + 1 };
        }
        sb.bin_ctx(Model::Suco(ctx.min(13) as u8)) != 0
    }

    /// `xevd_entropy_decode_tree`.
    fn tree(
        &mut self,
        sb: &mut Sbac<'_>,
        x: usize,
        y: usize,
        lw: u32,
        lh: u32,
        mut dq_code: u8,
        parent_suco: bool,
        mode_cons: u8,
        cus: &mut Vec<(usize, usize, usize, usize, u8)>,
    ) -> Result<(), Error> {
        let (cuw, cuh) = (1usize << lw, 1usize << lh);
        let min_cuwh = 1usize << self.sps.log2_min_cb;
        let (w, h) = (self.seq.w, self.seq.h);
        let mut split = NO_SPLIT;
        let mut bound = false;
        if cuw > min_cuwh || cuh > min_cuwh {
            if x + cuw <= w && y + cuh <= h {
                split = self.eco_split_mode(sb, x, y, lw, lh, mode_cons);
            } else {
                bound = true;
                if self.sps.tools.btt {
                    let b_b = y + cuh > h && x + cuw <= w;
                    let b_r = x + cuw > w && y + cuh <= h;
                    let allow = self.split_allow(lw, lh, (true, b_r, b_b), x, y, mode_cons);
                    split = if allow[usize::from(SPLIT_BI_VER)] {
                        SPLIT_BI_VER
                    } else if allow[usize::from(SPLIT_BI_HOR)] {
                        SPLIT_BI_HOR
                    } else {
                        return Err(Error::Malformed("no split allowed at the picture boundary"));
                    };
                } else {
                    split = self.eco_split_mode(sb, x, y, lw, lh, mode_cons);
                }
            }
        }
        let suco = self.eco_suco_flag(sb, cuw, cuh, split, bound, parent_suco);
        if self.dquant && self.cu_qp_delta {
            let area = self.cu_qp_delta_area;
            let tri = split == SPLIT_TRI_VER || split == SPLIT_TRI_HOR;
            if split == NO_SPLIT && lw + lh >= area && dq_code != 2 {
                dq_code = if lh == 7 || lw == 7 { 2 } else { 1 };
                self.core.dq_coded = false;
            } else if (tri && lw + lh == area + 1) || (lw + lh == area && dq_code != 2) {
                dq_code = 2;
                self.core.dq_coded = false;
            }
        }
        if split == NO_SPLIT {
            self.core.dq_code = dq_code;
            // The leaf's tree type is decided before 4x4 units and intra slices force intra only.
            let tree = if mode_cons == CONS_INTRA { TREE_L } else { TREE_LC };
            let mode_cons = if self.slice_type == SLICE_I || (self.admvp && lw == 2 && lh == 2) { CONS_INTRA } else { mode_cons };
            (self.core.tree, self.core.mode_cons) = (tree, mode_cons);
            cus.push((x, y, cuw, cuh, tree));
            return self.cu(sb, x, y, lw, lh);
        }
        // Local dual tree: a split whose chroma blocks would be too small fixes the prediction mode of its subtree.
        let mut child_cons = mode_cons;
        let changed = self.sps.tools.btt && self.admvp && self.seq.chroma && mode_cons == CONS_ALL && !chroma_split_allowed(cuw, cuh, split);
        if changed {
            // Signalled only when neither the slice type nor the block size decides it.
            let decided = self.slice_type == SLICE_I || mode_cons_by_split(split, cuw, cuh) == CONS_INTRA;
            child_cons = if decided || sb.bin_ctx(Model::ModeCons) != 0 { CONS_INTRA } else { CONS_INTER };
        }
        // Part structure (`xevd_split_get_part_structure`).
        let mut parts: Vec<(usize, usize, u32, u32)> = Vec::with_capacity(4);
        match split {
            SPLIT_QUAD => {
                let (hw, hh) = (cuw / 2, cuh / 2);
                for (dx, dy) in [(0, 0), (hw, 0), (0, hh), (hw, hh)] {
                    parts.push((x + dx, y + dy, lw - 1, lh - 1));
                }
            }
            SPLIT_BI_VER | SPLIT_TRI_VER => {
                let n = if split == SPLIT_BI_VER { 2 } else { 3 };
                let mut px = x;
                for i in 0..n {
                    let pl = if split == SPLIT_BI_VER || i == 1 { lw - 1 } else { lw - 2 };
                    parts.push((px, y, pl, lh));
                    px += 1usize << pl;
                }
            }
            _ => {
                let n = if split == SPLIT_BI_HOR { 2 } else { 3 };
                let mut py = y;
                for i in 0..n {
                    let pl = if split == SPLIT_BI_HOR || i == 1 { lh - 1 } else { lh - 2 };
                    parts.push((x, py, lw, pl));
                    py += 1usize << pl;
                }
            }
        }
        // `xevdm_split_get_suco_order`: with the flag set, vertical splits run right to left.
        let vertical = split == SPLIT_BI_VER || split == SPLIT_TRI_VER;
        if suco && vertical {
            parts.reverse();
        }
        for (px, py, pw, ph) in parts {
            if px < w && py < h {
                self.tree(sb, px, py, pw, ph, dq_code, suco, child_cons, cus)?;
            }
        }
        if changed && child_cons == CONS_INTRA {
            // The chroma blocks of the whole node are coded after its luma-only children.
            (self.core.tree, self.core.mode_cons) = (TREE_C, CONS_INTRA);
            cus.push((x, y, cuw, cuh, TREE_C));
            self.cu(sb, x, y, lw, lh)?;
        }
        Ok(())
    }

    fn chroma_qps(&mut self) {
        let lo = -6 * (self.bdc() as i32 - 8);
        let cb = (self.core.qp + self.qp_u_offset).clamp(lo, 57);
        let cr = (self.core.qp + self.qp_v_offset).clamp(lo, 57);
        let add = 6 * (self.bdc() as i32 - 8);
        self.core.qp_u = (self.chroma_qp)(0, cb) + add;
        self.core.qp_v = (self.chroma_qp)(1, cr) + add;
    }

    /// `xevd_eco_cu` followed by `xevd_recon_unit` and `xevd_set_dec_info`.
    fn cu(&mut self, sb: &mut Sbac<'_>, x: usize, y: usize, log2w: u32, log2h: u32) -> Result<(), Error> {
        let (cuw, cuh) = (1usize << log2w, 1usize << log2h);
        let w_scu = self.seq.w_scu;
        let (x_scu, y_scu) = (x >> MIN_CU_LOG2, y >> MIN_CU_LOG2);
        let scup = y_scu * w_scu + x_scu;
        let c = &mut self.core;
        c.pred_mode = MODE_INTRA;
        c.ats_intra = false;
        c.ats_mode = 0;
        c.ats_inter = 0;
        c.mvp_idx = [0, 0];
        c.bi_idx = 0;
        c.mvr_idx = 0;
        c.mmvd = false;
        c.mmvd_idx = 0;
        c.inter_dir = PRED_L0;
        c.mvd = [[0; 2]; 2];
        c.affine = 0;
        c.aff_mvd = [[[0; 2]; 3]; 2];
        let bd_m8 = self.sps.bit_depth_luma as i32 - 8;
        let n_c = if self.seq.chroma { 3 } else { 1 };
        let (tree, mode_cons) = (self.core.tree, self.core.mode_cons);
        // Which components this unit codes: a local dual tree splits the luma and chroma blocks into separate units.
        let (do_luma, do_chroma) = (tree != TREE_C, tree != TREE_L && self.seq.chroma);
        let comp_on = |comp: usize| if comp == 0 { do_luma } else { do_chroma };
        let (ccw, cch) = (cuw >> 1, cuh >> 1);
        let mut coef: [Vec<i16>; 3] = [vec![0; cuw * cuh], vec![0; ccw * cch], vec![0; ccw * cch]];
        let (skip_ctx, pm_ctx, aff_ctx, ibc_ctx) = self.ctx_flags(x_scu, y_scu, cuw, cuh);
        // Intra slices, 4x4 units with admvp and intra-constrained subtrees are intra only (`xevd_check_only_intra`).
        let only_intra = mode_cons == CONS_INTRA;
        if !only_intra && sb.bin_ctx(Model::Skip(skip_ctx)) != 0 {
            self.core.pred_mode = MODE_SKIP;
        }
        if self.core.pred_mode == MODE_SKIP {
            if self.admvp {
                if self.mmvd && sb.mmvd_flag() {
                    self.core.mmvd = true;
                    self.core.mmvd_idx = sb.mmvd_idx(self.mmvd_group && cuw * cuh > 32);
                } else {
                    if self.affine && cuw >= 8 && cuh >= 8 && sb.affine_flag(aff_ctx) {
                        self.core.affine = 1;
                    }
                    if self.core.affine != 0 {
                        self.core.mvp_idx[0] = sb.affine_mrg_idx() as u8;
                    } else {
                        let m = sb.merge_idx() as u8;
                        self.core.mvp_idx = [m, m];
                    }
                }
            } else {
                self.core.mvp_idx[0] = sb.mvp_idx() as u8;
                if self.slice_type == SLICE_B {
                    self.core.mvp_idx[1] = sb.mvp_idx() as u8;
                }
            }
            self.core.is_coef = [false; 3];
            self.core.is_coef_sub0 = [false; 3];
            self.core.is_coef_sub = [[false; 4]; 3];
            self.core.qp = if self.cu_qp_delta { self.core.qp_prev_eco } else { self.sh_qp };
            self.core.qp_y = self.core.qp + 6 * bd_m8;
            self.chroma_qps();
        } else {
            // xevdm_eco_pred_mode: the intra flag, then the IBC flag where a current-picture unit is allowed.
            let pred_intra = mode_cons == CONS_ALL && sb.bin_ctx(Model::PredMode(pm_ctx)) != 0;
            let ibc_allowed = self.ibc
                && log2w <= self.ibc_log2
                && log2h <= self.ibc_log2
                && tree != TREE_C
                && mode_cons != CONS_INTER
                && !(mode_cons == CONS_ALL && pred_intra);
            let ibc = ibc_allowed && sb.bin_ctx(Model::IbcFlag(ibc_ctx)) != 0;
            let intra = !ibc && (only_intra || pred_intra);
            self.core.pred_mode = if ibc {
                MODE_IBC
            } else if intra {
                MODE_INTRA
            } else {
                MODE_INTER
            };
            if ibc {
                // The motion vector is coded as a difference to nothing: whole samples in the current picture.
                self.core.inter_dir = PRED_IBC;
                self.core.refi = [-1, -1];
                self.core.mvd[0] = sb.mvd()?;
                self.core.mv = [self.core.mvd[0], [0, 0]];
            } else if !intra {
                if self.amvr {
                    self.core.mvr_idx = sb.mvr_idx();
                }
                if self.admvp {
                    if self.core.mvr_idx == 0 && sb.bin_ctx(Model::MergeMode) != 0 {
                        self.core.inter_dir = PRED_DIR;
                        if self.mmvd && sb.mmvd_flag() {
                            self.core.mmvd = true;
                            self.core.mmvd_idx = sb.mmvd_idx(self.mmvd_group && cuw * cuh > 32);
                        } else {
                            if self.affine && cuw >= 8 && cuh >= 8 && sb.affine_flag(aff_ctx) {
                                self.core.affine = 1;
                            }
                            if self.core.affine != 0 {
                                self.core.mvp_idx[0] = sb.affine_mrg_idx() as u8;
                            } else {
                                let m = sb.merge_idx() as u8;
                                self.core.mvp_idx = [m, m];
                            }
                        }
                    }
                } else if self.slice_type == SLICE_B && sb.bin_ctx(Model::DirectMode) != 0 {
                    self.core.inter_dir = PRED_DIR;
                }
                if self.core.inter_dir != PRED_DIR {
                    if self.slice_type == SLICE_B {
                        // xevdm_check_bi_applicability: with admvp, no bi-prediction for 8x4 and 4x8 units.
                        let bi_ok = !self.admvp || cuw + cuh > 12;
                        let t = if bi_ok { sb.bin_ctx(Model::InterDir(0)) } else { 1 };
                        self.core.inter_dir = if t == 0 {
                            PRED_BI
                        } else if sb.bin_ctx(Model::InterDir(1)) != 0 {
                            PRED_L1
                        } else {
                            PRED_L0
                        };
                    }
                    if self.admvp && self.affine && cuw >= 16 && cuh >= 16 && self.core.mvr_idx == 0 && sb.affine_flag(aff_ctx) {
                        self.core.affine = 1;
                    }
                    if self.core.affine != 0 {
                        self.core.affine += sb.affine_mode();
                        for l in 0..2 {
                            if ((self.core.inter_dir + 1) >> l) & 1 == 1 {
                                self.core.refi[l] = sb.refi(self.num_refp[l] as i32) as i8;
                                self.core.mvp_idx[l] = sb.affine_mvp_idx();
                                let bzero = sb.affine_mvd_flag(l);
                                for v in 0..=usize::from(self.core.affine) {
                                    if !bzero {
                                        let d = sb.mvd()?;
                                        if let Some(t) = self.core.aff_mvd[l].get_mut(v) {
                                            *t = d;
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        if self.admvp && self.core.inter_dir == PRED_BI {
                            self.core.bi_idx = sb.bi_idx() + 1;
                        }
                        for l in 0..2 {
                            if ((self.core.inter_dir + 1) >> l) & 1 == 1 {
                                let n = self.num_refp[l] as i32;
                                if !self.admvp {
                                    self.core.refi[l] = sb.refi(n) as i8;
                                    self.core.mvp_idx[l] = sb.mvp_idx() as u8;
                                    self.core.mvd[l] = sb.mvd()?;
                                } else {
                                    let bi = self.core.bi_idx;
                                    if bi != BI_FL0 && bi != BI_FL1 {
                                        self.core.refi[l] = sb.refi(n) as i8;
                                    }
                                    if usize::from(bi) != usize::from(BI_FL0) + l {
                                        self.core.mvd[l] = sb.mvd()?;
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                // xevd_get_mpm_b + xevd_eco_intra_dir_b.
                let mode_of = |s: &Self, n: usize| -> usize {
                    if s.seq.map_scu.get(n).is_some_and(|m| m & IF != 0) && s.seq.cod_eco.get(n).is_some_and(|&c| c != 0) {
                        (s.seq.map_ipm.get(n).copied().unwrap_or(-1) as i32 + 1).clamp(0, 5) as usize
                    } else {
                        0
                    }
                };
                // A chroma-only unit takes the luma mode of the block in its middle (`xevd_get_luma_cup`).
                let luma_cup = (y_scu + ((cuh >> MIN_CU_LOG2) >> 1)) * w_scu + x_scu + ((cuw >> MIN_CU_LOG2) >> 1);
                let luma_ipm = |s: &Self, dc: u8| -> u8 {
                    if s.seq.map_scu.get(luma_cup).is_some_and(|m| m & IF != 0) { s.seq.map_ipm.get(luma_cup).map_or(dc, |&v| v as u8) } else { dc }
                };
                if self.eipd {
                    let (mpm, ext, pims) = if do_luma { self.mpm_main(x_scu, y_scu, scup, cuw >> MIN_CU_LOG2) } else { ([0; 2], [0; 8], [0; 33]) };
                    let ipm = if !do_luma {
                        luma_ipm(self, dsp::MODE_DC)
                    } else if sb.bin_ipd(0) != 0 {
                        mpm[sb.bin_ipd(1) as usize]
                    } else if sb.bin_ep() != 0 {
                        ext[sb.bins_ep(3) as usize]
                    } else {
                        // intra_mode_read_trunc_binary(23)
                        let mut v = sb.bins_ep(4);
                        if v >= 9 {
                            v = (v << 1) + sb.bins_ep(1) - 9;
                        }
                        pims.get(10 + v as usize).copied().ok_or(Error::Malformed("intra mode out of range"))?
                    };
                    let mut ipm_c = 0u8;
                    if do_chroma {
                        let conv = matches!(ipm, dsp::MODE_VER | dsp::MODE_HOR | dsp::MODE_DC | dsp::MODE_BI);
                        let l = if conv { dsp::l2c(ipm) } else { 0 };
                        if sb.bin_ipd(2) == 0 {
                            let mut n = 0u8;
                            // sbac_read_unary_sym_ep(IPD_CHROMA_CNT - 1)
                            if sb.bin_ep() != 0 {
                                n = 1;
                                let mut counter = 1;
                                loop {
                                    let t = if counter == 4 { 0 } else { sb.bin_ep() };
                                    counter += 1;
                                    if t == 0 {
                                        break;
                                    }
                                    n += 1;
                                }
                            }
                            ipm_c = n + 1;
                            if conv && ipm_c >= l {
                                ipm_c += 1;
                            }
                        }
                    }
                    self.core.ipm = [ipm, ipm_c];
                    self.core.refi = [-1, -1];
                    self.core.mv = [[0; 2]; 2];
                } else {
                    let mut ipm = 0u8;
                    if do_luma {
                        let ipm_l = if x_scu > 0 { mode_of(self, scup - 1) } else { 0 };
                        let ipm_u = if y_scu > 0 { mode_of(self, scup - w_scu) } else { 0 };
                        let mpm = MPM[ipm_l][ipm_u];
                        let t = sb.unary(Unary::IntraDir)?;
                        for (i, &m) in mpm.iter().enumerate() {
                            if u32::from(m) == t {
                                ipm = i as u8;
                            }
                        }
                    } else {
                        ipm = luma_ipm(self, 0);
                    }
                    self.core.ipm = [ipm, ipm];
                    self.core.refi = [-1, -1];
                    self.core.mv = [[0; 2]; 2];
                }
            }
            self.coefs(sb, log2w, log2h, &mut coef)?;
        }
        sb.check()?;
        // Reconstruction.
        let mut pred: [Vec<i16>; 3] = [vec![0; cuw * cuh], vec![0; ccw * cch], vec![0; ccw * cch]];
        let mut pred1: [Vec<i16>; 3] = [vec![0; cuw * cuh], vec![0; ccw * cch], vec![0; ccw * cch]];
        if self.core.pred_mode != MODE_SKIP {
            let qps = [self.core.qp_y, self.core.qp_u, self.core.qp_v];
            for comp in (0..n_c).filter(|&c| comp_on(c)) {
                let (l_w, l_h) = if comp == 0 { (log2w, log2h) } else { (log2w - 1, log2h - 1) };
                let (lws, lhs) = (log2w.min(6), log2h.min(6));
                let (loop_w, loop_h) = (1usize << (log2w - lws), 1usize << (log2h - lhs));
                let sh = u32::from(comp != 0);
                let (lws, lhs) = (lws - sh, lhs - sh);
                if loop_w + loop_h > 2 {
                    // Coding units larger than 64: one inverse transform per coded 64x64 block.
                    let stride = 1usize << l_w;
                    let sw = 1usize << lws;
                    for j in 0..loop_h {
                        for i in 0..loop_w {
                            if !self.core.is_coef_sub[comp].get((j << 1) | i).copied().unwrap_or(false) {
                                continue;
                            }
                            let (px, py) = (i * sw, j * (1usize << lhs) * stride);
                            let mut tmp = vec![0i16; 1usize << (lws + lhs)];
                            for r in 0..(1usize << lhs) {
                                if let (Some(sr), Some(d)) =
                                    (coef[comp].get(px + py + r * stride..px + py + r * stride + sw), tmp.get_mut(r * sw..(r + 1) * sw))
                                {
                                    d.copy_from_slice(sr);
                                }
                            }
                            dsp::itdq(&mut tmp, lws, lhs, qps[comp], self.bdl(), self.iqt, None);
                            for r in 0..(1usize << lhs) {
                                if let (Some(d), Some(sr)) =
                                    (coef[comp].get_mut(px + py + r * stride..px + py + r * stride + sw), tmp.get(r * sw..(r + 1) * sw))
                                {
                                    d.copy_from_slice(sr);
                                }
                            }
                        }
                    }
                } else if self.core.is_coef_sub0[comp] {
                    let (lw, lh) = tu_size(self.core.ats_inter, l_w, l_h);
                    let ats = if comp != 0 {
                        None
                    } else if self.core.ats_inter != 0 {
                        ats_inter_trs(self.core.ats_inter, log2w, log2h)
                    } else if self.core.ats_intra {
                        Some(self.core.ats_mode)
                    } else {
                        None
                    };
                    dsp::itdq(&mut coef[comp], lw, lh, qps[comp], self.bdl(), self.iqt, ats);
                }
            }
        }
        self.core.dmvr = false;
        if self.core.pred_mode == MODE_IBC {
            self.ibc_mc(x, y, cuw, cuh, do_luma, do_chroma, &mut pred)?;
        } else if self.core.pred_mode != MODE_INTRA {
            let avail = self.avail_inter(x_scu, y_scu, scup, cuw, cuh);
            if self.core.affine != 0 {
                self.affine_motion(scup, cuw, cuh)?;
            } else if self.admvp {
                if self.core.pred_mode == MODE_SKIP || self.core.inter_dir == PRED_DIR {
                    if self.core.mmvd {
                        self.mmvd_motion(scup, cuw, cuh)?;
                    } else {
                        self.merge_motion(scup, cuw, cuh)?;
                    }
                } else {
                    self.amvp_motion(scup, cuw, cuh)?;
                }
            } else if self.core.pred_mode == MODE_SKIP {
                self.skip_motion(scup, cuw, avail)?;
            } else if self.core.inter_dir == PRED_DIR {
                let br = scup + (cuw / 4 - 1) + (cuh / 4 - 1) * w_scu;
                self.mv_dir(br)?;
                self.core.refi = [0, 0];
            } else {
                self.inter_motion(scup, cuw, avail)?;
            }
            // DMVR applies to merge units that are neither MMVD nor affine.
            if self.core.affine != 0 {
                self.affine_mc(x, y, cuw, cuh, &mut pred, &mut pred1)?;
            } else {
                let dmvr_en = self.dmvr && !self.core.mmvd && (self.core.pred_mode == MODE_SKIP || self.core.inter_dir == PRED_DIR);
                if let Some(v) = self.mc(x, y, cuw, cuh, dmvr_en, &mut pred, &mut pred1)? {
                    self.core.dmvr = true;
                    self.core.dmvr_mv = v;
                }
            }
        } else {
            let lr = {
                let s = &*self.seq;
                let l = x_scu > 0 && s.scu(scup as isize - 1) & COD != 0;
                let r = x_scu + (cuw >> MIN_CU_LOG2) < w_scu && s.scu((scup + (cuw >> MIN_CU_LOG2)) as isize) & COD != 0;
                u8::from(l) + 2 * u8::from(r)
            };
            for comp in (0..n_c).filter(|&c| comp_on(c)) {
                let (px, l) = if comp == 0 { (cuw, cuh) } else { (ccw, cch) };
                if self.eipd {
                    let nb = self.nbr_main(x, y, cuw, cuh, scup, comp);
                    if comp == 0 {
                        dsp::ipred_main(&nb, self.core.ipm[0], px, l, self.bdl(), lr, &mut pred[comp]);
                    } else {
                        dsp::ipred_uv_main(&nb, self.core.ipm[1], self.core.ipm[0], px, l, self.bdc(), lr, &mut pred[comp]);
                    }
                } else {
                    let nb = self.nbr(x, y, cuw, cuh, scup, comp);
                    dsp::ipred(&nb, self.core.ipm[usize::from(comp != 0)], px, l, &mut pred[comp]);
                }
            }
        }
        for comp in (0..n_c).filter(|&c| comp_on(c)) {
            let (szw, szh, ox, oy) = if comp == 0 { (cuw, cuh, x, y) } else { (ccw, cch, x >> 1, y >> 1) };
            let bd = if comp == 0 { self.bdl() } else { self.bdc() };
            let Some(plane) = self.cur.planes.get_mut(comp) else { continue };
            let off = oy * plane.stride + ox;
            let stride = plane.stride;
            let Some(dst) = plane.data.get_mut(off..) else {
                return Err(Error::Malformed("coding unit outside the picture"));
            };
            let res = if self.core.is_coef[comp] { Some(coef[comp].as_slice()) } else { None };
            match res {
                Some(r) if self.core.ats_inter != 0 => dsp::recon_ats(r, &pred[comp], szw, szh, dst, stride, bd, self.core.ats_inter),
                _ => dsp::recon(res, &pred[comp], szw, szh, dst, stride, bd),
            }
        }
        if self.htdf && do_luma && self.core.pred_mode != MODE_IBC && (self.core.is_coef[0] || self.core.pred_mode == MODE_INTRA) {
            self.htdf_luma(x, y, cuw, cuh, scup);
        }
        if !do_luma {
            // A chroma-only unit leaves the maps of its luma-only children untouched.
            return Ok(());
        }
        self.set_dec_info(scup, cuw, cuh);
        if self.hmvp && self.core.pred_mode != MODE_INTRA && self.core.pred_mode != MODE_IBC {
            // update_history_buffer_parse_affine: first in, first out, at most 23 entries.
            if self.history.len() >= 23 {
                self.history.remove(0);
            }
            // `xevdm_set_dec_info` ends by reloading the motion from the maps: a refined unit contributes its refined motion.
            let entry = if self.core.affine != 0 {
                self.affine_history(cuw, cuh)
            } else {
                let mv = self.cur.map_mv.get(scup).copied().unwrap_or(self.core.mv);
                HistoryEntry { refi: self.core.refi, mv }
            };
            self.history.push(entry);
        }
        // cod_eco and COD for the area of the coding unit.
        for j in 0..cuh >> MIN_CU_LOG2 {
            for i in 0..cuw >> MIN_CU_LOG2 {
                let k = scup + j * w_scu + i;
                if let Some(c) = self.seq.cod_eco.get_mut(k) {
                    *c = 1;
                }
                if let Some(m) = self.seq.map_scu.get_mut(k) {
                    *m |= COD;
                }
                if let Some(m) = self.seq.cu_mode.get_mut(k) {
                    *m = (log2w << 24) | (log2h << 28);
                }
            }
        }
        Ok(())
    }

    /// `xevdm_eco_ats_inter_info`.
    fn ats_inter_info(&self, sb: &mut Sbac<'_>, lw: u32, lh: u32, avail: u8) -> u8 {
        let (vert, hori, vert_q, hori_q) = (avail & 1 != 0, avail & 2 != 0, avail & 4 != 0, avail & 8 != 0);
        let cm = self.cm_init;
        let c_flag = if cm && lw + lh < 8 { 1 } else { 0 };
        let c_hor = if !cm || lw == lh {
            0
        } else if lw < lh {
            1
        } else {
            2
        };
        let flag = sb.bin_ats(1 + c_flag);
        let (mut quad, mut hor, mut pos) = (0u32, false, 0u32);
        if flag != 0 {
            if (vert_q || hori_q) && (vert || hori) {
                quad = sb.bin_ats(3);
            }
            hor = if (quad != 0 && vert_q && hori_q) || (quad == 0 && vert && hori) {
                sb.bin_ats(4 + c_hor) != 0
            } else {
                (quad != 0 && hori_q) || (quad == 0 && hori)
            };
            pos = sb.bin_ats(7);
        }
        let idx = (if quad != 0 { 2 } else { 0 }) + u32::from(hor) + flag;
        (idx + (pos << 4)) as u8
    }

    /// `xevd_eco_coef` for coding units up to 64×64 (one transform block).
    fn coefs(&mut self, sb: &mut Sbac<'_>, log2w: u32, log2h: u32, coef: &mut [Vec<i16>; 3]) -> Result<(), Error> {
        let tree = self.core.tree;
        let chroma = self.seq.chroma && tree != TREE_L;
        let luma = tree != TREE_C;
        let intra = self.core.pred_mode == MODE_INTRA;
        // `xevdm_eco_cbf`: only a unit with both luma and chroma that is not intra codes `all_cbf` and may infer the luma flag.
        let lc_inter = !intra && tree == TREE_LC;
        self.core.is_coef = [false; 3];
        self.core.is_coef_sub = [[false; 4]; 3];
        self.core.is_coef_sub0 = [false; 3];
        // Coding units wider or taller than 64 are coded as 64x64 transform blocks.
        let (lws, lhs) = (log2w.min(6), log2h.min(6));
        let (loop_w, loop_h) = (1usize << (log2w - lws), 1usize << (log2h - lhs));
        let is_sub = loop_w + loop_h > 2;
        let stride = 1usize << log2w;
        for j in 0..loop_h {
            for i in 0..loop_w {
                let mut cbf = [false; 3];
                // With admvp, a merge-coded unit has no `all_cbf` (`b_no_cbf`).
                let no_cbf = self.admvp && (self.core.inter_dir == PRED_DIR || self.core.mmvd);
                if lc_inter && !no_cbf && j + i == 0 && sb.bin_ctx(Model::CbfAll) == 0 {
                    self.core.qp = self.core.qp_prev_eco.rem_euclid(52);
                    self.core.qp_y = self.core.qp + 6 * (self.bdl() as i32 - 8);
                    return Ok(());
                }
                if chroma {
                    cbf[1] = sb.bin_ctx(Model::CbfCb) != 0;
                    cbf[2] = sb.bin_ctx(Model::CbfCr) != 0;
                }
                cbf[0] = if lc_inter && !cbf[1] && !cbf[2] && !is_sub { true } else { luma && sb.bin_ctx(Model::CbfLuma) != 0 };
                let any = cbf[0] || cbf[1] || cbf[2];
                let (code, coded) = (self.core.dq_code, self.core.dq_coded);
                if self.cu_qp_delta && (((!self.dquant || (code == 1 && !coded)) && any) || (code == 2 && !coded)) {
                    self.core.dq_coded = true;
                    let dqp = sb.dqp()?;
                    let qp = (self.core.qp_prev_eco + dqp + 52) % 52;
                    if qp < 0 {
                        return Err(Error::Malformed("QP delta out of range"));
                    }
                    self.core.qp = qp;
                    self.core.qp_prev_eco = qp;
                } else {
                    self.core.qp = (self.core.qp_prev_eco + 52) % 52;
                }
                self.core.qp_y = self.core.qp + 6 * (self.bdl() as i32 - 8);
                self.chroma_qps();
                if self.ats && intra && cbf[0] && log2w <= 5 && log2h <= 5 {
                    self.core.ats_intra = sb.bin_ep() != 0;
                    if self.core.ats_intra {
                        let h = sb.bin_ats(0);
                        let v = sb.bin_ats(0);
                        self.core.ats_mode = ((h << 1) | v) as u8;
                    }
                }
                let avail = ats_inter_avail(self.ats, self.core.pred_mode, 1 << log2w, 1 << log2h);
                if avail != 0 && (cbf[0] || cbf[1] || cbf[2]) {
                    self.core.ats_inter = self.ats_inter_info(sb, log2w, log2h, avail);
                }
                for comp in 0..3 {
                    if !cbf[comp] {
                        continue;
                    }
                    let (l_w, l_h) = if comp == 0 { (lws, lhs) } else { (lws - 1, lhs - 1) };
                    let (lw, lh) = tu_size(self.core.ats_inter, l_w, l_h);
                    let mut tmp = if is_sub { vec![0i16; 1usize << (lw + lh)] } else { Vec::new() };
                    {
                        let dst: &mut [i16] = if is_sub { &mut tmp } else { &mut coef[comp] };
                        if self.adcc {
                            self.adcc_coef(sb, dst, lw, lh, comp != 0)?;
                        } else {
                            if lw != lh {
                                return Err(Error::Unsupported("ATS inter transform without advanced coefficient coding"));
                            }
                            self.run_length(sb, dst, lw, comp != 0)?;
                        }
                    }
                    if is_sub {
                        let (sw, cstride) = (1usize << lw, if comp == 0 { stride } else { stride / 2 });
                        let (px, py) = (i * sw, j * (1usize << lh) * cstride);
                        for r in 0..(1usize << lh) {
                            if let (Some(d), Some(sr)) = (coef[comp].get_mut(px + py + r * cstride..px + py + r * cstride + sw), tmp.get(r * sw..(r + 1) * sw))
                            {
                                d.copy_from_slice(sr);
                            }
                        }
                    }
                    if let Some(f) = self.core.is_coef_sub[comp].get_mut((j << 1) | i) {
                        *f = true;
                    }
                    self.core.is_coef[comp] = true;
                }
                if j + i == 0 {
                    for comp in 0..3 {
                        self.core.is_coef_sub0[comp] = self.core.is_coef_sub[comp][0];
                    }
                }
            }
        }
        Ok(())
    }

    /// `xevdm_get_ctx_some_flags`: the contexts of the skip flag and the
    /// prediction mode from the left-bottom, up and right-bottom neighbours.
    fn ctx_flags(&self, x_scu: usize, y_scu: usize, cuw: usize, cuh: usize) -> (u8, u8, u8, u8) {
        let ibc_on = self.ibc && cuw <= 1usize << self.ibc_log2 && cuh <= 1usize << self.ibc_log2;
        if self.slice_type == SLICE_I && !ibc_on {
            return (0, 0, 0, 0);
        }
        let s = &*self.seq;
        let (w, n, nh) = (s.w_scu, cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let scup = y_scu * w + x_scu;
        let nb = [(y_scu > 0).then(|| scup - w), (x_scu > 0).then(|| scup - 1 + (nh - 1) * w), (x_scu + n < w).then(|| scup + n + (nh - 1) * w)];
        let (mut skip, mut intra, mut aff, mut ibc, mut any) = (0u32, 0u32, 0u32, 0u32, false);
        for k in nb.into_iter().flatten() {
            if s.cod_eco.get(k).is_some_and(|&c| c != 0) {
                any = true;
                let m = s.scu(k as isize);
                skip += u32::from(m & SF != 0);
                intra += u32::from(m & IF != 0);
                if self.slice_type != SLICE_I {
                    aff += (m >> 8) & 3;
                }
                ibc += u32::from(m & IBC != 0);
            }
        }
        if !any || !self.cm_init {
            return (0, 0, 0, 0);
        }
        (skip.min(1) as u8, intra.min(2) as u8, aff.min(1) as u8, if self.ibc { ibc.min(1) as u8 } else { 0 })
    }

    /// `xevdm_eco_run_length_cc` (`xevd_eco_run_length_cc` without `sps_cm_init_flag`).
    fn run_length(&self, sb: &mut Sbac<'_>, coef: &mut [i16], log2: u32, chroma: bool) -> Result<(), Error> {
        let idx = (log2 as usize).saturating_sub(1);
        let scan = self.seq.scan.get(idx).and_then(|r| r.get(idx)).ok_or(Error::Malformed("transform size out of range"))?;
        let num = 1usize << (2 * log2);
        let mut pos = 0usize;
        let mut prev_level = 6i32;
        loop {
            let t0 = if self.cm_init {
                (((prev_level - 1).min(5)) << 1) as usize + if chroma { 12 } else { 0 }
            } else if chroma {
                2
            } else {
                0
            };
            let run = sb.unary(Unary::Run(t0))? as usize;
            pos += run;
            if pos >= num {
                return Err(Error::Malformed("coefficient run past the block"));
            }
            let level = sb.unary(Unary::Level(t0))? as i32 + 1;
            prev_level = level;
            let sign = sb.bin_ep();
            let v = if sign != 0 { -(level as i16) } else { level as i16 };
            if let Some(c) = scan.get(pos).and_then(|&p| coef.get_mut(usize::from(p))) {
                *c = v;
            }
            if pos >= num - 1 {
                return Ok(());
            }
            pos += 1;
            if sb.bin_ctx(Model::Last(chroma)) != 0 {
                return Ok(());
            }
            sb.check()?;
        }
    }

    /// `xevdm_eco_adcc`: advanced coefficient coding of a transform block.
    fn adcc_coef(&self, sb: &mut Sbac<'_>, coef: &mut [i16], lw: u32, lh: u32, chroma: bool) -> Result<(), Error> {
        let (log2_w, log2_h) = (lw as usize, lh as usize);
        let (width, height) = (1usize << log2_w, 1usize << log2_h);
        let (ix, iy) = (log2_w.saturating_sub(1), log2_h.saturating_sub(1));
        let scan = self.seq.scan.get(ix).and_then(|r| r.get(iy)).ok_or(Error::Malformed("transform size out of range"))?;
        let inv = self.seq.scan_inv.get(ix).and_then(|r| r.get(iy)).ok_or(Error::Malformed("transform size out of range"))?;
        let cm = self.cm_init;
        let (last_x, last_y) = sb.last_pos(width, height, chroma);
        if last_x >= width || last_y >= height {
            return Err(Error::Malformed("last coefficient position outside the block"));
        }
        let num_coeff = usize::from(inv.get(last_x + last_y * width).copied().unwrap_or(0)) + 1;
        let log2_block = log2_w.min(log2_h);
        let offset0 = if log2_block <= 2 { 0 } else { 13usize << (log2_block - 3).min(1) };
        let (sig_base, gt_base) = match (cm, chroma) {
            (true, false) => (offset0, 0),
            (true, true) => (39, 13),
            (false, false) => (0, 0),
            (false, true) => (1, 1),
        };
        const CG_LOG2: usize = 4;
        let last_scan_set = (num_coeff - 1) >> CG_LOG2;
        let scan_pos_last = num_coeff - 1;
        let at = |c: &[i16], p: usize| -> i32 { i32::from(c.get(p).copied().unwrap_or(0)) };
        // The neighbours right and below used by the context derivations.
        let nbrs = |blkpos: usize| -> [Option<usize>; 5] {
            let (py, px) = (blkpos >> log2_w, blkpos & (width - 1));
            [
                (px < width - 1).then_some(blkpos + 1),
                (px < width - 1 && px < width - 2).then_some(blkpos + 2),
                (px < width - 1 && py < height - 1).then_some(blkpos + width + 1),
                (py < height - 1).then_some(blkpos + width),
                (py < height - 1 && py < height - 2).then_some(blkpos + 2 * width),
            ]
        };
        let sig_inc = |c: &[i16], blkpos: usize| -> usize {
            let (py, px) = (blkpos >> log2_w, blkpos & (width - 1));
            let diag = px + py;
            let n = nbrs(blkpos).iter().flatten().filter(|&&p| at(c, p) != 0).count();
            let mut inc = n.min(4) + 1;
            if diag < 2 {
                inc = inc.min(2);
            }
            let ofs = if !chroma {
                if diag < 2 {
                    0
                } else if diag < 5 {
                    2
                } else {
                    7
                }
            } else if diag < 2 {
                0
            } else {
                2
            };
            ofs + inc
        };
        let gt_inc = |c: &[i16], blkpos: usize, thr: i32| -> usize {
            let (py, px) = (blkpos >> log2_w, blkpos & (width - 1));
            let diag = px + py;
            let n = nbrs(blkpos).iter().flatten().filter(|&&p| at(c, p).abs() > thr).count();
            let mut inc = n.min(3) + 1;
            if !chroma {
                inc += if diag < 3 {
                    0
                } else if diag < 10 {
                    4
                } else {
                    8
                };
            }
            inc
        };
        let rice = |c: &[i16], blkpos: usize, base_level: i32| -> usize {
            let sum: i32 = nbrs(blkpos).iter().flatten().map(|&p| at(c, p).abs()).sum();
            let sum = (sum - 5 * base_level).clamp(0, 31);
            const RICE: [usize; 32] = [0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3];
            RICE.get(sum as usize).copied().unwrap_or(3)
        };
        let mut is_last_nz = false;
        let mut pos_last = 0usize;
        let mut ctx_gt_a = 0usize;
        let mut ctx_gt_b = 0usize;
        let mut ipos = scan_pos_last as isize;
        for sub_set in (0..=last_scan_set).rev() {
            let sub_pos = (sub_set << CG_LOG2) as isize;
            let mut pos = [0usize; 16];
            let mut num_nz = 0usize;
            while ipos >= sub_pos {
                let blkpos = scan.get(ipos as usize).copied().map_or(0, usize::from);
                let sig = if ipos as usize == scan_pos_last {
                    1
                } else {
                    let ctx = if cm { sig_inc(coef, blkpos) } else { 0 };
                    sb.bin_model(Cm::Sig(sig_base + ctx))
                };
                if let Some(c) = coef.get_mut(blkpos) {
                    *c = sig as i16;
                }
                if sig != 0 {
                    if let Some(p) = pos.get_mut(num_nz) {
                        *p = blkpos;
                    }
                    num_nz += 1;
                    if !is_last_nz {
                        pos_last = blkpos;
                        is_last_nz = true;
                    }
                }
                ipos -= 1;
            }
            sb.check()?;
            if num_nz == 0 {
                continue;
            }
            let mut abs_coef = [1i32; 16];
            let num_c1 = num_nz.min(8);
            let mut first_c2: Option<usize> = None;
            let mut escape = false;
            for i in 0..num_c1 {
                if pos[i] != pos_last {
                    ctx_gt_a = if cm { gt_inc(coef, pos[i], 1) } else { 0 };
                }
                let a = sb.bin_model(Cm::Gt(gt_base + ctx_gt_a));
                if let Some(c) = coef.get_mut(pos[i]) {
                    *c = c.wrapping_add(a as i16);
                }
                abs_coef[i] = a as i32 + 1;
                if a == 1 {
                    if first_c2.is_none() {
                        first_c2 = Some(i);
                    } else {
                        escape = true;
                    }
                }
            }
            if let Some(f) = first_c2 {
                if pos[f] != pos_last {
                    ctx_gt_b = if cm { gt_inc(coef, pos[f], 2) } else { 0 };
                }
                let b = sb.bin_model(Cm::Gt(gt_base + ctx_gt_b));
                if let Some(c) = coef.get_mut(pos[f]) {
                    *c = c.wrapping_add(b as i16);
                }
                abs_coef[f] = b as i32 + 2;
                if b != 0 {
                    escape = true;
                }
            }
            escape = escape || num_nz > 8;
            let mut first_coeff2 = 1;
            if escape {
                for i in 0..num_nz {
                    let base_level = if i < 8 { 2 + first_coeff2 } else { 1 };
                    if abs_coef[i] >= base_level {
                        let r = rice(coef, pos[i], base_level);
                        let rem = sb.coef_remain(r)?;
                        let v = rem.wrapping_add(base_level);
                        if let Some(c) = coef.get_mut(pos[i]) {
                            *c = v as i16;
                        }
                        abs_coef[i] = v;
                    }
                    if abs_coef[i] >= 2 {
                        first_coeff2 = 0;
                    }
                }
            }
            let mut signs = sb.bins_ep(num_nz as u32) << (32 - num_nz);
            for i in 0..num_nz {
                let v = abs_coef[i] as i16;
                let neg = signs >> 31 != 0;
                if let Some(c) = coef.get_mut(pos[i]) {
                    *c = if neg { v.wrapping_neg() } else { v };
                }
                signs <<= 1;
            }
        }
        Ok(())
    }

    /// `xevd_get_avail_inter`.
    fn avail_inter(&self, x_scu: usize, y_scu: usize, scup: usize, cuw: usize, _cuh: usize) -> u16 {
        let s = &self.seq;
        let w = s.w_scu as isize;
        let n = (cuw >> MIN_CU_LOG2) as isize;
        let p = scup as isize;
        let nif = |m: u32| m & IF == 0;
        let cod = |m: u32| m & COD != 0;
        let mut avail = 0u16;
        let not_ibc = |m: u32| m & IBC == 0;
        if x_scu > 0 && nif(s.scu(p - 1)) && cod(s.scu(p - 1)) && not_ibc(s.scu(p - 1)) {
            avail |= AV_LE;
        }
        if y_scu > 0 {
            if nif(s.scu(p - w)) && not_ibc(s.scu(p - w)) && s.same_tile(scup, scup - s.w_scu) {
                avail |= AV_UP;
            }
            let ur = s.scu(p - w + n);
            if x_scu + (n as usize) < s.w_scu && nif(ur) && cod(ur) {
                avail |= AV_UP_RI;
            }
        }
        avail
    }

    fn ref_pic(&self, refi: i8, list: usize) -> Result<&Pic, Error> {
        let r =
            usize::try_from(refi).ok().and_then(|i| self.refp.get(i)).and_then(|r| r[list].pic).ok_or(Error::Malformed("reference index without a picture"))?;
        self.refs.get(r).copied().flatten().ok_or(Error::Malformed("reference picture is the current picture"))
    }

    /// `xevd_get_motion`: the four motion vector predictor candidates.
    fn get_motion(&self, scup: usize, list: usize, cuw: usize, avail: u16) -> Result<[[i16; 2]; 4], Error> {
        let w = self.seq.w_scu;
        let mv_at = |k: Option<usize>| -> [i16; 2] { k.and_then(|k| self.cur.map_mv.get(k)).map_or([0, 0], |m| m[list]) };
        let mut c = [[1i16, 1]; 4];
        if avail & AV_LE != 0 {
            c[0] = mv_at(scup.checked_sub(1));
        }
        if avail & AV_UP != 0 {
            c[1] = mv_at(scup.checked_sub(w));
        }
        if avail & AV_UP_RI != 0 {
            c[2] = mv_at(scup.checked_sub(w).map(|k| k + (cuw >> MIN_CU_LOG2)));
        }
        let col = self.ref_pic(0, list)?;
        c[3] = col.map_mv.get(scup).map_or([0, 0], |m| m[0]);
        Ok(c)
    }

    fn skip_motion(&mut self, scup: usize, cuw: usize, avail: u16) -> Result<(), Error> {
        let i0 = usize::from(self.core.mvp_idx[0]).min(3);
        let c0 = self.get_motion(scup, 0, cuw, avail)?;
        self.core.refi[0] = 0;
        self.core.mv[0] = c0[i0];
        if self.slice_type == SLICE_P {
            self.core.refi[1] = -1;
            self.core.mv[1] = [0, 0];
        } else {
            let i1 = usize::from(self.core.mvp_idx[1]).min(3);
            let c1 = self.get_motion(scup, 1, cuw, avail)?;
            self.core.refi[1] = 0;
            self.core.mv[1] = c1[i1];
        }
        Ok(())
    }

    fn inter_motion(&mut self, scup: usize, cuw: usize, avail: u16) -> Result<(), Error> {
        for l in 0..2 {
            if ((self.core.inter_dir + 1) >> l) & 1 == 1 {
                let c = self.get_motion(scup, l, cuw, avail)?;
                let p = c[usize::from(self.core.mvp_idx[l]).min(3)];
                let d = self.core.mvd[l];
                self.core.mv[l] = [p[0].wrapping_add(d[0]), p[1].wrapping_add(d[1])];
            } else {
                self.core.refi[l] = -1;
                self.core.mv[l] = [0, 0];
            }
        }
        Ok(())
    }

    /// `xevd_check_nev_avail`: bit 0 when the left neighbour of the unit is decoded, bit 1 for the right one.
    fn nbr_lr(&self, x_scu: usize, y_scu: usize, scup: usize, scuw: usize) -> u8 {
        let s = &*self.seq;
        let _ = y_scu;
        let l = x_scu > 0 && s.scu(scup as isize - 1) & COD != 0;
        let r = x_scu + scuw < s.w_scu && s.scu((scup + scuw) as isize) & COD != 0;
        u8::from(l) + 2 * u8::from(r)
    }

    /// `xevdm_check_motion_availability` (five candidates, no IBC): the neighbouring unit of every
    /// candidate position when it is decoded, inter coded and inside the picture.
    fn motion_nbrs(&self, scup: usize, cuw: usize, cuh: usize) -> [Option<usize>; 5] {
        let s = &*self.seq;
        let (w, h) = (s.w_scu, s.h_scu);
        let (x, y) = (scup % w, scup / w);
        let (scuw, scuh) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let lr = self.nbr_lr(x, y, scup, scuw);
        let (p, wi, uw, uh) = (scup as isize, w as isize, scuw as isize, scuh as isize);
        let pick = |a: isize, ok: bool| -> Option<usize> {
            if !ok || a < 0 {
                return None;
            }
            let m = s.scu(a);
            (m & COD != 0 && m & (IF | IBC) == 0).then_some(a as usize)
        };
        let right = x + scuw < w;
        let below = y + scuh < h;
        let row = p + (uh - 1) * wi;
        match lr {
            3 => [pick(row - 1, x > 0), pick(row + uw, right), pick(p - wi, y > 0), pick(p - wi + uw, y > 0 && right), pick(p - wi - 1, x > 0 && y > 0)],
            2 => [
                pick(row + uw, right),
                pick(p - wi, y > 0),
                pick(p - wi - 1, y > 0 && x > 0),
                pick(p + uh * wi + uw, below && right),
                pick(p - wi + uw, y > 0 && right),
            ],
            _ => [
                pick(row - 1, x > 0),
                pick(p - wi + uw - 1, y > 0),
                pick(p - wi + uw, y > 0 && right),
                pick(p + uh * wi - 1, below && x > 0),
                pick(p - wi - 1, y > 0 && x > 0),
            ],
        }
    }

    /// `xevd_get_right_below_scup_merge` and its `_suco` variant: the unit of the bottom or the
    /// bottom-right (bottom-left with SUCO) temporal candidate, on the 8x8 grid.
    fn tmvp_below(&self, scup: usize, cuw: usize, cuh: usize, right: bool, suco: bool) -> Option<usize> {
        let s = &*self.seq;
        let (w, h) = (s.w_scu as isize, s.h_scu as isize);
        let (scuw, scuh) = ((cuw >> MIN_CU_LOG2) as isize, (cuh >> MIN_CU_LOG2) as isize);
        let l = s.log2_ctu;
        let x = (scup as isize % w) + if suco { -1 } else { scuw - 1 };
        let y = (scup as isize / w) + scuh - 1;
        let same = |a: isize, b: isize| ((a << MIN_CU_LOG2) >> l) == ((b << MIN_CU_LOG2) >> l);
        let r = if !right {
            if y + 1 >= h || !same(y + 1, y) {
                return None;
            }
            ((y + 1) >> 1 << 1) * w + if suco { (x + 1) >> 1 << 1 } else { x >> 1 << 1 }
        } else if suco {
            if x < 0 || !same(x + 1, x) {
                return None;
            }
            (y >> 1 << 1) * w + (x >> 1 << 1)
        } else {
            if x + 1 >= w || !same(x + 1, x) {
                return None;
            }
            (y >> 1 << 1) * w + ((x + 1) >> 1 << 1)
        };
        usize::try_from(r).ok()
    }

    /// `xevdm_get_mv_collocated`: the temporal motion at unit `scu` of the collocated picture, scaled
    /// to the current picture; the prediction flags (bit 0 list 0, bit 1 list 1) are 0 when unavailable.
    fn mv_collocated(&self, scu: usize, scup: usize) -> Result<(u8, [[i16; 2]; 2]), Error> {
        let rp = self.refp.get(self.col_ref).ok_or(Error::Malformed("collocated reference missing"))?[self.col_from_list];
        let col = rp.pic.and_then(|i| self.refs.get(i).copied().flatten()).ok_or(Error::Malformed("collocated picture missing"))?;
        let poc = self.poc as u32;
        let dpoc = [poc.wrapping_sub(self.refp[0][0].poc) as i32, poc.wrapping_sub(self.refp[0][1].poc) as i32];
        let (Some(&crefi), Some(&cmv)) = (col.map_refi.get(scu), col.map_mv.get(scu)) else {
            return Ok((0, [[0; 2]; 2]));
        };
        let dco = |refi: i8| -> i32 { usize::try_from(refi).ok().and_then(|r| col.list_poc.get(r)).map_or(0, |&lp| rp.poc.wrapping_sub(lp) as i32) };
        let ratio = |d: i32, c: i32| -> i32 { d.wrapping_mul(1 << MVP_SCALING_PRECISION).checked_div(c).unwrap_or(0) };
        let mut mvp = [[0i16; 2]; 2];
        let mut valid = [false; 2];
        if !self.col_assigned {
            for l in 0..2 {
                let c = dco(crefi[l]);
                if c != 0 && crefi[l] >= 0 {
                    valid[l] = true;
                    mvp[l] = scaling_mv(ratio(dpoc[l], c), cmv[l]);
                }
            }
        } else {
            let src = self.col_src_list;
            let c = if crefi[src] >= 0 { dco(crefi[src]) } else { 0 };
            if c != 0 {
                valid = [true, true];
                mvp[0] = scaling_mv(ratio(dpoc[0], c), cmv[src]);
                mvp[1] = scaling_mv(ratio(dpoc[1], c), cmv[src]);
            }
        }
        // xevdm_clip_mv_pic
        let pad = (MAX_CU_SIZE + 16) as i32;
        let w = self.seq.w_scu;
        let (x, y) = (((scup % w) << MIN_CU_LOG2) as i32, ((scup / w) << MIN_CU_LOG2) as i32);
        let max_x = pad + (w << MIN_CU_LOG2) as i32 - 1;
        let max_y = pad + (self.seq.h_scu << MIN_CU_LOG2) as i32 - 1;
        for m in &mut mvp {
            if x + i32::from(m[0]) < -pad {
                m[0] = (-(x - pad)) as i16;
            }
            if y + i32::from(m[1]) < -pad {
                m[1] = (-(y - pad)) as i16;
            }
            if x + i32::from(m[0]) > max_x {
                m[0] = (max_x - x) as i16;
            }
            if y + i32::from(m[1]) > max_y {
                m[1] = (max_y - y) as i16;
            }
        }
        Ok((u8::from(valid[0]) | (u8::from(valid[1]) << 1), mvp))
    }

    /// `xevdm_get_motion_merge_main` (without HMVP, MMVD and DMVR): the merge candidate lists.
    /// `xevdm_get_motion_merge_main`; `refined` reads the neighbours' refined motion (the MMVD list passes no unrefined map).
    fn merge_list(&self, scup: usize, cuw: usize, cuh: usize, refined: bool) -> Result<MergeList, Error> {
        let w_scu = self.seq.w_scu;
        let (x_scu, y_scu) = (scup % w_scu, scup / w_scu);
        let lr = self.nbr_lr(x_scu, y_scu, scup, cuw >> MIN_CU_LOG2);
        let b = self.slice_type == SLICE_B;
        let bi_ok = b && cuw + cuh > 12;
        let limit = if cuw * cuh <= 32 { 4 } else { 6 };
        let mut l = MergeList { refi: [[-1; 6]; 2], mv: [[[0; 2]; 6]; 2] };
        let mut cnt = 0usize;
        for n in self.motion_nbrs(scup, cuw, cuh) {
            if let Some(n) = n {
                let r = self.cur.map_refi.get(n).copied().unwrap_or([-1, -1]);
                let m = if refined { self.cur.map_mv.get(n) } else { self.cur.map_umv.get(n) }.copied().unwrap_or([[0; 2]; 2]);
                l.insert(cnt, r, m, b, bi_ok);
                l.redundancy(b, &mut cnt);
                cnt += 1;
            }
            if cnt == limit - 1 {
                break;
            }
        }
        // Temporal candidates: centre, then bottom and bottom-right (bottom-left with SUCO) of the unit.
        let suco = lr == 2;
        let mut added = false;
        for attempt in 0..3 {
            if added {
                break;
            }
            let col = match attempt {
                0 => Some(((x_scu + (cuw >> 1 >> MIN_CU_LOG2)) >> 1 << 1) + ((y_scu + (cuh >> 1 >> MIN_CU_LOG2)) >> 1 << 1) * w_scu),
                1 => self.tmvp_below(scup, cuw, cuh, false, suco),
                _ => self.tmvp_below(scup, cuw, cuh, true, suco),
            };
            let Some(col) = col else { continue };
            let (pred, mv) = self.mv_collocated(col, scup)?;
            if pred == 0 {
                continue;
            }
            let src = [if pred & 1 != 0 { 0 } else { -1 }, if pred & 2 != 0 { 0 } else { -1 }];
            let before = cnt;
            l.insert(cnt, src, mv, b, bi_ok);
            l.redundancy(b, &mut cnt);
            cnt += 1;
            added = cnt == before + 1;
            if cnt >= limit {
                return Ok(l);
            }
        }
        if cnt < limit {
            let cur = self.history.len();
            let mut k = 3;
            while k <= cur.min(if limit == 4 { 15 } else { 23 }) {
                if let Some(e) = self.history.get(cur - k) {
                    l.insert(cnt, e.refi, e.mv, b, bi_ok);
                    l.redundancy(b, &mut cnt);
                    cnt += 1;
                    if cnt >= limit {
                        return Ok(l);
                    }
                }
                k += 4;
            }
        }
        if bi_ok {
            const P0: [usize; 20] = [0, 1, 0, 2, 1, 2, 0, 3, 1, 3, 2, 3, 0, 4, 1, 4, 2, 4, 3, 4];
            const P1: [usize; 20] = [1, 0, 2, 0, 2, 1, 3, 0, 3, 1, 3, 2, 4, 0, 4, 1, 4, 2, 4, 3];
            let cur = cnt;
            let mut i = 0;
            while i < cur * cur.saturating_sub(1) && cnt != limit {
                let (Some(&i0), Some(&i1)) = (P0.get(i), P1.get(i)) else { break };
                if l.refi[0][i0] >= 0 && l.refi[1][i1] >= 0 && cnt < 6 {
                    l.refi[0][cnt] = l.refi[0][i0];
                    l.mv[0][cnt] = l.mv[0][i0];
                    l.refi[1][cnt] = l.refi[1][i1];
                    l.mv[1][cnt] = l.mv[1][i1];
                    cnt += 1;
                }
                i += 1;
            }
            if cnt == limit {
                return Ok(l);
            }
        }
        for k in cnt..limit {
            l.refi[0][k] = 0;
            l.mv[0][k] = [0; 2];
            l.refi[1][k] = if bi_ok { 0 } else { -1 };
            l.mv[1][k] = [0; 2];
        }
        Ok(l)
    }

    /// Skip and merge-coded units with `admvp`: motion from the merge candidate `merge_idx`.
    fn merge_motion(&mut self, scup: usize, cuw: usize, cuh: usize) -> Result<(), Error> {
        let list = self.merge_list(scup, cuw, cuh, false)?;
        let i = usize::from(self.core.mvp_idx[0]);
        for l in 0..2 {
            self.core.refi[l] = list.refi[l].get(i).copied().ok_or(Error::Malformed("merge index out of range"))?;
            self.core.mv[l] = list.mv[l].get(i).copied().unwrap_or([0; 2]);
        }
        if self.slice_type == SLICE_P {
            self.core.refi[1] = -1;
            self.core.mv[1] = [0, 0];
        }
        if self.core.refi[0] < 0 && self.core.refi[1] < 0 {
            return Err(Error::Malformed("merge candidate without motion"));
        }
        Ok(())
    }

    /// `xevdm_get_mmvd_motion`: the motion of the merge candidate `mmvd_idx` refined by one of the
    /// 32 offsets (eight distances, four directions), in one of three candidate groups.
    fn mmvd_motion(&mut self, scup: usize, cuw: usize, cuh: usize) -> Result<(), Error> {
        let list = self.merge_list(scup, cuw, cuh, true)?;
        let idx = self.core.mmvd_idx;
        let base = ((idx & 127) >> 5) as usize;
        let set = (idx >> 7) as usize;
        let k = (idx & 31) as usize;
        let small = cuw * cuh <= 32;
        let b = self.slice_type == SLICE_B;
        let poc_c = self.poc;
        let ref_poc = |l: usize, r: i32| -> i32 { usize::try_from(r).ok().and_then(|r| self.refp.get(r)).map_or(0, |p| p[l].poc as i32) };
        let n_ref = self.num_refp;
        // base_mv: [list] -> (x, y, refi)
        let at = |l: usize| -> [i32; 3] {
            let (src_l, src_i) = if b || l == 0 { (l, base) } else { (1, 0) };
            let m = list.mv[src_l].get(src_i).copied().unwrap_or([0; 2]);
            [i32::from(m[0]), i32::from(m[1]), i32::from(list.refi[src_l].get(src_i).copied().unwrap_or(-1))]
        };
        let mut t = [at(0), at(1)];
        let clip = |v: i32| v.clamp(-32768, 32767);
        let scale = |w: i32, v: i32, sign: i32| clip(sign * ((w.wrapping_mul(v).wrapping_abs().wrapping_add(16)) >> MVP_SCALING_PRECISION));
        let div = |a: i32, b: i32| a.wrapping_mul(1 << MVP_SCALING_PRECISION).checked_div(b).unwrap_or(0);
        let mut types: [u8; 3];
        // base_mv_p of the P slice: the three alternative candidates (x, y, refi).
        let mut p_alt = [[0i32; 3]; 3];
        if t[0][2] >= 0 && t[1][2] >= 0 {
            types = [0, 1, 2];
        } else if t[0][2] >= 0 {
            if !b {
                types = [1, 1, 1];
                let r0 = t[0][2];
                let n = n_ref[0];
                p_alt[0][2] = r0;
                p_alt[1][2] = if n == 1 { r0 } else { i32::from(r0 == 0) };
                p_alt[2][2] = if n == 1 || n < 3 {
                    r0
                } else if r0 < 2 {
                    2
                } else {
                    1
                };
                p_alt[0][0] = t[0][0];
                p_alt[0][1] = t[0][1];
                if n == 1 {
                    p_alt[1] = [t[0][0] + 3, t[0][1], p_alt[1][2]];
                    p_alt[2] = [t[0][0] - 3, t[0][1], p_alt[2][2]];
                } else {
                    let w = div(poc_c - ref_poc(0, p_alt[0][2]), poc_c - ref_poc(0, p_alt[1][2]));
                    p_alt[1][0] = scale(w, t[0][0], 1);
                    p_alt[1][1] = scale(w, t[0][1], 1);
                    if n == 2 {
                        p_alt[2][0] = t[0][0] - 3;
                        p_alt[2][1] = t[0][1];
                    } else {
                        let w = div(poc_c - ref_poc(0, p_alt[0][2]), poc_c - ref_poc(0, p_alt[2][2]));
                        p_alt[2][0] = scale(w, t[0][0], 1);
                        p_alt[2][1] = scale(w, t[0][1], 1);
                    }
                }
            } else {
                types = [1, 0, 2];
                let poc0 = ref_poc(0, t[0][2]);
                t[1][2] = i32::from(n_ref[1] > 1 && ref_poc(1, 1) - poc_c == poc_c - poc0);
                let poc1 = ref_poc(1, t[1][2]);
                let w = div(poc_c - poc1, poc_c - poc0);
                for c in 0..2 {
                    let sign = if w.wrapping_mul(t[0][c]) < 0 { -1 } else { 1 };
                    t[1][c] = scale(w, t[0][c], sign);
                }
            }
        } else if t[1][2] >= 0 {
            types = [2, 0, 1];
            let poc1 = ref_poc(1, t[1][2]);
            t[0][2] = i32::from(n_ref[0] > 1 && ref_poc(0, 1) - poc_c == poc_c - poc1);
            let poc0 = ref_poc(0, t[0][2]);
            let w = div(poc_c - poc0, poc_c - poc1);
            for c in 0..2 {
                let sign = if w.wrapping_mul(t[1][c]) < 0 { -1 } else { 1 };
                t[0][c] = scale(w, t[1][c], sign);
            }
        } else {
            types = [3, 3, 3];
        }
        if small {
            types[0] = 1;
        }
        let ty = *types.get(set).ok_or(Error::Malformed("MMVD group out of range"))?;
        // `base_mv` keeps the candidate's own values (also the motion vector of an unused list).
        let mut bm = [at(0), at(1)];
        match ty {
            0 => bm = t,
            1 => {
                if b {
                    bm[0] = t[0];
                } else {
                    bm[0] = *p_alt.get(set).unwrap_or(&[0; 3]);
                }
                bm[1][2] = -1;
            }
            2 => {
                bm[0][2] = -1;
                bm[1] = t[1];
            }
            _ => {
                bm[0][2] = -1;
                bm[1][2] = -1;
            }
        }
        let (r0, r1) = (bm[0][2], bm[1][2]);
        let mut sign = 1;
        if b && r0 != -1 && r1 != -1 {
            let (poc0, poc1) = (ref_poc(0, r0), ref_poc(1, r1));
            if (poc0 - poc_c).wrapping_mul(poc_c - poc1) > 0 {
                sign = -1;
            }
        }
        const CANDS: [i32; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
        let mut d0 = CANDS.get(k / 4).copied().unwrap_or(1);
        let mut d1 = d0;
        if r0 != -1 && r1 != -1 {
            let (poc0, poc1) = (ref_poc(0, r0), ref_poc(1, r1));
            let (a0, a1) = ((poc0 - poc_c).abs(), (poc1 - poc_c).abs());
            let c = d0;
            if a1 >= a0 {
                let w = (a0 << MVP_SCALING_PRECISION).checked_div(a1).unwrap_or(0);
                d0 = clip((w.wrapping_mul(c) + (1 << (MVP_SCALING_PRECISION - 1))) >> MVP_SCALING_PRECISION);
            } else {
                let w = (a1 << MVP_SCALING_PRECISION).checked_div(a0).unwrap_or(0);
                d1 = clip((w.wrapping_mul(c) + (1 << (MVP_SCALING_PRECISION - 1))) >> MVP_SCALING_PRECISION);
            }
        }
        let (h0, v0, h1, v1) = match k % 4 {
            0 => (d0, 0, d1 * sign, 0),
            1 => (-d0, 0, -d1 * sign, 0),
            2 => (0, d0, 0, d1 * sign),
            _ => (0, -d0, 0, -d1 * sign),
        };
        self.core.mv[0] = [bm[0][0].wrapping_add(h0) as i16, bm[0][1].wrapping_add(v0) as i16];
        self.core.refi[0] = r0 as i8;
        if b {
            self.core.refi[1] = r1 as i8;
            self.core.mv[1] = [bm[1][0].wrapping_add(h1) as i16, bm[1][1].wrapping_add(v1) as i16];
        } else {
            self.core.refi[1] = -1;
            self.core.mv[1] = [0, 0];
        }
        if self.core.refi[0] < 0 && self.core.refi[1] < 0 {
            return Err(Error::Malformed("MMVD candidate without motion"));
        }
        Ok(())
    }

    /// `xevdm_get_default_motion` (without HMVP): the first of the two nearest candidates with the
    /// wanted reference index, else the first with any.
    fn default_motion(&self, nb: &[Option<usize>; 5], cur_refi: i8, list: usize) -> (i8, [i16; 2]) {
        let at = |n: usize| -> (i8, [i16; 2]) {
            let r = self.cur.map_refi.get(n).map_or(-1, |r| r[list]);
            (if r >= 0 { r } else { -1 }, self.cur.map_umv.get(n).map_or([0; 2], |m| m[list]))
        };
        for n in nb.iter().take(2).flatten() {
            let (r, m) = at(*n);
            if r == cur_refi {
                return (r, m);
            }
        }
        for n in nb.iter().take(2).flatten() {
            let (r, m) = at(*n);
            if r != -1 {
                return (r, m);
            }
        }
        if self.hmvp {
            let cur = self.history.len();
            for any in [false, true] {
                for k in 1..=cur.min(4) {
                    let Some(e) = self.history.get(cur - k) else { continue };
                    let r = e.refi[list];
                    if r >= 0 && (any || r == cur_refi) {
                        return (r, e.mv[list]);
                    }
                }
            }
        }
        (0, [0; 2])
    }

    /// `xevdm_get_motion_from_mvr`: the motion vector predictor of a list, from the neighbour
    /// `mvr_idx` (the unit order is tied to the motion vector resolution), rounded to that resolution.
    fn amvp_pred(&self, nb: &[Option<usize>; 5], list: usize, cur_refi: i8) -> Result<[i16; 2], Error> {
        let mvr = u32::from(self.core.mvr_idx);
        let (def_refi, def_mv) = self.default_motion(nb, cur_refi, list);
        let rp = |i: usize| self.refp.get(i).map(|r| r[list].poc);
        let poc = self.poc as u32;
        let cur_poc = usize::try_from(cur_refi).ok().and_then(rp).ok_or(Error::Malformed("reference index out of range"))?;
        let ratio = |r: i8| -> i32 {
            let Some(p) = usize::try_from(r).ok().and_then(rp) else { return 0 };
            let t0 = poc.wrapping_sub(p) as i32;
            (poc.wrapping_sub(cur_poc) as i32).wrapping_mul(1 << MVP_SCALING_PRECISION).checked_div(t0).unwrap_or(0)
        };
        let from_default = || if def_refi == cur_refi { def_mv } else { scaling_mv(ratio(def_refi), def_mv) };
        let p = match nb.get(mvr as usize).copied().flatten() {
            Some(n) => {
                let r = self.cur.map_refi.get(n).map_or(-1, |r| r[list]);
                let m = self.cur.map_umv.get(n).map_or([0; 2], |m| m[list]);
                if r == cur_refi {
                    m
                } else if r < 0 {
                    from_default()
                } else {
                    scaling_mv(ratio(r), m)
                }
            }
            None => from_default(),
        };
        let rounding = if mvr > 0 { 1i32 << (mvr - 1) } else { 0 };
        let r = |v: i16| -> i16 {
            let v = i32::from(v);
            (if v >= 0 { ((v + rounding) >> mvr) << mvr } else { -(((-v + rounding) >> mvr) << mvr) }) as i16
        };
        Ok([r(p[0]), r(p[1])])
    }

    /// Inter units with `admvp` and without a merge index: reference indices, predictors and
    /// motion vector differences (`xevd_get_inter_motion`, `mvr_idx` 0).
    fn amvp_motion(&mut self, scup: usize, cuw: usize, cuh: usize) -> Result<(), Error> {
        let nb = self.motion_nbrs(scup, cuw, cuh);
        for l in 0..2 {
            if ((self.core.inter_dir + 1) >> l) & 1 == 0 {
                self.core.refi[l] = -1;
                self.core.mv[l] = [0, 0];
                continue;
            }
            let bi = self.core.bi_idx;
            if bi == BI_FL0 || bi == BI_FL1 {
                // xevdm_get_first_refi
                let (def_refi, _) = self.default_motion(&nb, 0, l);
                self.core.refi[l] = match nb.get(usize::from(self.core.mvr_idx)).copied().flatten() {
                    Some(n) => self.cur.map_refi.get(n).map_or(def_refi, |r| if r[l] >= 0 { r[l] } else { def_refi }),
                    None => def_refi,
                };
            }
            let p = self.amvp_pred(&nb, l, self.core.refi[l])?;
            self.core.mvp_idx[l] = 0;
            if usize::from(bi) == usize::from(BI_FL0) + l {
                self.core.mvd[l] = [0, 0];
            }
            let d = self.core.mvd[l];
            let sh = u32::from(self.core.mvr_idx);
            self.core.mv[l] = [p[0].wrapping_add(((i32::from(d[0])) << sh) as i16), p[1].wrapping_add(((i32::from(d[1])) << sh) as i16)];
        }
        Ok(())
    }

    /// `xevd_get_mv_dir`: temporal direct mode from the first backward
    /// reference, at the bottom-right 4×4 unit of the coding unit.
    fn mv_dir(&mut self, scu_br: usize) -> Result<(), Error> {
        let r1 = self.refp[0][1];
        let r0 = self.refp[0][0];
        let col = self.ref_pic(0, 1)?;
        let mvc = col.map_mv.get(scu_br).map_or([0, 0], |m| m[0]);
        let dpoc_co = r1.poc.wrapping_sub(col.list_poc[0]) as i32;
        let poc = self.poc as u32;
        let dpoc_l0 = poc.wrapping_sub(r0.poc) as i32;
        let dpoc_l1 = r1.poc.wrapping_sub(poc) as i32;
        if dpoc_co == 0 {
            self.core.mv = [[0; 2]; 2];
        } else {
            for k in 0..2 {
                let m = i32::from(mvc[k]);
                self.core.mv[0][k] = dpoc_l0.wrapping_mul(m).wrapping_div(dpoc_co) as i16;
                self.core.mv[1][k] = dpoc_l1.wrapping_neg().wrapping_mul(m).wrapping_div(dpoc_co) as i16;
            }
        }
        Ok(())
    }

    /// `xevd_mc`.
    #[allow(clippy::too_many_arguments)]
    fn mc(
        &self,
        x: usize,
        y: usize,
        cuw: usize,
        cuh: usize,
        dmvr_en: bool,
        pred: &mut [Vec<i16>; 3],
        pred1: &mut [Vec<i16>; 3],
    ) -> Result<Option<Vec<[[i16; 2]; 2]>>, Error> {
        let refi = self.core.refi;
        let mv = self.core.mv;
        let (x4, y4, w4, h4) = ((x as i32) << 2, (y as i32) << 2, (cuw as i32) << 2, (cuh as i32) << 2);
        let min = -(128 << 2);
        let max_x = (self.seq.w as i32 - 1 + 128) << 2;
        let max_y = (self.seq.h as i32 - 1 + 128) << 2;
        let mut mv_t = mv;
        for l in 0..2 {
            if refi[l] >= 0 {
                let (mx, my) = (i32::from(mv[l][0]), i32::from(mv[l][1]));
                if x4 + mx < min {
                    mv_t[l][0] = (min - x4) as i16;
                }
                if y4 + my < min {
                    mv_t[l][1] = (min - y4) as i16;
                }
                if x4 + mx + w4 - 4 > max_x {
                    mv_t[l][0] = (max_x - x4 - w4 + 4) as i16;
                }
                if y4 + my + h4 - 4 > max_y {
                    mv_t[l][1] = (max_y - y4 - h4 + 4) as i16;
                }
            }
        }
        if dmvr_en && refi[0] >= 0 && refi[1] >= 0 && cuw >= 8 && cuh >= 8 {
            let poc_of = |l: usize| self.refp.get(refi[l] as usize).map_or(0, |r| r[l].poc as i32);
            let (d0, d1) = (i64::from(self.poc) - i64::from(poc_of(0)), i64::from(self.poc) - i64::from(poc_of(1)));
            let p0 = self.ref_pic(refi[0], 0)?;
            let p1 = self.ref_pic(refi[1], 1)?;
            if d0 * d1 < 0 && d0.abs() == d1.abs() && !(p0.poc == p1.poc && mv_t[0] == mv_t[1]) {
                let unit = crate::dmvr::Unit {
                    x,
                    y,
                    w: cuw,
                    h: cuh,
                    pic_w: self.seq.w,
                    pic_h: self.seq.h,
                    start: [[i32::from(mv_t[0][0]), i32::from(mv_t[0][1])], [i32::from(mv_t[1][0]), i32::from(mv_t[1][1])]],
                    bd_luma: self.bdl(),
                    bd_chroma: self.bdc(),
                };
                let mut both = [std::mem::take(pred), std::mem::take(pred1)];
                let mvs = crate::dmvr::run(&unit, [p0, p1], &mut both);
                let [a, b] = both;
                *pred = a;
                *pred1 = b;
                for (a, b) in pred.iter_mut().zip(pred1.iter()) {
                    for (p, q) in a.iter_mut().zip(b.iter()) {
                        *p = ((i32::from(*p) + i32::from(*q) + 1) >> 1) as i16;
                    }
                }
                return Ok(Some(mvs));
            }
        }
        let mut bidx = 0;
        let run = |pic: &Pic, l: usize, out: &mut [Vec<i16>; 3]| {
            let qx = i64::from(x4 + i32::from(mv_t[l][0]));
            let qy = i64::from(y4 + i32::from(mv_t[l][1]));
            for (comp, p) in pic.planes.iter().enumerate() {
                let rp = RefPlane { data: &p.data, stride: p.stride, w: p.w, h: p.h };
                if comp == 0 {
                    dsp::mc_luma(&rp, qx, qy, mv[l], cuw, cuh, self.bdl(), self.admvp, &mut out[0]);
                } else {
                    dsp::mc_chroma(&rp, qx, qy, mv[l], cuw / 2, cuh / 2, self.bdc(), self.admvp, &mut out[comp]);
                }
            }
        };
        if refi[0] >= 0 {
            run(self.ref_pic(refi[0], 0)?, 0, pred);
            bidx += 1;
        }
        if refi[0] >= 0 && refi[1] >= 0 {
            let p0 = self.ref_pic(refi[0], 0)?.poc;
            let p1 = self.ref_pic(refi[1], 1)?.poc;
            if p0 == p1 && mv_t[0] == mv_t[1] {
                return Ok(None);
            }
        }
        if refi[1] >= 0 {
            let pic = self.ref_pic(refi[1], 1)?;
            if bidx == 0 {
                run(pic, 1, pred);
            } else {
                run(pic, 1, pred1);
            }
            bidx += 1;
        }
        if bidx == 2 {
            for (a, b) in pred.iter_mut().zip(pred1.iter()) {
                for (p, q) in a.iter_mut().zip(b.iter()) {
                    *p = ((i32::from(*p) + i32::from(*q) + 1) >> 1) as i16;
                }
            }
        }
        Ok(None)
    }

    /// `xevdm_htdf` for the luma block of the coding unit just reconstructed.
    fn htdf_luma(&mut self, x: usize, y: usize, cuw: usize, cuh: usize, scup: usize) {
        const TBL: [[u8; 16]; 5] = [
            [0, 0, 2, 6, 10, 14, 19, 23, 28, 32, 36, 41, 45, 49, 53, 57],
            [0, 0, 5, 12, 20, 29, 38, 47, 56, 65, 73, 82, 90, 98, 107, 115],
            [0, 0, 1, 4, 9, 16, 24, 32, 41, 50, 59, 68, 77, 86, 94, 103],
            [0, 0, 3, 9, 19, 32, 47, 64, 81, 99, 117, 135, 154, 179, 205, 230],
            [0, 0, 0, 2, 6, 11, 18, 27, 38, 51, 64, 96, 128, 160, 192, 224],
        ];
        const THR_LOG2: [i32; 5] = [6, 7, 7, 8, 8];
        let intra = self.core.pred_mode == MODE_INTRA;
        let mut qp = self.sh_qp;
        let (min_sz, max_sz) = (cuw.min(cuh), cuw.max(cuh));
        if qp <= 17 || cuw * cuh < 64 || max_sz >= 128 || (!intra && min_sz >= 32) {
            return;
        }
        if intra && cuw == cuh && min_sz >= 32 {
            qp -= 8;
        }
        let (w_scu, h_scu) = (self.seq.w_scu, self.seq.h_scu);
        let (x_scu, y_scu) = (x >> MIN_CU_LOG2, y >> MIN_CU_LOG2);
        let (n, nh) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let s = &*self.seq;
        let cod = |k: usize| s.map_scu.get(k).is_some_and(|m| m & COD != 0);
        let ifm = |k: usize| s.map_scu.get(k).is_some_and(|m| m & IF != 0);
        let av_le = x_scu > 0 && cod(scup - 1);
        let av_lo_le = av_le && y_scu + nh < h_scu && cod(scup + w_scu * nh - 1);
        let av_up = y_scu > 0 && s.same_tile(scup, scup - w_scu);
        let av_up_le = y_scu > 0 && x_scu > 0 && cod(scup - w_scu - 1);
        let av_up_ri = y_scu > 0 && x_scu + n < w_scu && cod(scup - w_scu + n);
        let av_ri = x_scu + n < w_scu && cod(scup + n);
        let av_lo_ri = av_ri && y_scu + nh < h_scu && cod(scup + w_scu * nh + n);
        let cip = self.cip && intra;
        let maxv = (1i32 << self.bdl()) - 1;
        let Some(pl) = self.cur.planes.get_mut(0) else { return };
        let stride = pl.stride;
        let at = |d: &Vec<u16>, px: isize, py: isize| -> i32 { i32::from(d.get((py * stride as isize + px) as usize).copied().unwrap_or(0)) };
        let (xi, yi) = (x as isize, y as isize);
        let (bw, bh) = (cuw, cuh);
        let (we, he) = (bw + 2, bh + 2);
        let mut t = vec![0i32; we * he];
        for i in 0..bh {
            for j in 0..bw {
                t[(i + 1) * we + j + 1] = at(&pl.data, xi + j as isize, yi + i as isize);
            }
        }
        let rec = |t: &Vec<i32>, i: usize, j: usize| t[(i + 1) * we + j + 1];
        for i in 1..he - 1 {
            let k = (i - 1) >> MIN_CU_LOG2;
            t[i * we] = if av_le && (!cip || ifm(scup - 1 + k * w_scu)) { at(&pl.data, xi - 1, yi + i as isize - 1) } else { rec(&t, i - 1, 0) };
            t[i * we + we - 1] =
                if av_ri && (!cip || ifm(scup + n + k * w_scu)) { at(&pl.data, xi + bw as isize, yi + i as isize - 1) } else { rec(&t, i - 1, bw - 1) };
        }
        for i in 1..we - 1 {
            let k = (i - 1) >> MIN_CU_LOG2;
            t[i] = if av_up && (!cip || ifm(scup - w_scu + k)) { at(&pl.data, xi + i as isize - 1, yi - 1) } else { rec(&t, 0, i - 1) };
        }
        for i in 1..we - 1 {
            t[(he - 1) * we + i] = rec(&t, bh - 1, i - 1);
        }
        t[0] = if av_up_le { at(&pl.data, xi - 1, yi - 1) } else { rec(&t, 0, 0) };
        t[we - 1] = if av_up_ri { at(&pl.data, xi + bw as isize, yi - 1) } else { rec(&t, 0, bw - 1) };
        t[we * (he - 1)] = if av_lo_le { at(&pl.data, xi - 1, yi + bh as isize) } else { rec(&t, bh - 1, 0) };
        t[we * he - 1] = if av_lo_ri { at(&pl.data, xi + bw as isize, yi + bh as isize) } else { rec(&t, bh - 1, bw - 1) };
        let idx = ((qp - 20 + 4) >> 3).clamp(0, 4) as usize;
        let tbl = &TBL[idx];
        let log2 = THR_LOG2[idx];
        let shift = log2 - 4;
        let round = (1i32 << shift) >> 1;
        let thr = (1i32 << log2) - (1 << shift);
        let read = |z: i32| -> i32 {
            let sg = z >> 31;
            let v = (z + sg) ^ sg;
            let i = (((v + round) & thr) >> shift) as usize;
            let w0 = if v < thr { i32::from(tbl[i.min(15)]) } else { v };
            (w0 + sg) ^ sg
        };
        let mut acc = vec![0i32; we * he];
        for r in 0..he - 1 {
            for c in 0..we - 1 {
                let p = r * we + c;
                let (x0, x1, x2, x3) = (t[p], t[p + 1], t[p + we], t[p + we + 1]);
                let (y0, y1, y2, y3) = (x0 + x2, x1 + x3, x0 - x2, x1 - x3);
                let (t0, t1, t2, t3) = (y0 + y1, y0 - y1, y2 + y3, y2 - y3);
                let (z0, z1, z2, z3) = (t0, read(t1), read(t2), read(t3));
                let (iy0, iy1, iy2, iy3) = (z0 + z2, z1 + z3, z0 - z2, z1 - z3);
                acc[p] += (iy0 + iy1) >> 2;
                acc[p + 1] += (iy0 - iy1) >> 2;
                acc[p + we] += (iy2 + iy3) >> 2;
                acc[p + we + 1] += (iy2 - iy3) >> 2;
                t[p] = ((acc[p] + 2) >> 2).clamp(0, maxv);
            }
        }
        for i in 0..bh {
            for j in 0..bw {
                if let Some(d) = pl.data.get_mut((yi as usize + i) * stride + xi as usize + j) {
                    *d = t[(i + 1) * we + j + 1] as u16;
                }
            }
        }
    }

    /// `xevdm_get_nbr` (left availability only): unavailable samples repeat the previous one.
    fn nbr_main(&self, x: usize, y: usize, cuw: usize, cuh: usize, scup: usize, comp: usize) -> Nbr {
        let s = &self.seq;
        let w_scu = s.w_scu as isize;
        let p = scup as isize;
        let (unit, ox, oy) = if comp == 0 { (4usize, x, y) } else { (2usize, x / 2, y / 2) };
        let n_up = (cuw >> MIN_CU_LOG2) + (cuh >> MIN_CU_LOG2);
        let n_left = n_up;
        let (x_scu, y_scu) = (x >> MIN_CU_LOG2, y >> MIN_CU_LOG2);
        let dflt = 1i32 << (self.bdl() - 1);
        let plane = self.cur.planes.get(comp);
        let at = |px: isize, py: isize| -> i32 {
            match plane {
                Some(pl) if px >= 0 && py >= 0 => i32::from(pl.data.get(py as usize * pl.stride + px as usize).copied().unwrap_or(0)),
                _ => 0,
            }
        };
        let ok = |m: u32| m & COD != 0 && (!self.cip || m & IF != 0);
        let mut up = vec![dflt; 1 + n_up * unit + 1];
        let mut left = vec![dflt; 1 + n_left * unit + 1];
        let (ox, oy) = (ox as isize, oy as isize);
        let ul = s.scu(p - w_scu - 1);
        let corner_ok = x_scu > 0 && y_scu > 0 && ul & COD != 0 && (!self.cip || ul & IF != 0);
        up[0] = if corner_ok { at(ox - 1, oy - 1) } else { dflt };
        for i in 0..n_up {
            let avail = y_scu > 0 && x_scu + i < s.w_scu && ok(s.scu(p - w_scu + i as isize));
            for j in 0..unit {
                let k = 1 + i * unit + j;
                up[k] = if avail { at(ox + (i * unit + j) as isize, oy - 1) } else { up[k - 1] };
            }
        }
        // An unavailable corner repeats the first sample above (the reference fills `up[-1]` last).
        if !corner_ok {
            up[0] = up[1];
        }
        left[0] = up[0];
        for i in 0..n_left {
            let avail = x_scu > 0 && y_scu + i < s.h_scu && ok(s.scu(p - 1 + i as isize * w_scu));
            for j in 0..unit {
                let k = 1 + i * unit + j;
                left[k] = if avail { at(ox - 1, oy + (i * unit + j) as isize) } else { left[k - 1] };
            }
        }
        let mut right = vec![dflt; 1 + n_left * unit + 1];
        let (cw, scuw) = (if comp == 0 { cuw } else { cuw / 2 }, cuw >> MIN_CU_LOG2);
        if let Some(v) = up.get(cw + 1) {
            right[0] = *v;
        }
        for i in 0..n_left {
            let avail = x_scu + scuw < s.w_scu && y_scu + i < s.h_scu && ok(s.scu(p + scuw as isize + i as isize * w_scu));
            for j in 0..unit {
                let k = 1 + i * unit + j;
                right[k] = if avail { at(ox + cw as isize, oy + (i * unit + j) as isize) } else { right[k - 1] };
            }
        }
        Nbr { left, up, right }
    }

    /// `xevdm_get_mpm`.
    fn mpm_main(&self, x_scu: usize, y_scu: usize, scup: usize, scuw: usize) -> ([u8; 2], [u8; 8], [u8; 33]) {
        let s = &self.seq;
        let w_scu = s.w_scu;
        let nbr = |n: usize| -> Option<u8> {
            (s.map_scu.get(n).is_some_and(|m| m & IF != 0) && s.cod_eco.get(n).is_some_and(|&c| c != 0)).then(|| s.map_ipm.get(n).copied().unwrap_or(0) as u8)
        };
        let l_opt = if x_scu > 0 { nbr(scup - 1) } else { None };
        let u_opt = if y_scu > 0 { nbr(scup - w_scu) } else { None };
        let r_opt = if x_scu + scuw < w_scu { nbr(scup + scuw) } else { None };
        let (valid_l, valid_u) = (l_opt.is_some(), u_opt.is_some());
        let (mut ipm_l, mut ipm_u) = (l_opt.unwrap_or(0), u_opt.unwrap_or(0));
        let mut valid_r = false;
        let ipm_r = r_opt.unwrap_or(0);
        if r_opt.is_some() {
            if valid_l && valid_u {
                if ipm_l == ipm_u {
                    ipm_u = ipm_r;
                } else {
                    valid_r = true;
                }
            } else if !valid_l {
                ipm_l = ipm_r;
            } else {
                ipm_u = ipm_r;
            }
            if valid_r && (ipm_l == ipm_r || ipm_u == ipm_r) {
                valid_r = false;
            }
        }
        let mut mpm = [ipm_l.min(ipm_u), ipm_l.max(ipm_u)];
        if mpm[0] == mpm[1] {
            mpm[0] = 0;
            mpm[1] = if mpm[1] == 0 { 2 } else { mpm[1] };
        }
        let mut ext = [0u8; 8];
        let fill = |ext: &mut [u8; 8], list: &[u8], mut cnt: usize| {
            for &c in list {
                for j in 0..cnt {
                    if c == ext[j] || c == mpm[0] || c == mpm[1] {
                        break;
                    }
                    if j == cnt - 1 {
                        if let Some(e) = ext.get_mut(cnt) {
                            *e = c;
                        }
                        cnt += 1;
                        break;
                    }
                }
                if cnt > 7 {
                    break;
                }
            }
        };
        let (m0, m1) = (mpm[0], mpm[1]);
        // The shared neighbour-derived candidates (`list[0..2]`, `IPD_CNT` = 33).
        let near = |m: u8| -> [u8; 2] {
            let a = if m == 3 || m == 4 { m + 1 } else { m - 2 };
            let b = if m >= 31 { m - 1 } else { m + 2 };
            [a, b]
        };
        const TAIL: [u8; 8] = [12, 24, 18, 1, 6, 30, 16, 20];
        if m0 < 3 && m1 < 3 {
            if m0 == 0 {
                ext[0] = if m1 == 2 { 1 } else { 2 };
            } else if m0 == 1 {
                ext[0] = 0;
            }
            ext[1..].copy_from_slice(&[12, 24, 18, 6, 30, 16, 20]);
            if valid_r && ipm_r >= 3 {
                const LIST: [u8; 10] = [12, 24, 18, 1, 6, 30, 16, 20, 8, 28];
                ext[1] = ipm_r;
                ext[2] = if ipm_r == 3 || ipm_r == 4 { ipm_r + 1 } else { ipm_r - 2 };
                ext[3] = if ipm_r >= 31 { ipm_r - 1 } else { ipm_r + 2 };
                fill(&mut ext, &LIST, 4);
            }
        } else if m0 < 3 {
            if m0 == 1 {
                ext[0] = 2;
                ext[1] = 0;
            } else {
                ext[0] = if m0 == 2 { 0 } else { 2 };
                ext[1] = 1;
            }
            if valid_r && ipm_r >= 3 {
                let [l0, l1] = near(ipm_r);
                let [l2, l3] = near(m1);
                let l4 = (ipm_r + m1 + 1) >> 1;
                let l5 = (l4 + ipm_r + 1) >> 1;
                let l6 = (l4 + m1 + 1) >> 1;
                let mut list = vec![l0, l1, l2, l3, l4, l5, l6];
                list.extend_from_slice(&TAIL[0..1]);
                list.extend_from_slice(&[24, 18, 1, 6, 30, 16, 20]);
                ext[2] = ipm_r;
                fill(&mut ext, &list, 3);
            } else if m1 > 30 {
                ext[2] = if m1 == 32 { 31 } else { 32 };
                ext[3..].copy_from_slice(&[30, 29, 28, 24, 18]);
            } else if m1 < 5 {
                ext[2] = if m1 == 3 { 4 } else { 3 };
                ext[3..].copy_from_slice(&[5, 6, 7, 12, 18]);
            } else {
                ext[2] = m1 + 2;
                ext[3] = m1 - 2;
                ext[4] = m1 + 1;
                ext[5] = m1 - 1;
                if (13..=23).contains(&m1) {
                    ext[6] = m1 - 5;
                    ext[7] = m1 + 5;
                } else if m1 > 23 {
                    ext[6] = m1 - 5;
                    ext[7] = m1 - 10;
                } else {
                    ext[6] = m1 + 5;
                    ext[7] = m1 + 10;
                }
            }
        } else {
            let a = if m0 == 3 || m0 == 4 { m0 + 1 } else { m0 - 2 };
            let b = if m0 == 31 { m0 - 1 } else { m0 + 2 };
            let c = if m1 == 4 { m1 + 1 } else { m1 - 2 };
            let d = if m1 == 32 || m1 == 31 { m1 - 1 } else { m1 + 2 };
            if valid_r && ipm_r >= 3 {
                let e = if ipm_r == 3 || ipm_r == 4 { ipm_r + 1 } else { ipm_r - 2 };
                let f = if ipm_r >= 31 { ipm_r - 1 } else { ipm_r + 2 };
                let g = if ipm_r < m1 { (m0 + ipm_r + 1) >> 1 } else { (m0 + m1 + 1) >> 1 };
                let h = if ipm_r < m0 { (m0 + m1 + 1) >> 1 } else { (m1 + ipm_r + 1) >> 1 };
                let mut list = vec![a, b, c, d, e, f, g, h];
                list.extend_from_slice(&TAIL);
                ext[0] = 2;
                ext[1] = 0;
                ext[2] = ipm_r;
                fill(&mut ext, &list, 3);
            } else {
                let l4 = (m0 + m1 + 1) >> 1;
                let l5 = (l4 + m0 + 1) >> 1;
                let l6 = (l4 + m1 + 1) >> 1;
                let mut list = vec![a, b, c, d, l4, l5, l6];
                list.extend_from_slice(&TAIL);
                if valid_r {
                    // `ipm_r < 3`: the right mode leads the list.
                    ext[0] = ipm_r;
                    ext[1] = if ipm_r == 2 { 0 } else { 2 };
                } else {
                    ext[0] = 2;
                    ext[1] = 0;
                }
                fill(&mut ext, &list, 2);
            }
        }
        let mut pims = [0u8; 33];
        let mut inc = [false; 33];
        let mut n = 0usize;
        let mut push = |m: u8, pims: &mut [u8; 33], inc: &mut [bool; 33]| {
            if let Some(f) = inc.get_mut(usize::from(m))
                && !*f
            {
                *f = true;
                if let Some(p) = pims.get_mut(n) {
                    *p = m;
                }
                n += 1;
            }
        };
        for m in mpm.into_iter().chain(ext) {
            push(m, &mut pims, &mut inc);
        }
        const DEF: [u8; 33] = [0, 2, 12, 1, 24, 11, 13, 10, 14, 9, 15, 23, 25, 22, 26, 21, 27, 18, 6, 3, 4, 5, 30, 31, 32, 17, 16, 20, 19, 7, 8, 29, 28];
        for m in DEF {
            push(m, &mut pims, &mut inc);
        }
        (mpm, ext, pims)
    }

    /// `xevd_get_nbr_b` for component `comp`.
    fn nbr(&self, x: usize, y: usize, cuw: usize, cuh: usize, scup: usize, comp: usize) -> Nbr {
        let s = &self.seq;
        let w_scu = s.w_scu as isize;
        let p = scup as isize;
        let (unit, ox, oy) = if comp == 0 { (4, x, y) } else { (2, x / 2, y / 2) };
        let (n_up, n_left) = (2 * (cuw >> MIN_CU_LOG2), 2 * (cuh >> MIN_CU_LOG2));
        let (x_scu, y_scu) = (x >> MIN_CU_LOG2, y >> MIN_CU_LOG2);
        // Intra neighbours use the luma bit depth for the default value.
        let dflt = 1i32 << (self.bdl() - 1);
        let plane = self.cur.planes.get(comp);
        let at = |px: isize, py: isize| -> i32 {
            match plane {
                Some(pl) if px >= 0 && py >= 0 => i32::from(pl.data.get(py as usize * pl.stride + px as usize).copied().unwrap_or(0)),
                _ => 0,
            }
        };
        let ok = |m: u32| m & COD != 0 && (!self.cip || m & IF != 0);
        let mut up = vec![dflt; 1 + n_up * unit + 1];
        let mut left = vec![dflt; 1 + n_left * unit + 1];
        let (ox, oy) = (ox as isize, oy as isize);
        // Up-left corner.
        let ul = s.scu(p - w_scu - 1);
        let corner = if x_scu > 0 && y_scu > 0 && ul & COD != 0 && (!self.cip || ul & IF != 0) { at(ox - 1, oy - 1) } else { dflt };
        up[0] = corner;
        left[0] = corner;
        for i in 0..n_up {
            let avail = y_scu > 0 && x_scu + i < s.w_scu && ok(s.scu(p - w_scu + i as isize));
            if avail {
                for j in 0..unit {
                    up[1 + i * unit + j] = at(ox + (i * unit + j) as isize, oy - 1);
                }
            }
        }
        for i in 0..n_left {
            let avail = x_scu > 0 && y_scu + i < s.h_scu && ok(s.scu(p - 1 + i as isize * w_scu));
            if avail {
                for j in 0..unit {
                    left[1 + i * unit + j] = at(ox - 1, oy + (i * unit + j) as isize);
                }
            }
        }
        Nbr { left, up, right: Vec::new() }
    }

    /// `xevdm_IBC_mc`: the prediction is a block of the picture being decoded, a whole-sample vector away.
    fn ibc_mc(&mut self, x: usize, y: usize, cuw: usize, cuh: usize, do_luma: bool, do_chroma: bool, pred: &mut [Vec<i16>; 3]) -> Result<(), Error> {
        let [mx, my] = self.core.mv[0].map(i32::from);
        for comp in 0..3 {
            if (comp == 0 && !do_luma) || (comp != 0 && !do_chroma) {
                continue;
            }
            let (bw, bh, px, py, dx, dy) = if comp == 0 { (cuw, cuh, x, y, mx, my) } else { (cuw >> 1, cuh >> 1, x >> 1, y >> 1, mx >> 1, my >> 1) };
            let (Some(pl), Some(dst)) = (self.cur.planes.get(comp), pred.get_mut(comp)) else { continue };
            let (sx, sy) = (px as i64 + i64::from(dx), py as i64 + i64::from(dy));
            if sx < 0 || sy < 0 || sx as usize + bw > pl.aw || sy as usize + bh > pl.ah {
                return Err(Error::Malformed("current-picture reference outside the picture"));
            }
            for r in 0..bh {
                let off = (sy as usize + r) * pl.stride + sx as usize;
                let src = pl.data.get(off..off + bw).ok_or(Error::Malformed("current-picture reference outside the picture"))?;
                let out = dst.get_mut(r * bw..(r + 1) * bw).ok_or(Error::Malformed("current-picture block size"))?;
                for (d, &v) in out.iter_mut().zip(src) {
                    *d = v as i16;
                }
            }
        }
        Ok(())
    }

    /// `xevd_set_dec_info`.
    fn set_dec_info(&mut self, scup: usize, cuw: usize, cuh: usize) {
        let c = &self.core;
        let (nw, nh) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let w_scu = self.seq.w_scu;
        let intra = c.pred_mode == MODE_INTRA;
        for j in 0..nh {
            for i in 0..nw {
                let k = scup + j * w_scu + i;
                if let Some(m) = self.seq.map_scu.get_mut(k) {
                    let mut v = *m;
                    if c.pred_mode == MODE_SKIP {
                        v |= SF;
                    } else {
                        v &= !SF;
                    }
                    if c.is_coef_sub0[0] && (c.ats_inter == 0 || in_ats_tu(c.ats_inter, cuw, cuh, i, j)) {
                        v |= CBFL;
                    } else {
                        v &= !CBFL;
                    }
                    v = (v & 0xFF80_7F80) | ((c.qp as u32 & 0x7F) << 16) | (u32::from(intra) << 15);
                    v = (v & !0x300) | (u32::from(c.affine & 3) << 8);
                    v = if c.pred_mode == MODE_IBC { v | IBC } else { v & !IBC };
                    *m = v;
                }
                if let (true, Some(a)) = (c.affine != 0, self.seq.map_aff.get_mut(k)) {
                    {
                        *a = cuw.trailing_zeros() | (cuh.trailing_zeros() << 8) | ((i as u32 & 0xFF) << 16) | ((j as u32 & 0xFF) << 24);
                    }
                }
                if let Some(r) = self.cur.map_refi.get_mut(k) {
                    *r = c.refi;
                }
                let refined = if c.dmvr { c.dmvr_mv.get(j * nw + i).copied() } else { None };
                if let Some(mv) = self.cur.map_mv.get_mut(k) {
                    *mv = refined.unwrap_or(c.mv);
                }
                if let Some(mv) = self.cur.map_umv.get_mut(k) {
                    *mv = c.mv;
                }
                if let Some(a) = self.seq.map_ats.get_mut(k) {
                    *a = c.ats_inter;
                }
                if let Some(ipm) = self.seq.map_ipm.get_mut(k) {
                    *ipm = c.ipm[0] as i8;
                }
            }
        }
        if self.core.affine != 0 {
            self.affine_set_mvf(scup, cuw, cuh);
        }
    }

    /// The deblocking pass over the picture, vertical edges first, then
    /// horizontal ones (`xevd_deblock`, one task).
    fn deblock(&mut self, cus: &[(usize, usize, usize, usize, u8)], hor: bool) {
        for m in &mut self.seq.map_scu {
            *m &= !COD;
        }
        // The coding units are in tile order, in decoding order inside each tile.
        for &(x, y, cuw, cuh, tt) in cus {
            if hor {
                self.deblock_cu_hor(x, y, cuw, cuh, tt);
            } else {
                self.deblock_cu_ver(x, y, cuw, cuh, tt);
            }
        }
    }

    /// An edge between the units `a` and `b` is filtered inside a tile, and across tiles when allowed.
    fn edge_ok(&self, a: usize, b: usize) -> bool {
        self.across || self.seq.same_tile(a, b)
    }

    /// The row of `DF_ST` for the edge between SCUs `a` and `b` (`get_tbl_qp_to_st`).
    fn edge_strength(&self, a: usize, b: usize) -> usize {
        let m0 = self.seq.map_scu.get(a).copied().unwrap_or(0);
        let m1 = self.seq.map_scu.get(b).copied().unwrap_or(0);
        if m0 & IF != 0 || m1 & IF != 0 {
            0
        } else if m0 & CBFL != 0 || m1 & CBFL != 0 {
            1
        } else if m0 & IBC != 0 || m1 & IBC != 0 {
            2
        } else {
            let r0 = self.cur.map_refi.get(a).copied().unwrap_or([-1, -1]);
            let r1 = self.cur.map_refi.get(b).copied().unwrap_or([-1, -1]);
            let v0 = self.cur.map_mv.get(a).copied().unwrap_or_default();
            let v1 = self.cur.map_mv.get(b).copied().unwrap_or_default();
            let mvs = |r: [i8; 2], v: [[i16; 2]; 2]| -> [[i32; 2]; 2] {
                let mut o = [[0i32; 2]; 2];
                for l in 0..2 {
                    if r[l] >= 0 {
                        o[l] = [i32::from(v[l][0]), i32::from(v[l][1])];
                    }
                }
                o
            };
            let (a0, a1) = (mvs(r0, v0), mvs(r1, v1));
            let far = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs() >= 4 || (p[1] - q[1]).abs() >= 4;
            if r0[0] == r1[0] && r0[1] == r1[1] {
                if far(a0[0], a1[0]) || far(a0[1], a1[1]) { 2 } else { 3 }
            } else if r0[0] == r1[1] && r0[1] == r1[0] {
                if far(a0[0], a1[1]) || far(a0[1], a1[0]) { 2 } else { 3 }
            } else {
                2
            }
        }
    }

    /// Chroma edge strengths. At high bit depths a negative chroma offset can make the mapped QP
    /// negative; xevd then reads before its table row, i.e. the end of the previous row of
    /// `xevd_tbl_df_st` (a row-major `[4][52]` array). That is reproduced here; before row 0 it
    /// reads unrelated memory, which is taken as 0 (no filtering).
    fn chroma_st(&self, tbl: usize, qp: i32) -> (i32, i32) {
        let bdc = self.bdc() as i32;
        let lo = -6 * (bdc - 8);
        let st = |off: i32, i: usize| -> i32 {
            let q = (qp + off).clamp(lo, 57);
            let m = (self.chroma_qp)(i, q);
            df_st(tbl, m) << (bdc - 8)
        };
        (st(self.qp_u_offset, 0), st(self.qp_v_offset, 1))
    }

    fn set_cod(&mut self, x: usize, y: usize, cuw: usize, cuh: usize) {
        let w_scu = self.seq.w_scu;
        let p = (y >> MIN_CU_LOG2) * w_scu + (x >> MIN_CU_LOG2);
        for j in 0..cuh >> MIN_CU_LOG2 {
            for i in 0..cuw >> MIN_CU_LOG2 {
                if let Some(m) = self.seq.map_scu.get_mut(p + j * w_scu + i) {
                    *m |= COD;
                }
            }
        }
    }

    /// `get_bs` of the advanced deblocking filter.
    fn addb_bs(&self, a: usize, b: usize, xa: usize, ya: usize, xb: usize, yb: usize) -> u8 {
        let m0 = self.seq.map_scu.get(a).copied().unwrap_or(0);
        let m1 = self.seq.map_scu.get(b).copied().unwrap_or(0);
        let ats = self.seq.map_ats.get(a).copied().unwrap_or(0) != 0 || self.seq.map_ats.get(b).copied().unwrap_or(0) != 0;
        if m0 & IF != 0 || m1 & IF != 0 {
            let l = self.seq.log2_ctu;
            let same = (xa >> l) == (xb >> l) && (ya >> l) == (yb >> l);
            return if same { 3 } else { 4 };
        }
        if m0 & IBC != 0 || m1 & IBC != 0 {
            return 3;
        }
        if m0 & CBFL != 0 || m1 & CBFL != 0 || ats {
            return 2;
        }
        let r0 = self.cur.map_refi.get(a).copied().unwrap_or([-1, -1]);
        let r1 = self.cur.map_refi.get(b).copied().unwrap_or([-1, -1]);
        let v0 = self.cur.map_umv.get(a).copied().unwrap_or_default();
        let v1 = self.cur.map_umv.get(b).copied().unwrap_or_default();
        let pic = |r: [i8; 2], l: usize| -> Option<usize> { usize::try_from(r[l]).ok().and_then(|i| self.refp.get(i)).and_then(|p| p[l].pic) };
        let (p0, p1) = ([pic(r0, 0), pic(r0, 1)], [pic(r1, 0), pic(r1, 1)]);
        let mv = |r: [i8; 2], v: [[i16; 2]; 2], l: usize| -> [i32; 2] { if r[l] >= 0 { [i32::from(v[l][0]), i32::from(v[l][1])] } else { [0, 0] } };
        let (a0, a1, b0, b1) = (mv(r0, v0, 0), mv(r0, v0, 1), mv(r1, v1, 0), mv(r1, v1, 1));
        let same = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs() < 4 && (p[1] - q[1]).abs() < 4;
        if (p0[0] == p1[0] && p0[1] == p1[1]) || (p0[0] == p1[1] && p0[1] == p1[0]) {
            if p0[0] == p0[1] {
                if same(a0, b0) && same(a1, b1) && same(a0, b1) && same(a1, b0) { 0 } else { 1 }
            } else if p0[0] == p1[0] && p0[1] == p1[1] {
                if same(a0, b0) && same(a1, b1) { 0 } else { 1 }
            } else if same(a0, b1) && same(a1, b0) {
                0
            } else {
                1
            }
        } else {
            1
        }
    }

    /// The luma and chroma lines across one 4-sample edge segment (`deblock_scu_addb_*`).
    /// `vertical` edges filter horizontally; `(ex, ey)` is the first luma sample right of / below the edge.
    fn addb_segment(&mut self, vertical: bool, ex: usize, ey: usize, a: usize, bs: u8, tt: u8) {
        const ALPHA: [u16; 52] = [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 5, 6, 7, 8, 9, 10, 12, 13, 15, 17, 20, 22, 25, 28, 32, 36, 40, 45, 50, 56, 63, 71, 80, 90,
            101, 113, 127, 144, 162, 182, 203, 226, 255, 255,
        ];
        const BETA: [u8; 52] = [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15,
            15, 16, 16, 17, 17, 18, 18,
        ];
        const CLIP: [[u8; 5]; 52] = [
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 1, 1],
            [0, 0, 0, 1, 1],
            [0, 0, 0, 1, 1],
            [0, 0, 0, 1, 1],
            [0, 0, 1, 1, 1],
            [0, 0, 1, 1, 1],
            [0, 1, 1, 1, 1],
            [0, 1, 1, 1, 1],
            [0, 1, 1, 1, 1],
            [0, 1, 1, 1, 1],
            [0, 1, 1, 2, 2],
            [0, 1, 1, 2, 2],
            [0, 1, 1, 2, 2],
            [0, 1, 1, 2, 2],
            [0, 1, 2, 3, 3],
            [0, 1, 2, 3, 3],
            [0, 2, 2, 3, 3],
            [0, 2, 2, 4, 4],
            [0, 2, 3, 4, 4],
            [0, 2, 3, 4, 4],
            [0, 3, 3, 5, 5],
            [0, 3, 4, 6, 6],
            [0, 3, 4, 6, 6],
            [0, 4, 5, 7, 7],
            [0, 4, 5, 8, 8],
            [0, 4, 6, 9, 9],
            [0, 5, 7, 10, 10],
            [0, 6, 8, 11, 11],
            [0, 6, 8, 13, 13],
            [0, 7, 10, 14, 14],
            [0, 8, 11, 16, 16],
            [0, 9, 12, 18, 18],
            [0, 10, 13, 20, 20],
            [0, 11, 15, 23, 23],
            [0, 13, 17, 25, 25],
        ];
        let qp = {
            let q0 = (self.seq.map_scu.get(a).copied().unwrap_or(0) >> 16) & 0x7F;
            let other = if vertical { a - 1 } else { a - self.seq.w_scu };
            let q1 = (self.seq.map_scu.get(other).copied().unwrap_or(0) >> 16) & 0x7F;
            ((q0 + q1 + 1) >> 1) as i32
        };
        let (bdl, bdc) = (self.bdl() as i32, self.bdc() as i32);
        let idx = |q: i32, off: i32| (q + off).clamp(0, 51) as usize;
        let ia = idx(qp, self.deblock_alpha);
        let ib = idx(qp, self.deblock_beta);
        let alpha = ALPHA[ia] << (bdl - 8);
        let beta = BETA[ib] << (bdl - 8);
        let c1 = CLIP[ia][usize::from(bs)] << (bdl - 9).max(0);
        let mut comps: Vec<(usize, usize, usize, u16, u8, u8, i32, usize)> = Vec::new();
        // (plane, x, y, alpha, beta, c, bit depth, lines) — luma first.
        if tt != TREE_C {
            comps.push((0, ex, ey, alpha, beta, c1, bdl, 4));
        }
        if self.seq.chroma && tt != TREE_L {
            let (cx, cy) = (ex / 2, ey / 2);
            for (comp, off) in [(1usize, self.qp_u_offset), (2usize, self.qp_v_offset)] {
                let qc = (qp + off).clamp(-6 * (bdc - 8), 57);
                let m = (self.chroma_qp)(comp - 1, qc);
                let (ia, ib) = (idx(m, self.deblock_alpha), idx(m, self.deblock_beta));
                let c = CLIP[ia][usize::from(bs)];
                let c0 = (c + 1) << (bdc - 9).max(0);
                comps.push((comp, cx, cy, ALPHA[ia] << (bdl - 8), BETA[ib] << (bdl - 8), c0, bdc, 2));
            }
        }
        for (comp, px, py, alpha, beta, c, bd, lines) in comps {
            let Some(pl) = self.cur.planes.get_mut(comp) else { continue };
            let stride = pl.stride;
            for l in 0..lines {
                let (step, base) = if vertical { (1isize, (py + l) * stride + px) } else { (stride as isize, py * stride + px + l) };
                addb_line(&mut pl.data, base as isize, step, bs, alpha, beta, c, bd, comp == 0);
            }
        }
    }

    /// `deblock_addb_cu_hor`.
    fn addb_cu_hor(&mut self, x: usize, y: usize, cuw: usize, cuh: usize, tt: u8) {
        let w_scu = self.seq.w_scu;
        let t = (y >> MIN_CU_LOG2) * w_scu + (x >> MIN_CU_LOG2);
        if y.is_multiple_of(8) && y > 0 && self.edge_ok(t, t - w_scu) {
            for i in 0..cuw >> MIN_CU_LOG2 {
                let bs = self.addb_bs(t + i, t + i - w_scu, x + 4 * i, y, x + 4 * i, y - 1);
                self.addb_segment(false, x + 4 * i, y, t + i, bs, tt);
            }
        }
        self.set_cod(x, y, cuw, cuh);
    }

    /// `deblock_addb_cu_ver`.
    fn addb_cu_ver(&mut self, x: usize, y: usize, cuw: usize, cuh: usize, tt: u8) {
        let w_scu = self.seq.w_scu;
        let (n, nh) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let t = (y >> MIN_CU_LOG2) * w_scu + (x >> MIN_CU_LOG2);
        let cod = |s: &Self, k: usize| s.seq.map_scu.get(k).is_some_and(|m| m & COD != 0);
        let mut edges = Vec::new();
        if x.is_multiple_of(8) && x > 0 && cod(self, t - 1) && self.edge_ok(t, t - 1) {
            edges.push((x, 0usize));
        }
        if (x + cuw).is_multiple_of(8) && x + cuw < self.seq.w && cod(self, t + n) && self.edge_ok(t, t + n) {
            edges.push((x + cuw, n));
        }
        for (ex, off) in edges {
            for i in 0..nh {
                let cur = t + off + i * w_scu;
                let bs = self.addb_bs(cur, cur - 1, ex, y + 4 * i, ex - 1, y + 4 * i);
                self.addb_segment(true, ex, y + 4 * i, cur, bs, tt);
            }
        }
        self.set_cod(x, y, cuw, cuh);
    }

    /// `xevd_deblock_cu_hor`.
    fn deblock_cu_hor(&mut self, x: usize, y: usize, cuw: usize, cuh: usize, tt: u8) {
        if self.addb {
            return self.addb_cu_hor(x, y, cuw, cuh, tt);
        }
        let w_scu = self.seq.w_scu;
        let t = (y >> MIN_CU_LOG2) * w_scu + (x >> MIN_CU_LOG2);
        if y > 0 && self.edge_ok(t, t - w_scu) {
            for i in 0..cuw >> MIN_CU_LOG2 {
                let tbl = self.edge_strength(t + i, t + i - w_scu);
                let qp = ((self.seq.map_scu.get(t + i).copied().unwrap_or(0) >> 16) & 0x7F) as i32;
                let st = df_st(tbl, qp) << (self.bdl() - 8);
                let (st_u, st_v) = if self.seq.chroma && tt != TREE_L { self.chroma_st(tbl, qp) } else { (0, 0) };
                let (bdl, bdc) = (self.bdl(), self.bdc());
                if st != 0
                    && tt != TREE_C
                    && let Some(pl) = self.cur.planes.get_mut(0)
                {
                    let s = pl.stride;
                    let x0 = x + 4 * i;
                    dsp::deblock_luma(&mut pl.data, |k, j| (y as isize + k).try_into().ok().map(|r: usize| r * s + x0 + j), st, bdl);
                }
                if st_u != 0 || st_v != 0 {
                    for (comp, stc) in [(1, st_u), (2, st_v)] {
                        if stc == 0 {
                            continue;
                        }
                        if let Some(pl) = self.cur.planes.get_mut(comp) {
                            let s = pl.stride;
                            let (cx, cy) = (x / 2 + 2 * i, y / 2);
                            dsp::deblock_chroma(&mut pl.data, |k, j| (cy as isize + k).try_into().ok().map(|r: usize| r * s + cx + j), 2, stc, bdc);
                        }
                    }
                }
            }
        }
        self.set_cod(x, y, cuw, cuh);
    }

    /// `xevd_deblock_cu_ver`.
    fn deblock_cu_ver(&mut self, x: usize, y: usize, cuw: usize, cuh: usize, tt: u8) {
        if self.addb {
            return self.addb_cu_ver(x, y, cuw, cuh, tt);
        }
        let w_scu = self.seq.w_scu;
        let (n, nh) = (cuw >> MIN_CU_LOG2, cuh >> MIN_CU_LOG2);
        let t = (y >> MIN_CU_LOG2) * w_scu + (x >> MIN_CU_LOG2);
        let cod = |s: &Self, k: usize| s.seq.map_scu.get(k).is_some_and(|m| m & COD != 0);
        let mut edges = Vec::new();
        if x > 0 && cod(self, t - 1) && self.edge_ok(t, t - 1) {
            edges.push((x, 0usize));
        }
        if x + cuw < self.seq.w && cod(self, t + n) && self.edge_ok(t, t + n) {
            edges.push((x + cuw, n));
        }
        for (ex, off) in edges {
            for i in 0..nh {
                let cur = t + off + i * w_scu;
                let tbl = self.edge_strength(cur, cur - 1);
                let qp = ((self.seq.map_scu.get(cur).copied().unwrap_or(0) >> 16) & 0x7F) as i32;
                let st = df_st(tbl, qp) << (self.bdl() - 8);
                let (st_u, st_v) = if self.seq.chroma && tt != TREE_L { self.chroma_st(tbl, qp) } else { (0, 0) };
                let (bdl, bdc) = (self.bdl(), self.bdc());
                if st != 0
                    && tt != TREE_C
                    && let Some(pl) = self.cur.planes.get_mut(0)
                {
                    let s = pl.stride;
                    let y0 = y + 4 * i;
                    dsp::deblock_luma(&mut pl.data, |k, j| (ex as isize + k).try_into().ok().map(|c: usize| (y0 + j) * s + c), st, bdl);
                }
                for (comp, stc) in [(1, st_u), (2, st_v)] {
                    if stc == 0 {
                        continue;
                    }
                    if let Some(pl) = self.cur.planes.get_mut(comp) {
                        let s = pl.stride;
                        let (cx, cy) = (ex / 2, y / 2 + 2 * i);
                        dsp::deblock_chroma(&mut pl.data, |k, j| (cx as isize + k).try_into().ok().map(|c: usize| (cy + j) * s + c), 2, stc, bdc);
                    }
                }
            }
        }
        self.set_cod(x, y, cuw, cuh);
    }
}

/// `xevd_tbl_df_st[row][i]` read as xevd reads it: `i` may be negative (see `chroma_st`).
fn df_st(row: usize, i: i32) -> i32 {
    let flat = (row as i64) * 52 + i64::from(i);
    usize::try_from(flat).ok().and_then(|f| DF_ST.get(f / 52).and_then(|r| r.get(f % 52))).map_or(0, |&v| i32::from(v))
}

/// `deblock_scu_line_luma` / `deblock_scu_line_chroma` for the line through `base` (the first sample
/// after the edge); `step` is the distance of samples across the edge.
#[allow(clippy::too_many_arguments)]
fn addb_line(data: &mut [u16], base: isize, step: isize, bs: u8, alpha: u16, beta: u8, c: u8, bd: i32, luma: bool) {
    let n = if luma { 4 } else { 2 };
    let at = |d: &[u16], k: isize| -> i32 { usize::try_from(base + k * step).ok().and_then(|i| d.get(i)).map_or(0, |&v| i32::from(v)) };
    let mut p = [0i32; 4];
    let mut q = [0i32; 4];
    for i in 0..n {
        q[i] = at(data, i as isize);
        p[i] = at(data, -(i as isize) - 1);
    }
    let (alpha, beta, c) = (i32::from(alpha), i32::from(beta), i32::from(c));
    if bs == 0 || !((p[0] - q[0]).abs() < alpha && (p[1] - p[0]).abs() < beta && (q[1] - q[0]).abs() < beta) {
        return;
    }
    let maxv = (1i32 << bd) - 1;
    let (mut po, mut qo) = (p, q);
    let strong_c = |x: &[i32; 4], y: &[i32; 4]| (2 * x[1] + x[0] + y[1] + 2) >> 2;
    if luma {
        let ap = (p[0] - p[2]).abs() < beta;
        let aq = (q[0] - q[2]).abs() < beta;
        if bs == 4 {
            let strong = |x: &[i32; 4], y: &[i32; 4], o: &mut [i32; 4]| {
                o[0] = (x[2] + 2 * (x[1] + x[0] + y[0]) + y[1] + 4) >> 3;
                o[1] = (x[2] + x[1] + x[0] + y[0] + 2) >> 2;
                o[2] = (2 * x[3] + 3 * x[2] + x[1] + x[0] + y[0] + 4) >> 3;
            };
            let near = (p[0] - q[0]).abs() < ((alpha >> 2) + 2);
            if ap && near {
                strong(&p, &q, &mut po);
            } else {
                po[0] = strong_c(&p, &q);
            }
            if aq && near {
                strong(&q, &p, &mut qo);
            } else {
                qo[0] = strong_c(&q, &p);
            }
        } else {
            let c0 = c + ((i32::from(ap) + i32::from(aq)) << (bd - 9).max(0));
            let d0 = ((4 * (q[0] - p[0]) + p[1] - q[1] + 4) >> 3).clamp(-c0, c0);
            po[0] = (p[0] + d0).clamp(0, maxv);
            qo[0] = (q[0] - d0).clamp(0, maxv);
            let d1 = |x: &[i32; 4], y: &[i32; 4]| ((3 * (x[2] + x[0] + y[0]) - 8 * x[1] - y[1]) >> 4).clamp(-c, c);
            if ap {
                po[1] = p[1] + d1(&p, &q);
            }
            if aq {
                qo[1] = q[1] + d1(&q, &p);
            }
        }
    } else if bs == 4 {
        po[0] = strong_c(&p, &q);
        qo[0] = strong_c(&q, &p);
    } else {
        let d0 = ((4 * (q[0] - p[0]) + p[1] - q[1] + 4) >> 3).clamp(-c, c);
        po[0] = (p[0] + d0).clamp(0, maxv);
        qo[0] = (q[0] - d0).clamp(0, maxv);
    }
    for i in 0..n {
        for (k, v) in [(i as isize, qo[i]), (-(i as isize) - 1, po[i])] {
            if let Some(d) = usize::try_from(base + k * step).ok().and_then(|ix| data.get_mut(ix)) {
                *d = v.clamp(0, maxv) as u16;
            }
        }
    }
}
