//! `intra_frame_mode_info()` (spec §5.20.5.3) and the pieces it calls that the other modules do
//! not cover: `intra_segment_id` / `read_segment_id` (§5.20.5.7–5.20.5.8), `read_cdef`
//! (§5.20.10.1), `read_ccso` (§5.20.10.2) and `read_gdf` (§5.20.10.3), with the §8.3.2 CDF
//! selection of `use_intrabc`, `seg_id_ext_flag` and `segment_id`.
//!
//! The leaf reads (`skip_flag`, the quantizer delta, `cdef_idx`, `ccso_blk`, `use_gdf`, the intra
//! Y and UV modes, the CFL alphas, DIP and the luma palette) are in their own modules; this
//! module only fixes their order and their conditions. Neighbour-derived contexts and the
//! frame-level grids belong to the block decoder: they are inputs, and what the spec stores into
//! a grid is returned in [`IntraFrameModeInfo`] for the caller to write.
//!
//! Intra block copy (`use_intrabc == 1`) is parsed too: `read_intrabc_info` (§5.20.5.4) with
//! `find_mv_stack` ([`crate::mv_stack`]) and `assign_mv` ([`crate::mv_read`]). The decoded
//! neighbours and the bank of recent block vectors are inputs ([`IbcInputs`]); the block vector
//! and the data to store are returned in [`IntrabcBlock`]. Whether the vector is valid
//! (`is_mv_valid`, a bitstream conformance requirement on the encoder) is not checked, and the
//! prediction itself is not part of this module.

use crate::block_flags::{CflAlphas, CflInputs, DeltaQParams, read_ccso_blk, read_cdef_idx, read_cfl_alphas, read_delta_qindex, read_skip, read_use_gdf};
use crate::block_tables::{BLOCK_4X4, BLOCK_8X8, BLOCK_64X64, BLOCK_SIZES, NUM_4X4_WIDE};
use crate::cdf_default::{
    DEFAULT_INTRABC_CDF, DEFAULT_INTRABC_MODE_CDF, DEFAULT_INTRABC_PRECISION_CDF, DEFAULT_MORPH_PRED_CDF, DEFAULT_SEG_ID_EXT_FLAG_CDF, DEFAULT_SEGMENT_ID_CDF,
    DEFAULT_SEGMENT_ID_EXT_CDF,
};
use crate::cdf_set::CdfSet;
use crate::intra_mode::{
    DC_PRED, FSC_MAX, UV_CFL_PRED, UvModeInputs, UvModeRead, YModeInfo, YModeInputs, YModeRead, neg_deinterleave, read_intra_uv_mode, read_intra_y_mode,
};
use crate::mv_read::{MV_INTRABC_CONTEXT, MV_PRECISION_ONE_PEL, MV_PRECISION_QUARTER_PEL, lower_mv_precision, mv_clamp_to_integer, read_mv_shell};
use crate::mv_stack::{IbcStack, IbcStackParams, MvGrid, RefMvBank, find_ibc_mv_stack};
use crate::palette_dip::{DipInfo, DipInputs, Palette, PaletteInputs, read_dip_mode_info, read_palette_mode_info};
use crate::partition::{block_height, block_width};
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

/// Number of segments (`MAX_SEGMENTS`, with the extended segment ids).
pub const MAX_SEGMENTS: usize = 16;
/// `MI_SIZE_LOG2`.
const MI_SIZE_LOG2: u32 = 2;
/// Largest block that can use intra block copy or a palette, in samples.
const MAX_BC_PALETTE_SIZE: u32 = 64;

/// Segmentation parameters of the frame.
#[derive(Debug, Clone, Copy)]
pub struct SegmentParams {
    pub segmentation_enabled: bool,
    pub seg_id_pre_skip: bool,
    pub enable_ext_seg: bool,
    pub last_active_seg_id: u8,
    pub has_lossless_segment: bool,
    /// `LosslessArray[ segment_id ]`.
    pub lossless: [bool; MAX_SEGMENTS],
}

/// `SegmentIds` of the up-left, up and left neighbours (`None` when unavailable).
#[derive(Debug, Clone, Copy, Default)]
pub struct SegmentNeighbours {
    pub up_left: Option<u8>,
    pub up: Option<u8>,
    pub left: Option<u8>,
}

fn seg_ctx(ul: i32, u: i32, l: i32) -> usize {
    if ul < 0 {
        0
    } else if ul == u && ul == l {
        2
    } else if ul == u || ul == l || u == l {
        1
    } else {
        0
    }
}

