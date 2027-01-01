//! Tile and block state of the decoder (spec § 5.20.2, § 5.20.4): the above/left context
//! arrays, the block-size grids the partition syntax reads, and the `BlockDecoded` flags.
//!
//! The per-block mode info that later steps need (modes, skip flags, palette sizes) is added
//! next to the syntax that reads it; this module holds what the tile loop itself owns.

use crate::block_tables::{BLOCK_256X256, BLOCK_INVALID, NUM_4X4_HIGH, NUM_4X4_WIDE};
use crate::partition::PartitionNeighbours;
use crate::{Error, Result};

/// Upper bound on the mode-info cells of one frame (`MiRows * MiCols`), so hostile headers
/// cannot make the grids allocate without limit (R2.4). 8192x8192 luma samples.
pub const MAX_MI_CELLS: u64 = 2048 * 2048;

/// `clear_above_context` and `clear_left_context` state plus the block-size grids.
#[derive(Clone, Debug)]
pub struct TileState {
    mi_rows: u32,
    mi_cols: u32,
    /// `MiSizes[ planeStart ][ r ][ c ]`, row-major over the frame.
    mi_sizes: [Vec<u8>; 2],
    /// `AboveMiSizes[ planeStart ][ c ]`, `numSbs * sbSize4` entries.
    above_mi_sizes: [Vec<u8>; 2],
    /// `LeftMiSizes[ planeStart ][ r ]`.
    left_mi_sizes: [Vec<u8>; 2],
    /// `LumaPartitions[ r ][ c ]`; `BLOCK_INVALID` where not written.
    luma_partitions: Vec<u8>,
    /// `ChromaPartitionKnown[ r ][ c ]`.
    chroma_known: Vec<bool>,
    /// `AboveLevelContext`, `AboveDcContext` per plane.
    pub above_level: [Vec<u8>; 3],
    pub above_dc: [Vec<u8>; 3],
    /// `LeftLevelContext`, `LeftDcContext` per plane.
    pub left_level: [Vec<u8>; 3],
    pub left_dc: [Vec<u8>; 3],
    /// `AboveSegPredContext`, `LeftSegPredContext`.
    pub above_seg_pred: Vec<u8>,
    pub left_seg_pred: Vec<u8>,
    sb_size4: u32,
}

fn round_up(n: u32, unit: u32) -> Result<usize> {
    let units = n.checked_add(unit - 1).ok_or(Error::Invalid("frame size"))? / unit;
    usize::try_from(units.checked_mul(unit).ok_or(Error::Invalid("frame size"))?).map_err(|_| Error::Invalid("frame size"))
}

impl TileState {
    /// State for a frame of `mi_rows` x `mi_cols` units and a superblock of `sb_size4` units.
    pub fn new(mi_rows: u32, mi_cols: u32, sb_size4: u32) -> Result<Self> {
        if mi_rows == 0 || mi_cols == 0 || sb_size4 == 0 || u64::from(mi_rows) * u64::from(mi_cols) > MAX_MI_CELLS {
            return Err(Error::Invalid("mode info grid size"));
        }
        let cells = usize::try_from(u64::from(mi_rows) * u64::from(mi_cols)).map_err(|_| Error::Invalid("mode info grid size"))?;
        let above_len = round_up(mi_cols, sb_size4)?;
        let left_len = round_up(mi_rows, sb_size4)?;
        let (cols, rows) = (usize::try_from(mi_cols).map_err(|_| Error::Invalid("mi cols"))?, usize::try_from(mi_rows).map_err(|_| Error::Invalid("mi rows"))?);
        let mut s = TileState {
            mi_rows,
            mi_cols,
            mi_sizes: [vec![BLOCK_256X256; cells], vec![BLOCK_256X256; cells]],
            above_mi_sizes: [vec![BLOCK_256X256; above_len], vec![BLOCK_256X256; above_len]],
            left_mi_sizes: [vec![BLOCK_256X256; left_len], vec![BLOCK_256X256; left_len]],
            luma_partitions: vec![BLOCK_INVALID; cells],
            chroma_known: vec![false; cells],
            above_level: std::array::from_fn(|_| vec![0; cols]),
            above_dc: std::array::from_fn(|_| vec![0; cols]),
            left_level: std::array::from_fn(|_| vec![0; rows]),
            left_dc: std::array::from_fn(|_| vec![0; rows]),
            above_seg_pred: vec![0; cols],
            left_seg_pred: vec![0; rows],
            sb_size4,
        };
        s.clear_above_context();
        s.clear_left_context();
        Ok(s)
    }

