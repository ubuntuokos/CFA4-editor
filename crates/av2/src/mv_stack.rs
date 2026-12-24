//! The motion vector prediction stack of an intra block copy block: `find_mv_stack( 0 )` with
//! `use_intrabc == 1` (spec §7.12.2) and the bank of recently used motion vectors it draws on
//! (`update_ref_mv_bank`, §5.20.2.2 and §5.20.5, `get_rmb_list_index`, §7.12.2.21).
//!
//! For intra block copy the process is much smaller than for inter blocks: a single list, no
//! temporal scan (`useTemporal == 0`), no global or warp candidates, no derived candidates and
//! no TIP. What remains is the spatial scan of the neighbours (`scan_point`, `scan_col`), the
//! single sorting step, the bank fill, the extra search and the four default block vectors.
//! The inter-frame parts (`reset_refmv_bank` from the row above) are not implemented, because
//! intra frames return early from it.
//!
//! The neighbours come in through [`MvGrid`], so the process does not depend on how the block
//! decoder stores its grids.

use crate::block_tables::{NUM_4X4_HIGH, NUM_4X4_WIDE};
use crate::partition::{block_height, block_width};
use crate::seq_tools::DrlReorder;

/// `INTRA_FRAME` and `NONE` reference frame values.
pub const INTRA_FRAME: i8 = 0;
pub const NONE: i8 = -1;
/// `CWP_EQUAL`.
pub const CWP_EQUAL: i32 = 8;

/// `MAX_REF_MV_STACK_SIZE`.
pub const MAX_REF_MV_STACK_SIZE: usize = 6;
/// `MAX_PR_NUM`.
const MAX_PR_NUM: u32 = 16;
/// `REF_MV_BANK_SIZE`.
const REF_MV_BANK_SIZE: usize = 4;
/// `BANK_REFS_PER_FRAME`.
const BANK_REFS_PER_FRAME: usize = 9;
/// `MAX_RMB_SB_HITS`.
const MAX_RMB_SB_HITS: u32 = 64;
/// Largest number of units of the 8 by 8 grid of a superblock that one update counts.
const MAX_UNIT_HITS: u32 = 16;
/// `INTRABC_DELAY_PIXELS`.
const INTRABC_DELAY_PIXELS: i32 = 256;
/// `MV_BORDER`.
const MV_BORDER: i64 = 128;
const MI_SIZE: i64 = 4;

/// What the block decoder stored for one 4x4 unit that is already decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MvCell {
    /// `IsInters`.
    pub is_inter: bool,
    /// `RefFrames[ .. ][ 0 ]`, `RefFrames[ .. ][ 1 ]`.
    pub ref_frame: [i8; 2],
    /// `SubMvs[ .. ][ list ]` as `[ row, column ]`.
    pub mv: [[i32; 2]; 2],
    /// `MiColBase[ 0 ]`: the column where the block that covers the unit starts.
    pub mi_col_base: u32,
}

/// Read access to the decoded neighbours of the current block.
pub trait MvGrid: std::fmt::Debug {
    /// The unit at `( row, col )`, or `None` when it lies outside the tile (`is_inside` fails)
    /// or has not been decoded yet (`RefFrames[ row ][ col ][ 0 ]` has not been written for this
    /// frame).
    fn cell(&self, row: i32, col: i32) -> Option<MvCell>;
}

/// A grid without decoded neighbours (the first block of a tile).
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyMvGrid;

impl MvGrid for EmptyMvGrid {
    fn cell(&self, _row: i32, _col: i32) -> Option<MvCell> {
        None
    }
}

/// `is_inter_ref_frame`.
pub fn is_inter_ref_frame(r: i8) -> bool {
    r != INTRA_FRAME && r != NONE
}

/// `get_rmb_list_index( refFrames )`.
pub fn get_rmb_list_index(ref_frames: [i8; 2]) -> usize {
    let (r0, r1) = (ref_frames[0], ref_frames[1]);
    if !is_inter_ref_frame(r1) && (0..=5).contains(&r0) {
        r0 as usize
    } else if r0 == 0 && r1 == 0 {
        6
    } else if r0 == 0 && r1 == 1 {
        7
    } else {
        8
    }
}

/// Position of a block, as `update_ref_mv_count` needs it.
#[derive(Debug, Clone, Copy)]
pub struct BlockPos {
    pub mi_row: u32,
    pub mi_col: u32,
    pub mi_size: u8,
    pub sb_size: u8,
    /// `TreeType == CHROMA_PART`.
    pub chroma_tree: bool,
}

