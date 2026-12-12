//! Transform size syntax (spec §5.20.6): `read_tx_size`, `read_block_tx_size` and
//! `read_tx_partition`, with the §8.3.2 CDF selection of `tx_do_partition`,
//! `tx_partition_type`, `tx_2or3_partition_type` and `lossless_tx_size`.
//!
//! The spec stores the result in the frame-level arrays `LumaTxSizes`, `LumaTxMiddle` and
//! `LumaTxScanOrder`. Those arrays belong to the block decoder, so the reads here return the
//! `set_tx_size` calls the spec would make ([`TxBlock`]) and the final `TxSize`; the caller
//! writes them into its grids.

use crate::block_flags::SIZE_GROUP;
use crate::block_tables::{
    BLOCK_4X4, BLOCK_INVALID, BLOCK_SIZES, MAX_TX_SIZE_RECT, NUM_4X4_HIGH, NUM_4X4_WIDE, SIZE_TO_TX_PART_GROUP, SIZE_TO_TX_TYPE_GROUP_VERT_AND_HORZ,
    SIZE_TO_TX_TYPE_GROUP_VERT_OR_HORZ, TX_HEIGHT, TX_WIDTH,
};
use crate::cdf_default::{DEFAULT_LOSSLESS_TX_SIZE_CDF, DEFAULT_TX_2OR3_PARTITION_TYPE_CDF, DEFAULT_TX_DO_PARTITION_CDF, DEFAULT_TX_PARTITION_TYPE_CDF};
use crate::cdf_set::CdfSet;
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

/// Number of transform sizes (`TX_SIZES_ALL`).
pub const TX_SIZES_ALL: usize = 25;
pub const TX_4X4: u8 = 0;
pub const TX_64X64: u8 = 4;
/// `TX_INVALID`.
pub const TX_INVALID: u8 = 255;

/// `txPartition` values (spec Table 6.23).
pub const TX_PARTITION_NONE: u8 = 0;
pub const TX_PARTITION_SPLIT: u8 = 1;
pub const TX_PARTITION_HORZ: u8 = 2;
pub const TX_PARTITION_VERT: u8 = 3;
pub const TX_PARTITION_HORZ4: u8 = 4;
pub const TX_PARTITION_VERT4: u8 = 5;
pub const TX_PARTITION_HORZ5: u8 = 6;
pub const TX_PARTITION_VERT5: u8 = 7;

/// `Tx_Width[ txSz ]` in samples.
pub fn tx_width(tx: u8) -> Result<u32> {
    TX_WIDTH.get(usize::from(tx)).map(|&v| u32::from(v)).ok_or(Error::Invalid("transform size"))
}

/// `Tx_Height[ txSz ]` in samples.
pub fn tx_height(tx: u8) -> Result<u32> {
    TX_HEIGHT.get(usize::from(tx)).map(|&v| u32::from(v)).ok_or(Error::Invalid("transform size"))
}

/// `find_tx_size( w, h )`: [`TX_INVALID`] when no transform has these dimensions.
pub fn find_tx_size(w: u32, h: u32) -> u8 {
    for (i, (&tw, &th)) in TX_WIDTH.iter().zip(TX_HEIGHT.iter()).enumerate() {
        if u32::from(tw) == w && u32::from(th) == h {
            return i as u8;
        }
    }
    TX_INVALID
}

fn find_valid(w: u32, h: u32) -> Result<u8> {
    match find_tx_size(w, h) {
        TX_INVALID => Err(Error::Invalid("transform partition size")),
        t => Ok(t),
    }
}

/// One `set_tx_size( row, col, h4, w4, mid, scanOrder )` call: a transform block of
/// `w4` x `h4` 4x4 units at (`row`, `col`), in mode info units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TxBlock {
    pub row: u32,
    pub col: u32,
    pub h4: u32,
    pub w4: u32,
    /// `LumaTxMiddle` value.
    pub mid: bool,
    /// `LumaTxScanOrder` value.
    pub scan_order: bool,
    /// The transform size `find_tx_size( w4 << 2, h4 << 2 )` that the call stores.
    pub tx_size: u8,
}