/// `read_segment_id` (§5.20.5.8).
pub fn read_segment_id(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &SegmentParams, nb: &SegmentNeighbours, skip_flag: bool) -> Result<u8> {
    let prev_ul = if nb.up.is_some() && nb.left.is_some() { nb.up_left.map_or(-1, i32::from) } else { -1 };
    let prev_u = nb.up.map_or(-1, i32::from);
    let prev_l = nb.left.map_or(-1, i32::from);
    let pred = if prev_u == -1 {
        if prev_l == -1 { 0 } else { prev_l }
    } else if prev_l == -1 || prev_ul == prev_u {
        prev_u
    } else {
        prev_l
    };
    if skip_flag && !p.has_lossless_segment {
        return u8::try_from(pred).map_err(|_| Error::Invalid("segment id"));
    }
    let ctx = seg_ctx(prev_ul, prev_u, prev_l);
    let ext = p.enable_ext_seg && sym.read_symbol(cdfs.cdf_mut(&DEFAULT_SEG_ID_EXT_FLAG_CDF, &[ctx])?)? != 0;
    let table = if ext { &DEFAULT_SEGMENT_ID_EXT_CDF } else { &DEFAULT_SEGMENT_ID_CDF };
    let mut id = sym.read_symbol(cdfs.cdf_mut(table, &[ctx])?)? as i32;
    if ext {
        id += 8;
    }
    let id = neg_deinterleave(id, pred, i32::from(p.last_active_seg_id) + 1).ok_or(Error::Invalid("segment id"))?;
    match usize::try_from(id) {
        Ok(v) if v < MAX_SEGMENTS => Ok(v as u8),
        _ => Err(Error::Invalid("segment id")),
    }
}

/// `intra_segment_id` (§5.20.5.7): `colocated` is `SegmentIds[ MiRow ][ MiCol ]` for the chroma
/// tree. Returns `(segment_id, Lossless)`.
pub fn read_intra_segment_id(
    sym: &mut SymbolDecoder<'_>,
    cdfs: &mut CdfSet,
    p: &SegmentParams,
    nb: &SegmentNeighbours,
    chroma_tree: bool,
    colocated: u8,
    skip_flag: bool,
) -> Result<(u8, bool)> {
    let id = if chroma_tree {
        colocated
    } else if p.segmentation_enabled {
        read_segment_id(sym, cdfs, p, nb, skip_flag)?
    } else {
        0
    };
    let lossless = *p.lossless.get(usize::from(id)).ok_or(Error::Invalid("segment id"))?;
    Ok((id, lossless))
}

/// Frame-level `read_cdef` parameters.
#[derive(Debug, Clone, Copy)]
pub struct CdefParams {
    pub cdef_frame_enable: bool,
    pub cdef_on_skip_txfm_frame_enable: bool,
    pub cdef_strengths: u32,
}

/// `read_cdef` (§5.20.10.1). `unset` is `cdef_idx[ r ][ c ] == -1` for the 64x64 unit of the
/// block and `ctx` its [`crate::block_flags::cdef_index0_ctx`]. Returns the new `cdef_idx` of the
/// unit; the caller also writes it to the other 64x64 units the block covers.
pub fn read_cdef(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &CdefParams, skip_flag: bool, unset: bool, ctx: usize) -> Result<Option<u8>> {
    if (skip_flag && !p.cdef_on_skip_txfm_frame_enable) || !p.cdef_frame_enable || !unset {
        return Ok(None);
    }
    Ok(Some(read_cdef_idx(sym, cdfs, p.cdef_strengths, ctx)?))
}

/// Frame-level `read_ccso` parameters.
#[derive(Debug, Clone, Copy)]
pub struct CcsoParams {
    pub enable_ccso: bool,
    pub ccso_luma_size_log2: u32,
    pub num_planes: usize,
    pub ccso_planes: [bool; 3],
    pub sb_reuse_ccso: [bool; 3],
}

/// `read_ccso` (§5.20.10.2). `left_blk[ plane ]` is `CcsoBlks` of the block to the left when it
/// lies inside the tile. Returns the `ccso_blk` of each plane that was read; the caller writes
/// `CcsoBlks[ plane ][ MiRow >> shift ][ MiCol >> shift ]`.
pub fn read_ccso(
    sym: &mut SymbolDecoder<'_>,
    cdfs: &mut CdfSet,
    p: &CcsoParams,
    mi_row: u32,
    mi_col: u32,
    left_blk: [Option<u8>; 3],
) -> Result<[Option<u8>; 3]> {
    let mut out = [None; 3];
    if !p.enable_ccso {
        return Ok(out);
    }
    let shift = p.ccso_luma_size_log2.checked_sub(MI_SIZE_LOG2).filter(|&s| s < 8).ok_or(Error::Invalid("ccso luma size"))?;
    let mask = (1u32 << shift) - 1;
    if mi_row & mask != 0 || mi_col & mask != 0 {
        return Ok(out);
    }
    for plane in 0..p.num_planes.min(3) {
        if p.ccso_planes[plane] && !p.sb_reuse_ccso[plane] {
            out[plane] = Some(read_ccso_blk(sym, cdfs, plane, left_blk[plane])?);
        }
    }
    Ok(out)
}

/// Frame-level `read_gdf` parameters.
#[derive(Debug, Clone, Copy)]
pub struct GdfParams {
    pub gdf_frame_enable: bool,
    pub gdf_per_block: bool,
    pub gdf_blk_size: u32,
}

