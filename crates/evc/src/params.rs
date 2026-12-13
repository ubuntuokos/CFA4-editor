// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//! NAL unit header, sequence/picture parameter sets and slice header of the
//! EVC Baseline profile (`xevd_eco.c`).

use crate::Error;
use crate::bits::Bits;

pub(crate) const NUT_IDR: i32 = 1;
pub(crate) const NUT_SPS: i32 = 24;
pub(crate) const NUT_PPS: i32 = 25;
pub(crate) const NUT_APS: i32 = 26;
pub(crate) const NUT_SEI: i32 = 28;

pub(crate) const SLICE_B: u32 = 0;
pub(crate) const SLICE_P: u32 = 1;
pub(crate) const SLICE_I: u32 = 2;

/// MaxLumaPs of level 6.2 (Table A.1).
const MAX_LUMA_PS: u64 = 35_651_584;

/// Tile counts above the limits of the reference decoder are hostile.
const MAX_TILES: u64 = 22 * 20;

#[derive(Clone, Copy, Debug)]
pub(crate) struct NalHeader {
    /// `nal_unit_type_plus1 - 1`; -1 is possible and decoded as a slice, as the
    /// reference decoder does.
    pub(crate) nal_type: i32,
    pub(crate) temporal_id: u8,
}

pub(crate) fn nal_header(bs: &mut Bits<'_>) -> Result<NalHeader, Error> {
    if bs.bit() != 0 {
        return Err(Error::Malformed("forbidden_zero_bit is set"));
    }
    let plus1 = bs.bits(6) as i32;
    let tid = bs.bits(3) as u8;
    if bs.bits(5) != 0 {
        return Err(Error::Malformed("nuh_reserved_zero_5bits is not zero"));
    }
    if bs.bit() != 0 {
        return Err(Error::Malformed("nuh_extension_flag is set"));
    }
    if bs.overrun {
        return Err(Error::Truncated);
    }
    Ok(NalHeader { nal_type: plus1 - 1, temporal_id: tid })
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ChromaQpTable {
    pub(crate) present: bool,
    pub(crate) same_for_chroma: bool,
    pub(crate) global_offset: bool,
    pub(crate) num_points_minus1: [u32; 2],
    pub(crate) delta_in_minus1: [Vec<i32>; 2],
    pub(crate) delta_out: [Vec<i32>; 2],
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Sps {
    pub(crate) profile_idc: u32,
    pub(crate) level_idc: u32,
    pub(crate) chroma_format_idc: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bit_depth_luma: u32,
    pub(crate) bit_depth_chroma: u32,
    pub(crate) log2_sub_gop_length: u32,
    pub(crate) log2_ref_pic_gap_length: u32,
    pub(crate) max_num_ref_pics: u32,
    /// Crop offsets in chroma units (left, right, top, bottom).
    pub(crate) crop: Option<[u32; 4]>,
    pub(crate) chroma_qp: ChromaQpTable,
    pub(crate) sar: Option<(u32, u32)>,
    pub(crate) timing: Option<(u32, u32)>,
    pub(crate) num_reorder_pics: Option<u32>,
    /// Main-profile tool switches (all off in the Baseline profiles).
    pub(crate) tools: Tools,
    /// Main-profile syntax (`profile_idc` 1 or 3).
    pub(crate) main: bool,
    /// `log2_ctu_size_minus5 + 5` (6 without `sps_btt_flag`).
    pub(crate) log2_ctu: u32,
    /// `log2_min_cb_size_minus2 + 2` (2 without `sps_btt_flag`).
    pub(crate) log2_min_cb: u32,
    pub(crate) log2_diff_ctu_max_14_cb: u32,
    pub(crate) log2_diff_ctu_max_tt_cb: u32,
    pub(crate) log2_diff_min_cb_min_tt_cb_minus2: u32,
    pub(crate) log2_diff_ctu_max_suco_cb: u32,
    pub(crate) log2_diff_max_suco_min_suco_cb: u32,
    pub(crate) ibc_log_max_size: u32,
    pub(crate) log2_max_poc_lsb: u32,
    pub(crate) max_dec_pic_buffering_minus1: u32,
    pub(crate) long_term_ref_pics: bool,
    pub(crate) rpl1_same_as_rpl0: bool,
    pub(crate) rpls: [Vec<Rpl>; 2],
}

/// The tool flags of the Main profile SPS.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tools {
    pub(crate) btt: bool,
    pub(crate) suco: bool,
    pub(crate) admvp: bool,
    pub(crate) affine: bool,
    pub(crate) amvr: bool,
    pub(crate) dmvr: bool,
    pub(crate) mmvd: bool,
    pub(crate) hmvp: bool,
    pub(crate) eipd: bool,
    pub(crate) ibc: bool,
    pub(crate) cm_init: bool,
    pub(crate) adcc: bool,
    pub(crate) iqt: bool,
    pub(crate) ats: bool,
    pub(crate) addb: bool,
    pub(crate) alf: bool,
    pub(crate) htdf: bool,
    pub(crate) rpl: bool,
    pub(crate) pocs: bool,
    pub(crate) dquant: bool,
    pub(crate) dra: bool,
}

/// A reference picture list (`XEVD_RPL`): POC distances to the current picture.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rpl {
    pub(crate) ref_pic_num: usize,
    pub(crate) ref_pics: [i32; MAX_RPL],
    pub(crate) active_num: usize,
}

