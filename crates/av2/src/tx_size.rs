//! Transform size syntax (spec §5.20.6.1–5.20.6.2) and the transform size tables.
//!
//! Only the paths without a transform partition are decoded: when `TX_MODE_SELECT` lets a block
//! choose a partition (`read_tx_partition`), [`read_tx_size`] returns [`Error::Unsupported`]; the
//! intra corpus streams do not select transform sizes.

use crate::block_flags::SIZE_GROUP;
use crate::block_tables::{BLOCK_4X4, BLOCK_SIZES, NUM_4X4_HIGH, NUM_4X4_WIDE};
use crate::cdf_default::DEFAULT_LOSSLESS_TX_SIZE_CDF;
use crate::cdf_set::CdfSet;
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

pub const TX_4X4: u8 = 0;
pub const TX_8X8: u8 = 1;
pub const TX_16X16: u8 = 2;
pub const TX_32X32: u8 = 3;
pub const TX_64X64: u8 = 4;
pub const TX_INVALID: u8 = 255;
pub const TX_SIZES_ALL: usize = 25;

/// `Tx_Width` / `Tx_Height` in samples, indexed by `TxSize` (Table 6.x of the TxSize semantics).
pub const TX_WIDTH: [u8; TX_SIZES_ALL] = [4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64, 4, 32, 8, 64, 4, 64];
pub const TX_HEIGHT: [u8; TX_SIZES_ALL] = [4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16, 32, 4, 64, 8, 64, 4];

/// `Max_Tx_Size_Rect`, indexed by block size.
pub const MAX_TX_SIZE_RECT: [u8; BLOCK_SIZES] = [0, 5, 6, 1, 7, 8, 2, 9, 10, 3, 11, 12, 4, 4, 4, 4, 4, 4, 4, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22];

/// `find_tx_size`: the transform size with the given dimensions in samples, or [`TX_INVALID`].
pub fn find_tx_size(w: u32, h: u32) -> u8 {
    (0..TX_SIZES_ALL).find(|&i| u32::from(TX_WIDTH[i]) == w && u32::from(TX_HEIGHT[i]) == h).map_or(TX_INVALID, |i| i as u8)
}

/// Inputs of `read_tx_size`.
#[derive(Debug, Clone, Copy)]
pub struct TxSizeInputs {
    pub lossless: bool,
    pub mi_size: u8,
    pub is_inter: bool,
    pub fsc_mode: bool,
    pub allow_select: bool,
    /// `TxMode == TX_MODE_SELECT`.
    pub tx_mode_select: bool,
}

/// `read_tx_size` for the cases without a transform partition: returns `TxSize`.
pub fn read_tx_size(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &TxSizeInputs) -> Result<u8> {
    let size = usize::from(p.mi_size);
    let w = u32::from(*NUM_4X4_WIDE.get(size).ok_or(Error::Invalid("block size"))?) * 4;
    let h = u32::from(*NUM_4X4_HIGH.get(size).ok_or(Error::Invalid("block size"))?) * 4;
    if p.lossless {
        if p.mi_size == BLOCK_4X4 || (!p.is_inter && !p.fsc_mode) || !p.allow_select {
            return Ok(TX_4X4);
        }
        let group = usize::from(SIZE_GROUP[size]);
        let big = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_LOSSLESS_TX_SIZE_CDF, &[group, usize::from(p.is_inter)])?)? != 0;
        return Ok(if big { find_tx_size(w.min(32), h.min(32)) } else { TX_4X4 });
    }
    if p.mi_size > BLOCK_4X4 && p.allow_select && p.tx_mode_select {
        return Err(Error::Unsupported("transform partition (TX_MODE_SELECT)"));
    }
    Ok(MAX_TX_SIZE_RECT[size])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_16X16, BLOCK_64X64};

    #[test]
    fn max_tx_size_rect_matches_block_dimensions() {
        for b in 0..BLOCK_SIZES {
            let t = usize::from(MAX_TX_SIZE_RECT[b]);
            let bw = u32::from(NUM_4X4_WIDE[b]) * 4;
            let bh = u32::from(NUM_4X4_HIGH[b]) * 4;
            assert_eq!(u32::from(TX_WIDTH[t]), bw.min(64), "width of block {b}");
            assert_eq!(u32::from(TX_HEIGHT[t]), bh.min(64), "height of block {b}");
        }
    }

    #[test]
    fn find_tx_size_roundtrip() {
        for i in 0..TX_SIZES_ALL {
            assert_eq!(usize::from(find_tx_size(u32::from(TX_WIDTH[i]), u32::from(TX_HEIGHT[i]))), i);
        }
        assert_eq!(find_tx_size(128, 128), TX_INVALID);
    }

    #[test]
    fn no_select_uses_the_largest_transform() {
        let d = [0x5au8; 16];
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let mut p = TxSizeInputs { lossless: false, mi_size: BLOCK_16X16, is_inter: false, fsc_mode: false, allow_select: true, tx_mode_select: false };
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p).unwrap(), TX_16X16);
        p.mi_size = BLOCK_64X64;
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p).unwrap(), TX_64X64);
        p.tx_mode_select = true;
        assert!(matches!(read_tx_size(&mut sym, &mut cdfs, &p), Err(Error::Unsupported(_))));
        p.allow_select = false;
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p).unwrap(), TX_64X64);
    }

    #[test]
    fn lossless_intra_without_fsc_is_4x4() {
        let d = [0x5au8; 16];
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let p = TxSizeInputs { lossless: true, mi_size: BLOCK_16X16, is_inter: false, fsc_mode: false, allow_select: true, tx_mode_select: false };
        assert_eq!(read_tx_size(&mut sym, &mut cdfs, &p).unwrap(), TX_4X4);
        let p = TxSizeInputs { fsc_mode: true, ..p };
        let t = read_tx_size(&mut sym, &mut cdfs, &p).unwrap();
        assert!(t == TX_4X4 || t == TX_16X16);
    }
}
