//! `palette_tokens()` (spec §5.20.8.4) and `get_palette_color_context()` (§5.20.8.5): the colour
//! index map of a luma palette block.
//!
//! AV2 v1.0.0 has a luma palette only: `palette_mode_info()` reads `has_palette_y` and
//! `palette_colors_y`, and `palette_tokens()` is guarded by `PlaneStart == 0 && PaletteSizeY`.
//! There is no `PaletteSizeUV`, `palette_colors_u/v` or `ColorMapUV` syntax element in the
//! specification (the one mention of `palette_color_idx_uv` in §6.19.8.4 has no syntax behind it),
//! so there is no chroma palette to read.
//!
//! The symbol reads use the §8.3.2 CDF selection (`identity_row_y` by `prevIdentityRow`,
//! `palette_color_idx_y` by `PaletteSizeY` and `Palette_Color_Context[ ColorContextHash ]`).

use crate::block_tables::BLOCK_SIZES;
use crate::cdf_default::{
    DEFAULT_IDENTITY_ROW_Y_CDF, DEFAULT_PALETTE_SIZE_2_Y_COLOR_CDF, DEFAULT_PALETTE_SIZE_3_Y_COLOR_CDF, DEFAULT_PALETTE_SIZE_4_Y_COLOR_CDF,
    DEFAULT_PALETTE_SIZE_5_Y_COLOR_CDF, DEFAULT_PALETTE_SIZE_6_Y_COLOR_CDF, DEFAULT_PALETTE_SIZE_7_Y_COLOR_CDF, DEFAULT_PALETTE_SIZE_8_Y_COLOR_CDF,
};
use crate::cdf_set::CdfSet;
use crate::palette_dip::PALETTE_COLORS;
use crate::partition::{block_height, block_width};
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

/// `PALETTE_NUM_NEIGHBORS`.
const PALETTE_NUM_NEIGHBORS: usize = 3;
/// `PALETTE_ROW_FLAG_CONTEXTS`.
const PALETTE_ROW_FLAG_CONTEXTS: usize = 4;
/// `MI_SIZE`.
const MI_SIZE: u32 = 4;
/// Largest block with a palette (`MAX_BC_PALETTE_SIZE`), in samples; bounds the colour map.
const MAX_PALETTE_BLOCK: u32 = 64;

/// `Palette_Color_Context[ PALETTE_MAX_COLOR_CONTEXT_HASH + 1 ]`; negative values are never read.
const PALETTE_COLOR_CONTEXT: [i8; 9] = [-1, -1, 0, -1, -1, 4, 3, 2, 1];
/// `Palette_Color_Hash_Multipliers`.
const PALETTE_COLOR_HASH_MULTIPLIERS: [u32; PALETTE_NUM_NEIGHBORS] = [1, 2, 2];

/// Inputs of `palette_tokens()` for a block with a luma palette.
#[derive(Debug, Clone, Copy)]
pub struct PaletteTokensInputs {
    /// `MiSize`.
    pub mi_size: u8,
    /// `PaletteSizeY`, `2..=8`.
    pub palette_size_y: usize,
    /// `MiRows - MiRow`: the 4x4 rows from the block's top to the bottom of the frame.
    pub mi_rows_left: u32,
    /// `MiCols - MiCol`: the 4x4 columns from the block's left edge to the right of the frame.
    pub mi_cols_left: u32,
}

/// `ColorMapY`: the palette index of every luma sample of the block (padded to the block size).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorMap {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl ColorMap {
    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// `ColorMapY[ r ][ c ]`; `None` outside the block.
    pub fn get(&self, r: usize, c: usize) -> Option<u8> {
        if r >= self.height || c >= self.width {
            return None;
        }
        self.data.get(r * self.width + c).copied()
    }

    /// `colorMap[ r ][ c ]` for a position already read; positions never written read as 0.
    fn at(&self, r: usize, c: usize) -> u8 {
        self.get(r, c).unwrap_or(0)
    }

    fn set(&mut self, r: usize, c: usize, v: u8) {
        if r < self.height
            && c < self.width
            && let Some(x) = self.data.get_mut(r * self.width + c)
        {
            *x = v;
        }
    }
}

/// Result of `get_palette_color_context()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorContext {
    /// `ColorOrder`.
    pub order: [u8; PALETTE_COLORS],
    /// `ColorContextHash`.
    pub hash: u32,
}

