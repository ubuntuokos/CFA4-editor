//! `decode_partition` (spec § 5.20.3.1) for intra frames: the recursive walk over a superblock
//! that reads the partition of every block and hands the leaves to a [`BlockDecoder`].
//!
//! Scope: intra frames only. Extended SDP, the region type and the intra block copy buffer
//! bookkeeping of `update_ibc_buffers` (only needed for conformance checks) are not part of
//! the intra walk; inter frames are [`Error::Unsupported`].

use crate::block_tables::{BLOCK_8X32, BLOCK_32X8, BLOCK_64X64, BLOCK_128X128, BLOCK_INVALID, NUM_4X4_HIGH, NUM_4X4_WIDE};
use crate::cdf_set::CdfSet;
use crate::partition::{
    PARTITION_HORZ, PARTITION_HORZ_3, PARTITION_HORZ_4A, PARTITION_HORZ_4B, PARTITION_NONE, PARTITION_SPLIT, PARTITION_VERT, PARTITION_VERT_3,
    PARTITION_VERT_4A, PARTITION_VERT_4B, PartitionGeom, PartitionRead, PartitionState, RegionType, TreeType, h_midsize, is_chroma_offset_for_partition,
    partition_subsize,
};
use crate::symbol::SymbolDecoder;
use crate::tile_state::TileState;
use crate::{Error, Result};

/// Recursion bound; a valid tree is at most 8 levels deep.
const MAX_DEPTH: u32 = 16;

/// The tile-level objects every syntax element read touches.
pub struct TileCtx<'a, 'd> {
    pub sym: &'a mut SymbolDecoder<'d>,
    pub cdfs: &'a mut CdfSet,
    pub state: &'a mut TileState,
}

/// Constants of the walk (frame, tile and sequence parameters).
#[derive(Clone, Copy, Debug)]
pub struct WalkParams {
    pub geom: PartitionGeom,
    /// `SbSize` as a block size.
    pub sb_size: u8,
    pub enable_sdp: bool,
    /// `bru_mode == BRU_ACTIVE`.
    pub bru_active: bool,
    pub mi_row_start: u32,
    pub mi_row_end: u32,
    pub mi_col_start: u32,
    pub mi_col_end: u32,
}

/// The decoder variables of the partition walk that `decode_block` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkVars {
    pub tree_type: TreeType,
    pub region_type: RegionType,
    pub plane_start: usize,
    pub plane_end: usize,
    pub chroma_mi_row: u32,
    pub chroma_mi_col: u32,
    pub chroma_mi_size: u8,
    pub top_luma_horz: bool,
    pub top_luma_vert: bool,
    pub top_luma_uneven_horz: bool,
    pub top_luma_uneven_vert: bool,
    pub chroma_follows_luma: bool,
    pub cfl_allowed_in_sdp: bool,
    pub allow_extra_ibc_range: bool,
}

/// One leaf of the partition tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockSite {
    pub r: u32,
    pub c: u32,
    pub mi_size: u8,
    /// `HasChroma`.
    pub has_chroma: bool,
    /// `AvailU`, `AvailL`.
    pub avail_u: bool,
    pub avail_l: bool,
    pub vars: WalkVars,
}

/// What the partition walk calls for the parts of the syntax it does not own.
pub trait BlockDecoder {
    /// `read_lr( r, c, SbSize )`, called at the start of every superblock partition.
    fn read_lr(&mut self, _ctx: &mut TileCtx<'_, '_>, _r: u32, _c: u32) -> Result<()> {
        Ok(())
    }

    /// A block outside the frame (`r >= MiRows || c >= MiCols`): the walk only marks it.
    fn outside_frame(&mut self, _r: u32, _c: u32, _mi_size: u8) {}

    /// `decode_block( r, c, subSize )`.
    fn decode_block(&mut self, ctx: &mut TileCtx<'_, '_>, site: &BlockSite) -> Result<()>;
}

/// The recursive walk.
pub struct PartitionWalker {
    p: WalkParams,
    v: WalkVars,
}