/// The `set_tx_size` calls of one `read_tx_partition`, in spec order (at most five).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TxLayout {
    blocks: [TxBlock; 5],
    len: usize,
    /// `TxSize` after the partition: the return value of the last `set_tx_size`.
    pub tx_size: u8,
}

impl TxLayout {
    /// The transform blocks, in the order the spec stores them.
    pub fn blocks(&self) -> &[TxBlock] {
        self.blocks.get(..self.len).unwrap_or(&[])
    }

    fn new() -> Self {
        TxLayout { blocks: [TxBlock::default(); 5], len: 0, tx_size: TX_INVALID }
    }

    /// `set_tx_size`: record the call; errors when the size does not exist (a conformance
    /// requirement of §6.19.6.3).
    fn set(&mut self, row: u32, col: u32, h4: u32, w4: u32, mid: bool, scan_order: bool) -> Result<u8> {
        let tx_size = find_valid(w4.checked_mul(4).ok_or(Error::Invalid("transform width"))?, h4.checked_mul(4).ok_or(Error::Invalid("transform height"))?)?;
        let slot = self.blocks.get_mut(self.len).ok_or(Error::Invalid("transform partition"))?;
        *slot = TxBlock { row, col, h4, w4, mid, scan_order, tx_size };
        self.len += 1;
        self.tx_size = tx_size;
        Ok(tx_size)
    }
}

/// The `set_tx_size` calls that apply `txPartition` to the transform block `tx_sz` at
/// (`row`, `col`) (the second half of `read_tx_partition`, § 5.20.6.3).
pub fn tx_partition_layout(row: u32, col: u32, tx_sz: u8, tx_partition: u8) -> Result<TxLayout> {
    let mut w4 = tx_width(tx_sz)? / 4;
    let mut h4 = tx_height(tx_sz)? / 4;
    let (mut row, mut col) = (row, col);
    let mut l = TxLayout::new();
    match tx_partition {
        TX_PARTITION_NONE => {
            l.set(row, col, h4, w4, false, false)?;
        }
        TX_PARTITION_HORZ => {
            h4 >>= 1;
            l.set(row, col, h4, w4, false, false)?;
            row += h4;
            l.set(row, col, h4, w4, false, false)?;
        }
        TX_PARTITION_VERT => {
            w4 >>= 1;
            l.set(row, col, h4, w4, false, false)?;
            col += w4;
            l.set(row, col, h4, w4, false, false)?;
        }
        TX_PARTITION_HORZ4 => {
            h4 >>= 2;
            for _ in 0..4 {
                l.set(row, col, h4, w4, false, false)?;
                row += h4;
            }
        }
        TX_PARTITION_VERT4 => {
            w4 >>= 2;
            for _ in 0..4 {
                l.set(row, col, h4, w4, false, false)?;
                col += w4;
            }
        }
        TX_PARTITION_HORZ5 => {
            h4 >>= 2;
            w4 >>= 1;
            l.set(row, col, h4, w4, false, false)?;
            col += w4;
            l.set(row, col, h4, w4, true, false)?;
            col -= w4;
            row += h4;
            h4 <<= 1;
            w4 <<= 1;
            l.set(row, col, h4, w4, true, false)?;
            row += h4;
            h4 >>= 1;
            w4 >>= 1;
            l.set(row, col, h4, w4, true, false)?;
            col += w4;
            l.set(row, col, h4, w4, true, false)?;
        }
        TX_PARTITION_VERT5 => {
            h4 >>= 1;
            w4 >>= 2;
            l.set(row, col, h4, w4, false, true)?;
            row += h4;
            l.set(row, col, h4, w4, true, true)?;
            col += w4;
            row -= h4;
            h4 <<= 1;
            w4 <<= 1;
            l.set(row, col, h4, w4, true, true)?;
            col += w4;
            h4 >>= 1;
            w4 >>= 1;
            l.set(row, col, h4, w4, true, true)?;
            row += h4;
            l.set(row, col, h4, w4, true, true)?;
        }
        TX_PARTITION_SPLIT => {
            w4 >>= 1;
            h4 >>= 1;
            l.set(row, col + w4, h4, w4, false, false)?;
            l.set(row, col, h4, w4, false, false)?;
            l.set(row + h4, col, h4, w4, false, false)?;
            l.set(row + h4, col + w4, h4, w4, false, false)?;
        }
        _ => return Err(Error::Invalid("transform partition")),
    }
    Ok(l)
}