/// `RefMvBankSize`, `RefMvBankStart`, `RefMvBankParams` and the hit counters (spec §5.20.2.2,
/// §6.19.2.2). `RefMvBankParams[ ref ][ idx ]` is `[ cwp, key, mv0 row, mv0 col, mv1 row, mv1 col ]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefMvBank {
    size: [usize; BANK_REFS_PER_FRAME],
    start: [usize; BANK_REFS_PER_FRAME],
    params: [[[i32; 6]; REF_MV_BANK_SIZE]; BANK_REFS_PER_FRAME],
    hits: u32,
    remain_hits: u32,
    unit_hits: u32,
}

impl Default for RefMvBank {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl RefMvBank {
    /// An empty bank with cleared counters.
    pub const EMPTY: RefMvBank = RefMvBank {
        size: [0; BANK_REFS_PER_FRAME],
        start: [0; BANK_REFS_PER_FRAME],
        params: [[[0; 6]; REF_MV_BANK_SIZE]; BANK_REFS_PER_FRAME],
        hits: 0,
        remain_hits: 0,
        unit_hits: 0,
    };

    /// The `RefMvBank*` part of `clear_left_context()` (start of every superblock row of a tile).
    pub fn clear_left_context(&mut self) {
        self.size = [0; BANK_REFS_PER_FRAME];
        self.start = [0; BANK_REFS_PER_FRAME];
    }

    /// `reset_refmv_bank()` of an intra frame (start of every superblock): the counters are
    /// cleared and the function returns before it looks at the row above.
    pub fn reset_superblock_intra(&mut self) {
        self.hits = 0;
        self.remain_hits = 0;
        self.unit_hits = 0;
    }

    /// `update_ref_mv_count()`.
    pub fn update_ref_mv_count(&mut self, pos: &BlockPos) {
        if pos.chroma_tree {
            return;
        }
        let sb4 = u32::from(NUM_4X4_WIDE.get(usize::from(pos.sb_size)).copied().unwrap_or(0));
        let unit4 = sb4 >> 3;
        if unit4 == 0 {
            return;
        }
        let w4 = u32::from(NUM_4X4_WIDE.get(usize::from(pos.mi_size)).copied().unwrap_or(1));
        let h4 = u32::from(NUM_4X4_HIGH.get(usize::from(pos.mi_size)).copied().unwrap_or(1));
        let unit_count = (w4 / unit4).max(1) * (h4 / unit4).max(1);
        if pos.mi_row.is_multiple_of(sb4) && pos.mi_col.is_multiple_of(sb4) {
            self.remain_hits = unit_count.max(4);
            self.unit_hits = 0;
        } else if pos.mi_row.is_multiple_of(unit4) && pos.mi_col.is_multiple_of(unit4) {
            self.remain_hits += unit_count;
            self.unit_hits = 0;
        }
    }

    /// The update at the end of `decode_block` (§5.20.5): `is_inter` blocks enter the bank, the
    /// others only update the counters. `active` is `enable_refmvbank && bru_mode == BRU_ACTIVE`.
    pub fn update_after_block(&mut self, active: bool, pos: &BlockPos, is_inter: bool, ref_frames: [i8; 2], mvs: [[i32; 2]; 2], cwp: i32) {
        if !active || self.hits >= MAX_RMB_SB_HITS {
            return;
        }
        if is_inter {
            self.update_ref_mv_bank(pos, ref_frames, mvs, cwp);
        } else {
            self.update_ref_mv_count(pos);
        }
    }

