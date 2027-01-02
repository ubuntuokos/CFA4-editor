//! The per-block mode info that later blocks read as context (spec § 5.20.4.1 `decode_block`
//! stores, § 5.20.4 `add_neighbor`, § 8.3.2 context derivations, § 5.20.8.1 `get_palette_cache`):
//! the neighbour positions `NPos` / `NPosBuf`, the luma and chroma cell grids, and the context
//! sums the mode-info syntax needs. Intra frames only: the inter-only arrays (`Mvs`,
//! `InterpFilters`, `CompGroupIdxs`, warp parameters and so on) are not stored here.
//!
//! The grids are sized `MiRows x MiCols` from the frame header (bounded by
//! [`crate::tile_state::MAX_MI_CELLS`]) and every access is a checked `get`.

use crate::palette_dip::PALETTE_COLORS;
use crate::tile_state::MAX_MI_CELLS;
use crate::{Error, Result};

/// The tile rectangle `is_inside` tests against (in 4x4 units).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileBounds {
    pub mi_row_start: u32,
    pub mi_row_end: u32,
    pub mi_col_start: u32,
    pub mi_col_end: u32,
}

impl TileBounds {
    /// `is_inside( r, c )`.
    pub fn is_inside(&self, r: i64, c: i64) -> bool {
        c >= i64::from(self.mi_col_start) && c < i64::from(self.mi_col_end) && r >= i64::from(self.mi_row_start) && r < i64::from(self.mi_row_end)
    }
}

/// `NPos` (same superblock row only) and `NPosBuf` (may reach the superblock row above).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Neighbours {
    pos: [(u32, u32); 2],
    n: usize,
    buf: [(u32, u32); 2],
    n_buf: usize,
}

impl Neighbours {
    /// The four `add_neighbor` calls of `decode_block`. `sb_width_log2` is `Mi_Width_Log2[ SbSize ]`.
    pub fn new(bounds: &TileBounds, mi_row: u32, mi_col: u32, bw4: u32, bh4: u32, sb_width_log2: u32) -> Self {
        let mut nb = Neighbours { pos: [(0, 0); 2], n: 0, buf: [(0, 0); 2], n_buf: 0 };
        let (r, c) = (i64::from(mi_row), i64::from(mi_col));
        let (bw, bh) = (i64::from(bw4), i64::from(bh4));
        for (nr, nc) in [(r + bh - 1, c - 1), (r - 1, c + bw - 1), (r, c - 1), (r - 1, c)] {
            let above_sb_boundary = (r >> sb_width_log2) != (nr >> sb_width_log2);
            if !bounds.is_inside(nr, nc) {
                continue;
            }
            // `is_inside` holds, so both are non-negative and fit in u32.
            let (Ok(ur), Ok(uc)) = (u32::try_from(nr), u32::try_from(nc)) else { continue };
            if nb.n < 2 && !above_sb_boundary {
                nb.pos[nb.n] = (ur, uc);
                nb.n += 1;
            }
            if nb.n_buf < 2 {
                nb.buf[nb.n_buf] = (ur, uc);
                nb.n_buf += 1;
            }
        }
        nb
    }

    /// `NPos[ 0..NNum ]`.
    pub fn pos(&self) -> &[(u32, u32)] {
        &self.pos[..self.n]
    }

    /// `NPosBuf[ 0..NNumBuf ]`.
    pub fn pos_buf(&self) -> &[(u32, u32)] {
        &self.buf[..self.n_buf]
    }
}

/// The luma-plane data `decode_block` stores for every 4x4 unit of the block (`PlaneStart == 0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LumaCell {
    /// `IntraJointModes`.
    pub joint_mode: u8,
    /// `YModes`.
    pub y_mode: u8,
    /// `AngleDeltaYs`.
    pub angle_delta_y: i8,
    /// `IsInters` (intra block copy in an intra frame).
    pub is_inter: bool,
    /// `Skips`.
    pub skip: bool,
    /// `FscModes`.
    pub fsc_mode: bool,
    /// `UsesMrls`: 0, 1 (`mrl_index > 0`) or 2 (`mrl_sec_index` set).
    pub uses_mrl: u8,
    /// `UseDip`.
    pub use_dip: bool,
    /// `MorphPreds`.
    pub morph_pred: bool,
    /// `SegmentIds`.
    pub segment_id: u8,
}

/// `IBCCoded`-independent chroma data (`UVCfls`) per 4x4 chroma unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ChromaCell {
    uv_cfl: bool,
}