    /// `clear_above_context()` (§ 6.19.2.1): level, DC and segment-prediction contexts to 0,
    /// `AboveMiSizes` to `BLOCK_256X256`.
    pub fn clear_above_context(&mut self) {
        for plane in self.above_level.iter_mut().chain(self.above_dc.iter_mut()) {
            plane.fill(0);
        }
        self.above_seg_pred.fill(0);
        for a in &mut self.above_mi_sizes {
            a.fill(BLOCK_256X256);
        }
    }

    /// `clear_left_context()`; the warp and reference-MV banks are not part of this state yet.
    pub fn clear_left_context(&mut self) {
        for plane in self.left_level.iter_mut().chain(self.left_dc.iter_mut()) {
            plane.fill(0);
        }
        self.left_seg_pred.fill(0);
        for a in &mut self.left_mi_sizes {
            a.fill(BLOCK_256X256);
        }
    }

    fn cell(&self, r: u32, c: u32) -> Option<usize> {
        if r >= self.mi_rows || c >= self.mi_cols {
            return None;
        }
        usize::try_from(u64::from(r) * u64::from(self.mi_cols) + u64::from(c)).ok()
    }

    /// The mode-info size of one block's writes (`MiSizes`, `LeftMiSizes`, `AboveMiSizes` for
    /// `plane_start` 0 or 1) over `bw4` x `bh4` units at (`r`, `c`); units outside the frame are
    /// not stored.
    pub fn store_block_size(&mut self, plane_start: usize, r: u32, c: u32, mi_size: u8) -> Result<()> {
        let i = usize::from(mi_size);
        let (w, h) =
            (u32::from(*NUM_4X4_WIDE.get(i).ok_or(Error::Invalid("block size"))?), u32::from(*NUM_4X4_HIGH.get(i).ok_or(Error::Invalid("block size"))?));
        let ps = plane_start.min(1);
        for y in 0..h {
            if let Some(l) = self.left_mi_sizes[ps].get_mut(usize::try_from(r.saturating_add(y)).unwrap_or(usize::MAX)) {
                *l = mi_size;
            }
            for x in 0..w {
                if let Some(a) = self.above_mi_sizes[ps].get_mut(usize::try_from(c.saturating_add(x)).unwrap_or(usize::MAX)) {
                    *a = mi_size;
                }
                if let Some(k) = self.cell(r.saturating_add(y), c.saturating_add(x)) {
                    self.mi_sizes[ps][k] = mi_size;
                }
            }
        }
        Ok(())
    }

    /// `LumaPartitions[ r ][ c ] = partition`.
    pub fn set_luma_partition(&mut self, r: u32, c: u32, partition: u8) {
        if let Some(k) = self.cell(r, c) {
            self.luma_partitions[k] = partition;
        }
    }

    /// `ChromaPartitionKnown[ r ][ c ] = known`.
    pub fn set_chroma_partition_known(&mut self, r: u32, c: u32, known: bool) {
        if let Some(k) = self.cell(r, c) {
            self.chroma_known[k] = known;
        }
    }

    /// The superblock size in 4x4 units.
    pub fn sb_size4(&self) -> u32 {
        self.sb_size4
    }
}

impl PartitionNeighbours for TileState {
    fn above_mi_size(&self, plane_start: usize, c: u32) -> u8 {
        usize::try_from(c).ok().and_then(|i| self.above_mi_sizes[plane_start.min(1)].get(i)).copied().unwrap_or(BLOCK_256X256)
    }

    fn left_mi_size(&self, plane_start: usize, r: u32) -> u8 {
        usize::try_from(r).ok().and_then(|i| self.left_mi_sizes[plane_start.min(1)].get(i)).copied().unwrap_or(BLOCK_256X256)
    }

    fn mi_size(&self, plane_start: usize, r: u32, c: u32) -> u8 {
        self.cell(r, c).map_or(BLOCK_256X256, |k| self.mi_sizes[plane_start.min(1)][k])
    }