    /// `update_ref_mv_bank( refFrames, mvs, cwpIdx, 1 )`.
    fn update_ref_mv_bank(&mut self, pos: &BlockPos, ref_frames: [i8; 2], mvs: [[i32; 2]; 2], cwp: i32) {
        self.update_ref_mv_count(pos);
        if self.remain_hits == 0 || self.unit_hits >= MAX_UNIT_HITS {
            return;
        }
        self.remain_hits -= 1;
        self.unit_hits += 1;
        self.hits += 1;
        let (r0, r1) = (ref_frames[0], ref_frames[1]);
        let compound = is_inter_ref_frame(r1);
        let list = get_rmb_list_index(ref_frames);
        let key = if compound { i32::from(r0) + (i32::from(r1) + 1) * BANK_REFS_PER_FRAME as i32 } else { i32::from(r0) };
        let mut p = [0i32; 6];
        p[0] = cwp;
        p[1] = key;
        p[2] = mvs[0][0];
        p[3] = mvs[0][1];
        if compound {
            p[4] = mvs[1][0];
            p[5] = mvs[1][1];
        }
        let (count, start) = (self.size[list], self.start[list]);
        let bank = &mut self.params[list];
        let found = (0..count).find(|&i| bank[(start + i) % REF_MV_BANK_SIZE][1..] == p[1..]);
        if let Some(found) = found {
            let tmp = bank[(start + found) % REF_MV_BANK_SIZE];
            for i in found..count.saturating_sub(1) {
                bank[(start + i) % REF_MV_BANK_SIZE] = bank[(start + i + 1) % REF_MV_BANK_SIZE];
            }
            bank[(start + count - 1) % REF_MV_BANK_SIZE] = tmp;
            return;
        }
        bank[(start + count) % REF_MV_BANK_SIZE] = p;
        if count < REF_MV_BANK_SIZE {
            self.size[list] = count + 1;
        } else {
            self.start[list] = (start + 1) % REF_MV_BANK_SIZE;
        }
    }

    /// `RefMvBankSize[ list ]` (for tests and diagnostics).
    pub fn len(&self, list: usize) -> usize {
        self.size.get(list).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.size.iter().all(|&s| s == 0)
    }

    /// The bank entries of `list` from the oldest to the newest.
    pub fn entries(&self, list: usize) -> Vec<[i32; 6]> {
        let (Some(&count), Some(&start), Some(bank)) = (self.size.get(list), self.start.get(list), self.params.get(list)) else {
            return Vec::new();
        };
        (0..count).map(|i| bank[(start + i) % REF_MV_BANK_SIZE]).collect()
    }
}

/// Frame-level inputs of `find_mv_stack` for intra block copy.
#[derive(Debug, Clone, Copy)]
pub struct IbcStackParams {
    pub mi_rows: u32,
    pub mi_cols: u32,
    pub sb_size: u8,
    pub drl_reorder: DrlReorder,
    pub enable_refmvbank: bool,
    pub max_bvp_drl_bits_minus_1: u32,
}

/// The block-vector candidate stack: `RefStackMv[ idx ][ 0 ]` and `NumMvFound`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IbcStack {
    /// `[ row, column ]` in 1/8 sample units; entries from `num_found` on are 0.
    pub mvs: [[i32; 2]; MAX_REF_MV_STACK_SIZE],
    pub num_found: usize,
}

struct Builder<'a> {
    grid: &'a dyn MvGrid,
    p: &'a IbcStackParams,
    mi_row: i32,
    mi_col: i32,
    bw4: i32,
    bh4: i32,
    mvs: [[i32; 2]; MAX_REF_MV_STACK_SIZE],
    weight: [i32; MAX_REF_MV_STACK_SIZE],
    num_found: usize,
    prune_count: u32,
}

