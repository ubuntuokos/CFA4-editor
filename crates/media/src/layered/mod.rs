//! Layered still images (CFA4-IMAGE-INTELLIGENCE-001 K1): Photoshop PSD and OpenRaster.
//!
//! [`Document::open`] reads the layer tree without decoding any pixels; [`Document::layer`] decodes
//! one layer (8-bit straight RGBA, its own rectangle, layer mask already in the alpha) and
//! [`Document::merged`] the merged picture the file stores. Every input is treated as hostile:
//! sizes, offsets and the total amount of pixel data are checked before anything is allocated.
//! Clipping layers and groups are reported, not composited: that is the caller's job.

mod ora;
mod psd;
#[cfg(test)]
mod tests;

use crate::MediaError;

/// Longest side of the canvas or of one layer (the still path's limit).
pub const MAX_SIDE: u32 = 16_384;
/// Most pixels in the canvas or in one layer.
pub const MAX_PIXELS: u64 = 1 << 28;
/// Most layers and groups together.
pub const MAX_LAYERS: usize = 256;
/// Deepest group nesting.
pub const MAX_DEPTH: usize = 32;
/// Most decoded pixel data (RGBA8) of all layers together.
pub const MAX_TOTAL_BYTES: u64 = 4 << 30;

/// Straight-alpha 8-bit RGBA, row by row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Something the file holds that does not come across as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// Text layer: the stored pixels are used, the text is not editable.
    Text,
    SmartObject,
    LayerEffects,
    VectorMask,
    /// Adjustment or fill layer (its PSD key); it has no pixels of its own.
    Adjustment(String),
    UnknownKey(String),
    /// 16 bits per channel, reduced to 8.
    SixteenBit,
    /// The file has no merged picture.
    NoMerged,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    /// PSD layer id (`lyid`); OpenRaster has none.
    pub id: Option<u32>,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub visible: bool,
    /// 0.0 to 1.0.
    pub opacity: f32,
    /// The file's own blend mode name: a PSD key (`norm`, `mul `) or an OpenRaster operator
    /// (`svg:src-over`).
    pub blend: String,
    /// Clipped to the layer below.
    pub clipped: bool,
    pub notes: Vec<Note>,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Pixels, read with [`Document::layer`] by this index.
    Raster(usize),
    /// Layers bottom to top.
    Group { layers: Vec<Layer>, pass_through: bool },
}

/// The layer tree of a PSD or OpenRaster file.
pub struct Document<'a> {
    pub width: u32,
    pub height: u32,
    /// Bottom to top.
    pub layers: Vec<Layer>,
    pub notes: Vec<Note>,
    pub has_merged: bool,
    source: Source<'a>,
}

enum Source<'a> {
    Psd(psd::Psd<'a>),
    Ora(ora::Ora<'a>),
}

impl<'a> Document<'a> {
    /// Open a PSD or OpenRaster file held in memory, by its content.
    pub fn open(data: &'a [u8]) -> Result<Self, MediaError> {
        match data {
            [b'8', b'B', b'P', b'S', ..] => psd::open(data),
            [b'P', b'K', ..] => ora::open(data),
            _ => Err(MediaError::Unsupported("not a PSD or OpenRaster file".into())),
        }
    }

    /// The pixels of one raster layer. An empty layer is 0 × 0.
    pub fn layer(&mut self, index: usize) -> Result<Pixels, MediaError> {
        match &mut self.source {
            Source::Psd(p) => p.layer(index),
            Source::Ora(o) => o.layer(index),
        }
    }

    /// The merged picture stored in the file (canvas size).
    pub fn merged(&mut self) -> Result<Pixels, MediaError> {
        match &mut self.source {
            Source::Psd(p) => p.merged(),
            Source::Ora(o) => o.merged(),
        }
    }
}

fn bad(what: impl Into<String>) -> MediaError {
    MediaError::Decode(what.into())
}

/// Check a rectangle against the limits and return its pixel count.
fn check_size(width: u32, height: u32) -> Result<u64, MediaError> {
    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_SIDE || height > MAX_SIDE || pixels > MAX_PIXELS {
        return Err(MediaError::Unsupported(format!("layered image of {width} × {height} is too large")));
    }
    Ok(pixels)
}

/// A zeroed buffer, or an error when it does not fit in memory.
fn buffer(len: u64) -> Result<Vec<u8>, MediaError> {
    let len = usize::try_from(len).map_err(|_| bad("layer too large for this system"))?;
    let mut out = Vec::new();
    out.try_reserve_exact(len).map_err(|_| bad("not enough memory for the layer"))?;
    out.resize(len, 0);
    Ok(out)
}