impl PartitionWalker {
    /// A walker for an intra frame; other frames are unsupported.
    pub fn new(p: WalkParams) -> Result<Self> {
        if !p.geom.frame_is_intra {
            return Err(Error::Unsupported("partition walk of inter frames"));
        }
        let v = WalkVars {
            tree_type: TreeType::Shared,
            region_type: RegionType::Mixed,
            plane_start: 0,
            plane_end: usize::try_from(p.geom.num_planes).map_err(|_| Error::Invalid("planes"))?,
            chroma_mi_row: 0,
            chroma_mi_col: 0,
            chroma_mi_size: BLOCK_INVALID,
            top_luma_horz: false,
            top_luma_vert: false,
            top_luma_uneven_horz: false,
            top_luma_uneven_vert: false,
            chroma_follows_luma: false,
            cfl_allowed_in_sdp: false,
            allow_extra_ibc_range: false,
        };
        Ok(PartitionWalker { p, v })
    }

    /// The variables as they stand (after a walk: the last block's).
    pub fn vars(&self) -> &WalkVars {
        &self.v
    }

    /// Decode one superblock at (`r`, `c`): `decode_partition( r, c, SbSize, BLOCK_INVALID, 0, 1, 0 )`.
    pub fn decode_superblock(&mut self, ctx: &mut TileCtx<'_, '_>, dec: &mut dyn BlockDecoder, r: u32, c: u32) -> Result<()> {
        self.v.tree_type = TreeType::Shared;
        self.v.region_type = RegionType::Mixed;
        self.v.plane_start = 0;
        self.v.plane_end = usize::try_from(self.p.geom.num_planes).map_err(|_| Error::Invalid("planes"))?;
        self.partition(ctx, dec, Node { r, c, size: self.p.sb_size, parent: BLOCK_INVALID, chroma_offset: false, has_chroma: true }, 0)
    }

    fn is_inside(&self, r: i64, c: i64) -> bool {
        c >= i64::from(self.p.mi_col_start) && c < i64::from(self.p.mi_col_end) && r >= i64::from(self.p.mi_row_start) && r < i64::from(self.p.mi_row_end)
    }

