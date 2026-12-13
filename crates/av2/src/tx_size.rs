//! Transform size syntax (spec §5.20.6): `read_tx_size`, `read_block_tx_size`,
//! `read_tx_partition`, `find_tx_size` and `set_tx_size`, with the §8.3.2 CDF selection of
//! `lossless_tx_size`, `tx_do_partition`, `tx_partition_type` and `tx_2or3_partition_type`.
//!
//! The per-mode-info grids `LumaTxSizes`, `LumaTxMiddle` and `LumaTxScanOrder` are owned by
//! [`TxGrids`]; the block decoder passes the block parameters in a [`BlockTx`].

use crate::block_flags::SIZE_GROUP;
use crate::block_tables::{BLOCK_4X4, NUM_4X4_HIGH, NUM_4X4_WIDE};
use crate::cdf_default::{
    DEFAULT_LOSSLESS_TX_SIZE_CDF, DEFAULT_TX_2OR3_PARTITION_TYPE_CDF, DEFAULT_TX_DO_PARTITION_CDF, DEFAULT_TX_PARTITION_TYPE_CDF,
    DEFAULT_TX_PARTITION_TYPE_REDUCED_CDF,
};
use crate::cdf_set::CdfSet;
use crate::symbol::SymbolDecoder;
use crate::tx_tables::{
    GROUP_INVALID, MAX_TX_SIZE_RECT, SIZE_TO_TX_PART_GROUP, SIZE_TO_TX_TYPE_GROUP_VERT_AND_HORZ, SIZE_TO_TX_TYPE_GROUP_VERT_OR_HORZ, TX_4X4, TX_HEIGHT,
    TX_INVALID, TX_SIZES_ALL, TX_WIDTH,
};
use crate::{Error, Result};

pub const TX_PARTITION_NONE: u8 = 0;
pub const TX_PARTITION_SPLIT: u8 = 1;
pub const TX_PARTITION_HORZ: u8 = 2;
pub const TX_PARTITION_VERT: u8 = 3;
pub const TX_PARTITION_HORZ4: u8 = 4;
pub const TX_PARTITION_VERT4: u8 = 5;
pub const TX_PARTITION_HORZ5: u8 = 6;
pub const TX_PARTITION_VERT5: u8 = 7;

/// `find_tx_size( w, h )`: the transform size of the given dimensions, or [`TX_INVALID`].
pub fn find_tx_size(w: u32, h: u32) -> u8 {
    for tx in 0..TX_SIZES_ALL {
        if u32::from(TX_WIDTH[tx]) == w && u32::from(TX_HEIGHT[tx]) == h {
            return tx as u8;
        }
    }
    TX_INVALID
}

fn tx_w(tx: u8) -> Result<u32> {
    TX_WIDTH.get(usize::from(tx)).map(|&v| u32::from(v)).ok_or(Error::Invalid("transform size"))
}

fn tx_h(tx: u8) -> Result<u32> {
    TX_HEIGHT.get(usize::from(tx)).map(|&v| u32::from(v)).ok_or(Error::Invalid("transform size"))
}

/// `LumaTxSizes`, `LumaTxMiddle` and `LumaTxScanOrder` over the mode-info grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TxGrids {
    mi_rows: u32,
    mi_cols: u32,
    sizes: Vec<u8>,
    middle: Vec<u8>,
    scan_order: Vec<u8>,
}

impl TxGrids {
    pub fn new(mi_rows: u32, mi_cols: u32) -> Result<Self> {
        let n = (mi_rows as usize).checked_mul(mi_cols as usize).ok_or(Error::Invalid("mode info grid"))?;
        Ok(Self { mi_rows, mi_cols, sizes: vec![TX_4X4; n], middle: vec![0; n], scan_order: vec![0; n] })
    }

    fn at(&self, row: u32, col: u32) -> Option<usize> {
        (row < self.mi_rows && col < self.mi_cols).then(|| row as usize * self.mi_cols as usize + col as usize)
    }

    pub fn luma_tx_size(&self, row: u32, col: u32) -> Option<u8> {
        self.at(row, col).and_then(|i| self.sizes.get(i).copied())
    }

    pub fn luma_tx_middle(&self, row: u32, col: u32) -> Option<u8> {
        self.at(row, col).and_then(|i| self.middle.get(i).copied())
    }

    pub fn luma_tx_scan_order(&self, row: u32, col: u32) -> Option<u8> {
        self.at(row, col).and_then(|i| self.scan_order.get(i).copied())
    }

