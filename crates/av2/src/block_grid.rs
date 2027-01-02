//! Per-unit block information of the current frame (the arrays `decode_block` writes at the end
//! of § 5.20.4.1) and the neighbour sets and context values derived from them (`add_neighbor`
//! § 5.20.4.x, context derivations of § 8.3.2).
//!
//! Only what the intra syntax reads is kept here; motion data comes with the inter syntax.

use crate::block_tables::{MI_WIDTH_LOG2, NUM_4X4_HIGH, NUM_4X4_WIDE};
use crate::mv_stack::INTRA_FRAME;
use crate::tile_state::MAX_MI_CELLS;
use crate::{Error, Result};

/// What one decoded block stores for each 4x4 unit it covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockInfo {
    /// `IsInters`.
    pub is_inter: bool,
    /// `Skips`.
    pub skip: bool,
    /// `FscModes`.
    pub fsc_mode: bool,
    /// `UsesMrls`: 0, 1 (`mrl_index > 0`) or 2 (`mrl_sec_index` set).
    pub uses_mrl: u8,
    /// `UseDip`.
    pub use_dip: bool,
    /// `MorphPreds` (`use_intrabc && morph_pred`).
    pub morph_pred: bool,
    /// `RefFrames[ .. ][ 0..2 ]`.
    pub ref_frame: [i8; 2],
    /// `YModes`.
    pub y_mode: u8,
    /// `AngleDeltaYs`.
    pub angle_delta_y: i8,
    /// `IntraJointModes`.
    pub joint_mode: u8,
    /// `SegmentIds`.
    pub segment_id: u8,
    /// `PaletteSizes`.
    pub palette_size_y: u8,
}

/// What a block stores at its chroma position (`UVSmooth`, `UVCfls`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChromaInfo {
    pub uv_smooth: bool,
    pub uv_cfl: bool,
}

/// The arrays of `BlockInfo` over the frame; a unit is `None` until its block is decoded.
#[derive(Clone, Debug)]
pub struct BlockGrid {
    mi_rows: u32,
    mi_cols: u32,
    luma: Vec<Option<BlockInfo>>,
    chroma: Vec<Option<ChromaInfo>>,
}

/// The tile and superblock geometry `add_neighbor` depends on.
#[derive(Clone, Copy, Debug)]
pub struct NeighbourGeom {
    pub mi_row_start: u32,
    pub mi_row_end: u32,
    pub mi_col_start: u32,
    pub mi_col_end: u32,
    /// `SbSize` as a block size (for `Mi_Width_Log2[ SbSize ]`).
    pub sb_size: u8,
}

impl NeighbourGeom {
    fn is_inside(&self, r: i64, c: i64) -> bool {
        c >= i64::from(self.mi_col_start) && c < i64::from(self.mi_col_end) && r >= i64::from(self.mi_row_start) && r < i64::from(self.mi_row_end)
    }
}

/// `NPos` / `NPosBuf` of a block: at most two neighbouring units each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Neighbours {
    /// `NPos[ 0..NNum ]`, the units in the same superblock row.
    pub pos: [(u32, u32); 2],
    pub num: usize,
    /// `NPosBuf[ 0..NNumBuf ]`, which may lie in another superblock row.
    pub pos_buf: [(u32, u32); 2],
    pub num_buf: usize,
}

impl Neighbours {
    /// The four `add_neighbor` calls of `decode_block` for the block at (`r`, `c`) of
    /// `bw4` x `bh4` units.
    pub fn new(g: &NeighbourGeom, r: u32, c: u32, bw4: u32, bh4: u32) -> Self {
        let mut n = Neighbours::default();
        let (r, c) = (i64::from(r), i64::from(c));
        let sb_log2 = u32::from(MI_WIDTH_LOG2.get(usize::from(g.sb_size)).copied().unwrap_or(0));
        // the spec compares `MiRow >> Mi_Width_Log2[ SbSize ]` with the neighbour's row
        let sb_of = |row: i64| row >> sb_log2;
        for (nr, nc) in [(r + i64::from(bh4) - 1, c - 1), (r - 1, c + i64::from(bw4) - 1), (r, c - 1), (r - 1, c)] {
            let inside = g.is_inside(nr, nc);
            let above_sb_boundary = sb_of(r) != sb_of(nr);
            if let (Ok(ur), Ok(uc)) = (u32::try_from(nr), u32::try_from(nc)) {
                if n.num < 2 && inside && !above_sb_boundary {
                    n.pos[n.num] = (ur, uc);
                    n.num += 1;
                }
                if n.num_buf < 2 && inside {
                    n.pos_buf[n.num_buf] = (ur, uc);
                    n.num_buf += 1;
                }
            }
        }
        n
    }
}