/// `read_gdf` (§5.20.10.3). Returns `use_gdf` when it was read; the caller writes
/// `GdfBlks[ sbRow / sbPerGdf ][ sbCol / sbPerGdf ]`.
pub fn read_gdf(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &GdfParams, sb_size: u8, mi_row: u32, mi_col: u32) -> Result<Option<bool>> {
    if !p.gdf_frame_enable || !p.gdf_per_block {
        return Ok(None);
    }
    let sb4 = u32::from(*NUM_4X4_WIDE.get(usize::from(sb_size)).ok_or(Error::Invalid("superblock size"))?);
    if sb4 == 0 || !mi_row.is_multiple_of(sb4) || !mi_col.is_multiple_of(sb4) {
        return Ok(None);
    }
    let sb_per_gdf = p.gdf_blk_size / block_width(sb_size);
    if sb_per_gdf == 0 {
        return Err(Error::Invalid("gdf block size"));
    }
    if !(mi_col / sb4).is_multiple_of(sb_per_gdf) || !(mi_row / sb4).is_multiple_of(sb_per_gdf) {
        return Ok(None);
    }
    Ok(Some(read_use_gdf(sym, cdfs)?))
}

/// Frame-level inputs of `intra_frame_mode_info`.
#[derive(Debug, Clone, Copy)]
pub struct IntraFrameParams {
    pub seg: SegmentParams,
    pub allow_intrabc: bool,
    pub allow_screen_content_tools: bool,
    pub sb_size: u8,
    pub bit_depth: u32,
    pub delta_q: DeltaQParams,
    pub gdf: GdfParams,
    pub cdef: CdefParams,
    pub ccso: CcsoParams,
    pub enable_cfl_intra: bool,
    pub enable_mhccp: bool,
    pub cfl_allowed_in_sdp: bool,
    pub enable_mrls: bool,
    pub enable_dip: bool,
    pub enable_idtx_intra: bool,
    pub ibc: IntrabcFrameParams,
}

/// Frame-level inputs of the intra block copy syntax.
#[derive(Debug, Clone, Copy)]
pub struct IntrabcFrameParams {
    pub force_integer_mv: bool,
    pub enable_bawp: bool,
    pub stack: IbcStackParams,
}

/// The decoded neighbours and the block vector bank for an intra block copy block.
#[derive(Debug, Clone, Copy)]
pub struct IbcInputs<'a> {
    pub grid: &'a dyn MvGrid,
    pub bank: &'a RefMvBank,
    /// The sum of `Skips` over the neighbours in `NPosBuf` (`skip_flag` context).
    pub skip_ctx: usize,
    /// The sum of `MorphPreds` over the neighbours in `NPos` (`morph_pred` context).
    pub morph_ctx: usize,
}

/// What the block decoder knows about the block and its neighbours.
#[derive(Debug, Clone, Copy)]
pub struct IntraBlockInputs<'a> {
    pub mi_row: u32,
    pub mi_col: u32,
    pub mi_size: u8,
    /// `TreeType == CHROMA_PART`.
    pub chroma_tree: bool,
    pub has_chroma: bool,
    /// `get_plane_residual_size( ChromaMiSize, 1 )`.
    pub chroma_plane_size: u8,
    pub seg_neighbours: SegmentNeighbours,
    /// `SegmentIds[ MiRow ][ MiCol ]` (used by the chroma tree).
    pub colocated_segment_id: u8,
    /// `use_intrabc` context: neighbours with `RefFrame[ 0 ] == INTRA_FRAME && IsInter`.
    pub intrabc_ctx: usize,
    pub cdef_unset: bool,
    pub cdef_ctx: usize,
    pub ccso_left_blk: [Option<u8>; 3],
    /// `ReadDeltas`.
    pub read_deltas: bool,
    /// `CurrentQIndex` before this block.
    pub current_q_index: i32,
    /// `YModes`, `AngleDeltaYs` and `PaletteSizes` at the block (used by the chroma tree).
    pub grid_luma: LumaFromGrid,
    /// `get_joint_mode( 0 )`, `get_joint_mode( 1 )`.
    pub joint_modes: [u8; 2],
    pub fsc_ctx: usize,
    pub mrl_ctx: usize,
    pub mrl_sec_ctx: usize,
    pub is_cfl_ctx: usize,
    pub neighbour_use_dip: usize,
    /// `PaletteColors` of the above and left neighbours that `get_palette_cache` uses.
    pub palette_above: &'a [u16],
    pub palette_left: &'a [u16],
    pub ibc: IbcInputs<'a>,
}

/// The luma mode info the chroma tree takes from the block grids.
#[derive(Debug, Clone, Copy)]
pub struct LumaFromGrid {
    pub y_mode: u8,
    pub angle_delta_y: i32,
    pub palette_size_y: usize,
}

/// The result of `intra_frame_mode_info`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntraFrameModeInfo {
    pub segment_id: u8,
    pub lossless: bool,
    /// `skip_flag`: only read for intra block copy, 0 otherwise.
    pub skip_flag: bool,
    pub use_gdf: Option<bool>,
    /// A new `cdef_idx` for the block's 64x64 unit.
    pub cdef_idx: Option<u8>,
    pub ccso_blk: [Option<u8>; 3],
    pub current_q_index: i32,
    /// For the chroma tree only `mode` is the luma mode taken from the grid; the other fields
    /// are 0 and must not be stored as luma data.
    pub y: YModeRead,
    pub uv: Option<UvModeRead>,
    pub cfl: Option<CflAlphas>,
    pub palette: Palette,
    pub dip: DipInfo,
    /// Set for a block that uses intra block copy (`is_inter == 1`); `y`, `palette` and `dip`
    /// then hold the values `read_intrabc_info` sets (`DC_PRED`, no palette, no DIP).
    pub ibc: Option<IntrabcBlock>,
}