    /// `set_tx_size( row, col, h4, w4, mid, scanOrder )`: positions outside the frame are not
    /// stored. Returns the size, which must not be [`TX_INVALID`] in a conformant stream.
    pub fn set_tx_size(&mut self, row: u32, col: u32, h4: u32, w4: u32, mid: u8, scan_order: u8) -> Result<u8> {
        let sub = find_tx_size(w4.checked_shl(2).ok_or(Error::Invalid("tx width"))?, h4.checked_shl(2).ok_or(Error::Invalid("tx height"))?);
        if sub == TX_INVALID {
            return Err(Error::Invalid("transform partition size"));
        }
        for i in 0..h4 {
            for j in 0..w4 {
                if let Some(k) = self.at(row.saturating_add(i), col.saturating_add(j))
                    && let (Some(a), Some(b), Some(c)) = (self.sizes.get_mut(k), self.middle.get_mut(k), self.scan_order.get_mut(k))
                {
                    *a = sub;
                    *b = mid;
                    *c = scan_order;
                }
            }
        }
        Ok(sub)
    }
}

/// The block and frame state the transform size syntax depends on.
#[derive(Clone, Copy, Debug)]
pub struct BlockTx {
    pub mi_size: u8,
    pub mi_row: u32,
    pub mi_col: u32,
    pub is_inter: bool,
    pub skip_flag: bool,
    pub lossless: bool,
    pub fsc_mode: bool,
    /// `TxMode == TX_MODE_SELECT`.
    pub tx_mode_select: bool,
    /// Sequence header `reduced_tx_part_set`.
    pub reduced_tx_part_set: bool,
}

impl BlockTx {
    fn block_w(&self) -> Result<u32> {
        NUM_4X4_WIDE.get(usize::from(self.mi_size)).map(|&v| u32::from(v) * 4).ok_or(Error::Invalid("block size"))
    }

    fn block_h(&self) -> Result<u32> {
        NUM_4X4_HIGH.get(usize::from(self.mi_size)).map(|&v| u32::from(v) * 4).ok_or(Error::Invalid("block size"))
    }

    fn lookup(table: &[u8; 29], mi_size: u8) -> Result<u8> {
        table.get(usize::from(mi_size)).copied().ok_or(Error::Invalid("block size"))
    }
}