/// The mode-info grids of one frame.
#[derive(Clone, Debug)]
pub struct BlockGrid {
    mi_rows: u32,
    mi_cols: u32,
    luma: Vec<LumaCell>,
    chroma: Vec<ChromaCell>,
    /// `PaletteSizes`.
    palette_size: Vec<u8>,
    /// `PaletteColors`: `PALETTE_COLORS` entries per 4x4 unit.
    palette_colors: Vec<u16>,
}

impl BlockGrid {
    pub fn new(mi_rows: u32, mi_cols: u32) -> Result<Self> {
        if mi_rows == 0 || mi_cols == 0 || u64::from(mi_rows) * u64::from(mi_cols) > MAX_MI_CELLS {
            return Err(Error::Invalid("block grid size"));
        }
        let cells = usize::try_from(u64::from(mi_rows) * u64::from(mi_cols)).map_err(|_| Error::Invalid("block grid size"))?;
        Ok(BlockGrid {
            mi_rows,
            mi_cols,
            luma: vec![LumaCell::default(); cells],
            chroma: vec![ChromaCell::default(); cells],
            palette_size: vec![0; cells],
            palette_colors: vec![0; cells * PALETTE_COLORS],
        })
    }

    fn idx(&self, r: u32, c: u32) -> Option<usize> {
        if r < self.mi_rows && c < self.mi_cols { usize::try_from(u64::from(r) * u64::from(self.mi_cols) + u64::from(c)).ok() } else { None }
    }

    /// The luma cell at (`r`, `c`); `None` outside the frame.
    pub fn luma(&self, r: u32, c: u32) -> Option<&LumaCell> {
        self.idx(r, c).and_then(|i| self.luma.get(i))
    }

    /// `PaletteSizes[ r ][ c ]` (0 outside the frame).
    pub fn palette_size(&self, r: u32, c: u32) -> usize {
        self.idx(r, c).and_then(|i| self.palette_size.get(i)).map_or(0, |&n| usize::from(n))
    }

    /// `PaletteColors[ r ][ c ][ 0..PaletteSizes ]`.
    pub fn palette_colors(&self, r: u32, c: u32) -> &[u16] {
        let n = self.palette_size(r, c);
        self.idx(r, c).and_then(|i| self.palette_colors.get(i * PALETTE_COLORS..i * PALETTE_COLORS + n)).unwrap_or(&[])
    }

    /// The luma stores of `decode_block` for a block of `bw4` x `bh4` units at (`r`, `c`);
    /// units outside the frame are skipped. `palette` is `palette_colors_y` (at most `PALETTE_COLORS`).
    pub fn store_luma(&mut self, r: u32, c: u32, bw4: u32, bh4: u32, cell: &LumaCell, palette: &[u16]) -> Result<()> {
        if palette.len() > PALETTE_COLORS {
            return Err(Error::Invalid("palette size"));
        }
        for y in 0..bh4 {
            for x in 0..bw4 {
                let (Some(rr), Some(cc)) = (r.checked_add(y), c.checked_add(x)) else { continue };
                let Some(i) = self.idx(rr, cc) else { continue };
                if let Some(slot) = self.luma.get_mut(i) {
                    *slot = *cell;
                }
                if let Some(slot) = self.palette_size.get_mut(i) {
                    *slot = palette.len() as u8;
                }
                if let Some(dst) = self.palette_colors.get_mut(i * PALETTE_COLORS..i * PALETTE_COLORS + palette.len()) {
                    dst.copy_from_slice(palette);
                }
            }
        }
        Ok(())
    }

    /// The chroma stores of `decode_block` (`UVCfls`) for `ChromaMiSize` units at
    /// (`chroma_mi_row`, `chroma_mi_col`).
    pub fn store_chroma(&mut self, chroma_mi_row: u32, chroma_mi_col: u32, w4: u32, h4: u32, uv_cfl: bool) {
        for y in 0..h4 {
            for x in 0..w4 {
                let (Some(rr), Some(cc)) = (chroma_mi_row.checked_add(y), chroma_mi_col.checked_add(x)) else { continue };
                if let Some(slot) = self.idx(rr, cc).and_then(|i| self.chroma.get_mut(i)) {
                    slot.uv_cfl = uv_cfl;
                }
            }
        }
    }

    fn sum(&self, nb: &[(u32, u32)], f: impl Fn(&LumaCell) -> usize) -> usize {
        nb.iter().filter_map(|&(r, c)| self.luma(r, c)).map(f).sum()
    }

    /// `use_intrabc` context: neighbours in `NPos` that used intra block copy.
    pub fn intrabc_ctx(&self, nb: &Neighbours) -> usize {
        self.sum(nb.pos(), |c| usize::from(c.is_inter))
    }

    /// `morph_pred` context.
    pub fn morph_ctx(&self, nb: &Neighbours) -> usize {
        self.sum(nb.pos(), |c| usize::from(c.morph_pred))
    }