/// The result of `read_intrabc_info` (§5.20.5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntrabcBlock {
    /// `BlockMvs[ 0 ]` as `[ row, column ]` in 1/8 sample units.
    pub mv: [i32; 2],
    /// `PredMvs[ 0 ]` (`RefStackMv[ RefMvIdx ][ 0 ]`, lowered to `MvPrecision` for `NEWMV`).
    pub pred_mv: [i32; 2],
    /// `intrabc_mode`: 1 means no motion vector difference.
    pub intrabc_mode: bool,
    pub ref_mv_idx: u32,
    /// `MvPrecision` of the block.
    pub mv_precision: u32,
    pub morph_pred: bool,
    /// The candidate stack the vector was predicted from.
    pub stack: IbcStack,
}

/// `read_intrabc_info()` (§5.20.5.4) together with `assign_mv( 0 )` (§5.20.7.13).
fn read_intrabc_info(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, f: &IntraFrameParams, b: &IntraBlockInputs<'_>) -> Result<IntrabcBlock> {
    let stack = find_ibc_mv_stack(b.ibc.grid, b.ibc.bank, &f.ibc.stack, b.mi_row, b.mi_col, b.mi_size);
    let m = f.ibc.stack.max_bvp_drl_bits_minus_1 + 1;
    let intrabc_mode = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTRABC_MODE_CDF, &[])?)? != 0;
    let mut ref_mv_idx = 0;
    for idx in 0..m {
        if sym.read_literal(1) == 0 {
            ref_mv_idx = idx;
            break;
        }
        ref_mv_idx = idx + 1;
    }
    let mut precision = if f.ibc.force_integer_mv { MV_PRECISION_ONE_PEL } else { MV_PRECISION_QUARTER_PEL };
    if !intrabc_mode && !f.ibc.force_integer_mv {
        let quarter = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTRABC_PRECISION_CDF, &[])?)? != 0;
        precision = if quarter { MV_PRECISION_QUARTER_PEL } else { MV_PRECISION_ONE_PEL };
    }
    // assign_mv( 0 ) for use_intrabc: NEARMV when intrabc_mode, else NEWMV.
    let mut pred_mv = *stack.mvs.get(ref_mv_idx as usize).ok_or(Error::Invalid("ref mv index"))?;
    let mut diff = [0i32; 2];
    if !intrabc_mode {
        // MvPrecision < MV_PRECISION_HALF_PEL here means one sample precision.
        if precision == MV_PRECISION_ONE_PEL {
            pred_mv = lower_mv_precision(precision, pred_mv);
        }
        diff = read_mv_shell(sym, cdfs, MV_INTRABC_CONTEXT, precision)?;
        // `is_mvd_sign_derive_allowed` is 0 for intra block copy: every non-zero component has a sign.
        for d in &mut diff {
            if *d != 0 && sym.read_literal(1) != 0 {
                *d = -*d;
            }
        }
    }
    let mv = [mv_clamp_to_integer(i64::from(pred_mv[0]) + i64::from(diff[0])), mv_clamp_to_integer(i64::from(pred_mv[1]) + i64::from(diff[1]))];
    let morph_pred = if f.allow_screen_content_tools && f.ibc.enable_bawp {
        sym.read_symbol(cdfs.cdf_mut(&DEFAULT_MORPH_PRED_CDF, &[b.ibc.morph_ctx.min(2)])?)? != 0
    } else {
        false
    };
    Ok(IntrabcBlock { mv, pred_mv, intrabc_mode, ref_mv_idx, mv_precision: precision, morph_pred, stack })
}