    fn forced_chroma_partition(&self, r: u32, c: u32) -> Option<u8> {
        let k = self.cell(r, c)?;
        (self.chroma_known[k] && self.luma_partitions[k] != BLOCK_INVALID).then_some(self.luma_partitions[k])
    }
}

/// `BlockDecoded[ plane ][ y ][ x ]` for one superblock, `y` and `x` from -1 (§ 5.20.2.3).
#[derive(Clone, Debug)]
pub struct BlockDecoded {
    planes: Vec<Vec<bool>>,
    /// Row stride per plane.
    stride: Vec<usize>,
    rows: Vec<usize>,
}

impl BlockDecoded {
    /// `clear_block_decoded_flags( r, c, sbSize4 )` for the superblock at (`r`, `c`) of a tile
    /// that ends at `mi_row_end` / `mi_col_end`.
    pub fn cleared(r: u32, c: u32, sb_size4: u32, (mi_row_end, mi_col_end): (u32, u32), (sub_x, sub_y): (u32, u32), num_planes: usize) -> Result<Self> {
        if sb_size4 == 0 || sb_size4 > 64 || num_planes == 0 || num_planes > 3 || sub_x > 1 || sub_y > 1 {
            return Err(Error::Invalid("block decoded parameters"));
        }
        let (mut planes, mut stride, mut rows) = (Vec::new(), Vec::new(), Vec::new());
        for plane in 0..num_planes {
            let (sx, sy) = if plane > 0 { (sub_x, sub_y) } else { (0, 0) };
            let sb_width4 = i64::from(mi_col_end.saturating_sub(c) >> sx);
            let sb_height4 = i64::from(mi_row_end.saturating_sub(r) >> sy);
            let y_max = i64::from(sb_size4 >> sy);
            let x_max = i64::from((2 * sb_size4) >> sx);
            let (w, h) = (usize::try_from(x_max + 2).map_err(|_| Error::Invalid("sb"))?, usize::try_from(y_max + 2).map_err(|_| Error::Invalid("sb"))?);
            let mut v = vec![false; w * h];
            for y in -1..=y_max {
                for x in -1..=x_max {
                    let on = (y < 0 && x < sb_width4) || (x < 0 && y < sb_height4);
                    v[usize::try_from((y + 1) * (x_max + 2) + x + 1).map_err(|_| Error::Invalid("sb"))?] = on;
                }
            }
            // BlockDecoded[ plane ][ sbSize4 >> subY ][ -1 ] = 0
            v[usize::try_from((y_max + 1) * (x_max + 2)).map_err(|_| Error::Invalid("sb"))?] = false;
            planes.push(v);
            stride.push(w);
            rows.push(h);
        }
        Ok(BlockDecoded { planes, stride, rows })
    }

    fn index(&self, plane: usize, y: i32, x: i32) -> Option<usize> {
        let (row, col) = (usize::try_from(y.checked_add(1)?).ok()?, usize::try_from(x.checked_add(1)?).ok()?);
        (row < *self.rows.get(plane)? && col < *self.stride.get(plane)?).then(|| row * self.stride[plane] + col)
    }

    /// `BlockDecoded[ plane ][ y ][ x ]`; positions outside the stored window read as 0.
    pub fn get(&self, plane: usize, y: i32, x: i32) -> bool {
        self.index(plane, y, x).and_then(|i| self.planes.get(plane)?.get(i)).copied().unwrap_or(false)
    }