/// Block and frame state `read_tx_partition`, `read_tx_size` and `read_block_tx_size` depend on.
#[derive(Clone, Copy, Debug)]
pub struct TxSizeParams {
    pub mi_size: u8,
    pub mi_row: u32,
    pub mi_col: u32,
    /// `MiRows` and `MiCols`.
    pub mi_rows: u32,
    pub mi_cols: u32,
    pub is_inter: bool,
    pub fsc_mode: bool,
    pub skip_flag: bool,
    pub lossless: bool,
    /// `TxMode == TX_MODE_SELECT`.
    pub tx_mode_select: bool,
    /// Sequence header `reduced_tx_part_set`.
    pub reduced_tx_part_set: bool,
}

impl TxSizeParams {
    fn block_dims(&self) -> Result<(u32, u32)> {
        let i = usize::from(self.mi_size);
        let w = NUM_4X4_WIDE.get(i).ok_or(Error::Invalid("block size"))?;
        let h = NUM_4X4_HIGH.get(i).ok_or(Error::Invalid("block size"))?;
        Ok((u32::from(*w) * 4, u32::from(*h) * 4))
    }

    fn max_tx_size_rect(&self) -> Result<u8> {
        MAX_TX_SIZE_RECT.get(usize::from(self.mi_size)).copied().ok_or(Error::Invalid("block size"))
    }
}

fn table_u8(table: &[u8; BLOCK_SIZES], mi_size: u8) -> Result<u8> {
    table.get(usize::from(mi_size)).copied().ok_or(Error::Invalid("block size"))
}

/// `read_tx_partition( row, col, txSz )`: the symbol reads and the resulting layout, or `None`
/// when (`row`, `col`) is outside the frame (the syntax returns without reading).
///
/// `cdfs` must hold the `TxPartitionTypeCdf` of the sequence ([`CdfSet::with_reduced_tx_part_set`]).
pub fn read_tx_partition(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &TxSizeParams, row: u32, col: u32, tx_sz: u8) -> Result<Option<TxLayout>> {
    if row >= p.mi_rows || col >= p.mi_cols {
        return Ok(None);
    }
    let horz_tx = find_tx_size(tx_width(tx_sz)?, tx_height(tx_sz)? >> 1);
    let vert_tx = find_tx_size(tx_width(tx_sz)? >> 1, tx_height(tx_sz)?);
    let allow_horz = horz_tx != TX_INVALID;
    let allow_vert = vert_tx != TX_INVALID;
    let mut tx_partition = TX_PARTITION_NONE;
    let (bw, bh) = p.block_dims()?;
    if bw <= 64 && bh <= 64 {
        let (fsc, inter) = (usize::from(p.fsc_mode), usize::from(p.is_inter));
        let group = usize::from(table_u8(&SIZE_TO_TX_PART_GROUP, p.mi_size)?);
        let do_partition = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_TX_DO_PARTITION_CDF, &[fsc, inter, group])?)? != 0;
        if do_partition {
            let or_group = table_u8(&SIZE_TO_TX_TYPE_GROUP_VERT_OR_HORZ, p.mi_size)?;
            if allow_horz && allow_vert {
                let g = table_u8(&SIZE_TO_TX_TYPE_GROUP_VERT_AND_HORZ, p.mi_size)?;
                if g == BLOCK_INVALID {
                    return Err(Error::Invalid("transform partition group"));
                }
                let t = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_TX_PARTITION_TYPE_CDF, &[fsc, inter, usize::from(g)])?)?;
                tx_partition = u8::try_from(t + 1).map_err(|_| Error::Invalid("tx_partition_type"))?;
            } else if or_group > 0 {
                if or_group == BLOCK_INVALID {
                    return Err(Error::Invalid("transform partition group"));
                }
                let two_or_three = if p.reduced_tx_part_set {
                    false
                } else {
                    sym.read_symbol(cdfs.cdf_mut(&DEFAULT_TX_2OR3_PARTITION_TYPE_CDF, &[fsc, inter, usize::from(or_group) - 1])?)? != 0
                };
                tx_partition = match (allow_horz, two_or_three) {
                    (true, true) => TX_PARTITION_HORZ4,
                    (true, false) => TX_PARTITION_HORZ,
                    (false, true) => TX_PARTITION_VERT4,
                    (false, false) => TX_PARTITION_VERT,
                };
            } else {
                tx_partition = if allow_horz { TX_PARTITION_HORZ } else { TX_PARTITION_VERT };
            }
        }
    }
    tx_partition_layout(row, col, tx_sz, tx_partition).map(Some)
}