/// `XEVD_MAX_NUM_REF_PICS`.
pub(crate) const MAX_RPL: usize = 21;
/// `MAX_NUM_RPLS`.
const MAX_NUM_RPLS: u32 = 32;

/// `xevdm_eco_rlp`.
fn rpl_syntax(bs: &mut Bits<'_>) -> Result<Rpl, Error> {
    let mut r = Rpl::default();
    let n = bs.ue();
    if n as usize > MAX_RPL {
        return Err(Error::Malformed("reference picture list too long"));
    }
    r.ref_pic_num = n as usize;
    let mut sign = 0u32;
    if n > 0 {
        let d = bs.ue() as i32;
        r.ref_pics[0] = d;
        if d != 0 {
            sign = bs.bit();
            r.ref_pics[0] = d.wrapping_mul(1 - 2 * sign as i32);
        }
    }
    for i in 1..r.ref_pic_num {
        let d = bs.ue() as i32;
        if d != 0 {
            sign = bs.bit();
        }
        r.ref_pics[i] = r.ref_pics[i - 1].wrapping_add(d.wrapping_mul(1 - 2 * sign as i32));
    }
    Ok(r)
}

/// The Main-profile part of the SPS between the bit depths and the cropping
/// window (`xevdm_eco_sps`).
fn sps_main_tools(bs: &mut Bits<'_>, s: &mut Sps) -> Result<(), Error> {
    let t = &mut s.tools;
    s.log2_ctu = 6;
    s.log2_min_cb = 2;
    t.btt = bs.flag();
    if t.btt {
        s.log2_ctu = bs.ue().saturating_add(5);
        s.log2_min_cb = bs.ue().saturating_add(2);
        s.log2_diff_ctu_max_14_cb = bs.ue();
        s.log2_diff_ctu_max_tt_cb = bs.ue();
        s.log2_diff_min_cb_min_tt_cb_minus2 = bs.ue();
    }
    t.suco = bs.flag();
    if t.suco {
        s.log2_diff_ctu_max_suco_cb = bs.ue();
        s.log2_diff_max_suco_min_suco_cb = bs.ue();
    }
    t.admvp = bs.flag();
    if t.admvp {
        t.affine = bs.flag();
        t.amvr = bs.flag();
        t.dmvr = bs.flag();
        t.mmvd = bs.flag();
        t.hmvp = bs.flag();
    }
    t.eipd = bs.flag();
    if t.eipd {
        t.ibc = bs.flag();
        if t.ibc {
            s.ibc_log_max_size = bs.ue().saturating_add(2);
        }
    }
    t.cm_init = bs.flag();
    if t.cm_init {
        t.adcc = bs.flag();
    }
    t.iqt = bs.flag();
    if t.iqt {
        t.ats = bs.flag();
    }
    t.addb = bs.flag();
    t.alf = bs.flag();
    t.htdf = bs.flag();
    t.rpl = bs.flag();
    t.pocs = bs.flag();
    t.dquant = bs.flag();
    t.dra = bs.flag();
    if t.pocs {
        s.log2_max_poc_lsb = bs.ue().saturating_add(4);
        if s.log2_max_poc_lsb > 20 {
            return Err(Error::Malformed("log2_max_pic_order_cnt_lsb out of range"));
        }
    }
    if !t.rpl || !t.pocs {
        s.log2_sub_gop_length = bs.ue();
        if s.log2_sub_gop_length == 0 {
            s.log2_ref_pic_gap_length = bs.ue();
        }
    }
    if !t.rpl {
        s.max_num_ref_pics = bs.ue();
    } else {
        s.max_dec_pic_buffering_minus1 = bs.ue();
        s.long_term_ref_pics = bs.flag();
        s.rpl1_same_as_rpl0 = bs.flag();
        let n0 = bs.ue();
        if n0 > MAX_NUM_RPLS {
            return Err(Error::Malformed("too many reference picture lists"));
        }
        for _ in 0..n0 {
            let r = rpl_syntax(bs)?;
            s.rpls[0].push(r);
        }
        if !s.rpl1_same_as_rpl0 {
            let n1 = bs.ue();
            if n1 > MAX_NUM_RPLS {
                return Err(Error::Malformed("too many reference picture lists"));
            }
            for _ in 0..n1 {
                let r = rpl_syntax(bs)?;
                s.rpls[1].push(r);
            }
        } else {
            // xevd asserts "hasn't been implemented yet" here.
            return Err(Error::Unsupported("rpl1_same_as_rpl0_flag"));
        }
    }
    Ok(())
}