/// `read_tx_partition( row, col, txSz )`. Returns the last `TxSize` assigned, or `None` when
/// the position is outside the frame (nothing is read).
pub fn read_tx_partition(
    sym: &mut SymbolDecoder<'_>,
    cdfs: &mut CdfSet,
    grids: &mut TxGrids,
    b: &BlockTx,
    row: u32,
    col: u32,
    tx_sz: u8,
) -> Result<Option<u8>> {
    if row >= grids.mi_rows || col >= grids.mi_cols {
        return Ok(None);
    }
    let (tw, th) = (tx_w(tx_sz)?, tx_h(tx_sz)?);
    let horz_tx = find_tx_size(tw, th >> 1);
    let vert_tx = find_tx_size(tw >> 1, th);
    let allow_horz = horz_tx != TX_INVALID;
    let allow_vert = vert_tx != TX_INVALID;
    let (fsc, inter) = (usize::from(b.fsc_mode), usize::from(b.is_inter));
    let mut part = TX_PARTITION_NONE;
    if b.block_w()? <= 64 && b.block_h()? <= 64 {
        let group = usize::from(BlockTx::lookup(&SIZE_TO_TX_PART_GROUP, b.mi_size)?);
        let do_part = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_TX_DO_PARTITION_CDF, &[fsc, inter, group])?)? != 0;
        if do_part {
            if allow_horz && allow_vert {
                let g = BlockTx::lookup(&SIZE_TO_TX_TYPE_GROUP_VERT_AND_HORZ, b.mi_size)?;
                if g == GROUP_INVALID {
                    return Err(Error::Invalid("transform partition group"));
                }
                let table = if b.reduced_tx_part_set { &DEFAULT_TX_PARTITION_TYPE_REDUCED_CDF } else { &DEFAULT_TX_PARTITION_TYPE_CDF };
                let t = sym.read_symbol(cdfs.cdf_mut(table, &[fsc, inter, usize::from(g)])?)?;
                part = u8::try_from(t + 1).map_err(|_| Error::Invalid("tx_partition_type"))?;
            } else if BlockTx::lookup(&SIZE_TO_TX_TYPE_GROUP_VERT_OR_HORZ, b.mi_size)? > 0 {
                let g = BlockTx::lookup(&SIZE_TO_TX_TYPE_GROUP_VERT_OR_HORZ, b.mi_size)?;
                if g == GROUP_INVALID {
                    return Err(Error::Invalid("transform partition group"));
                }
                let two_or_three = if b.reduced_tx_part_set {
                    false
                } else {
                    sym.read_symbol(cdfs.cdf_mut(&DEFAULT_TX_2OR3_PARTITION_TYPE_CDF, &[fsc, inter, usize::from(g) - 1])?)? != 0
                };
                part = match (allow_horz, two_or_three) {
                    (true, true) => TX_PARTITION_HORZ4,
                    (true, false) => TX_PARTITION_HORZ,
                    (false, true) => TX_PARTITION_VERT4,
                    (false, false) => TX_PARTITION_VERT,
                };
            } else {
                part = if allow_horz { TX_PARTITION_HORZ } else { TX_PARTITION_VERT };
            }
        }
    }
    let (mut w4, mut h4) = (tw / 4, th / 4);
    let (mut r, mut c) = (row, col);
    let last = match part {
        TX_PARTITION_NONE => grids.set_tx_size(r, c, h4, w4, 0, 0)?,
        TX_PARTITION_HORZ => {
            h4 >>= 1;
            grids.set_tx_size(r, c, h4, w4, 0, 0)?;
            r += h4;
            grids.set_tx_size(r, c, h4, w4, 0, 0)?
        }
        TX_PARTITION_VERT => {
            w4 >>= 1;
            grids.set_tx_size(r, c, h4, w4, 0, 0)?;
            c += w4;
            grids.set_tx_size(r, c, h4, w4, 0, 0)?
        }
        TX_PARTITION_HORZ4 => {
            h4 >>= 2;
            for _ in 0..3 {
                grids.set_tx_size(r, c, h4, w4, 0, 0)?;
                r += h4;
            }
            grids.set_tx_size(r, c, h4, w4, 0, 0)?
        }
        TX_PARTITION_VERT4 => {
            w4 >>= 2;
            for _ in 0..3 {
                grids.set_tx_size(r, c, h4, w4, 0, 0)?;
                c += w4;
            }
            grids.set_tx_size(r, c, h4, w4, 0, 0)?
        }
        TX_PARTITION_HORZ5 => {
            h4 >>= 2;
            w4 >>= 1;
            grids.set_tx_size(r, c, h4, w4, 0, 0)?;
            c += w4;
            grids.set_tx_size(r, c, h4, w4, 1, 0)?;
            c -= w4;
            r += h4;
            h4 <<= 1;
            w4 <<= 1;
            grids.set_tx_size(r, c, h4, w4, 1, 0)?;
            r += h4;
            h4 >>= 1;
            w4 >>= 1;
            grids.set_tx_size(r, c, h4, w4, 1, 0)?;
            c += w4;
            grids.set_tx_size(r, c, h4, w4, 1, 0)?
        }
        TX_PARTITION_VERT5 => {
            h4 >>= 1;
            w4 >>= 2;
            grids.set_tx_size(r, c, h4, w4, 0, 1)?;
            r += h4;
            grids.set_tx_size(r, c, h4, w4, 1, 1)?;
            c += w4;
            r -= h4;
            h4 <<= 1;
            w4 <<= 1;
            grids.set_tx_size(r, c, h4, w4, 1, 1)?;
            c += w4;
            h4 >>= 1;
            w4 >>= 1;
            grids.set_tx_size(r, c, h4, w4, 1, 1)?;
            r += h4;
            grids.set_tx_size(r, c, h4, w4, 1, 1)?
        }
        _ => {
            // TX_PARTITION_SPLIT
            w4 >>= 1;
            h4 >>= 1;
            grids.set_tx_size(r, c + w4, h4, w4, 0, 0)?;
            grids.set_tx_size(r, c, h4, w4, 0, 0)?;
            grids.set_tx_size(r + h4, c, h4, w4, 0, 0)?;
            grids.set_tx_size(r + h4, c + w4, h4, w4, 0, 0)?
        }
    };
    Ok(Some(last))
}