    /// `skip_flag` context input: the sum of `Skips` over `NPosBuf`.
    pub fn skip_sum(&self, nb: &Neighbours) -> usize {
        self.sum(nb.pos_buf(), |c| usize::from(c.skip))
    }

    /// `fsc_mode` context for an intra frame: the sum of `FscModes` over `NPos`.
    pub fn fsc_ctx(&self, nb: &Neighbours) -> usize {
        self.sum(nb.pos(), |c| usize::from(c.fsc_mode))
    }

    /// `mrl_index` context.
    pub fn mrl_ctx(&self, nb: &Neighbours) -> usize {
        self.sum(nb.pos(), |c| usize::from(c.uses_mrl > 0))
    }

    /// `mrl_sec_index` context.
    pub fn mrl_sec_ctx(&self, nb: &Neighbours) -> usize {
        self.sum(nb.pos(), |c| usize::from(c.uses_mrl == 2))
    }

    /// `use_dip` context (the sum of `UseDip` over `NPos`).
    pub fn dip_ctx(&self, nb: &Neighbours) -> usize {
        self.sum(nb.pos(), |c| usize::from(c.use_dip))
    }

    /// `get_joint_mode( 0 )` (left, bottom row of the block) and `get_joint_mode( 1 )` (above,
    /// right column); `DC_PRED` when outside the tile.
    pub fn joint_modes(&self, bounds: &TileBounds, mi_row: u32, mi_col: u32, bw4: u32, bh4: u32) -> [u8; 2] {
        let get = |r: i64, c: i64| -> u8 {
            if !bounds.is_inside(r, c) {
                return crate::intra_mode::DC_PRED;
            }
            match (u32::try_from(r), u32::try_from(c)) {
                (Ok(r), Ok(c)) => self.luma(r, c).map_or(crate::intra_mode::DC_PRED, |l| l.joint_mode),
                _ => crate::intra_mode::DC_PRED,
            }
        };
        let (r, c) = (i64::from(mi_row), i64::from(mi_col));
        [get(r + i64::from(bh4) - 1, c - 1), get(r - 1, c + i64::from(bw4) - 1)]
    }

    /// `is_cfl` context: the chroma neighbours above and left that used `UV_CFL_PRED`.
    pub fn is_cfl_ctx(&self, chroma_mi_row: u32, chroma_mi_col: u32, avail_u_chroma: bool, avail_l_chroma: bool) -> usize {
        let at = |r: u32, c: u32| self.idx(r, c).and_then(|i| self.chroma.get(i)).is_some_and(|x| x.uv_cfl);
        let above = avail_u_chroma && chroma_mi_row.checked_sub(1).is_some_and(|r| at(r, chroma_mi_col));
        let left = avail_l_chroma && chroma_mi_col.checked_sub(1).is_some_and(|c| at(chroma_mi_row, c));
        usize::from(above) + usize::from(left)
    }