fn hrd(bs: &mut Bits<'_>) -> Result<(), Error> {
    let cpb_cnt_minus1 = bs.ue();
    if cpb_cnt_minus1 > 31 {
        return Err(Error::Malformed("cpb_cnt_minus1 out of range"));
    }
    bs.bits(8);
    for _ in 0..=cpb_cnt_minus1 {
        bs.ue();
        bs.ue();
        bs.bit();
    }
    bs.bits(20);
    Ok(())
}

/// Table E-1 sample aspect ratios (`aspect_ratio_idc` 1..16).
const SAR: [(u32, u32); 17] = [
    (0, 0),
    (1, 1),
    (12, 11),
    (10, 11),
    (16, 11),
    (40, 33),
    (24, 11),
    (20, 11),
    (32, 11),
    (80, 33),
    (18, 11),
    (15, 11),
    (64, 33),
    (160, 99),
    (4, 3),
    (3, 2),
    (2, 1),
];

fn vui(bs: &mut Bits<'_>, sps: &mut Sps) -> Result<(), Error> {
    if bs.flag() {
        let idc = bs.bits(8);
        if idc == 255 {
            let w = bs.bits(16);
            let h = bs.bits(16);
            sps.sar = Some((w, h));
        } else {
            sps.sar = SAR.get(idc as usize).copied().filter(|&(w, h)| w > 0 && h > 0);
        }
    }
    if bs.flag() {
        bs.bit();
    }
    if bs.flag() {
        bs.bits(4);
        if bs.flag() {
            bs.bits(24);
        }
    }
    if bs.flag() {
        bs.ue();
        bs.ue();
    }
    bs.bit();
    bs.bit();
    if bs.flag() {
        let units = bs.bits(32);
        let scale = bs.bits(32);
        bs.bit();
        sps.timing = Some((units, scale));
    }
    let nal_hrd = bs.flag();
    if nal_hrd {
        hrd(bs)?;
    }
    let vcl_hrd = bs.flag();
    if vcl_hrd {
        hrd(bs)?;
    }
    if nal_hrd || vcl_hrd {
        bs.bit();
    }
    bs.bit();
    if bs.flag() {
        bs.bit();
        for _ in 0..4 {
            bs.ue();
        }
        sps.num_reorder_pics = Some(bs.ue());
        bs.ue();
    }
    Ok(())
}