impl BlockGrid {
    /// An empty grid for a frame of `mi_rows` x `mi_cols` units.
    pub fn new(mi_rows: u32, mi_cols: u32) -> Result<Self> {
        if mi_rows == 0 || mi_cols == 0 || u64::from(mi_rows) * u64::from(mi_cols) > MAX_MI_CELLS {
            return Err(Error::Invalid("mode info grid size"));
        }
        let n = usize::try_from(u64::from(mi_rows) * u64::from(mi_cols)).map_err(|_| Error::Invalid("mode info grid size"))?;
        Ok(BlockGrid { mi_rows, mi_cols, luma: vec![None; n], chroma: vec![None; n] })
    }

    fn index(&self, r: u32, c: u32) -> Option<usize> {
        (r < self.mi_rows && c < self.mi_cols).then(|| usize::try_from(u64::from(r) * u64::from(self.mi_cols) + u64::from(c)).ok()).flatten()
    }

    /// Store `info` over the block at (`r`, `c`) of size `mi_size` (clipped to the frame).
    pub fn store_luma(&mut self, r: u32, c: u32, mi_size: u8, info: BlockInfo) -> Result<()> {
        let (w, h) = dims(mi_size)?;
        for y in r..r.saturating_add(h) {
            for x in c..c.saturating_add(w) {
                if let Some(k) = self.index(y, x) {
                    self.luma[k] = Some(info);
                }
            }
        }
        Ok(())
    }

    /// Store `info` over the chroma block at (`chroma_r`, `chroma_c`) of size `chroma_size`.
    pub fn store_chroma(&mut self, chroma_r: u32, chroma_c: u32, chroma_size: u8, info: ChromaInfo) -> Result<()> {
        let (w, h) = dims(chroma_size)?;
        for y in chroma_r..chroma_r.saturating_add(h) {
            for x in chroma_c..chroma_c.saturating_add(w) {
                if let Some(k) = self.index(y, x) {
                    self.chroma[k] = Some(info);
                }
            }
        }
        Ok(())
    }

    /// The stored information of a unit, if its block has been decoded.
    pub fn luma(&self, r: u32, c: u32) -> Option<&BlockInfo> {
        self.index(r, c).and_then(|k| self.luma.get(k)).and_then(Option::as_ref)
    }

    /// The stored chroma information of a unit.
    pub fn chroma(&self, r: u32, c: u32) -> Option<&ChromaInfo> {
        self.index(r, c).and_then(|k| self.chroma.get(k)).and_then(Option::as_ref)
    }

    fn sum(&self, pos: &[(u32, u32)], f: impl Fn(&BlockInfo) -> usize) -> usize {
        pos.iter().filter_map(|&(r, c)| self.luma(r, c)).map(f).sum()
    }

    /// `use_intrabc` context: neighbours with `RefFrames[ .. ][ 0 ] == INTRA_FRAME && IsInters`.
    pub fn intrabc_ctx(&self, n: &Neighbours) -> usize {
        self.sum(&n.pos[..n.num], |b| usize::from(b.ref_frame[0] == INTRA_FRAME && b.is_inter))
    }

    /// `morph_pred` context: the sum of `MorphPreds` over `NPos`.
    pub fn morph_ctx(&self, n: &Neighbours) -> usize {
        self.sum(&n.pos[..n.num], |b| usize::from(b.morph_pred))
    }

    /// `fsc_mode` context for intra frames: the sum of `FscModes` over `NPos`.
    pub fn fsc_ctx_intra(&self, n: &Neighbours) -> usize {
        self.sum(&n.pos[..n.num], |b| usize::from(b.fsc_mode))
    }

    /// `mrl_index` context: neighbours with `UsesMrls > 0`.
    pub fn mrl_ctx(&self, n: &Neighbours) -> usize {
        self.sum(&n.pos[..n.num], |b| usize::from(b.uses_mrl > 0))
    }

    /// `mrl_sec_index` context: neighbours with `UsesMrls == 2`.
    pub fn mrl_sec_ctx(&self, n: &Neighbours) -> usize {
        self.sum(&n.pos[..n.num], |b| usize::from(b.uses_mrl == 2))
    }

    /// `use_dip` context: the sum of `UseDip` over `NPos`.
    pub fn dip_ctx(&self, n: &Neighbours) -> usize {
        self.sum(&n.pos[..n.num], |b| usize::from(b.use_dip))
    }

    /// `skip_flag` context without skip mode: the sum of `Skips` over `NPosBuf`.
    pub fn skip_ctx(&self, n: &Neighbours) -> usize {
        self.sum(&n.pos_buf[..n.num_buf], |b| usize::from(b.skip))
    }

    /// `is_cfl` context from the chroma neighbours (`AvailUChroma`, `AvailLChroma`).
    pub fn is_cfl_ctx(&self, chroma_r: u32, chroma_c: u32, avail_u_chroma: bool, avail_l_chroma: bool) -> usize {
        let cfl = |r: Option<u32>, c: Option<u32>| match (r, c) {
            (Some(r), Some(c)) => self.chroma(r, c).is_some_and(|i| i.uv_cfl),
            _ => false,
        };
        usize::from(avail_u_chroma && cfl(chroma_r.checked_sub(1), Some(chroma_c)))
            + usize::from(avail_l_chroma && cfl(Some(chroma_r), chroma_c.checked_sub(1)))
    }
}