/// `intra_frame_mode_info` (§5.20.5.3).
pub fn read_intra_frame_mode_info(
    sym: &mut SymbolDecoder<'_>,
    cdfs: &mut CdfSet,
    f: &IntraFrameParams,
    b: &IntraBlockInputs<'_>,
) -> Result<IntraFrameModeInfo> {
    let size = usize::from(b.mi_size);
    if size >= BLOCK_SIZES {
        return Err(Error::Invalid("block size"));
    }
    let (bw, bh) = (block_width(b.mi_size), block_height(b.mi_size));
    // `skip_flag` is only read for intra block copy; with `SegIdPreSkip` the segment id is read
    // before it and sees 0.
    let mut skip_flag = false;
    let mut segment = None;
    if f.seg.seg_id_pre_skip {
        segment = Some(read_intra_segment_id(sym, cdfs, &f.seg, &b.seg_neighbours, b.chroma_tree, b.colocated_segment_id, skip_flag)?);
    }
    let mut use_intrabc = false;
    if f.allow_intrabc && !b.chroma_tree && bw <= MAX_BC_PALETTE_SIZE && bh <= MAX_BC_PALETTE_SIZE && b.mi_size != BLOCK_64X64 {
        use_intrabc = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_INTRABC_CDF, &[b.intrabc_ctx.min(2)])?)? != 0;
    }
    if use_intrabc {
        skip_flag = read_skip(sym, cdfs, b.ibc.skip_ctx, false)?;
    }
    let (segment_id, lossless) = match segment {
        Some(s) => s,
        None => read_intra_segment_id(sym, cdfs, &f.seg, &b.seg_neighbours, b.chroma_tree, b.colocated_segment_id, skip_flag)?,
    };
    let (mut use_gdf, mut cdef_idx, mut ccso_blk, mut current_q_index) = (None, None, [None; 3], b.current_q_index);
    if !b.chroma_tree {
        use_gdf = read_gdf(sym, cdfs, &f.gdf, f.sb_size, b.mi_row, b.mi_col)?;
        cdef_idx = read_cdef(sym, cdfs, &f.cdef, skip_flag, b.cdef_unset, b.cdef_ctx)?;
        ccso_blk = read_ccso(sym, cdfs, &f.ccso, b.mi_row, b.mi_col, b.ccso_left_blk)?;
        let read_delta = b.read_deltas && !(b.mi_size == f.sb_size && skip_flag);
        current_q_index = read_delta_qindex(sym, cdfs, &f.delta_q, b.current_q_index, read_delta)?;
    }
    if use_intrabc {
        let ibc = read_intrabc_info(sym, cdfs, f, b)?;
        let y = YModeRead { mode: YModeInfo { y_mode: DC_PRED, angle_delta: 0, joint_mode: DC_PRED }, fsc_mode: 0, mrl_index: 0, mrl_sec_index: 0 };
        return Ok(IntraFrameModeInfo {
            segment_id,
            lossless,
            skip_flag,
            use_gdf,
            cdef_idx,
            ccso_blk,
            current_q_index,
            y,
            uv: None,
            cfl: None,
            palette: Palette::default(),
            dip: DipInfo::default(),
            ibc: Some(ibc),
        });
    }
    let allow_fsc = f.enable_idtx_intra && bw <= FSC_MAX && bh <= FSC_MAX;
    let y = if b.chroma_tree {
        YModeRead {
            mode: YModeInfo { y_mode: b.grid_luma.y_mode, angle_delta: b.grid_luma.angle_delta_y, joint_mode: 0 },
            fsc_mode: 0,
            mrl_index: 0,
            mrl_sec_index: 0,
        }
    } else {
        read_intra_y_mode(
            sym,
            cdfs,
            &YModeInputs {
                lossless,
                mi_size: b.mi_size,
                joint: b.joint_modes,
                allow_fsc,
                chroma_tree: false,
                fsc_ctx: b.fsc_ctx,
                enable_mrls: f.enable_mrls,
                mrl_ctx: b.mrl_ctx,
                mrl_sec_ctx: b.mrl_sec_ctx,
            },
        )?
    };
    let mut palette = Palette { size: if b.chroma_tree { b.grid_luma.palette_size_y } else { 0 }, ..Palette::default() };
    let (mut uv, mut cfl) = (None, None);
    if b.has_chroma {
        let psz = usize::from(b.chroma_plane_size);
        if psz >= BLOCK_SIZES {
            return Err(Error::Invalid("chroma plane size"));
        }
        let (pw, ph) = (block_width(b.chroma_plane_size), block_height(b.chroma_plane_size));
        let sdp_blocked = b.chroma_tree && !f.cfl_allowed_in_sdp;
        let cfl_allowed = if !f.enable_cfl_intra || sdp_blocked {
            false
        } else if lossless {
            b.chroma_plane_size == BLOCK_4X4
        } else {
            pw <= MAX_BC_PALETTE_SIZE && ph <= MAX_BC_PALETTE_SIZE
        };
        let mhccp_allowed = if !f.enable_mhccp || sdp_blocked {
            false
        } else if lossless {
            b.chroma_plane_size == BLOCK_4X4
        } else {
            (pw > 4 || ph > 4) && pw <= 32 && ph <= 32
        };
        let r = read_intra_uv_mode(
            sym,
            cdfs,
            &UvModeInputs { lossless, y_mode: y.mode.y_mode, angle_delta_y: y.mode.angle_delta, cfl_allowed, mhccp_allowed, is_cfl_ctx: b.is_cfl_ctx },
        )?;
        if r.uv_mode == UV_CFL_PRED {
            cfl = Some(read_cfl_alphas(sym, cdfs, &CflInputs { enable_cfl_intra: f.enable_cfl_intra, mhccp_allowed, mi_size: b.mi_size })?);
        }
        uv = Some(r);
    }
    if b.mi_size >= BLOCK_8X8 && bw <= MAX_BC_PALETTE_SIZE && bh <= MAX_BC_PALETTE_SIZE && f.allow_screen_content_tools {
        let pal = read_palette_mode_info(
            sym,
            cdfs,
            &PaletteInputs { allowed: !b.chroma_tree && y.mode.y_mode == DC_PRED, bit_depth: f.bit_depth, above: b.palette_above, left: b.palette_left },
        )?;
        if !b.chroma_tree {
            palette = pal;
        }
    }
    let dip = if b.chroma_tree {
        DipInfo::default()
    } else {
        read_dip_mode_info(
            sym,
            cdfs,
            &DipInputs {
                enable_dip: f.enable_dip,
                y_mode: y.mode.y_mode,
                palette_size_y: palette.size,
                mi_size: b.mi_size,
                neighbour_use_dip: b.neighbour_use_dip,
            },
        )?
    };
    Ok(IntraFrameModeInfo { segment_id, lossless, skip_flag, use_gdf, cdef_idx, ccso_blk, current_q_index, y, uv, cfl, palette, dip, ibc: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_16X16, BLOCK_128X128};
    use crate::mv_stack::EmptyMvGrid;
    use crate::seq_tools::DrlReorder;

    fn data() -> Vec<u8> {
        (0..160u32).map(|i| (i * 197 + 41) as u8).collect()
    }

    fn seg(enabled: bool) -> SegmentParams {
        SegmentParams {
            segmentation_enabled: enabled,
            seg_id_pre_skip: false,
            enable_ext_seg: true,
            last_active_seg_id: 7,
            has_lossless_segment: true,
            lossless: [false; MAX_SEGMENTS],
        }
    }

    fn frame(sb: u8) -> IntraFrameParams {
        IntraFrameParams {
            seg: seg(true),
            allow_intrabc: true,
            allow_screen_content_tools: true,
            sb_size: sb,
            bit_depth: 10,
            delta_q: DeltaQParams { delta_q_present: true, delta_q_res: 1, max_q: 255 },
            gdf: GdfParams { gdf_frame_enable: true, gdf_per_block: true, gdf_blk_size: 128 },
            cdef: CdefParams { cdef_frame_enable: true, cdef_on_skip_txfm_frame_enable: false, cdef_strengths: 4 },
            ccso: CcsoParams { enable_ccso: true, ccso_luma_size_log2: 6, num_planes: 3, ccso_planes: [true; 3], sb_reuse_ccso: [false, false, true] },
            enable_cfl_intra: true,
            enable_mhccp: true,
            cfl_allowed_in_sdp: true,
            enable_mrls: true,
            enable_dip: true,
            enable_idtx_intra: true,
            ibc: IntrabcFrameParams {
                force_integer_mv: false,
                enable_bawp: true,
                stack: IbcStackParams {
                    mi_rows: 128,
                    mi_cols: 128,
                    sb_size: sb,
                    drl_reorder: DrlReorder::Always,
                    enable_refmvbank: true,
                    max_bvp_drl_bits_minus_1: 1,
                },
            },
        }
    }

    fn block<'a>(mi_size: u8, chroma_tree: bool, row: u32, col: u32) -> IntraBlockInputs<'a> {
        IntraBlockInputs {
            mi_row: row,
            mi_col: col,
            mi_size,
            chroma_tree,
            has_chroma: true,
            chroma_plane_size: mi_size,
            seg_neighbours: SegmentNeighbours { up_left: Some(2), up: Some(2), left: Some(3) },
            colocated_segment_id: 1,
            intrabc_ctx: 1,
            cdef_unset: true,
            cdef_ctx: 1,
            ccso_left_blk: [Some(1), None, None],
            read_deltas: true,
            current_q_index: 100,
            grid_luma: LumaFromGrid { y_mode: 5, angle_delta_y: 0, palette_size_y: 0 },
            joint_modes: [22, 3],
            fsc_ctx: 1,
            mrl_ctx: 1,
            mrl_sec_ctx: 0,
            is_cfl_ctx: 1,
            neighbour_use_dip: 1,
            palette_above: &[],
            palette_left: &[],
            ibc: IbcInputs { grid: &EmptyMvGrid, bank: &RefMvBank::EMPTY, skip_ctx: 1, morph_ctx: 0 },
        }
    }

    #[test]
    fn segment_id_is_predicted_when_skipped() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = seg(true);
        p.has_lossless_segment = false;
        let nb = SegmentNeighbours { up_left: Some(2), up: Some(2), left: Some(5) };
        assert_eq!(read_segment_id(&mut sym, &mut cdfs, &p, &nb, true).unwrap(), 2);
        let nb = SegmentNeighbours { up_left: Some(1), up: Some(2), left: Some(5) };
        assert_eq!(read_segment_id(&mut sym, &mut cdfs, &p, &nb, true).unwrap(), 5);
        let nb = SegmentNeighbours { up_left: None, up: None, left: Some(4) };
        assert_eq!(read_segment_id(&mut sym, &mut cdfs, &p, &nb, true).unwrap(), 4);
        assert_eq!(read_segment_id(&mut sym, &mut cdfs, &p, &SegmentNeighbours::default(), true).unwrap(), 0);
    }

    #[test]
    fn segment_ctx_follows_the_neighbours() {
        assert_eq!(seg_ctx(-1, 1, 1), 0);
        assert_eq!(seg_ctx(2, 2, 2), 2);
        assert_eq!(seg_ctx(2, 2, 3), 1);
        assert_eq!(seg_ctx(2, 3, 2), 1);
        assert_eq!(seg_ctx(2, 3, 4), 0);
    }

    #[test]
    fn intra_segment_id_cases() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = seg(false);
        p.lossless[1] = true;
        let nb = SegmentNeighbours::default();
        assert_eq!(read_intra_segment_id(&mut sym, &mut cdfs, &p, &nb, false, 1, false).unwrap(), (0, false));
        assert_eq!(read_intra_segment_id(&mut sym, &mut cdfs, &p, &nb, true, 1, false).unwrap(), (1, true));
        assert!(read_intra_segment_id(&mut sym, &mut cdfs, &p, &nb, true, 16, false).is_err());
    }

    #[test]
    fn segment_ids_stay_in_range() {
        let d = data();
        for seed in 0..64usize {
            let mut sym = SymbolDecoder::new(&d[seed..], false).unwrap();
            let mut cdfs = CdfSet::new(100);
            let p = seg(true);
            let nb = SegmentNeighbours { up_left: Some((seed % 8) as u8), up: Some((seed % 5) as u8), left: Some((seed % 3) as u8) };
            for _ in 0..10 {
                match read_segment_id(&mut sym, &mut cdfs, &p, &nb, false) {
                    Ok(id) => assert!(usize::from(id) < MAX_SEGMENTS),
                    Err(Error::Invalid(_)) => {}
                    Err(e) => panic!("{e:?}"),
                }
            }
        }
    }

    #[test]
    fn cdef_gating() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = CdefParams { cdef_frame_enable: true, cdef_on_skip_txfm_frame_enable: false, cdef_strengths: 1 };
        assert_eq!(read_cdef(&mut sym, &mut cdfs, &p, false, true, 0).unwrap(), Some(0));
        assert_eq!(read_cdef(&mut sym, &mut cdfs, &p, true, true, 0).unwrap(), None);
        assert_eq!(read_cdef(&mut sym, &mut cdfs, &p, false, false, 0).unwrap(), None);
        p.cdef_frame_enable = false;
        assert_eq!(read_cdef(&mut sym, &mut cdfs, &p, false, true, 0).unwrap(), None);
        p.cdef_frame_enable = true;
        p.cdef_on_skip_txfm_frame_enable = true;
        assert_eq!(read_cdef(&mut sym, &mut cdfs, &p, true, true, 0).unwrap(), Some(0));
    }

    #[test]
    fn ccso_only_on_its_grid() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p =
            CcsoParams { enable_ccso: true, ccso_luma_size_log2: 6, num_planes: 3, ccso_planes: [true, false, true], sb_reuse_ccso: [false, false, true] };
        // 64 samples = 16 mi units
        assert_eq!(read_ccso(&mut sym, &mut cdfs, &p, 8, 16, [None; 3]).unwrap(), [None; 3]);
        assert_eq!(read_ccso(&mut sym, &mut cdfs, &p, 16, 15, [None; 3]).unwrap(), [None; 3]);
        let got = read_ccso(&mut sym, &mut cdfs, &p, 16, 32, [None; 3]).unwrap();
        assert!(got[0].is_some() && got[1].is_none() && got[2].is_none());
        p.enable_ccso = false;
        assert_eq!(read_ccso(&mut sym, &mut cdfs, &p, 0, 0, [None; 3]).unwrap(), [None; 3]);
        p.enable_ccso = true;
        p.ccso_luma_size_log2 = 1;
        assert!(read_ccso(&mut sym, &mut cdfs, &p, 0, 0, [None; 3]).is_err());
    }

    #[test]
    fn gdf_only_on_its_grid() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = GdfParams { gdf_frame_enable: true, gdf_per_block: true, gdf_blk_size: 256 };
        // 128x128 superblocks (32 mi units), two superblocks per gdf block
        assert!(read_gdf(&mut sym, &mut cdfs, &p, BLOCK_128X128, 0, 0).unwrap().is_some());
        assert!(read_gdf(&mut sym, &mut cdfs, &p, BLOCK_128X128, 0, 32).unwrap().is_none());
        assert!(read_gdf(&mut sym, &mut cdfs, &p, BLOCK_128X128, 32, 0).unwrap().is_none());
        assert!(read_gdf(&mut sym, &mut cdfs, &p, BLOCK_128X128, 64, 64).unwrap().is_some());
        assert!(read_gdf(&mut sym, &mut cdfs, &p, BLOCK_128X128, 4, 0).unwrap().is_none());
        p.gdf_blk_size = 64;
        assert!(read_gdf(&mut sym, &mut cdfs, &p, BLOCK_128X128, 0, 0).is_err());
        p.gdf_per_block = false;
        assert!(read_gdf(&mut sym, &mut cdfs, &p, BLOCK_128X128, 0, 0).unwrap().is_none());
    }

    #[test]
    fn mode_info_is_in_range_on_arbitrary_data() {
        let d = data();
        let mut intrabc = 0;
        let mut ok = 0;
        for seed in 0..192usize {
            let mut sym = SymbolDecoder::new(&d[seed % 64..], false).unwrap();
            let mut cdfs = CdfSet::new(100);
            let mut f = frame(BLOCK_128X128);
            f.seg.seg_id_pre_skip = seed % 2 == 0;
            f.seg.segmentation_enabled = seed % 3 != 0;
            f.allow_intrabc = seed % 5 != 0;
            for (size, chroma_tree) in [(BLOCK_16X16, false), (BLOCK_64X64, false), (BLOCK_16X16, true), (BLOCK_4X4, false)] {
                let b = block(size, chroma_tree, 0, 0);
                match read_intra_frame_mode_info(&mut sym, &mut cdfs, &f, &b) {
                    Ok(m) => {
                        ok += 1;
                        if let Some(ibc) = &m.ibc {
                            intrabc += 1;
                            assert!(!chroma_tree && m.uv.is_none() && m.palette.size == 0 && !m.dip.use_dip);
                            assert_eq!(m.y.mode.y_mode, DC_PRED);
                            assert!(ibc.ref_mv_idx <= f.ibc.stack.max_bvp_drl_bits_minus_1 + 1);
                            assert!(ibc.mv.iter().all(|c| c.abs() <= 1 << 16));
                            if ibc.intrabc_mode {
                                assert_eq!(ibc.mv, ibc.pred_mv, "NEARMV has no difference");
                            }
                        }
                        assert!(usize::from(m.segment_id) < MAX_SEGMENTS);
                        assert!((1..=255).contains(&m.current_q_index) || chroma_tree);
                        assert!(!m.skip_flag || m.ibc.is_some());
                        assert!(m.cdef_idx.is_none_or(|c| u32::from(c) < 4));
                        if let Some(uv) = m.uv {
                            assert!(uv.uv_mode <= UV_CFL_PRED);
                            assert_eq!(m.cfl.is_some(), uv.uv_mode == UV_CFL_PRED);
                        }
                        if chroma_tree {
                            assert!(m.use_gdf.is_none() && m.cdef_idx.is_none() && m.ccso_blk == [None; 3]);
                            assert_eq!(m.dip, DipInfo::default());
                            assert_eq!(m.y.mode.y_mode, 5);
                            assert_eq!(m.current_q_index, 100);
                        }
                        if m.dip.use_dip {
                            assert_eq!(m.y.mode.y_mode, DC_PRED);
                            assert_eq!(m.palette.size, 0);
                        }
                    }
                    Err(Error::Invalid(_)) => {}
                    Err(e) => panic!("{e:?}"),
                }
            }
        }
        assert!(ok > 100, "only {ok} blocks parsed");
        assert!(intrabc > 0, "the intra block copy branch was never reached");
    }

    #[derive(Debug)]
    struct LeftNeighbour;

    impl MvGrid for LeftNeighbour {
        fn cell(&self, row: i32, col: i32) -> Option<crate::mv_stack::MvCell> {
            // one 16x16 intra block copy block at rows 8..12, columns 4..8
            ((8..12).contains(&row) && (4..8).contains(&col)).then_some(crate::mv_stack::MvCell {
                is_inter: true,
                ref_frame: [crate::mv_stack::INTRA_FRAME, crate::mv_stack::NONE],
                mv: [[-40, -96], [0; 2]],
                mi_col_base: 4,
            })
        }
    }

    #[test]
    fn intrabc_block_predicts_from_the_neighbour_and_reads_its_own_skip_flag() {
        let d = data();
        let (mut found, mut skipped) = (0, 0);
        for seed in 0..64usize {
            let mut sym = SymbolDecoder::new(&d[seed % 48..], false).unwrap();
            let mut cdfs = CdfSet::new(100);
            let mut f = frame(BLOCK_128X128);
            f.seg.segmentation_enabled = false;
            f.ibc.force_integer_mv = seed % 2 == 0;
            let mut b = block(BLOCK_16X16, false, 8, 8);
            b.ibc.grid = &LeftNeighbour;
            if let Ok(m) = read_intra_frame_mode_info(&mut sym, &mut cdfs, &f, &b)
                && let Some(ibc) = m.ibc
            {
                found += 1;
                skipped += usize::from(m.skip_flag);
                assert_eq!(ibc.stack.mvs[0], [-40, -96], "the left block is the first candidate");
                assert_eq!(ibc.mv_precision, if f.ibc.force_integer_mv { MV_PRECISION_ONE_PEL } else { ibc.mv_precision });
                if ibc.intrabc_mode {
                    assert_eq!(ibc.mv, ibc.stack.mvs[ibc.ref_mv_idx as usize]);
                }
            }
        }
        assert!(found > 5 && skipped > 0, "found {found}, skipped {skipped}");
    }

    #[test]
    fn intrabc_is_not_offered_where_the_spec_forbids_it() {
        // chroma tree and 64x64 never read use_intrabc: with allow_intrabc set the result must
        // equal the result with allow_intrabc cleared (same symbols consumed).
        let d = data();
        for (size, chroma_tree) in [(BLOCK_64X64, false), (BLOCK_16X16, true), (BLOCK_128X128, false)] {
            let run = |allow: bool| {
                let mut sym = SymbolDecoder::new(&d, false).unwrap();
                let mut cdfs = CdfSet::new(100);
                let mut f = frame(BLOCK_128X128);
                f.allow_intrabc = allow;
                read_intra_frame_mode_info(&mut sym, &mut cdfs, &f, &block(size, chroma_tree, 0, 0))
            };
            assert_eq!(run(true), run(false), "size {size} chroma {chroma_tree}");
        }
    }

    #[test]
    fn rejects_bad_sizes() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let f = frame(BLOCK_128X128);
        let mut b = block(BLOCK_16X16, false, 0, 0);
        b.mi_size = 200;
        assert!(read_intra_frame_mode_info(&mut sym, &mut cdfs, &f, &b).is_err());
        let mut b = block(BLOCK_16X16, false, 0, 0);
        b.chroma_plane_size = 200;
        assert!(read_intra_frame_mode_info(&mut sym, &mut cdfs, &f, &b).is_err());
    }
}