pub(crate) fn sps(bs: &mut Bits<'_>) -> Result<Sps, Error> {
    let mut s = Sps::default();
    bs.ue();
    s.profile_idc = bs.bits(8);
    if s.profile_idc > 3 {
        return Err(Error::Unsupported("unknown profile_idc"));
    }
    s.main = s.profile_idc & 1 == 1;
    s.level_idc = bs.bits(8);
    bs.bits(32);
    bs.bits(32);
    s.chroma_format_idc = bs.ue();
    s.width = bs.ue();
    s.height = bs.ue();
    s.bit_depth_luma = bs.ue().saturating_add(8);
    s.bit_depth_chroma = bs.ue().saturating_add(8);
    if s.main {
        sps_main_tools(bs, &mut s)?;
    } else {
        // sps_btt_flag, sps_suco_flag and the Main-profile tool flags. The
        // reference Baseline decoder reads and ignores them; so does this one.
        s.log2_ctu = 6;
        s.log2_min_cb = 2;
        let mut tools = [false; 13];
        for t in &mut tools {
            *t = bs.flag();
        }
        let tool_rpl = tools[9];
        let tool_pocs = tools[10];
        if !tool_rpl || !tool_pocs {
            s.log2_sub_gop_length = bs.ue();
            if s.log2_sub_gop_length == 0 {
                s.log2_ref_pic_gap_length = bs.ue();
            }
        }
        if !tool_rpl {
            s.max_num_ref_pics = bs.ue();
        }
    }
    if bs.flag() {
        s.crop = Some([bs.ue(), bs.ue(), bs.ue(), bs.ue()]);
    }
    if s.chroma_format_idc != 0 {
        let t = &mut s.chroma_qp;
        t.present = bs.flag();
        if t.present {
            t.same_for_chroma = bs.flag();
            t.global_offset = bs.flag();
            for i in 0..if t.same_for_chroma { 1 } else { 2 } {
                let n = bs.ue();
                if n > 57 {
                    return Err(Error::Malformed("too many chroma QP table points"));
                }
                t.num_points_minus1[i] = n;
                for _ in 0..=n {
                    t.delta_in_minus1[i].push(bs.bits(6) as i32);
                    t.delta_out[i].push(bs.se());
                }
            }
        }
    }
    if bs.flag() {
        vui(bs, &mut s)?;
    }
    if bs.overrun {
        return Err(Error::Truncated);
    }
    if s.chroma_format_idc > 1 {
        return Err(Error::Unsupported("only 4:0:0 and 4:2:0 are supported"));
    }
    if !(8..=12).contains(&s.bit_depth_luma) || !(8..=12).contains(&s.bit_depth_chroma) {
        return Err(Error::Unsupported("bit depth outside 8..12"));
    }
    if s.width == 0 || s.height == 0 || s.width > 16384 || s.height > 16384 {
        return Err(Error::Malformed("picture size out of range"));
    }
    // MaxLumaPs of the highest level (6.2) caps the picture allocations.
    if u64::from(s.width) * u64::from(s.height) > MAX_LUMA_PS {
        return Err(Error::Unsupported("picture larger than level 6.2 allows"));
    }
    if s.log2_sub_gop_length > 8 || s.log2_ref_pic_gap_length > 16 || s.max_num_ref_pics > 21 {
        return Err(Error::Malformed("reference structure out of range"));
    }
    if let Some(c) = s.crop {
        // Like xevd, luma offsets are twice the coded ones, also in 4:0:0,
        // and apply to the size aligned to 4.
        let horiz = (u64::from(c[0]) + u64::from(c[1])) * 2;
        let vert = (u64::from(c[2]) + u64::from(c[3])) * 2;
        if horiz >= u64::from(s.width.div_ceil(4) * 4) || vert >= u64::from(s.height.div_ceil(4) * 4) {
            return Err(Error::Malformed("cropping removes the whole picture"));
        }
    }
    Ok(s)
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Pps {
    pub(crate) num_ref_idx_default_active_minus1: [u32; 2],
    pub(crate) rpl1_idx_present_flag: bool,
    pub(crate) single_tile_in_pic_flag: bool,
    pub(crate) num_tile_columns_minus1: u32,
    pub(crate) num_tile_rows_minus1: u32,
    pub(crate) uniform_tile_spacing_flag: bool,
    pub(crate) tile_column_width_minus1: Vec<u32>,
    pub(crate) tile_row_height_minus1: Vec<u32>,
    pub(crate) loop_filter_across_tiles_enabled_flag: bool,
    pub(crate) tile_offset_lens_minus1: u32,
    pub(crate) tile_id_len_minus1: u32,
    pub(crate) explicit_tile_id_flag: bool,
    pub(crate) pic_dra_enabled_flag: bool,
    pub(crate) pic_dra_aps_id: u32,
    pub(crate) arbitrary_slice_present_flag: bool,
    pub(crate) constrained_intra_pred_flag: bool,
    pub(crate) cu_qp_delta_enabled_flag: bool,
    pub(crate) cu_qp_delta_area: u32,
}

/// `xevd_eco_pps` (Baseline) and `xevdm_eco_pps` (`main`).
pub(crate) fn pps(bs: &mut Bits<'_>, main: bool) -> Result<Pps, Error> {
    let mut p = Pps::default();
    let id = bs.ue();
    if id >= 64 {
        return Err(Error::Malformed("pps_pic_parameter_set_id out of range"));
    }
    bs.ue();
    p.num_ref_idx_default_active_minus1 = [bs.ue(), bs.ue()];
    bs.ue();
    p.rpl1_idx_present_flag = bs.flag();
    p.single_tile_in_pic_flag = bs.flag();
    if main && !p.single_tile_in_pic_flag {
        p.num_tile_columns_minus1 = bs.ue();
        p.num_tile_rows_minus1 = bs.ue();
        if u64::from(p.num_tile_columns_minus1) >= MAX_TILES_COL || u64::from(p.num_tile_rows_minus1) >= MAX_TILES_ROW {
            return Err(Error::Malformed("too many tiles"));
        }
        p.uniform_tile_spacing_flag = bs.flag();
        if !p.uniform_tile_spacing_flag {
            for _ in 0..p.num_tile_columns_minus1 {
                p.tile_column_width_minus1.push(bs.ue());
            }
            for _ in 0..p.num_tile_rows_minus1 {
                p.tile_row_height_minus1.push(bs.ue());
            }
        }
        p.loop_filter_across_tiles_enabled_flag = bs.flag();
        p.tile_offset_lens_minus1 = bs.ue();
        if p.tile_offset_lens_minus1 > 31 {
            return Err(Error::Malformed("tile_offset_len_minus1 out of range"));
        }
    }
    p.tile_id_len_minus1 = bs.ue();
    p.explicit_tile_id_flag = bs.flag();
    if main && p.explicit_tile_id_flag {
        return Err(Error::Unsupported("explicit tile ids"));
    }
    p.pic_dra_enabled_flag = bs.flag();
    if main && p.pic_dra_enabled_flag {
        p.pic_dra_aps_id = bs.bits(5);
    }
    p.arbitrary_slice_present_flag = bs.flag();
    p.constrained_intra_pred_flag = bs.flag();
    p.cu_qp_delta_enabled_flag = bs.flag();
    if p.cu_qp_delta_enabled_flag {
        p.cu_qp_delta_area = bs.ue().saturating_add(6);
    }
    if bs.overrun {
        return Err(Error::Truncated);
    }
    if p.tile_id_len_minus1 > 31 {
        return Err(Error::Malformed("tile_id_len_minus1 out of range"));
    }
    Ok(p)
}

const MAX_TILES_COL: u64 = 20;
const MAX_TILES_ROW: u64 = 22;

/// Slice header. Like the reference decoder's context, one instance lives for
/// the whole stream, so flags that a slice does not code keep their value.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sh {
    pub(crate) single_tile_in_slice_flag: bool,
    pub(crate) first_tile_id: u32,
    pub(crate) last_tile_id: u32,
    pub(crate) arbitrary_slice_flag: bool,
    pub(crate) num_remaining_tiles_in_slice_minus1: u32,
    pub(crate) slice_type: u32,
    pub(crate) deblocking_filter_on: bool,
    pub(crate) qp: i32,
    pub(crate) qp_u_offset: i32,
    pub(crate) qp_v_offset: i32,
    pub(crate) qp_u: i32,
    pub(crate) qp_v: i32,
    // Main profile.
    pub(crate) delta_tile_id_minus1: Vec<u32>,
    pub(crate) no_output_of_prior_pics_flag: bool,
    pub(crate) mmvd_group_enable_flag: bool,
    pub(crate) alf_on: bool,
    pub(crate) aps_id_y: usize,
    pub(crate) aps_id_ch: usize,
    pub(crate) alf_chroma_idc: u32,
    pub(crate) is_ctb_alf_on: bool,
    pub(crate) poc_lsb: u32,
    pub(crate) ref_pic_list_sps_flag: [bool; 2],
    pub(crate) rpl_l0_idx: usize,
    pub(crate) rpl_l1_idx: usize,
    pub(crate) rpl: [Rpl; 2],
    pub(crate) num_ref_idx_active_override_flag: bool,
    pub(crate) temporal_mvp_assigned_flag: bool,
    pub(crate) collocated_from_list_idx: u32,
    pub(crate) collocated_mvp_source_list_idx: u32,
    pub(crate) collocated_from_ref_idx: u32,
    pub(crate) deblock_alpha_offset: i32,
    pub(crate) deblock_beta_offset: i32,
    pub(crate) entry_point_offset_minus1: Vec<u32>,
    pub(crate) num_tiles_in_slice: usize,
}