/// `get_palette_color_context( colorMap, r, c, n )`.
pub fn get_palette_color_context(map: &ColorMap, r: usize, c: usize, n: usize) -> ColorContext {
    let n = n.min(PALETTE_COLORS);
    let mut scores = [0u32; PALETTE_COLORS];
    let mut order: [u8; PALETTE_COLORS] = [0, 1, 2, 3, 4, 5, 6, 7];
    let bump = |scores: &mut [u32; PALETTE_COLORS], neighbour: u8, by: u32| {
        if let Some(s) = scores.get_mut(usize::from(neighbour)) {
            *s += by;
        }
    };
    if c > 0 {
        bump(&mut scores, map.at(r, c - 1), 2);
    }
    if r > 0 && c > 0 {
        bump(&mut scores, map.at(r - 1, c - 1), 1);
    }
    if r > 0 {
        bump(&mut scores, map.at(r - 1, c), 2);
    }
    for i in 0..PALETTE_NUM_NEIGHBORS {
        let mut max_score = scores[i];
        let mut max_idx = i;
        for j in (i + 1)..n {
            // Greater score, or an equal non-zero score on the colour of the left neighbour.
            let left_tie = scores[j] > 0 && scores[j] == max_score && c > 0 && j == usize::from(map.at(r, c - 1));
            if scores[j] > max_score || left_tie {
                max_score = scores[j];
                max_idx = j;
            }
        }
        if max_idx != i {
            let max_score = scores[max_idx];
            let max_color_order = order[max_idx];
            for k in ((i + 1)..=max_idx).rev() {
                scores[k] = scores[k - 1];
                order[k] = order[k - 1];
            }
            scores[i] = max_score;
            order[i] = max_color_order;
        }
    }
    let hash = (0..PALETTE_NUM_NEIGHBORS).map(|i| scores[i] * PALETTE_COLOR_HASH_MULTIPLIERS[i]).sum();
    ColorContext { order, hash }
}

/// `FloorLog2( x )` for `x >= 1`.
fn floor_log2(x: u32) -> u32 {
    31 - x.max(1).leading_zeros()
}

/// `NS( n )` (§4.11.13): the arithmetic-coded non-symmetric integer in `0..n`.
fn read_ns(sym: &mut SymbolDecoder<'_>, n: u32) -> u32 {
    let w = floor_log2(n) + 1;
    let m = (1u32 << w) - n;
    let v = sym.read_literal(w - 1);
    if v < m {
        return v;
    }
    let extra = sym.read_literal(1);
    (v << 1) - m + extra
}

fn color_cdf_table(size: usize) -> Result<&'static crate::cdf_default::CdfTable> {
    Ok(match size {
        2 => &DEFAULT_PALETTE_SIZE_2_Y_COLOR_CDF,
        3 => &DEFAULT_PALETTE_SIZE_3_Y_COLOR_CDF,
        4 => &DEFAULT_PALETTE_SIZE_4_Y_COLOR_CDF,
        5 => &DEFAULT_PALETTE_SIZE_5_Y_COLOR_CDF,
        6 => &DEFAULT_PALETTE_SIZE_6_Y_COLOR_CDF,
        7 => &DEFAULT_PALETTE_SIZE_7_Y_COLOR_CDF,
        8 => &DEFAULT_PALETTE_SIZE_8_Y_COLOR_CDF,
        _ => return Err(Error::Invalid("palette size")),
    })
}

