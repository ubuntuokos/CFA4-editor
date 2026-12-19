//! DIP and luma palette mode info syntax of the intra frame mode info (spec §5.20.7.9 and
//! §5.20.8.1): `dip_mode_info`, `palette_mode_info` for the Y plane and `get_palette_cache`.
//!
//! The symbol reads use the § 8.3.2 CDF selection; the neighbour data (`UseDip` of the `NPos`
//! blocks, the above and left palettes) are inputs the block decoder supplies.

use crate::block_tables::{NUM_4X4_HIGH, NUM_4X4_WIDE};
use crate::cdf_default::{DEFAULT_DIP_MODE_CDF, DEFAULT_PALETTE_Y_MODE_CDF, DEFAULT_PALETTE_Y_SIZE_CDF, DEFAULT_USE_DIP_CDF};
use crate::cdf_set::CdfSet;
use crate::intra_mode::DC_PRED;
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

/// `PALETTE_COLORS`: the largest palette.
pub const PALETTE_COLORS: usize = 8;

/// Inputs of `dip_mode_info`.
#[derive(Debug, Clone, Copy)]
pub struct DipInputs {
    pub enable_dip: bool,
    pub y_mode: u8,
    pub palette_size_y: usize,
    pub mi_size: u8,
    /// Sum of `UseDip` over the `NNum` neighbours of `NPos`.
    pub neighbour_use_dip: usize,
}

/// Result of `dip_mode_info`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DipInfo {
    pub use_dip: bool,
    pub dip_transpose: bool,
    pub dip_mode: u8,
}

/// `dip_mode_info()`.
pub fn read_dip_mode_info(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &DipInputs) -> Result<DipInfo> {
    let size = usize::from(p.mi_size);
    let (Some(&w4), Some(&h4)) = (NUM_4X4_WIDE.get(size), NUM_4X4_HIGH.get(size)) else {
        return Err(Error::Invalid("block size"));
    };
    let (w, h) = (u32::from(w4) * 4, u32::from(h4) * 4);
    if !(p.enable_dip && p.y_mode == DC_PRED && p.palette_size_y == 0 && w > 4 && h > 4 && w * h >= 128) {
        return Ok(DipInfo::default());
    }
    let ctx = p.neighbour_use_dip.min(2);
    let use_dip = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_USE_DIP_CDF, &[ctx])?)? != 0;
    if !use_dip {
        return Ok(DipInfo::default());
    }
    let dip_transpose = sym.read_literal(1) != 0;
    let dip_mode = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_DIP_MODE_CDF, &[])?)? as u8;
    Ok(DipInfo { use_dip, dip_transpose, dip_mode })
}

/// A luma palette (`PaletteSizeY` and `palette_colors_y`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Palette {
    pub size: usize,
    pub colors: [u16; PALETTE_COLORS],
}

impl Palette {
    pub fn colors(&self) -> &[u16] {
        self.colors.get(..self.size).unwrap_or(&[])
    }
}

/// `get_palette_cache()`: interleaves the above and left palettes. `above` is empty unless
/// `(MiRow * MI_SIZE) % 64 != 0`, `left` is empty unless `AvailL`. Returns the cache and its length.
pub fn get_palette_cache(above: &[u16], left: &[u16]) -> ([u16; 2 * PALETTE_COLORS], usize) {
    let above = above.get(..PALETTE_COLORS.min(above.len())).unwrap_or(&[]);
    let left = left.get(..PALETTE_COLORS.min(left.len())).unwrap_or(&[]);
    let mut cache = [0u16; 2 * PALETTE_COLORS];
    let (mut a, mut l, mut n) = (0, 0, 0);
    while a < above.len() || l < left.len() {
        if let Some(&v) = above.get(a) {
            a += 1;
            cache[n] = v;
            n += 1;
        }
        if let Some(&v) = left.get(l) {
            l += 1;
            cache[n] = v;
            n += 1;
        }
    }
    (cache, n)
}

/// `CeilLog2( x )` (§4.7).
fn ceil_log2(x: u32) -> u32 {
    if x < 2 {
        return 0;
    }
    let (mut i, mut p) = (1, 2u32);
    while p < x {
        i += 1;
        p <<= 1;
    }
    i
}

/// Inputs of the Y part of `palette_mode_info`.
#[derive(Debug, Clone, Copy)]
pub struct PaletteInputs<'a> {
    /// `PlaneStart == 0 && YMode == DC_PRED` (otherwise nothing is read).
    pub allowed: bool,
    pub bit_depth: u32,
    pub above: &'a [u16],
    pub left: &'a [u16],
}