    fn partition(&mut self, ctx: &mut TileCtx<'_, '_>, dec: &mut dyn BlockDecoder, n: Node, depth: u32) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(Error::Invalid("partition depth"));
        }
        let Node { r, c, size: b, parent, mut chroma_offset, has_chroma } = n;
        if r >= self.p.geom.mi_rows || c >= self.p.geom.mi_cols {
            dec.outside_frame(r, c, b);
            return Ok(());
        }
        let num_planes = usize::try_from(self.p.geom.num_planes).map_err(|_| Error::Invalid("planes"))?;
        if self.p.enable_sdp && self.v.tree_type == TreeType::Shared && b == BLOCK_64X64 {
            // FrameIsIntra: the luma tree, then the chroma tree over the same 64x64 block.
            self.v.tree_type = TreeType::Luma;
            self.v.plane_start = 0;
            self.v.plane_end = 1;
            self.partition(ctx, dec, Node { chroma_offset: false, has_chroma: true, ..n }, depth + 1)?;
            self.v.tree_type = TreeType::Chroma;
            self.v.plane_start = 1;
            self.v.plane_end = num_planes;
            self.partition(ctx, dec, Node { chroma_offset: false, has_chroma: true, ..n }, depth + 1)?;
            self.v.tree_type = TreeType::Shared;
            self.v.plane_start = 0;
            self.v.plane_end = num_planes;
            return Ok(());
        }
        if self.p.sb_size == b {
            dec.read_lr(ctx, r, c)?;
        }
        let avail_u = self.is_inside(i64::from(r) - 1, i64::from(c));
        let avail_l = self.is_inside(i64::from(r), i64::from(c) - 1);
        let (w4, h4) = (u32::from(dim(&NUM_4X4_WIDE, b)?), u32::from(dim(&NUM_4X4_HIGH, b)?));
        let (half_w, half_h) = (w4 >> 1, h4 >> 1);
        let state =
            PartitionState { tree_type: self.v.tree_type, region_type: self.v.region_type, plane_start: self.v.plane_start, bru_active: self.p.bru_active };
        let partition = PartitionRead { geom: &self.p.geom, state: &state, neighbours: &*ctx.state, avail_u, avail_l }.read(
            ctx.sym,
            ctx.cdfs,
            r,
            c,
            b,
            chroma_offset,
            has_chroma,
        )?;
        let sub = partition_subsize(partition, b);
        if sub == BLOCK_INVALID {
            return Err(Error::Invalid("partition sub size"));
        }
        // AllowExtraIBCRange
        if self.p.sb_size == BLOCK_128X128 {
            if b == BLOCK_128X128 {
                self.v.allow_extra_ibc_range = partition == PARTITION_HORZ || partition == PARTITION_SPLIT;
            }
        } else {
            self.v.allow_extra_ibc_range = false;
        }
        // Luma/chroma partition bookkeeping of the separate-tree intra frames.
        let this_horz = matches!(partition, PARTITION_HORZ | PARTITION_HORZ_3 | PARTITION_HORZ_4A | PARTITION_HORZ_4B);
        let this_vert = matches!(partition, PARTITION_VERT | PARTITION_VERT_3 | PARTITION_VERT_4A | PARTITION_VERT_4B);
        if self.v.tree_type == TreeType::Luma && b == BLOCK_64X64 {
            self.v.top_luma_horz = partition == PARTITION_HORZ || partition == PARTITION_HORZ_3;
            self.v.top_luma_vert = partition == PARTITION_VERT || partition == PARTITION_VERT_3;
            self.v.top_luma_uneven_horz = partition == PARTITION_HORZ_4A || partition == PARTITION_HORZ_4B;
            self.v.top_luma_uneven_vert = partition == PARTITION_VERT_4A || partition == PARTITION_VERT_4B;
            self.v.chroma_follows_luma = partition == PARTITION_NONE || self.v.top_luma_horz || self.v.top_luma_vert;
            ctx.state.set_luma_partition(r, c, partition);
        }
        if self.v.tree_type == TreeType::Chroma && b == BLOCK_64X64 {
            self.v.update_cfl_allowed(partition, this_horz, this_vert);
        }
        if self.v.tree_type == TreeType::Luma
            && parent == BLOCK_64X64
            && (partition == PARTITION_NONE || (self.v.top_luma_horz && this_horz) || (self.v.top_luma_vert && this_vert))
        {
            self.v.chroma_follows_luma = false;
        }
        if !chroma_offset && has_chroma {
            chroma_offset = is_chroma_offset_for_partition(&self.p.geom, partition, b);
            self.v.chroma_mi_row = r;
            self.v.chroma_mi_col = c;
            self.v.chroma_mi_size = b;
        }
        let g = self.p.geom;
        let d = depth + 1;
        let co = chroma_offset;
        let hc = has_chroma;
        let hc_not_co = hc && !co;
        let (w8, h8) = (w4 >> 3, h4 >> 3);
        let child = |r: u32, c: u32, size: u8, chroma_offset: bool, has_chroma: bool| Node { r, c, size, parent: b, chroma_offset, has_chroma };
        match partition {
            PARTITION_NONE => {
                let has = hc && self.p.geom.num_planes > 1 && self.v.tree_type != TreeType::Luma;
                let site = BlockSite { r, c, mi_size: sub, has_chroma: has, avail_u, avail_l, vars: self.v };
                dec.decode_block(ctx, &site)?;
            }
            PARTITION_HORZ => {
                self.partition(ctx, dec, child(r, c, sub, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r + half_h, c, sub, co, hc), d)?;
            }
            PARTITION_VERT => {
                self.partition(ctx, dec, child(r, c, sub, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r, c + half_w, sub, co, hc), d)?;
            }
            PARTITION_HORZ_3 => {
                self.partition(ctx, dec, child(r, c, sub, co, hc_not_co), d)?;
                let middle_chroma = b == BLOCK_8X32 && hc && g.sub_x;
                if middle_chroma {
                    self.v.chroma_mi_row = r + (half_h >> 1);
                    self.v.chroma_mi_col = c;
                    self.v.chroma_mi_size = partition_subsize(PARTITION_HORZ, b);
                }
                let mid = h_midsize(b);
                self.partition(ctx, dec, child(r + (half_h >> 1), c, mid, co || middle_chroma, hc_not_co && !middle_chroma), d)?;
                self.partition(ctx, dec, child(r + (half_h >> 1), c + half_w, mid, co || middle_chroma, hc_not_co), d)?;
                self.partition(ctx, dec, child(r + 3 * (half_h >> 1), c, sub, co, hc), d)?;
            }
            PARTITION_HORZ_4A | PARTITION_HORZ_4B => {
                let big = partition_subsize(PARTITION_HORZ, b);
                let med = partition_subsize(PARTITION_HORZ, big);
                let (second, third, third_row) = if partition == PARTITION_HORZ_4A { (med, big, 3) } else { (big, med, 5) };
                self.partition(ctx, dec, child(r, c, sub, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r + h8, c, second, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r + third_row * h8, c, third, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r + 7 * h8, c, sub, co, hc), d)?;
            }
            PARTITION_VERT_4A | PARTITION_VERT_4B => {
                let big = partition_subsize(PARTITION_VERT, b);
                let med = partition_subsize(PARTITION_VERT, big);
                let (second, third, third_col) = if partition == PARTITION_VERT_4A { (med, big, 3) } else { (big, med, 5) };
                self.partition(ctx, dec, child(r, c, sub, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r, c + w8, second, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r, c + third_col * w8, third, co, hc_not_co), d)?;
                self.partition(ctx, dec, child(r, c + 7 * w8, sub, co, hc), d)?;
            }
            PARTITION_SPLIT => {
                self.partition(ctx, dec, child(r, c, sub, false, hc), d)?;
                self.partition(ctx, dec, child(r, c + half_w, sub, false, hc), d)?;
                self.partition(ctx, dec, child(r + half_h, c, sub, false, hc), d)?;
                self.partition(ctx, dec, child(r + half_h, c + half_w, sub, false, hc), d)?;
            }
            PARTITION_VERT_3 => {
                self.partition(ctx, dec, child(r, c, sub, co, hc_not_co), d)?;
                let middle_chroma = b == BLOCK_32X8 && hc && g.sub_y;
                if middle_chroma {
                    self.v.chroma_mi_row = r;
                    self.v.chroma_mi_col = c + (half_w >> 1);
                    self.v.chroma_mi_size = partition_subsize(PARTITION_VERT, b);
                }
                let mid = h_midsize(b);
                self.partition(ctx, dec, child(r, c + (half_w >> 1), mid, co || middle_chroma, hc_not_co && !middle_chroma), d)?;
                self.partition(ctx, dec, child(r + half_h, c + (half_w >> 1), mid, co || middle_chroma, hc_not_co), d)?;
                self.partition(ctx, dec, child(r, c + 3 * (half_w >> 1), sub, co, hc), d)?;
            }
            _ => return Err(Error::Invalid("partition type")),
        }
        if self.v.tree_type == TreeType::Luma && b == BLOCK_64X64 {
            ctx.state.set_chroma_partition_known(r, c, self.v.chroma_follows_luma);
        }
        Ok(())
    }
}