pub(crate) fn slice_header(bs: &mut Bits<'_>, sps: &Sps, pps: &Pps, sh: &mut Sh, nut: i32) -> Result<(), Error> {
    if bs.ue() >= 64 {
        return Err(Error::Malformed("slice_pic_parameter_set_id out of range"));
    }
    let id_len = pps.tile_id_len_minus1 + 1;
    if !pps.single_tile_in_pic_flag {
        sh.single_tile_in_slice_flag = bs.flag();
        sh.first_tile_id = bs.bits(id_len);
    } else {
        sh.single_tile_in_slice_flag = true;
    }
    if !sh.single_tile_in_slice_flag {
        if pps.arbitrary_slice_present_flag {
            sh.arbitrary_slice_flag = bs.flag();
        }
        if !sh.arbitrary_slice_flag {
            sh.last_tile_id = bs.bits(id_len);
        } else {
            sh.num_remaining_tiles_in_slice_minus1 = bs.ue();
            let n = u64::from(sh.num_remaining_tiles_in_slice_minus1) + 2;
            if n > MAX_TILES {
                return Err(Error::Malformed("too many tiles in the slice"));
            }
            for _ in 0..n - 1 {
                bs.ue();
            }
        }
    }
    sh.slice_type = bs.ue();
    if sh.slice_type > SLICE_I {
        return Err(Error::Malformed("unknown slice type"));
    }
    // The PPS of the Baseline profile has one tile column and one tile row.
    let num_tiles_in_slice: u64 = if !sh.arbitrary_slice_flag {
        let first = i64::from(sh.first_tile_id);
        let last = i64::from(sh.last_tile_id);
        let mut delta = last - first;
        if last < first {
            delta += 1;
        }
        (delta + 1).max(1) as u64
    } else {
        u64::from(sh.num_remaining_tiles_in_slice_minus1) + 2
    };
    if num_tiles_in_slice > MAX_TILES {
        return Err(Error::Malformed("too many tiles in the slice"));
    }
    if nut == NUT_IDR {
        bs.bit();
    }
    if sh.slice_type != SLICE_I && bs.flag() {
        bs.ue();
        if sh.slice_type == SLICE_B {
            bs.ue();
        }
    }
    let _ = pps.num_ref_idx_default_active_minus1;
    sh.deblocking_filter_on = bs.flag();
    sh.qp = bs.bits(6) as i32;
    if sh.qp > 51 {
        return Err(Error::Malformed("slice_qp out of range"));
    }
    sh.qp_u_offset = bs.se();
    sh.qp_v_offset = bs.se();
    let lo = -6 * (sps.bit_depth_luma as i32 - 8);
    sh.qp_u = sh.qp.saturating_add(sh.qp_u_offset).clamp(lo, 57);
    sh.qp_v = sh.qp.saturating_add(sh.qp_v_offset).clamp(lo, 57);
    if !sh.single_tile_in_slice_flag {
        // entry_point_offset_minus1 with tile_offset_lens_minus1 == 0.
        for _ in 1..num_tiles_in_slice {
            bs.bit();
        }
    }
    while !bs.is_byte_aligned() {
        if bs.bit() != 0 {
            return Err(Error::Malformed("slice header alignment bits are not zero"));
        }
    }
    if bs.overrun {
        return Err(Error::Truncated);
    }
    Ok(())
}