/// The luma part of `palette_mode_info()`; the block's palette is empty when no `has_palette_y`
/// is read or it is 0.
pub fn read_palette_mode_info(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &PaletteInputs<'_>) -> Result<Palette> {
    let mut pal = Palette::default();
    if !p.allowed {
        return Ok(pal);
    }
    if !(8..=12).contains(&p.bit_depth) {
        return Err(Error::Invalid("bit depth"));
    }
    if sym.read_symbol(cdfs.cdf_mut(&DEFAULT_PALETTE_Y_MODE_CDF, &[])?)? == 0 {
        return Ok(pal);
    }
    let size = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_PALETTE_Y_SIZE_CDF, &[])?)? as usize + 2;
    pal.size = size;
    let (cache, cache_n) = get_palette_cache(p.above, p.left);
    let max_val = (1u32 << p.bit_depth) - 1;
    let mut idx = 0usize;
    let mut i = 0usize;
    while i < cache_n && idx < size {
        if sym.read_literal(1) != 0 {
            pal.colors[idx] = cache[i];
            idx += 1;
        }
        i += 1;
    }
    if idx < size {
        pal.colors[idx] = sym.read_literal(p.bit_depth) as u16;
        idx += 1;
    }
    let mut palette_bits = 0;
    if idx < size {
        palette_bits = p.bit_depth - 3 + sym.read_literal(2);
    }
    while idx < size {
        let delta = sym.read_literal(palette_bits) + 1;
        let prev = u32::from(pal.colors[idx - 1]);
        let color = (prev + delta).min(max_val);
        pal.colors[idx] = color as u16;
        palette_bits = palette_bits.min(ceil_log2(max_val - color));
        idx += 1;
    }
    pal.colors[..size].sort_unstable();
    Ok(pal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_4X4, BLOCK_8X8, BLOCK_16X16};

    fn data() -> Vec<u8> {
        (0..96u32).map(|i| (i * 151 + 29) as u8).collect()
    }

    #[test]
    fn palette_cache_interleaves() {
        let (c, n) = get_palette_cache(&[1, 2, 3], &[10, 20]);
        assert_eq!(&c[..n], &[1, 10, 2, 20, 3]);
        let (c, n) = get_palette_cache(&[], &[7, 8]);
        assert_eq!(&c[..n], &[7, 8]);
        assert_eq!(get_palette_cache(&[], &[]).1, 0);
    }

    #[test]
    fn ceil_log2_matches_spec() {
        assert_eq!([0, 1, 2, 3, 4, 5, 255, 256, 257].map(ceil_log2), [0, 0, 1, 2, 2, 3, 8, 8, 9]);
    }

    #[test]
    fn dip_not_read_when_conditions_fail() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let base = DipInputs { enable_dip: true, y_mode: DC_PRED, palette_size_y: 0, mi_size: BLOCK_16X16, neighbour_use_dip: 0 };
        for p in [
            DipInputs { enable_dip: false, ..base },
            DipInputs { y_mode: 1, ..base },
            DipInputs { palette_size_y: 2, ..base },
            DipInputs { mi_size: BLOCK_4X4, ..base },
            DipInputs { mi_size: BLOCK_8X8, ..base },
        ] {
            assert_eq!(read_dip_mode_info(&mut sym, &mut cdfs, &p).unwrap(), DipInfo::default());
        }
        assert_eq!(cdfs, CdfSet::new(100));
    }

    #[test]
    fn dip_read_stays_in_range() {
        for seed in 0..32u32 {
            let d: Vec<u8> = (0..64u32).map(|i| (i * 37 + seed * 101 + 11) as u8).collect();
            let mut sym = SymbolDecoder::new(&d, false).unwrap();
            let mut cdfs = CdfSet::new(100);
            let p = DipInputs { enable_dip: true, y_mode: DC_PRED, palette_size_y: 0, mi_size: BLOCK_16X16, neighbour_use_dip: 2 };
            let r = read_dip_mode_info(&mut sym, &mut cdfs, &p).unwrap();
            assert!(r.dip_mode < 6);
            assert!(r.use_dip || (!r.dip_transpose && r.dip_mode == 0));
        }
    }

    #[test]
    fn palette_is_sorted_and_in_range() {
        for seed in 0..64u32 {
            let d: Vec<u8> = (0..96u32).map(|i| (i * 53 + seed * 131 + 7) as u8).collect();
            let mut sym = SymbolDecoder::new(&d, false).unwrap();
            let mut cdfs = CdfSet::new(100);
            let p = PaletteInputs { allowed: true, bit_depth: 10, above: &[5, 900], left: &[300] };
            let pal = read_palette_mode_info(&mut sym, &mut cdfs, &p).unwrap();
            assert!(pal.size == 0 || (2..=8).contains(&pal.size));
            assert!(pal.colors().windows(2).all(|w| w[0] <= w[1]));
            assert!(pal.colors().iter().all(|&c| c < 1024));
        }
    }

    #[test]
    fn palette_not_read_when_disallowed() {
        let d = data();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let p = PaletteInputs { allowed: false, bit_depth: 8, above: &[], left: &[] };
        assert_eq!(read_palette_mode_info(&mut sym, &mut cdfs, &p).unwrap(), Palette::default());
        assert_eq!(cdfs, CdfSet::new(100));
    }
}