/// The arguments of one recursive call.
#[derive(Clone, Copy, Debug)]
struct Node {
    r: u32,
    c: u32,
    size: u8,
    parent: u8,
    chroma_offset: bool,
    has_chroma: bool,
}

fn dim(table: &[u8; 29], b: u8) -> Result<u8> {
    table.get(usize::from(b)).copied().ok_or(Error::Invalid("block size"))
}

impl WalkVars {
    /// `CflAllowedInSdp` for the chroma tree at a 64x64 block.
    fn update_cfl_allowed(&mut self, partition: u8, this_horz: bool, this_vert: bool) {
        self.cfl_allowed_in_sdp = self.chroma_follows_luma
            || partition == PARTITION_NONE
            || ((self.top_luma_horz || self.top_luma_uneven_horz) && this_horz)
            || ((self.top_luma_vert || self.top_luma_uneven_vert) && this_vert);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::BLOCK_64X64;

    /// Records every leaf and stores its size like `decode_block` does.
    struct Recorder {
        rows: u32,
        cols: u32,
        /// How often each 4x4 unit was covered, per tree (shared/luma, chroma).
        cover: [Vec<u8>; 2],
        leaves: u32,
        outside: u32,
    }

    impl Recorder {
        fn new(rows: u32, cols: u32) -> Self {
            let n = (rows * cols) as usize;
            Recorder { rows, cols, cover: [vec![0; n], vec![0; n]], leaves: 0, outside: 0 }
        }
    }

    impl BlockDecoder for Recorder {
        fn outside_frame(&mut self, _: u32, _: u32, _: u8) {
            self.outside += 1;
        }

        fn decode_block(&mut self, ctx: &mut TileCtx<'_, '_>, site: &BlockSite) -> Result<()> {
            self.leaves += 1;
            let ps = site.vars.plane_start.min(1);
            ctx.state.store_block_size(ps, site.r, site.c, site.mi_size)?;
            let (w, h) = (u32::from(NUM_4X4_WIDE[usize::from(site.mi_size)]), u32::from(NUM_4X4_HIGH[usize::from(site.mi_size)]));
            for y in site.r..(site.r + h).min(self.rows) {
                for x in site.c..(site.c + w).min(self.cols) {
                    let k = (y * self.cols + x) as usize;
                    self.cover[ps][k] = self.cover[ps][k].saturating_add(1);
                }
            }
            Ok(())
        }
    }

    fn geom(rows: u32, cols: u32) -> PartitionGeom {
        PartitionGeom {
            mi_rows: rows,
            mi_cols: cols,
            sub_x: true,
            sub_y: true,
            num_planes: 3,
            frame_is_intra: true,
            enable_ext_partitions: true,
            enable_uneven_4way_partitions: true,
            max_pb_aspect_ratio: 4,
        }
    }

    fn noise(seed: u32, n: usize) -> Vec<u8> {
        let mut x = seed.wrapping_mul(2_654_435_761).wrapping_add(12_345);
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 11) as u8
            })
            .collect()
    }

    fn walk(rows: u32, cols: u32, sb: u8, enable_sdp: bool, seed: u32) -> Recorder {
        let p = WalkParams {
            geom: geom(rows, cols),
            sb_size: sb,
            enable_sdp,
            bru_active: true,
            mi_row_start: 0,
            mi_row_end: rows,
            mi_col_start: 0,
            mi_col_end: cols,
        };
        let sb4 = u32::from(NUM_4X4_WIDE[usize::from(sb)]);
        let data = noise(seed, 4096);
        let mut sym = SymbolDecoder::new(&data, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut state = TileState::new(rows, cols, sb4).unwrap();
        let mut rec = Recorder::new(rows, cols);
        let mut walker = PartitionWalker::new(p).unwrap();
        let mut ctx = TileCtx { sym: &mut sym, cdfs: &mut cdfs, state: &mut state };
        for r in (0..rows).step_by(sb4 as usize) {
            for c in (0..cols).step_by(sb4 as usize) {
                walker.decode_superblock(&mut ctx, &mut rec, r, c).unwrap();
            }
        }
        rec
    }

    #[test]
    fn leaves_cover_every_unit_exactly_once() {
        for (rows, cols, sb) in [(40, 52, BLOCK_64X64), (64, 64, BLOCK_128X128), (10, 7, BLOCK_64X64), (33, 33, BLOCK_128X128)] {
            for seed in 0..40 {
                let rec = walk(rows, cols, sb, false, seed);
                assert!(rec.cover[0].iter().all(|&n| n == 1), "{rows}x{cols} seed {seed}: {:?}", rec.cover[0].iter().filter(|&&n| n != 1).count());
                assert!(rec.cover[1].iter().all(|&n| n == 0));
                assert!(rec.leaves > 0);
            }
        }
    }

    #[test]
    fn separate_trees_cover_luma_and_chroma_once_each() {
        for seed in 0..40 {
            let rec = walk(48, 40, BLOCK_64X64, true, seed);
            assert!(rec.cover[0].iter().all(|&n| n == 1), "luma seed {seed}");
            assert!(rec.cover[1].iter().all(|&n| n == 1), "chroma seed {seed}");
        }
    }

    #[test]
    fn inter_frames_are_unsupported() {
        let mut g = geom(16, 16);
        g.frame_is_intra = false;
        let p =
            WalkParams { geom: g, sb_size: BLOCK_64X64, enable_sdp: false, bru_active: true, mi_row_start: 0, mi_row_end: 16, mi_col_start: 0, mi_col_end: 16 };
        assert!(matches!(PartitionWalker::new(p), Err(Error::Unsupported(_))));
    }

    #[test]
    fn a_partition_tree_is_deterministic() {
        let (a, b) = (walk(40, 52, BLOCK_64X64, true, 7), walk(40, 52, BLOCK_64X64, true, 7));
        assert_eq!((a.leaves, a.cover), (b.leaves, b.cover));
    }
}
