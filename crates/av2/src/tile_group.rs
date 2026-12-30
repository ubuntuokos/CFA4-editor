//! Tile layout of a tile group (spec § 5.20.1, `tile_group_payload`): which tile covers which
//! mode-info rectangle, where its bytes are, and its symbol decoder (`init_symbol( tileSize )`).
//!
//! The byte ranges come from [`crate::frame::TileGroup`]; this module only joins them with the
//! frame's tile grid. Bridge frames and BRU are outside the supported scope for now.

use crate::frame::{FrameHeader, TileGroup};
use crate::symbol::SymbolDecoder;
use crate::{Error, Result};

/// One tile of a tile group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileSpan {
    /// `TileNum`.
    pub tile_num: u32,
    pub tile_row: u32,
    pub tile_col: u32,
    pub mi_row_start: u32,
    pub mi_row_end: u32,
    pub mi_col_start: u32,
    pub mi_col_end: u32,
    /// Byte offset of the tile data in the OBU payload.
    pub data_offset: usize,
    /// `tileSize`.
    pub data_size: usize,
}

impl TileSpan {
    /// `init_symbol( tileSize )` over this tile's bytes of the OBU `payload`.
    pub fn symbol_decoder<'a>(&self, payload: &'a [u8], disable_cdf_update: bool) -> Result<SymbolDecoder<'a>> {
        let end = self.data_offset.checked_add(self.data_size).ok_or(Error::Invalid("tile range"))?;
        let data = payload.get(self.data_offset..end).ok_or(Error::Truncated("tile data"))?;
        SymbolDecoder::new(data, disable_cdf_update)
    }
}

/// Join a tile group's byte ranges with the tile grid given by `MiRowStarts` and `MiColStarts`
/// (each with the end appended: `TileRows + 1` and `TileCols + 1` entries).
pub fn tile_spans_from_grid(mi_row_starts: &[u32], mi_col_starts: &[u32], tg: &TileGroup) -> Result<Vec<TileSpan>> {
    let tile_cols = u32::try_from(mi_col_starts.len().saturating_sub(1)).map_err(|_| Error::Invalid("tile columns"))?;
    let tile_rows = mi_row_starts.len().saturating_sub(1);
    if tile_cols == 0 || tile_rows == 0 {
        return Err(Error::Invalid("tile grid"));
    }
    let count = tg.tg_end.checked_sub(tg.tg_start).and_then(|n| n.checked_add(1)).ok_or(Error::Invalid("tile group range"))?;
    if usize::try_from(count).ok() != Some(tg.tiles.len()) {
        return Err(Error::Invalid("tile group size"));
    }
    let mut out = Vec::with_capacity(tg.tiles.len());
    for (i, &(data_offset, data_size)) in tg.tiles.iter().enumerate() {
        let tile_num = tg.tg_start + u32::try_from(i).map_err(|_| Error::Invalid("tile index"))?;
        let (tile_row, tile_col) = (tile_num / tile_cols, tile_num % tile_cols);
        let row = usize::try_from(tile_row).map_err(|_| Error::Invalid("tile row"))?;
        let col = usize::try_from(tile_col).map_err(|_| Error::Invalid("tile column"))?;
        let (Some(&mi_row_start), Some(&mi_row_end), Some(&mi_col_start), Some(&mi_col_end)) =
            (mi_row_starts.get(row), mi_row_starts.get(row + 1), mi_col_starts.get(col), mi_col_starts.get(col + 1))
        else {
            return Err(Error::Invalid("tile number outside the grid"));
        };
        out.push(TileSpan { tile_num, tile_row, tile_col, mi_row_start, mi_row_end, mi_col_start, mi_col_end, data_offset, data_size });
    }
    Ok(out)
}

/// The tiles of `tg` in the frame described by `header`.
pub fn tile_spans(header: &FrameHeader, tg: &TileGroup) -> Result<Vec<TileSpan>> {
    tile_spans_from_grid(&header.mi_row_starts(), &header.mi_col_starts(), tg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(start: u32, end: u32, tiles: Vec<(usize, usize)>) -> TileGroup {
        TileGroup { frame_header: None, tg_start: start, tg_end: end, data_offset: 1, tiles }
    }

    #[test]
    fn maps_tile_numbers_to_the_grid() {
        // 2 rows x 3 columns; the group covers tiles 2..=4
        let rows = [0, 16, 24];
        let cols = [0, 16, 32, 40];
        let spans = tile_spans_from_grid(&rows, &cols, &group(2, 4, vec![(4, 10), (18, 5), (25, 7)])).unwrap();
        assert_eq!(spans.len(), 3);
        assert_eq!((spans[0].tile_row, spans[0].tile_col, spans[0].mi_col_start, spans[0].mi_col_end), (0, 2, 32, 40));
        assert_eq!((spans[1].tile_row, spans[1].tile_col, spans[1].mi_row_start, spans[1].mi_row_end), (1, 0, 16, 24));
        assert_eq!((spans[2].tile_num, spans[2].mi_col_start, spans[2].mi_col_end), (4, 16, 32));
    }

    #[test]
    fn rejects_inconsistent_groups() {
        let (rows, cols) = ([0, 8], [0, 8]);
        assert!(tile_spans_from_grid(&rows, &cols, &group(0, 1, vec![(0, 4)])).is_err());
        assert!(tile_spans_from_grid(&rows, &cols, &group(1, 1, vec![(0, 4)])).is_err());
        assert!(tile_spans_from_grid(&rows, &cols, &group(3, 1, vec![])).is_err());
        assert!(tile_spans_from_grid(&[0], &cols, &group(0, 0, vec![(0, 4)])).is_err());
    }

    #[test]
    fn symbol_decoder_is_bounded_to_the_tile() {
        let span =
            TileSpan { tile_num: 0, tile_row: 0, tile_col: 0, mi_row_start: 0, mi_row_end: 8, mi_col_start: 0, mi_col_end: 8, data_offset: 2, data_size: 3 };
        assert!(span.symbol_decoder(&[0, 0, 1, 2, 3, 4], false).is_ok());
        assert!(span.symbol_decoder(&[0, 0, 1], false).is_err());
        let empty = TileSpan { data_size: 0, ..span };
        assert!(empty.symbol_decoder(&[0, 0, 1, 2], false).is_err());
        let huge = TileSpan { data_offset: usize::MAX, data_size: 2, ..span };
        assert!(huge.symbol_decoder(&[0; 4], false).is_err());
    }
}