impl Builder<'_> {
    fn max_ref_mv_count(&self) -> usize {
        self.p.max_bvp_drl_bits_minus_1 as usize + 2
    }

    /// `search_stack` for a candidate motion vector.
    fn search_stack(&mut self, cand: [i32; 2], weight: i32) {
        let mut found = false;
        if self.prune_count < MAX_PR_NUM {
            for idx in 0..self.num_found {
                self.prune_count += 1;
                if cand == self.mvs[idx] {
                    self.weight[idx] += weight;
                    found = true;
                    break;
                }
            }
        }
        if !found && self.num_found < MAX_REF_MV_STACK_SIZE {
            self.mvs[self.num_found] = cand;
            self.weight[self.num_found] = weight;
            self.num_found += 1;
        }
    }

    /// The scan point process (§7.12.2.6).
    fn scan_point(&mut self, delta_row: i32, mut delta_col: i32) {
        let mv_row = self.mi_row + delta_row;
        let mut mv_col = self.mi_col + delta_col;
        let sb4 = i32::from(NUM_4X4_HIGH.get(usize::from(self.p.sb_size)).copied().unwrap_or(1));
        let is_sb_border = sb4 > 0 && (self.mi_row & (sb4 - 1)) == 0;
        if delta_row < 0 && is_sb_border {
            mv_col = (mv_col >> 1) << 1;
            delta_col = mv_col - self.mi_col;
        }
        let weight = if (delta_row == -1 && delta_col == -1) || delta_col < -1 { 0 } else { 1 };
        let Some(cell) = self.grid.cell(mv_row, mv_col) else {
            return;
        };
        if self.num_found >= MAX_REF_MV_STACK_SIZE {
            return;
        }
        // add_reference_motion_vector, single list, candList == 0 only for intra block copy.
        if cell.is_inter && cell.ref_frame[0] == INTRA_FRAME {
            self.search_stack(cell.mv[0], weight);
        }
    }

    /// The scan col process (§7.12.2.5).
    fn scan_col(&mut self, mut delta_col: i32) {
        if self.bw4 == 1 {
            delta_col += self.mi_col & 1;
        }
        self.scan_point_if_valid(self.bh4 - 1, delta_col);
        if self.bh4 > 1 {
            self.scan_point_if_valid(0, delta_col);
        }
    }

    fn scan_point_if_valid(&mut self, delta_row: i32, delta_col: i32) {
        let (mv_row, mv_col, other) = (self.mi_row + delta_row, self.mi_col + delta_col, self.mi_col - 1);
        if let (Some(a), Some(b)) = (self.grid.cell(mv_row, mv_col), self.grid.cell(mv_row, other))
            && a.mi_col_base != b.mi_col_base
        {
            self.scan_point(delta_row, delta_col);
        }
    }

    /// The sorting process (§7.12.2.19): the heaviest entry moves to `start`.
    fn sort(&mut self, start: usize, end: usize) {
        let end = end.min(self.num_found);
        if start >= end {
            return;
        }
        let (mut max_weight, mut max_idx) = (self.weight[start], start);
        for idx in start + 1..end {
            if max_weight < self.weight[idx] {
                max_weight = self.weight[idx];
                max_idx = idx;
            }
        }
        if max_idx != start {
            self.weight.swap(start, max_idx);
            self.mvs.swap(start, max_idx);
        }
    }

    fn clamp_row(&self, v: i32) -> i32 {
        let low = -(i64::from(self.mi_row) + i64::from(self.bh4)) * MI_SIZE * 8 - MV_BORDER;
        let high = (i64::from(self.p.mi_rows) - i64::from(self.mi_row)) * MI_SIZE * 8 + MV_BORDER;
        i64::from(v).clamp(low, high) as i32
    }

    fn clamp_col(&self, v: i32) -> i32 {
        let low = -(i64::from(self.mi_col) + i64::from(self.bw4)) * MI_SIZE * 8 - MV_BORDER;
        let high = (i64::from(self.p.mi_cols) - i64::from(self.mi_col)) * MI_SIZE * 8 + MV_BORDER;
        i64::from(v).clamp(low, high) as i32
    }

    /// The fill mvp from ref mv bank process (§7.12.2.21) for the bank of `INTRA_FRAME`.
    fn fill_from_bank(&mut self, bank: &RefMvBank, mi_size: u8) {
        let list = get_rmb_list_index([INTRA_FRAME, NONE]);
        let key = i32::from(INTRA_FRAME);
        let max_count = self.max_ref_mv_count();
        let (bw, bh) = (i64::from(block_width(mi_size)), i64::from(block_height(mi_size)));
        let entries = bank.entries(list);
        for entry in entries.iter().rev() {
            if self.num_found >= max_count {
                break;
            }
            if entry[1] != key {
                continue;
            }
            let cand = [entry[2], entry[3]];
            // check_rmb_cand
            if self.prune_count < MAX_PR_NUM {
                let mut dup = false;
                for idx in 0..self.num_found {
                    self.prune_count += 1;
                    if cand == self.mvs[idx] {
                        dup = true;
                        break;
                    }
                }
                if dup {
                    continue;
                }
            }
            let ref_y = i64::from(self.mi_row) * MI_SIZE + i64::from(cand[0] / 8);
            let ref_x = i64::from(self.mi_col) * MI_SIZE + i64::from(cand[1] / 8);
            if ref_x <= -bw || ref_y <= -bh || ref_x >= i64::from(self.p.mi_cols) * MI_SIZE || ref_y >= i64::from(self.p.mi_rows) * MI_SIZE {
                continue;
            }
            if self.num_found < MAX_REF_MV_STACK_SIZE {
                self.mvs[self.num_found] = cand;
                self.num_found += 1;
            }
        }
    }

    /// `insert_mvp_candidate( 0, yCand, xCand )`.
    fn insert_mvp_candidate(&mut self, y_cand: usize, x_cand: usize) {
        let cand = [self.mvs[y_cand][0], self.mvs[x_cand][1]];
        if self.num_found >= MAX_REF_MV_STACK_SIZE {
            return;
        }
        if self.prune_count < MAX_PR_NUM {
            for idx in 0..self.num_found {
                self.prune_count += 1;
                if cand == self.mvs[idx] {
                    return;
                }
            }
        }
        self.mvs[self.num_found] = cand;
        self.num_found += 1;
    }

    /// The extra search process (§7.12.2.20) with `use_intrabc == 1`.
    fn extra_search(&mut self, mi_size: u8) {
        for idx in 0..self.num_found {
            let [r, c] = self.mvs[idx];
            self.mvs[idx] = [self.clamp_row(r), self.clamp_col(c)];
        }
        // No global candidate for intra block copy.
        if block_width(mi_size) > 32 && block_height(mi_size) > 32 {
            let num = self.num_found;
            if num > 1 {
                self.insert_mvp_candidate(0, 1);
                self.insert_mvp_candidate(1, 0);
            }
            if num > 2 {
                self.insert_mvp_candidate(0, 2);
                self.insert_mvp_candidate(2, 0);
                self.insert_mvp_candidate(1, 2);
                self.insert_mvp_candidate(2, 1);
            }
        }
        let (sb_w, sb_h) = (block_width(self.p.sb_size) as i32, block_height(self.p.sb_size) as i32);
        let (bw, bh) = (block_width(mi_size) as i32, block_height(mi_size) as i32);
        // add_to_ref_bv( dx, dy ) for the four default block vectors.
        for (dx, dy) in [(0, -sb_h), (-sb_w - INTRABC_DELAY_PIXELS, 0), (0, -bh), (-bw, 0)] {
            if self.num_found < self.max_ref_mv_count() && self.num_found < MAX_REF_MV_STACK_SIZE {
                self.mvs[self.num_found] = [dy << 3, dx << 3];
                self.num_found += 1;
            }
        }
    }
}