/// `xevdm_eco_sh`: the slice header of the Main profile.
pub(crate) fn slice_header_main(bs: &mut Bits<'_>, sps: &Sps, pps: &Pps, sh: &mut Sh, nut: i32) -> Result<(), Error> {
    if bs.ue() >= 64 {
        return Err(Error::Malformed("slice_pic_parameter_set_id out of range"));
    }
    let id_len = pps.tile_id_len_minus1 + 1;
    if !pps.single_tile_in_pic_flag {
        sh.single_tile_in_slice_flag = bs.flag();
        sh.first_tile_id = bs.bits(id_len);
    } else {
        sh.single_tile_in_slice_flag = true;
    }
    sh.delta_tile_id_minus1.clear();
    sh.arbitrary_slice_flag = false;
    if !sh.single_tile_in_slice_flag {
        if pps.arbitrary_slice_present_flag {
            sh.arbitrary_slice_flag = bs.flag();
        }
        if !sh.arbitrary_slice_flag {
            sh.last_tile_id = bs.bits(id_len);
        } else {
            sh.num_remaining_tiles_in_slice_minus1 = bs.ue();
            let n = u64::from(sh.num_remaining_tiles_in_slice_minus1) + 2;
            if n > MAX_TILES {
                return Err(Error::Malformed("too many tiles in the slice"));
            }
            for _ in 0..n - 1 {
                sh.delta_tile_id_minus1.push(bs.ue());
            }
        }
    }
    sh.slice_type = bs.ue();
    if sh.slice_type > SLICE_I {
        return Err(Error::Malformed("unknown slice type"));
    }
    let w_tile = i64::from(pps.num_tile_columns_minus1) + 1;
    let tile_cnt = (i64::from(pps.num_tile_rows_minus1) + 1) * w_tile;
    let num_tiles_in_slice = if !sh.arbitrary_slice_flag {
        let first = i64::from(sh.first_tile_id);
        let last = i64::from(sh.last_tile_id);
        let (fc, lc) = (first % w_tile, last % w_tile);
        let mut delta = last - first;
        if last < first {
            delta += if fc > lc { tile_cnt + w_tile } else { tile_cnt };
        } else if fc > lc {
            delta += w_tile;
        }
        let w_slice = delta % w_tile + 1;
        let h_slice = delta / w_tile + 1;
        (w_slice * h_slice).max(1) as u64
    } else {
        u64::from(sh.num_remaining_tiles_in_slice_minus1) + 2
    };
    if num_tiles_in_slice > MAX_TILES {
        return Err(Error::Malformed("too many tiles in the slice"));
    }
    sh.num_tiles_in_slice = num_tiles_in_slice as usize;
    if nut == NUT_IDR {
        sh.no_output_of_prior_pics_flag = bs.flag();
    }
    sh.mmvd_group_enable_flag = sps.tools.mmvd && sh.slice_type != SLICE_I && bs.flag();
    sh.alf_on = false;
    if sps.tools.alf {
        sh.alf_on = bs.flag();
        sh.alf_chroma_idc = 0;
        sh.is_ctb_alf_on = false;
        if sh.alf_on {
            sh.aps_id_y = bs.bits(5) as usize;
            sh.is_ctb_alf_on = bs.flag();
            sh.alf_chroma_idc = bs.bits(2);
            if sh.alf_chroma_idc != 0 {
                match sps.chroma_format_idc {
                    1 | 2 => sh.aps_id_ch = bs.bits(5) as usize,
                    3 => return Err(Error::Unsupported("adaptive loop filter in 4:4:4")),
                    _ => {}
                }
            }
        }
    }
    if nut != NUT_IDR {
        if sps.tools.pocs {
            sh.poc_lsb = bs.bits(sps.log2_max_poc_lsb);
        }
        if sps.tools.rpl {
            let n0 = sps.rpls[0].len();
            let n1 = sps.rpls[1].len();
            sh.ref_pic_list_sps_flag[0] = n0 > 0 && bs.flag();
            if sh.ref_pic_list_sps_flag[0] {
                if n0 > 1 {
                    sh.rpl_l0_idx = bs.ue() as usize;
                    let r = sps.rpls[0].get(sh.rpl_l0_idx).ok_or(Error::Malformed("rpl_l0_idx out of range"))?;
                    sh.rpl[0] = r.clone();
                }
            } else {
                sh.rpl[0] = rpl_syntax(bs)?;
            }
            sh.ref_pic_list_sps_flag[1] = if pps.rpl1_idx_present_flag { n1 > 0 && bs.flag() } else { sh.ref_pic_list_sps_flag[0] };
            if sh.ref_pic_list_sps_flag[1] {
                if pps.rpl1_idx_present_flag {
                    if n1 > 1 {
                        sh.rpl_l1_idx = bs.ue() as usize;
                    }
                } else {
                    sh.rpl_l1_idx = sh.rpl_l0_idx;
                }
                let r = sps.rpls[1].get(sh.rpl_l1_idx).ok_or(Error::Malformed("rpl_l1_idx out of range"))?;
                sh.rpl[1] = r.clone();
            } else {
                sh.rpl[1] = rpl_syntax(bs)?;
            }
        }
    }
    if sh.slice_type != SLICE_I {
        sh.num_ref_idx_active_override_flag = bs.flag();
        if sh.num_ref_idx_active_override_flag {
            sh.rpl[0].active_num = bs.ue().saturating_add(1) as usize;
            if sh.slice_type == SLICE_B {
                sh.rpl[1].active_num = bs.ue().saturating_add(1) as usize;
            }
        } else {
            sh.rpl[0].active_num = pps.num_ref_idx_default_active_minus1[0] as usize + 1;
            sh.rpl[1].active_num = pps.num_ref_idx_default_active_minus1[1] as usize + 1;
        }
        if sps.tools.admvp {
            sh.temporal_mvp_assigned_flag = bs.flag();
            if sh.temporal_mvp_assigned_flag {
                if sh.slice_type == SLICE_B {
                    sh.collocated_from_list_idx = bs.bit();
                    sh.collocated_mvp_source_list_idx = bs.bit();
                }
                sh.collocated_from_ref_idx = bs.bit();
            }
        }
    }
    sh.deblocking_filter_on = bs.flag();
    if sh.deblocking_filter_on && sps.tools.addb {
        sh.deblock_alpha_offset = bs.se();
        sh.deblock_beta_offset = bs.se();
    }
    sh.qp = bs.bits(6) as i32;
    if sh.qp > 51 {
        return Err(Error::Malformed("slice_qp out of range"));
    }
    sh.qp_u_offset = bs.se();
    sh.qp_v_offset = bs.se();
    let lo = -6 * (sps.bit_depth_luma as i32 - 8);
    sh.qp_u = sh.qp.saturating_add(sh.qp_u_offset).clamp(lo, 57);
    sh.qp_v = sh.qp.saturating_add(sh.qp_v_offset).clamp(lo, 57);
    sh.entry_point_offset_minus1.clear();
    if !sh.single_tile_in_slice_flag {
        for _ in 1..num_tiles_in_slice {
            sh.entry_point_offset_minus1.push(bs.bits(pps.tile_offset_lens_minus1 + 1));
        }
    }
    while !bs.is_byte_aligned() {
        if bs.bit() != 0 {
            return Err(Error::Malformed("slice header alignment bits are not zero"));
        }
    }
    if bs.overrun {
        return Err(Error::Truncated);
    }
    Ok(())
}