/// What `read_tx_size` stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TxSizeRead {
    /// Return value 0: `TxSize` covers the whole block; the caller stores it with
    /// `LumaTxMiddle` and `LumaTxScanOrder` 0 (`read_block_tx_size`).
    Uniform { tx_size: u8 },
    /// Return value 1, blocks wider or taller than 64: every 64x64 chunk (16 x 16 mode info
    /// units, starting at `MiRow + (chunkY << 4)`, `MiCol + (chunkX << 4)`) stores `TX_64X64`
    /// with `LumaTxMiddle` and `LumaTxScanOrder` 0.
    Chunks { tx_size: u8 },
    /// Return value 1, a transform partition of the block.
    Partitioned(TxLayout),
}

impl TxSizeRead {
    /// `TxSize` after the read.
    pub fn tx_size(&self) -> u8 {
        match self {
            TxSizeRead::Uniform { tx_size } | TxSizeRead::Chunks { tx_size } => *tx_size,
            TxSizeRead::Partitioned(l) => l.tx_size,
        }
    }
}

/// `read_tx_size( allowSelect )` (§ 5.20.6.1).
pub fn read_tx_size(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &TxSizeParams, allow_select: bool) -> Result<TxSizeRead> {
    let (bw, bh) = p.block_dims()?;
    if p.lossless {
        if p.mi_size == BLOCK_4X4 || (!p.is_inter && !p.fsc_mode) || !allow_select {
            return Ok(TxSizeRead::Uniform { tx_size: TX_4X4 });
        }
        let group = usize::from(*SIZE_GROUP.get(usize::from(p.mi_size)).ok_or(Error::Invalid("block size"))?);
        let full = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_LOSSLESS_TX_SIZE_CDF, &[group, usize::from(p.is_inter)])?)? != 0;
        let tx_size = if full { find_valid(bw.min(32), bh.min(32))? } else { TX_4X4 };
        return Ok(TxSizeRead::Uniform { tx_size });
    }
    let max_rect = p.max_tx_size_rect()?;
    if p.mi_size > BLOCK_4X4 && allow_select && p.tx_mode_select {
        if (bw >> 6) > 1 || (bh >> 6) > 1 {
            return Ok(TxSizeRead::Chunks { tx_size: max_rect });
        }
        return match read_tx_partition(sym, cdfs, p, p.mi_row, p.mi_col, max_rect)? {
            Some(l) => Ok(TxSizeRead::Partitioned(l)),
            // The block starts inside the frame, so this is unreachable for a valid position.
            None => Err(Error::Invalid("transform partition position")),
        };
    }
    Ok(TxSizeRead::Uniform { tx_size: max_rect })
}

/// What `read_block_tx_size` stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockTxSize {
    /// `read_tx_size` returned 0; the caller fills the block with `tx_size`.
    Uniform { tx_size: u8 },
    /// `read_tx_size` returned 1 for a block larger than 64 in a dimension (see
    /// [`TxSizeRead::Chunks`]).
    Chunks { tx_size: u8 },
    /// The transform partitions that were read, in order (an inter block of transform-select
    /// frames reads one per maximum-size transform block that starts inside the frame);
    /// `tx_size` is `TxSize` after the last one.
    Partitioned { layouts: Vec<TxLayout>, tx_size: u8 },
}