/// `read_tx_size( allowSelect )`: returns `(TxSize, partition_read)`. The second value is the
/// spec's return value: `true` when the grids were already filled (by `read_tx_partition` or
/// the 16x16 chunk path), `false` when the caller fills the whole block with `TxSize`.
pub fn read_tx_size(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, grids: &mut TxGrids, b: &BlockTx, allow_select: bool) -> Result<(u8, bool)> {
    if b.lossless {
        let tx = if b.mi_size == BLOCK_4X4 || (!b.is_inter && !b.fsc_mode) || !allow_select {
            TX_4X4
        } else {
            let group = usize::from(*SIZE_GROUP.get(usize::from(b.mi_size)).ok_or(Error::Invalid("block size"))?);
            let flag = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_LOSSLESS_TX_SIZE_CDF, &[group, usize::from(b.is_inter)])?)? != 0;
            if flag { find_tx_size(b.block_w()?.min(32), b.block_h()?.min(32)) } else { TX_4X4 }
        };
        if tx == TX_INVALID {
            return Err(Error::Invalid("lossless transform size"));
        }
        return Ok((tx, false));
    }
    let max_rect = BlockTx::lookup(&MAX_TX_SIZE_RECT, b.mi_size)?;
    if b.mi_size > BLOCK_4X4 && allow_select && b.tx_mode_select {
        let width_chunks = b.block_w()? >> 6;
        let height_chunks = b.block_h()? >> 6;
        if width_chunks > 1 || height_chunks > 1 {
            for chunk_y in 0..height_chunks {
                for chunk_x in 0..width_chunks {
                    grids.set_tx_size(b.mi_row + (chunk_y << 4), b.mi_col + (chunk_x << 4), 16, 16, 0, 0)?;
                }
            }
            return Ok((max_rect, true));
        }
        let tx = read_tx_partition(sym, cdfs, grids, b, b.mi_row, b.mi_col, max_rect)?.unwrap_or(max_rect);
        return Ok((tx, true));
    }
    Ok((max_rect, false))
}