    /// `get_palette_cache()`: the above and left palettes interleaved, above first. The above
    /// palette counts only when the block does not start a 64-row unit.
    pub fn palette_cache(&self, mi_row: u32, mi_col: u32, avail_l: bool) -> Vec<u16> {
        let above: &[u16] = if (u64::from(mi_row) * 4) % 64 != 0 && mi_row > 0 { self.palette_colors(mi_row - 1, mi_col) } else { &[] };
        let left: &[u16] = if avail_l && mi_col > 0 { self.palette_colors(mi_row, mi_col - 1) } else { &[] };
        let mut out = Vec::with_capacity(above.len() + left.len());
        let (mut a, mut l) = (0, 0);
        while a < above.len() || l < left.len() {
            if let Some(&v) = above.get(a) {
                out.push(v);
                a += 1;
            }
            if let Some(&v) = left.get(l) {
                out.push(v);
                l += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> TileBounds {
        TileBounds { mi_row_start: 0, mi_row_end: 32, mi_col_start: 0, mi_col_end: 32 }
    }

    #[test]
    fn neighbours_follow_the_add_neighbor_order_and_superblock_rule() {
        // 8x8 block at (20, 16) in a 64x64 superblock (Mi_Width_Log2 = 4): all four neighbours inside.
        let nb = Neighbours::new(&bounds(), 20, 16, 2, 2, 4);
        assert_eq!(nb.pos(), &[(21, 15), (19, 17)]);
        assert_eq!(nb.pos_buf(), &[(21, 15), (19, 17)]);
        // Tile corner: nothing inside.
        let nb = Neighbours::new(&bounds(), 0, 0, 2, 2, 4);
        assert!(nb.pos().is_empty() && nb.pos_buf().is_empty());
    }

    #[test]
    fn above_neighbours_across_the_superblock_row_leave_npos() {
        let nb = Neighbours::new(&bounds(), 16, 20, 2, 2, 4);
        // (r + bh - 1, c - 1) = (17, 19) left, (r - 1, c + bw - 1) = (15, 21) above is in the row above.
        assert_eq!(nb.pos(), &[(17, 19), (16, 19)]);
        assert_eq!(nb.pos_buf(), &[(17, 19), (15, 21)]);
    }

    #[test]
    fn stores_and_context_sums() {
        let mut g = BlockGrid::new(32, 32).unwrap();
        let cell = LumaCell { is_inter: true, skip: true, fsc_mode: true, uses_mrl: 2, use_dip: true, morph_pred: true, joint_mode: 7, ..LumaCell::default() };
        g.store_luma(20, 14, 2, 4, &cell, &[5, 6, 7]).unwrap();
        let nb = Neighbours::new(&bounds(), 20, 16, 2, 2, 4);
        assert_eq!(nb.pos(), &[(21, 15), (19, 17)]);
        // Only the left neighbour was stored so far.
        assert_eq!(g.intrabc_ctx(&nb), 1);
        g.store_luma(19, 17, 1, 1, &cell, &[]).unwrap();
        assert_eq!(g.intrabc_ctx(&nb), 2);
        assert_eq!(g.morph_ctx(&nb), 2);
        assert_eq!(g.skip_sum(&nb), 2);
        assert_eq!(g.fsc_ctx(&nb), 2);
        assert_eq!(g.mrl_ctx(&nb), 2);
        assert_eq!(g.mrl_sec_ctx(&nb), 2);
        assert_eq!(g.dip_ctx(&nb), 2);
        assert_eq!(g.joint_modes(&bounds(), 20, 16, 2, 2), [7, 7]);
        assert_eq!(g.joint_modes(&bounds(), 0, 0, 2, 2), [crate::intra_mode::DC_PRED; 2]);
        assert_eq!(g.palette_colors(21, 15), &[5, 6, 7]);
        assert_eq!(g.palette_size(0, 0), 0);
    }

    #[test]
    fn palette_cache_interleaves_above_then_left() {
        let mut g = BlockGrid::new(32, 32).unwrap();
        let cell = LumaCell::default();
        g.store_luma(17, 20, 1, 1, &cell, &[1, 2, 3]).unwrap(); // above of (18, 20)
        g.store_luma(18, 19, 1, 1, &cell, &[10, 20]).unwrap(); // left of (18, 20)
        assert_eq!(g.palette_cache(18, 20, true), vec![1, 10, 2, 20, 3]);
        assert_eq!(g.palette_cache(18, 20, false), vec![1, 2, 3]);
        // Row 16 starts a 64-row unit: the above palette is ignored.
        g.store_luma(15, 20, 1, 1, &cell, &[9]).unwrap();
        assert_eq!(g.palette_cache(16, 20, false), Vec::<u16>::new());
    }

    #[test]
    fn is_cfl_context_counts_available_chroma_neighbours() {
        let mut g = BlockGrid::new(32, 32).unwrap();
        g.store_chroma(9, 10, 1, 1, true);
        g.store_chroma(10, 9, 1, 1, true);
        assert_eq!(g.is_cfl_ctx(10, 10, true, true), 2);
        assert_eq!(g.is_cfl_ctx(10, 10, false, true), 1);
        assert_eq!(g.is_cfl_ctx(0, 0, true, true), 0);
    }

    #[test]
    fn hostile_sizes_and_positions_never_panic() {
        assert!(BlockGrid::new(0, 4).is_err());
        assert!(BlockGrid::new(u32::MAX, u32::MAX).is_err());
        let mut g = BlockGrid::new(4, 4).unwrap();
        assert!(g.store_luma(3, 3, 100, 100, &LumaCell::default(), &[0; 9]).is_err());
        g.store_luma(3, 3, 100, 100, &LumaCell { skip: true, ..LumaCell::default() }, &[1]).unwrap();
        assert!(g.luma(3, 3).is_some_and(|c| c.skip));
        g.store_luma(u32::MAX, u32::MAX, 5, 5, &LumaCell::default(), &[]).unwrap();
        g.store_chroma(u32::MAX, 0, 3, 3, true);
        assert!(g.luma(4, 0).is_none());
        assert_eq!(g.palette_colors(99, 99), &[] as &[u16]);
        let _ = g.palette_cache(0, 0, true);
        let nb = Neighbours::new(&TileBounds { mi_row_start: 0, mi_row_end: 4, mi_col_start: 0, mi_col_end: 4 }, u32::MAX, u32::MAX, u32::MAX, u32::MAX, 63);
        assert!(nb.pos().len() <= 2);
    }
}