impl BlockTxSize {
    /// `TxSize` after the read.
    pub fn tx_size(&self) -> u8 {
        match self {
            BlockTxSize::Uniform { tx_size } | BlockTxSize::Chunks { tx_size } | BlockTxSize::Partitioned { tx_size, .. } => *tx_size,
        }
    }
}

/// `read_block_tx_size()` (§ 5.20.6.2).
pub fn read_block_tx_size(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &TxSizeParams) -> Result<BlockTxSize> {
    if p.tx_mode_select && p.mi_size > BLOCK_4X4 && p.is_inter && !p.skip_flag && !p.lossless {
        let max_tx = p.max_tx_size_rect()?;
        let tx_w4 = tx_width(max_tx)? / 4;
        let tx_h4 = tx_height(max_tx)? / 4;
        let bw4 = u32::from(*NUM_4X4_WIDE.get(usize::from(p.mi_size)).ok_or(Error::Invalid("block size"))?);
        let bh4 = u32::from(*NUM_4X4_HIGH.get(usize::from(p.mi_size)).ok_or(Error::Invalid("block size"))?);
        let mut layouts = Vec::new();
        let mut tx_size = max_tx;
        let mut row = p.mi_row;
        while row < p.mi_row + bh4 {
            let mut col = p.mi_col;
            while col < p.mi_col + bw4 {
                if let Some(l) = read_tx_partition(sym, cdfs, p, row, col, max_tx)? {
                    tx_size = l.tx_size;
                    layouts.push(l);
                }
                col += tx_w4.max(1);
            }
            row += tx_h4.max(1);
        }
        return Ok(BlockTxSize::Partitioned { layouts, tx_size });
    }
    Ok(match read_tx_size(sym, cdfs, p, !p.skip_flag || !p.is_inter)? {
        TxSizeRead::Uniform { tx_size } => BlockTxSize::Uniform { tx_size },
        TxSizeRead::Chunks { tx_size } => BlockTxSize::Chunks { tx_size },
        TxSizeRead::Partitioned(l) => BlockTxSize::Partitioned { tx_size: l.tx_size, layouts: vec![l] },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::*;

    fn data() -> Vec<u8> {
        (0..160u32).map(|i| (i * 197 + 61) as u8).collect()
    }

    fn params(mi_size: u8) -> TxSizeParams {
        TxSizeParams {
            mi_size,
            mi_row: 0,
            mi_col: 0,
            mi_rows: 64,
            mi_cols: 64,
            is_inter: false,
            fsc_mode: false,
            skip_flag: false,
            lossless: false,
            tx_mode_select: true,
            reduced_tx_part_set: false,
        }
    }

    #[test]
    fn find_tx_size_matches_the_tables() {
        assert_eq!(find_tx_size(4, 4), 0);
        assert_eq!(find_tx_size(64, 64), 4);
        assert_eq!(find_tx_size(64, 4), 24);
        assert_eq!(find_tx_size(4, 64), 23);
        assert_eq!(find_tx_size(2, 8), TX_INVALID);
        for t in 0..TX_SIZES_ALL as u8 {
            assert_eq!(find_tx_size(tx_width(t).unwrap(), tx_height(t).unwrap()), t);
        }
        assert!(tx_width(25).is_err());
    }

    #[test]
    fn max_tx_size_rect_matches_block_dimensions() {
        for b in 0..BLOCK_SIZES as u8 {
            let t = MAX_TX_SIZE_RECT[usize::from(b)];
            let (bw, bh) = (u32::from(NUM_4X4_WIDE[usize::from(b)]) * 4, u32::from(NUM_4X4_HIGH[usize::from(b)]) * 4);
            assert_eq!(tx_width(t).unwrap(), bw.min(64), "block {b}");
            assert_eq!(tx_height(t).unwrap(), bh.min(64), "block {b}");
        }
    }

    #[test]
    fn layouts_follow_the_spec_calls() {
        // TX_16X16 at (4, 8), in 4x4 units: 4x4.
        let tx = 2;
        let none = tx_partition_layout(4, 8, tx, TX_PARTITION_NONE).unwrap();
        assert_eq!(none.blocks(), &[TxBlock { row: 4, col: 8, h4: 4, w4: 4, mid: false, scan_order: false, tx_size: 2 }]);
        let split = tx_partition_layout(4, 8, tx, TX_PARTITION_SPLIT).unwrap();
        let pos: Vec<(u32, u32)> = split.blocks().iter().map(|b| (b.row, b.col)).collect();
        assert_eq!(pos, [(4, 10), (4, 8), (6, 8), (6, 10)]);
        assert_eq!(split.tx_size, 1);
        let horz = tx_partition_layout(4, 8, tx, TX_PARTITION_HORZ).unwrap();
        assert_eq!(horz.blocks().iter().map(|b| (b.row, b.col, b.tx_size)).collect::<Vec<_>>(), [(4, 8, 8), (6, 8, 8)]);
        assert_eq!(horz.tx_size, find_tx_size(16, 8));
        let v4 = tx_partition_layout(0, 0, tx, TX_PARTITION_VERT4).unwrap();
        assert_eq!(v4.blocks().iter().map(|b| b.col).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(v4.tx_size, find_tx_size(4, 16));
    }

    #[test]
    fn five_way_layouts_cover_the_block() {
        // TX_32X32: a 5-way partition tiles the 8x8 units exactly once.
        for part in [TX_PARTITION_HORZ5, TX_PARTITION_VERT5] {
            let l = tx_partition_layout(0, 0, 3, part).unwrap();
            assert_eq!(l.blocks().len(), 5);
            let mut covered = [[0u8; 8]; 8];
            for b in l.blocks() {
                for r in b.row..b.row + b.h4 {
                    for c in b.col..b.col + b.w4 {
                        covered[r as usize][c as usize] += 1;
                    }
                }
            }
            assert!(covered.iter().flatten().all(|&n| n == 1), "{part}");
            assert!(!l.blocks()[0].mid);
            assert!(l.blocks()[1..].iter().all(|b| b.mid));
            assert_eq!(l.blocks()[0].scan_order, part == TX_PARTITION_VERT5);
        }
    }

    #[test]
    fn impossible_partitions_are_errors() {
        // 4x4 cannot be split further; unknown partition values and sizes fail.
        assert!(tx_partition_layout(0, 0, TX_4X4, TX_PARTITION_SPLIT).is_err());
        assert!(tx_partition_layout(0, 0, TX_4X4, TX_PARTITION_HORZ).is_err());
        assert!(tx_partition_layout(0, 0, 2, 8).is_err());
        assert!(tx_partition_layout(0, 0, 40, TX_PARTITION_NONE).is_err());
    }

    #[test]
    fn partition_outside_the_frame_reads_nothing() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = params(BLOCK_16X16);
        p.mi_rows = 4;
        p.mi_cols = 4;
        assert_eq!(read_tx_partition(&mut sym, &mut cdfs, &p, 4, 0, 2).unwrap(), None);
        assert_eq!(read_tx_partition(&mut sym, &mut cdfs, &p, 0, 4, 2).unwrap(), None);
    }

    #[test]
    fn lossless_reads() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(0);
        let mut p = params(BLOCK_32X32);
        p.lossless = true;
        // intra, not fsc: TX_4X4 without a symbol read
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p, true).unwrap(), TxSizeRead::Uniform { tx_size: TX_4X4 });
        p.is_inter = true;
        for _ in 0..16 {
            let t = read_tx_size(&mut sym, &mut cdfs, &p, true).unwrap().tx_size();
            assert!(t == TX_4X4 || t == 3);
        }
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p, false).unwrap().tx_size(), TX_4X4);
        // 64x16 uses at most 32x16: min(32, w) x min(32, h)
        p.mi_size = BLOCK_64X16;
        for _ in 0..16 {
            let t = read_tx_size(&mut sym, &mut cdfs, &p, true).unwrap().tx_size();
            assert!(t == TX_4X4 || t == find_tx_size(32, 16));
        }
    }

    #[test]
    fn tx_size_without_select_is_the_maximum() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = params(BLOCK_16X8);
        p.tx_mode_select = false;
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p, true).unwrap(), TxSizeRead::Uniform { tx_size: MAX_TX_SIZE_RECT[usize::from(BLOCK_16X8)] });
        p.tx_mode_select = true;
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p, false).unwrap().tx_size(), find_tx_size(16, 8));
        p.mi_size = BLOCK_4X4;
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p, true).unwrap().tx_size(), TX_4X4);
        p.mi_size = BLOCK_128X64;
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p, true).unwrap(), TxSizeRead::Chunks { tx_size: TX_64X64 });
        p.mi_size = BLOCK_64X128;
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p, true).unwrap(), TxSizeRead::Chunks { tx_size: TX_64X64 });
    }

    #[test]
    fn reads_stay_in_range_for_every_block_size() {
        let d = data();
        for seed in 0..24usize {
            for reduced in [false, true] {
                let mut sym = SymbolDecoder::new(&d[seed..], false).unwrap();
                let mut cdfs = CdfSet::new(100).with_reduced_tx_part_set(reduced);
                for mi_size in 0..BLOCK_SIZES as u8 {
                    for (is_inter, fsc_mode, skip_flag) in [(false, false, false), (true, false, false), (true, false, true), (false, true, false)] {
                        let mut p = params(mi_size);
                        p.is_inter = is_inter;
                        p.fsc_mode = fsc_mode;
                        p.skip_flag = skip_flag;
                        p.reduced_tx_part_set = reduced;
                        // Random data can pick a partition that does not exist for the transform size
                        // (a nonconformant stream): that is the one allowed error.
                        let r = match read_block_tx_size(&mut sym, &mut cdfs, &p) {
                            Ok(r) => r,
                            Err(e) => {
                                assert_eq!(e, Error::Invalid("transform partition size"));
                                continue;
                            }
                        };
                        let max = MAX_TX_SIZE_RECT[usize::from(mi_size)];
                        match &r {
                            BlockTxSize::Uniform { tx_size } => assert_eq!(*tx_size, max),
                            BlockTxSize::Chunks { tx_size } => assert_eq!(*tx_size, TX_64X64),
                            BlockTxSize::Partitioned { layouts, tx_size } => {
                                assert!(!layouts.is_empty());
                                assert_ne!(*tx_size, TX_INVALID);
                                // Every layout tiles whole maximum-size transform blocks.
                                let area = tx_width(max).unwrap() * tx_height(max).unwrap() / 16;
                                for l in layouts {
                                    let sum: u32 = l.blocks().iter().map(|b| b.w4 * b.h4).sum();
                                    assert_eq!(sum, area, "block {mi_size}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn inter_blocks_read_one_partition_per_transform_block() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = params(BLOCK_128X128);
        p.is_inter = true;
        match read_block_tx_size(&mut sym, &mut cdfs, &p).unwrap() {
            // 128x128 holds four 64x64 transform blocks; blocks above 64 never partition.
            BlockTxSize::Partitioned { layouts, tx_size } => {
                assert_eq!(layouts.len(), 4);
                assert!(layouts.iter().all(|l| l.blocks().len() == 1 && l.tx_size == TX_64X64));
                assert_eq!(tx_size, TX_64X64);
            }
            other => panic!("unexpected {other:?}"),
        }
        // Positions beyond the frame are skipped.
        p.mi_rows = 16;
        p.mi_cols = 64;
        match read_block_tx_size(&mut sym, &mut cdfs, &p).unwrap() {
            BlockTxSize::Partitioned { layouts, .. } => assert_eq!(layouts.len(), 2),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn bad_block_size_is_an_error() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        assert!(read_block_tx_size(&mut sym, &mut cdfs, &params(40)).is_err());
    }
}