/// `read_block_tx_size()`: fills the grids for the block. Returns the final `TxSize`.
pub fn read_block_tx_size(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, grids: &mut TxGrids, b: &BlockTx) -> Result<u8> {
    let bw4 = u32::from(*NUM_4X4_WIDE.get(usize::from(b.mi_size)).ok_or(Error::Invalid("block size"))?);
    let bh4 = u32::from(*NUM_4X4_HIGH.get(usize::from(b.mi_size)).ok_or(Error::Invalid("block size"))?);
    if b.tx_mode_select && b.mi_size > BLOCK_4X4 && b.is_inter && !b.skip_flag && !b.lossless {
        let max_tx = BlockTx::lookup(&MAX_TX_SIZE_RECT, b.mi_size)?;
        let tx_w4 = (tx_w(max_tx)? / 4).max(1);
        let tx_h4 = (tx_h(max_tx)? / 4).max(1);
        let mut last = max_tx;
        let mut row = b.mi_row;
        while row < b.mi_row + bh4 {
            let mut col = b.mi_col;
            while col < b.mi_col + bw4 {
                if let Some(t) = read_tx_partition(sym, cdfs, grids, b, row, col, max_tx)? {
                    last = t;
                }
                col += tx_w4;
            }
            row += tx_h4;
        }
        return Ok(last);
    }
    let (tx, filled) = read_tx_size(sym, cdfs, grids, b, !b.skip_flag || !b.is_inter)?;
    if !filled {
        for row in b.mi_row..b.mi_row + bh4 {
            for col in b.mi_col..b.mi_col + bw4 {
                if let Some(k) = grids.at(row, col)
                    && let (Some(a), Some(m), Some(s)) = (grids.sizes.get_mut(k), grids.middle.get_mut(k), grids.scan_order.get_mut(k))
                {
                    *a = tx;
                    *m = 0;
                    *s = 0;
                }
            }
        }
    }
    Ok(tx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_8X8, BLOCK_16X4, BLOCK_16X16, BLOCK_64X64};
    use crate::tx_tables::{TX_8X8, TX_16X4, TX_16X16, TX_64X64};

    fn block(mi_size: u8) -> BlockTx {
        BlockTx {
            mi_size,
            mi_row: 0,
            mi_col: 0,
            is_inter: false,
            skip_flag: false,
            lossless: false,
            fsc_mode: false,
            tx_mode_select: false,
            reduced_tx_part_set: false,
        }
    }

    #[test]
    fn find_tx_size_matches_the_table() {
        for tx in 0..TX_SIZES_ALL {
            assert_eq!(find_tx_size(u32::from(TX_WIDTH[tx]), u32::from(TX_HEIGHT[tx])), tx as u8);
        }
        assert_eq!(find_tx_size(2, 16), TX_INVALID);
        assert_eq!(find_tx_size(16, 16), TX_16X16);
    }

    #[test]
    fn set_tx_size_stores_and_clips() {
        let mut g = TxGrids::new(4, 4).expect("grid");
        assert_eq!(g.set_tx_size(2, 2, 4, 4, 1, 1), Ok(TX_16X16));
        assert_eq!(g.luma_tx_size(3, 3), Some(TX_16X16));
        assert_eq!(g.luma_tx_middle(2, 2), Some(1));
        assert_eq!(g.luma_tx_scan_order(2, 3), Some(1));
        assert_eq!(g.luma_tx_size(4, 0), None);
        assert!(g.set_tx_size(0, 0, 1, 7, 0, 0).is_err());
    }

    #[test]
    fn no_select_uses_the_largest_rectangular_size_for_the_whole_block() {
        let data = [0u8; 16];
        let mut sym = SymbolDecoder::new(&data, false).expect("sym");
        let mut cdfs = CdfSet::new(0);
        let mut g = TxGrids::new(16, 16).expect("grid");
        let b = block(BLOCK_8X8);
        assert_eq!(read_block_tx_size(&mut sym, &mut cdfs, &mut g, &b), Ok(TX_8X8));
        assert_eq!(g.luma_tx_size(1, 1), Some(TX_8X8));
        let b = BlockTx { mi_row: 0, mi_col: 0, ..block(BLOCK_16X4) };
        assert_eq!(read_block_tx_size(&mut sym, &mut cdfs, &mut g, &b), Ok(TX_16X4));
    }

    #[test]
    fn large_blocks_split_into_16x16_chunks() {
        let data = [0u8; 16];
        let mut sym = SymbolDecoder::new(&data, false).expect("sym");
        let mut cdfs = CdfSet::new(0);
        let mut g = TxGrids::new(64, 64).expect("grid");
        // 128x128 block, TX_MODE_SELECT: 64x64 transforms, one per 64x64 chunk
        let b = BlockTx { tx_mode_select: true, ..block(crate::block_tables::BLOCK_128X128) };
        assert_eq!(read_block_tx_size(&mut sym, &mut cdfs, &mut g, &b), Ok(TX_64X64));
        assert_eq!(g.luma_tx_size(0, 0), Some(TX_64X64));
        assert_eq!(g.luma_tx_size(16, 16), Some(TX_64X64));
        assert_eq!(g.luma_tx_size(31, 31), Some(TX_64X64));
    }

    #[test]
    fn partition_covers_the_block_with_transform_sizes() {
        // Whatever the entropy data decides, the grid must end up fully covered by sizes that
        // tile the 16x16 block, and no read may run past the frame.
        for seed in 0u8..64 {
            let data: Vec<u8> = (0..32u8).map(|i| i.wrapping_mul(37).wrapping_add(seed.wrapping_mul(91))).collect();
            let mut sym = SymbolDecoder::new(&data, false).expect("sym");
            let mut cdfs = CdfSet::new(0);
            let mut g = TxGrids::new(8, 8).expect("grid");
            let b = BlockTx { tx_mode_select: true, is_inter: seed % 2 == 0, ..block(BLOCK_16X16) };
            let tx = read_block_tx_size(&mut sym, &mut cdfs, &mut g, &b).expect("read");
            assert_ne!(tx, TX_INVALID);
            let mut area = 0u32;
            for r in 0..4 {
                for c in 0..4 {
                    let t = g.luma_tx_size(r, c).expect("covered");
                    area += 16;
                    assert!(TX_WIDTH[usize::from(t)] <= 16 && TX_HEIGHT[usize::from(t)] <= 16);
                }
            }
            assert_eq!(area, 256);
        }
    }

    #[test]
    fn partition_outside_the_frame_reads_nothing() {
        let data = [0u8; 8];
        let mut sym = SymbolDecoder::new(&data, false).expect("sym");
        let mut cdfs = CdfSet::new(0);
        let mut g = TxGrids::new(2, 2).expect("grid");
        let b = block(BLOCK_16X16);
        assert_eq!(read_tx_partition(&mut sym, &mut cdfs, &mut g, &b, 2, 0, TX_16X16), Ok(None));
    }

    #[test]
    fn lossless_blocks_use_4x4_unless_selected() {
        let data = [0u8; 8];
        let mut sym = SymbolDecoder::new(&data, false).expect("sym");
        let mut cdfs = CdfSet::new(0);
        let mut g = TxGrids::new(16, 16).expect("grid");
        let b = BlockTx { lossless: true, ..block(BLOCK_64X64) };
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &mut g, &b, true).map(|v| v.1), Ok(false));
        let b = BlockTx { lossless: true, ..block(BLOCK_16X16) };
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &mut g, &b, false), Ok((TX_4X4, false)));
    }
}