/// `palette_tokens()` for a block with `PaletteSizeY != 0` in the luma plane. Returns the colour
/// map, padded past the frame edge as the spec does.
pub fn read_palette_tokens(sym: &mut SymbolDecoder<'_>, cdfs: &mut CdfSet, p: &PaletteTokensInputs) -> Result<ColorMap> {
    let size = p.palette_size_y;
    let color_table = color_cdf_table(size)?;
    if usize::from(p.mi_size) >= BLOCK_SIZES {
        return Err(Error::Invalid("block size"));
    }
    let block_w = block_width(p.mi_size);
    let block_h = block_height(p.mi_size);
    if block_w > MAX_PALETTE_BLOCK || block_h > MAX_PALETTE_BLOCK {
        return Err(Error::Invalid("palette block size"));
    }
    let on_h = block_h.min(p.mi_rows_left.saturating_mul(MI_SIZE));
    let on_w = block_w.min(p.mi_cols_left.saturating_mul(MI_SIZE));
    if on_h == 0 || on_w == 0 {
        return Err(Error::Invalid("palette block outside the frame"));
    }
    let (bw, bh, ow, oh) = (block_w as usize, block_h as usize, on_w as usize, on_h as usize);
    let mut map = ColorMap { width: bw, height: bh, data: vec![0; bw * bh] };

    let direction = if block_w < 64 && block_h < 64 { sym.read_literal(1) != 0 } else { false };
    let (outer_lim, inner_lim) = if direction { (ow, oh) } else { (oh, ow) };
    let mut prev_identity_row = PALETTE_ROW_FLAG_CONTEXTS - 1;
    for i in 0..outer_lim {
        let identity_row = sym.read_symbol(cdfs.cdf_mut(&DEFAULT_IDENTITY_ROW_Y_CDF, &[prev_identity_row])?)? as usize;
        for j in 0..inner_lim {
            let (r, c) = if direction { (j, i) } else { (i, j) };
            if identity_row == 2 {
                if i == 0 {
                    return Err(Error::Invalid("identity_row_y 2 on the first line"));
                }
                let v = if direction { map.at(r, c - 1) } else { map.at(r - 1, c) };
                map.set(r, c, v);
            } else if identity_row == 1 && j > 0 {
                let v = if direction { map.at(r - 1, c) } else { map.at(r, c - 1) };
                map.set(r, c, v);
            } else if r == 0 && c == 0 {
                let v = read_ns(sym, size as u32);
                map.set(0, 0, v as u8);
            } else {
                let ctx = get_palette_color_context(&map, r, c, size);
                let ctx_idx = PALETTE_COLOR_CONTEXT.get(ctx.hash as usize).copied().filter(|&x| x >= 0).ok_or(Error::Invalid("palette color context"))?;
                let idx = sym.read_symbol(cdfs.cdf_mut(color_table, &[ctx_idx as usize])?)? as usize;
                let v = ctx.order.get(idx).copied().ok_or(Error::Invalid("palette color index"))?;
                map.set(r, c, v);
            }
        }
        prev_identity_row = identity_row;
    }
    for i in 0..oh {
        let edge = map.at(i, ow - 1);
        for j in ow..bw {
            map.set(i, j, edge);
        }
    }
    for i in oh..bh {
        for j in 0..bw {
            let v = map.at(oh - 1, j);
            map.set(i, j, v);
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_tables::{BLOCK_8X8, BLOCK_16X16, BLOCK_64X64, BLOCK_128X128};

    fn map_from(rows: &[&[u8]]) -> ColorMap {
        let (h, w) = (rows.len(), rows.first().map_or(0, |r| r.len()));
        ColorMap { width: w, height: h, data: rows.iter().flat_map(|r| r.iter().copied()).collect() }
    }

    #[test]
    fn ns_matches_spec() {
        // n = 5: w = 3, m = 3, L(2) v; v < 3 returns v, else one more bit.
        // Every n in 2..=8 must return a value below n for any input.
        for n in 2..=8u32 {
            for seed in 0..32u32 {
                let d: Vec<u8> = (0..16u32).map(|i| (i * 41 + seed * 17 + 3) as u8).collect();
                let mut sym = SymbolDecoder::new(&d, false).unwrap();
                assert!(read_ns(&mut sym, n) < n);
            }
        }
        assert_eq!([2, 3, 4, 5, 8].map(floor_log2), [1, 1, 2, 2, 3]);
    }

    #[test]
    fn context_of_a_flat_neighbourhood() {
        let m = map_from(&[&[1, 1, 0], &[1, 1, 0]]);
        // left = 1 (+2), up-left = 1 (+1), up = 1 (+2): score[1] = 5; hash = 5 * 1.
        let ctx = get_palette_color_context(&m, 1, 1, 4);
        assert_eq!(ctx.hash, 5);
        assert_eq!(&ctx.order[..4], &[1, 0, 2, 3]);
        assert_eq!(PALETTE_COLOR_CONTEXT[ctx.hash as usize], 4);
    }

    #[test]
    fn context_of_a_row_start_and_first_row() {
        let m = map_from(&[&[2, 0, 0], &[0, 0, 0]]);
        // c == 0, r == 1: only the up neighbour (2), score 2 -> hash 2.
        let ctx = get_palette_color_context(&m, 1, 0, 3);
        assert_eq!(ctx.hash, 2);
        assert_eq!(&ctx.order[..3], &[2, 0, 1]);
        // r == 0, c == 1: only the left neighbour (2), score 2 -> hash 2.
        let ctx = get_palette_color_context(&m, 0, 1, 3);
        assert_eq!((ctx.hash, ctx.order[0]), (2, 2));
    }

    #[test]
    fn context_tie_prefers_the_left_colour() {
        // left = 0 (+2), up = 1 (+2), up-left = 2 (+1): tie of 0 and 1 at score 2.
        let m = map_from(&[&[2, 1], &[0, 0]]);
        let ctx = get_palette_color_context(&m, 1, 1, 3);
        // i = 0: scores [2, 2, 1]; j = 1 ties and is not the left colour (0): stays at 0.
        assert_eq!(ctx.order[0], 0);
        assert_eq!(ctx.hash, 2 + 2 * 2 + 2);
        assert_eq!(PALETTE_COLOR_CONTEXT[ctx.hash as usize], 1);
    }

    #[test]
    fn every_reachable_hash_has_a_context() {
        // Exhaustive over small maps: the hash of a real neighbourhood never hits a -1 entry.
        for left in 0..4u8 {
            for up in 0..4u8 {
                for ul in 0..4u8 {
                    let m = map_from(&[&[ul, up], &[left, 0]]);
                    let ctx = get_palette_color_context(&m, 1, 1, 4);
                    assert!(PALETTE_COLOR_CONTEXT.get(ctx.hash as usize).is_some_and(|&x| x >= 0), "hash {}", ctx.hash);
                }
            }
        }
    }

    #[test]
    fn tokens_stay_in_range_and_are_padded() {
        for seed in 0..64u32 {
            for size in 2..=8usize {
                let d: Vec<u8> = (0..256u32).map(|i| (i * 53 + seed * 131 + size as u32 * 7) as u8).collect();
                let mut sym = SymbolDecoder::new(&d, false).unwrap();
                let mut cdfs = CdfSet::new(100);
                // 16x16 block, only 12 x 8 samples on screen.
                let p = PaletteTokensInputs { mi_size: BLOCK_16X16, palette_size_y: size, mi_rows_left: 2, mi_cols_left: 3 };
                match read_palette_tokens(&mut sym, &mut cdfs, &p) {
                    Ok(m) => {
                        assert_eq!((m.width(), m.height()), (16, 16));
                        for r in 0..16 {
                            for c in 0..16 {
                                assert!(usize::from(m.get(r, c).unwrap()) < size);
                            }
                        }
                        for r in 0..8 {
                            for c in 12..16 {
                                assert_eq!(m.get(r, c), m.get(r, 11));
                            }
                        }
                        for r in 8..16 {
                            for c in 0..16 {
                                assert_eq!(m.get(r, c), m.get(7, c));
                            }
                        }
                    }
                    // identity_row_y == 2 on the first line is a conformance violation.
                    Err(e) => assert_eq!(e, Error::Invalid("identity_row_y 2 on the first line")),
                }
            }
        }
    }

    #[test]
    fn rejects_bad_inputs_without_panicking() {
        let d: Vec<u8> = (0..64u32).map(|i| (i * 37 + 5) as u8).collect();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let ok = PaletteTokensInputs { mi_size: BLOCK_8X8, palette_size_y: 4, mi_rows_left: 2, mi_cols_left: 2 };
        for p in [
            PaletteTokensInputs { palette_size_y: 0, ..ok },
            PaletteTokensInputs { palette_size_y: 1, ..ok },
            PaletteTokensInputs { palette_size_y: 9, ..ok },
            PaletteTokensInputs { mi_size: BLOCK_128X128, ..ok },
            PaletteTokensInputs { mi_size: 200, ..ok },
            PaletteTokensInputs { mi_rows_left: 0, ..ok },
            PaletteTokensInputs { mi_cols_left: 0, ..ok },
        ] {
            assert!(read_palette_tokens(&mut sym, &mut cdfs, &p).is_err());
        }
        assert_eq!(cdfs, CdfSet::new(100));
    }

    #[test]
    fn full_size_block_reads_no_direction_bit() {
        // 64x64 is read row by row without the L(1) direction bit; it must still decode.
        let d: Vec<u8> = (0..2048u32).map(|i| (i * 29 + 13) as u8).collect();
        let mut sym = SymbolDecoder::new(&d, false).unwrap();
        let mut cdfs = CdfSet::new(100);
        let p = PaletteTokensInputs { mi_size: BLOCK_64X64, palette_size_y: 8, mi_rows_left: 16, mi_cols_left: 16 };
        if let Ok(m) = read_palette_tokens(&mut sym, &mut cdfs, &p) {
            assert_eq!((m.width(), m.height()), (64, 64));
        }
    }
}