    /// Mark a decoded block: `BlockDecoded[ plane ][ y ][ x ] = 1` over `h4` x `w4` units.
    pub fn mark(&mut self, plane: usize, y: i32, x: i32, h4: u32, w4: u32) {
        for dy in 0..i32::try_from(h4).unwrap_or(0) {
            for dx in 0..i32::try_from(w4).unwrap_or(0) {
                if let Some(i) = self.index(plane, y.saturating_add(dy), x.saturating_add(dx))
                    && let Some(v) = self.planes.get_mut(plane).and_then(|p| p.get_mut(i))
                {
                    *v = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_16X16, BLOCK_64X64};

    #[test]
    fn contexts_start_at_the_largest_block() {
        let s = TileState::new(20, 30, 16).unwrap();
        assert_eq!(s.above_mi_size(0, 31), BLOCK_256X256);
        assert_eq!(s.left_mi_size(1, 31), BLOCK_256X256);
        assert_eq!(s.mi_size(0, 3, 3), BLOCK_256X256);
        // padded up to whole superblocks
        assert_eq!(s.above_mi_sizes[0].len(), 32);
        assert_eq!(s.left_mi_sizes[0].len(), 32);
    }

    #[test]
    fn stores_and_clears_block_sizes() {
        let mut s = TileState::new(20, 30, 16).unwrap();
        s.store_block_size(0, 4, 8, BLOCK_16X16).unwrap();
        assert_eq!(s.mi_size(0, 7, 11), BLOCK_16X16);
        assert_eq!(s.mi_size(0, 8, 11), BLOCK_256X256);
        assert_eq!(s.above_mi_size(0, 11), BLOCK_16X16);
        assert_eq!(s.left_mi_size(0, 7), BLOCK_16X16);
        assert_eq!(s.above_mi_size(1, 11), BLOCK_256X256);
        s.clear_above_context();
        assert_eq!(s.above_mi_size(0, 11), BLOCK_256X256);
        assert_eq!(s.left_mi_size(0, 7), BLOCK_16X16);
        s.clear_left_context();
        assert_eq!(s.left_mi_size(0, 7), BLOCK_256X256);
    }

    #[test]
    fn blocks_past_the_frame_edge_are_clipped() {
        let mut s = TileState::new(8, 8, 16).unwrap();
        s.store_block_size(0, 4, 4, BLOCK_64X64).unwrap();
        assert_eq!(s.mi_size(0, 7, 7), BLOCK_64X64);
        assert_eq!(s.mi_size(0, 8, 8), BLOCK_256X256);
        assert!(s.store_block_size(0, 0, 0, 200).is_err());
    }

    #[test]
    fn forced_chroma_partition_needs_both_arrays() {
        let mut s = TileState::new(16, 16, 16).unwrap();
        assert_eq!(s.forced_chroma_partition(0, 0), None);
        s.set_luma_partition(0, 0, 3);
        assert_eq!(s.forced_chroma_partition(0, 0), None);
        s.set_chroma_partition_known(0, 0, true);
        assert_eq!(s.forced_chroma_partition(0, 0), Some(3));
    }

    #[test]
    fn hostile_sizes_are_rejected() {
        assert!(TileState::new(0, 10, 16).is_err());
        assert!(TileState::new(u32::MAX, u32::MAX, 16).is_err());
        assert!(TileState::new(10, 10, 0).is_err());
        assert!(BlockDecoded::cleared(0, 0, 0, (8, 8), (1, 1), 3).is_err());
    }

    #[test]
    fn block_decoded_flags_follow_the_spec() {
        // first superblock of a 32x32-unit tile, 16-unit superblock, 4:2:0
        let mut b = BlockDecoded::cleared(0, 0, 16, (32, 32), (1, 1), 3).unwrap();
        // above row: set while x < sbWidth4 (32 luma)
        assert!(b.get(0, -1, -1));
        assert!(b.get(0, -1, 31));
        assert!(!b.get(0, -1, 32));
        // left column set while y < sbHeight4
        assert!(b.get(0, 15, -1));
        assert!(!b.get(0, 0, 0));
        // the cell below the left column of the superblock is forced to 0
        assert!(!b.get(0, 16, -1));
        // chroma: 8 units per side
        assert!(b.get(1, -1, 15));
        assert!(!b.get(1, -1, 16));
        assert!(!b.get(1, 8, -1));
        b.mark(0, 0, 0, 4, 4);
        assert!(b.get(0, 3, 3));
        assert!(!b.get(0, 4, 4));
        assert!(!b.get(0, 100, 100));
    }

    #[test]
    fn tile_edge_limits_the_above_row() {
        // a tile that ends 10 units after the superblock start
        let b = BlockDecoded::cleared(0, 0, 16, (10, 10), (1, 1), 1).unwrap();
        assert!(b.get(0, -1, 9));
        assert!(!b.get(0, -1, 10));
        assert!(b.get(0, 9, -1));
        assert!(!b.get(0, 10, -1));
    }
}