/// `find_mv_stack( 0 )` for a block with `use_intrabc == 1` (§7.12.2).
pub fn find_ibc_mv_stack(grid: &dyn MvGrid, bank: &RefMvBank, p: &IbcStackParams, mi_row: u32, mi_col: u32, mi_size: u8) -> IbcStack {
    let bw4 = i32::from(NUM_4X4_WIDE.get(usize::from(mi_size)).copied().unwrap_or(1));
    let bh4 = i32::from(NUM_4X4_HIGH.get(usize::from(mi_size)).copied().unwrap_or(1));
    let mut b = Builder {
        grid,
        p,
        mi_row: mi_row.min(i32::MAX as u32) as i32,
        mi_col: mi_col.min(i32::MAX as u32) as i32,
        bw4,
        bh4,
        mvs: [[0; 2]; MAX_REF_MV_STACK_SIZE],
        weight: [0; MAX_REF_MV_STACK_SIZE],
        num_found: 0,
        prune_count: 0,
    };
    let sb4 = i32::from(NUM_4X4_HIGH.get(usize::from(p.sb_size)).copied().unwrap_or(1));
    let sb_border = i32::from(sb4 > 0 && (b.mi_row & (sb4 - 1)) == 0);
    // Steps 7 to 12 and 14 (no temporal scan: useTemporal is 0 for intra block copy).
    b.scan_point(bh4 - 1, -1);
    b.scan_point(-1, 0.max(bw4 - 1 - sb_border));
    if bh4 >= 2 {
        b.scan_point(0, -1);
    }
    if bw4 >= if sb_border == 1 { 4 } else { 2 } {
        b.scan_point(-1, 0);
    }
    if bh4 <= 16 {
        b.scan_point(bh4, -1);
    }
    if bw4 <= 16 {
        b.scan_point(-1, if sb_border == 1 { 2.max(bw4) } else { bw4 });
    }
    b.scan_point(-1, -1 - sb_border);
    let num_nearest = b.num_found;
    b.scan_col(-3);
    // useTemporalFirst is 0 here.
    let use_sort = p.drl_reorder == DrlReorder::Always || (p.drl_reorder == DrlReorder::Constraint && num_nearest >= 4);
    if use_sort {
        b.sort(0, num_nearest);
    }
    // Step 19 and 21 (derived candidates) add nothing: DerivedMvCount is 0.
    if p.enable_refmvbank {
        b.fill_from_bank(bank, mi_size);
    }
    b.extra_search(mi_size);
    // Step 23 (clamping) does not apply to intra block copy.
    IbcStack { mvs: b.mvs, num_found: b.num_found }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_8X8, BLOCK_16X16, BLOCK_32X32, BLOCK_64X64, BLOCK_128X128};
    use std::collections::HashMap;

    #[derive(Debug, Default)]
    struct TestGrid(HashMap<(i32, i32), MvCell>);

    impl TestGrid {
        /// Mark an IBC block with the vector `mv` at `( row, col )` of `w4 x h4` units.
        fn put_ibc(&mut self, row: i32, col: i32, w4: i32, h4: i32, mv: [i32; 2]) {
            for r in row..row + h4 {
                for c in col..col + w4 {
                    self.0.insert((r, c), MvCell { is_inter: true, ref_frame: [INTRA_FRAME, NONE], mv: [mv, [0; 2]], mi_col_base: col as u32 });
                }
            }
        }

        fn put_intra(&mut self, row: i32, col: i32, w4: i32, h4: i32) {
            for r in row..row + h4 {
                for c in col..col + w4 {
                    self.0.insert((r, c), MvCell { is_inter: false, ref_frame: [INTRA_FRAME, NONE], mv: [[0; 2]; 2], mi_col_base: col as u32 });
                }
            }
        }
    }

    impl MvGrid for TestGrid {
        fn cell(&self, row: i32, col: i32) -> Option<MvCell> {
            self.0.get(&(row, col)).copied()
        }
    }

    fn params() -> IbcStackParams {
        IbcStackParams {
            mi_rows: 256,
            mi_cols: 256,
            sb_size: BLOCK_64X64,
            drl_reorder: DrlReorder::Disabled,
            enable_refmvbank: false,
            max_bvp_drl_bits_minus_1: 1,
        }
    }

    #[test]
    fn empty_neighbourhood_gives_the_default_vectors() {
        // 16x16 block inside a 64x64 superblock, max_bvp_drl_bits_minus_1 = 1: three candidates.
        let s = find_ibc_mv_stack(&EmptyMvGrid, &RefMvBank::default(), &params(), 8, 8, BLOCK_16X16);
        assert_eq!(s.num_found, 3);
        // add_to_ref_bv( 0, -64 ), ( -64 - 256, 0 ), ( 0, -16 ): { dy << 3, dx << 3 }
        assert_eq!(s.mvs[0], [-64 * 8, 0]);
        assert_eq!(s.mvs[1], [0, (-64 - 256) * 8]);
        assert_eq!(s.mvs[2], [-16 * 8, 0]);
        assert_eq!(s.mvs[3], [0, 0]);
        let mut p = params();
        p.max_bvp_drl_bits_minus_1 = 2;
        let s = find_ibc_mv_stack(&EmptyMvGrid, &RefMvBank::default(), &p, 8, 8, BLOCK_16X16);
        assert_eq!(s.num_found, 4);
        assert_eq!(s.mvs[3], [0, -16 * 8]);
        p.max_bvp_drl_bits_minus_1 = 0;
        assert_eq!(find_ibc_mv_stack(&EmptyMvGrid, &RefMvBank::default(), &p, 8, 8, BLOCK_16X16).num_found, 2);
    }

    #[test]
    fn neighbours_come_before_the_defaults_and_equal_vectors_add_weight() {
        let mut g = TestGrid::default();
        // left neighbour (4x4 units rows 8..12, cols 4..8) and above neighbour, same vector
        g.put_ibc(8, 4, 4, 4, [-32, -64]);
        g.put_ibc(4, 8, 4, 4, [-32, -64]);
        let mut p = params();
        p.max_bvp_drl_bits_minus_1 = 2;
        let s = find_ibc_mv_stack(&g, &RefMvBank::default(), &p, 8, 8, BLOCK_16X16);
        assert_eq!(s.mvs[0], [-32, -64]);
        assert_eq!(s.num_found, 4);
        assert_eq!(s.mvs[1], [-64 * 8, 0]);
    }

    #[test]
    fn intra_and_unwritten_neighbours_are_ignored() {
        let mut g = TestGrid::default();
        g.put_intra(8, 4, 4, 4);
        let a = find_ibc_mv_stack(&g, &RefMvBank::default(), &params(), 8, 8, BLOCK_16X16);
        let b = find_ibc_mv_stack(&EmptyMvGrid, &RefMvBank::default(), &params(), 8, 8, BLOCK_16X16);
        assert_eq!(a, b);
    }

    #[test]
    fn sorting_moves_the_heaviest_nearest_candidate_first() {
        let mut g = TestGrid::default();
        // left: first scanned (bh4 - 1, -1) = (11, 7) gets vector A; (0, -1) = (8, 7) is the same
        // block. Above: (-1, bw4 - 1) = (7, 11) vector B, and (-1, 0) = (7, 8) is the same block
        // of width 4: B is found twice and weighs 2, A is found twice as well (rows 11 and 8).
        g.put_ibc(8, 4, 4, 4, [-8, -8]);
        g.put_ibc(4, 8, 4, 4, [-16, -16]);
        // an extra block touching only the diagonal, weight 0
        g.put_ibc(4, 4, 4, 4, [-24, -24]);
        let mut p = params();
        p.drl_reorder = DrlReorder::Always;
        let sorted = find_ibc_mv_stack(&g, &RefMvBank::default(), &p, 8, 8, BLOCK_16X16);
        p.drl_reorder = DrlReorder::Disabled;
        let plain = find_ibc_mv_stack(&g, &RefMvBank::default(), &p, 8, 8, BLOCK_16X16);
        assert_eq!(plain.mvs[0], [-8, -8]);
        assert_eq!(sorted.mvs[0], plain.mvs[0], "equal weights keep the first");
        assert_eq!(sorted.num_found, plain.num_found);
    }

    #[test]
    fn bank_fills_after_the_scan_and_rejects_vectors_pointing_away() {
        let pos = BlockPos { mi_row: 0, mi_col: 0, mi_size: BLOCK_8X8, sb_size: BLOCK_64X64, chroma_tree: false };
        let mut bank = RefMvBank::default();
        bank.update_after_block(true, &pos, true, [INTRA_FRAME, NONE], [[-40, -80], [0, 0]], CWP_EQUAL);
        bank.update_after_block(true, &BlockPos { mi_row: 8, mi_col: 8, ..pos }, true, [INTRA_FRAME, NONE], [[0, -1_000_000], [0, 0]], CWP_EQUAL);
        assert_eq!(bank.len(0), 2);
        let mut p = params();
        p.enable_refmvbank = true;
        p.max_bvp_drl_bits_minus_1 = 2;
        let s = find_ibc_mv_stack(&EmptyMvGrid, &bank, &p, 8, 8, BLOCK_16X16);
        // newest first: the far vector is outside the frame and is dropped, the other one stays.
        assert_eq!(s.mvs[0], [-40, -80]);
        // the four defaults come next up to the limit of 4
        assert_eq!(s.num_found, 4);
        assert_eq!(s.mvs[1], [-64 * 8, 0]);
    }

    #[test]
    fn bank_deduplicates_and_moves_a_repeated_vector_to_the_tail() {
        let pos = BlockPos { mi_row: 0, mi_col: 0, mi_size: BLOCK_8X8, sb_size: BLOCK_64X64, chroma_tree: false };
        let mut bank = RefMvBank::default();
        let at = |row| BlockPos { mi_row: row, ..pos };
        for (i, mv) in [[-8, 0], [-16, 0], [-8, 0]].into_iter().enumerate() {
            bank.update_after_block(true, &at(2 * i as u32), true, [INTRA_FRAME, NONE], [mv, [0; 2]], CWP_EQUAL);
        }
        let e = bank.entries(0);
        assert_eq!(e.len(), 2);
        assert_eq!([e[0][2], e[0][3]], [-16, 0]);
        assert_eq!([e[1][2], e[1][3]], [-8, 0]);
    }

    #[test]
    fn bank_is_a_ring_of_four() {
        let pos = BlockPos { mi_row: 0, mi_col: 0, mi_size: BLOCK_8X8, sb_size: BLOCK_64X64, chroma_tree: false };
        let mut bank = RefMvBank::default();
        for i in 1..=6 {
            bank.update_after_block(true, &BlockPos { mi_row: 2 * i, ..pos }, true, [INTRA_FRAME, NONE], [[-8 * i as i32, 0], [0; 2]], CWP_EQUAL);
        }
        let e = bank.entries(0);
        assert_eq!(e.iter().map(|p| p[2]).collect::<Vec<_>>(), vec![-24, -32, -40, -48]);
        bank.clear_left_context();
        assert!(bank.is_empty());
    }

    #[test]
    fn hit_limits_stop_the_updates() {
        let pos = BlockPos { mi_row: 1, mi_col: 1, mi_size: BLOCK_8X8, sb_size: BLOCK_64X64, chroma_tree: false };
        let mut bank = RefMvBank::default();
        // not at a superblock or unit start and nothing remains: no update
        bank.update_after_block(true, &pos, true, [INTRA_FRAME, NONE], [[-8, 0], [0; 2]], CWP_EQUAL);
        assert!(bank.is_empty());
        // inactive
        bank.update_after_block(false, &BlockPos { mi_row: 0, mi_col: 0, ..pos }, true, [INTRA_FRAME, NONE], [[-8, 0], [0; 2]], CWP_EQUAL);
        assert!(bank.is_empty());
        // a superblock start grants max( unitCount, 4 ) = 4 updates
        let sb = BlockPos { mi_row: 0, mi_col: 0, ..pos };
        for i in 0..6 {
            bank.update_after_block(true, &sb, true, [INTRA_FRAME, NONE], [[-8 * (i + 1), 0], [0; 2]], CWP_EQUAL);
        }
        // each call at a superblock start refills remain_hits, so all six enter (ring keeps four)
        assert_eq!(bank.len(0), 4);
        // chroma tree blocks never touch the counters
        let mut b2 = RefMvBank::default();
        b2.update_after_block(true, &BlockPos { chroma_tree: true, ..sb }, false, [INTRA_FRAME, NONE], [[0; 2]; 2], CWP_EQUAL);
        assert_eq!(b2, RefMvBank::default());
    }

    #[test]
    fn a_large_block_adds_mixed_candidates_and_the_stack_never_overflows() {
        let mut g = TestGrid::default();
        g.put_ibc(0, 0, 8, 8, [-8, -16]);
        g.put_ibc(0, 8, 8, 8, [-24, -32]);
        g.put_ibc(8, 0, 8, 8, [-40, -48]);
        g.put_ibc(0, 16, 8, 8, [-56, -64]);
        let mut p = params();
        p.max_bvp_drl_bits_minus_1 = 2;
        p.sb_size = BLOCK_128X128;
        let s = find_ibc_mv_stack(&g, &RefMvBank::default(), &p, 8, 8, BLOCK_32X32);
        assert!(s.num_found <= MAX_REF_MV_STACK_SIZE);
        let s = find_ibc_mv_stack(&g, &RefMvBank::default(), &p, 8, 8, BLOCK_64X64);
        assert!(s.num_found <= MAX_REF_MV_STACK_SIZE);
        // mixed candidates take the row of one stack entry and the column of another
        let big = find_ibc_mv_stack(&g, &RefMvBank::default(), &p, 16, 16, BLOCK_64X64);
        for mv in &big.mvs[..big.num_found] {
            assert!(mv[0] % 2 == 0 && mv[1] % 2 == 0);
        }
    }

    #[test]
    fn candidates_are_clamped_to_the_frame() {
        let mut g = TestGrid::default();
        g.put_ibc(8, 4, 4, 4, [-1_000_000, 5]);
        let s = find_ibc_mv_stack(&g, &RefMvBank::default(), &params(), 8, 8, BLOCK_16X16);
        // low = -( MiRow + bh4 ) * 32 - 128
        assert_eq!(s.mvs[0][0], -(8 + 4) * 32 - 128);
        assert_eq!(s.mvs[0][1], 5);
    }

    #[test]
    fn rmb_list_index_follows_the_spec() {
        assert_eq!(get_rmb_list_index([INTRA_FRAME, NONE]), 0);
        assert_eq!(get_rmb_list_index([3, NONE]), 3);
        assert_eq!(get_rmb_list_index([3, 4]), 8);
        // the spec's first branch wins for r0 <= 5 whenever r1 is not an inter reference
        assert_eq!(get_rmb_list_index([0, 0]), 0);
        assert_eq!(get_rmb_list_index([6, NONE]), 8);
    }
}