fn dims(mi_size: u8) -> Result<(u32, u32)> {
    let i = usize::from(mi_size);
    Ok((u32::from(*NUM_4X4_WIDE.get(i).ok_or(Error::Invalid("block size"))?), u32::from(*NUM_4X4_HIGH.get(i).ok_or(Error::Invalid("block size"))?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_8X8, BLOCK_16X16, BLOCK_64X64};

    const GEOM: NeighbourGeom = NeighbourGeom { mi_row_start: 0, mi_row_end: 64, mi_col_start: 0, mi_col_end: 64, sb_size: BLOCK_64X64 };

    #[test]
    fn neighbours_follow_add_neighbor_order() {
        // block at (8, 8), 4x4 units: candidates (11,7), (7,11), (8,7), (7,8); two are kept
        let n = Neighbours::new(&GEOM, 8, 8, 4, 4);
        assert_eq!((n.num, n.pos), (2, [(11, 7), (7, 11)]));
        assert_eq!((n.num_buf, n.pos_buf), (2, [(11, 7), (7, 11)]));
    }

    #[test]
    fn tile_edges_drop_candidates() {
        let n = Neighbours::new(&GEOM, 0, 0, 4, 4);
        assert_eq!((n.num, n.num_buf), (0, 0));
        let n = Neighbours::new(&GEOM, 0, 8, 4, 4);
        // only the left candidates exist
        assert_eq!((n.num, n.pos), (2, [(3, 7), (0, 7)]));
        let n = Neighbours::new(&GEOM, 8, 0, 4, 4);
        assert_eq!((n.num, n.pos), (2, [(7, 3), (7, 0)]));
    }

    #[test]
    fn the_superblock_boundary_only_limits_pos() {
        // first row of the second superblock row: the above candidates are in another superblock row
        let g = NeighbourGeom { mi_row_end: 128, ..GEOM };
        let n = Neighbours::new(&g, 16, 16, 4, 4);
        assert_eq!(n.pos[..n.num], [(19, 15), (16, 15)]);
        assert_eq!(n.pos_buf[..n.num_buf], [(19, 15), (15, 19)]);
    }

    #[test]
    fn contexts_sum_over_the_neighbours() {
        let mut g = BlockGrid::new(64, 64).unwrap();
        let intrabc = BlockInfo {
            is_inter: true,
            ref_frame: [INTRA_FRAME, -1],
            morph_pred: true,
            fsc_mode: true,
            uses_mrl: 2,
            use_dip: true,
            skip: true,
            ..BlockInfo::default()
        };
        let plain = BlockInfo { ref_frame: [INTRA_FRAME, -1], ..BlockInfo::default() };
        g.store_luma(8, 4, BLOCK_16X16, intrabc).unwrap(); // covers (8..12, 4..8): the left neighbours
        g.store_luma(4, 8, BLOCK_8X8, plain).unwrap();
        let n = Neighbours::new(&GEOM, 8, 8, 4, 4); // (11,7) inside intrabc, (7,11) undecoded
        assert_eq!(g.intrabc_ctx(&n), 1);
        assert_eq!(g.morph_ctx(&n), 1);
        assert_eq!(g.fsc_ctx_intra(&n), 1);
        assert_eq!((g.mrl_ctx(&n), g.mrl_sec_ctx(&n)), (1, 1));
        assert_eq!(g.dip_ctx(&n), 1);
        assert_eq!(g.skip_ctx(&n), 1);
        let empty = BlockGrid::new(64, 64).unwrap();
        assert_eq!((empty.intrabc_ctx(&n), empty.skip_ctx(&n)), (0, 0));
    }

    #[test]
    fn chroma_cfl_context_needs_availability() {
        let mut g = BlockGrid::new(32, 32).unwrap();
        g.store_chroma(4, 4, BLOCK_16X16, ChromaInfo { uv_smooth: false, uv_cfl: true }).unwrap();
        assert_eq!(g.is_cfl_ctx(6, 4, true, false), 1); // above (5,4) is in the block
        assert_eq!(g.is_cfl_ctx(4, 6, false, true), 1); // left (4,5)
        assert_eq!(g.is_cfl_ctx(6, 6, true, true), 2);
        assert_eq!(g.is_cfl_ctx(6, 6, false, false), 0);
        assert_eq!(g.is_cfl_ctx(0, 0, true, true), 0);
    }

    #[test]
    fn storing_is_clipped_and_bounded() {
        let mut g = BlockGrid::new(6, 6).unwrap();
        g.store_luma(4, 4, BLOCK_16X16, BlockInfo::default()).unwrap();
        assert!(g.luma(5, 5).is_some());
        assert!(g.luma(6, 6).is_none());
        assert!(g.store_luma(0, 0, 200, BlockInfo::default()).is_err());
        assert!(BlockGrid::new(0, 5).is_err());
        assert!(BlockGrid::new(u32::MAX, u32::MAX).is_err());
    }
}
