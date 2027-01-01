//! Sparse tiled canvas: only tiles that intersect the canvas are kept.

use std::collections::BTreeMap;

use hokusai_core::{Dab, TiledSurface};

use crate::BrushError;

pub const TILE_SIZE: usize = hokusai_core::TILE_SIZE;
/// Largest canvas side.
pub(crate) const MAX_SIDE: u32 = 16_384;

/// `[y][x][rgba]`, linear sRGB, premultiplied, `1 << 15` is one.
pub type Tile = hokusai_core::TilePixels;

pub struct Canvas {
    width: u32,
    height: u32,
    tiles: BTreeMap<(i32, i32), Box<Tile>>,
    /// Where the engine writes what falls outside the canvas.
    outside: Box<Tile>,
}

impl Canvas {
    pub(crate) fn new(width: u32, height: u32) -> Result<Self, BrushError> {
        let side = 1..=MAX_SIDE;
        if !side.contains(&width) || !side.contains(&height) {
            return Err(BrushError::CanvasSize);
        }
        Ok(Self { width, height, tiles: BTreeMap::new(), outside: hokusai_core::tile::empty_tile() })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Painted tiles by tile coordinate, in a stable order. A tile at the right or bottom edge may
    /// reach past the canvas; those pixels are to be ignored.
    pub fn tiles(&self) -> impl Iterator<Item = ((u32, u32), &Tile)> {
        self.tiles.iter().filter_map(|(&(x, y), t)| Some(((u32::try_from(x).ok()?, u32::try_from(y).ok()?), &**t)))
    }

    fn inside(&self, tx: i32, ty: i32) -> bool {
        let fits = |t: i32, side: u32| u32::try_from(t).is_ok_and(|t| t < side.div_ceil(TILE_SIZE as u32));
        fits(tx, self.width) && fits(ty, self.height)
    }
}

impl TiledSurface for Canvas {
    fn tile_request_start(&mut self, tx: i32, ty: i32) -> &mut Tile {
        if self.inside(tx, ty) {
            self.tiles.entry((tx, ty)).or_insert_with(hokusai_core::tile::empty_tile)
        } else {
            *self.outside = [[[0; 4]; TILE_SIZE]; TILE_SIZE];
            &mut self.outside
        }
    }

    fn tile_request_end(&mut self, _tx: i32, _ty: i32) {}

    /// A dab wholly outside the canvas changes nothing: skip its pixels.
    fn draw_dab(&mut self, dab: &Dab) -> bool {
        let reach = dab.radius + 2.0;
        if dab.x + reach < 0.0 || dab.y + reach < 0.0 || dab.x - reach > self.width as f32 || dab.y - reach > self.height as f32 {
            return false;
        }
        hokusai_core::brushmodes::draw_dab_default(self, dab)
    }

    fn tile_lookup(&self, tx: i32, ty: i32) -> Option<&Tile> {
        self.tiles.get(&(tx, ty)).map(|t| &**t)
    }
}
