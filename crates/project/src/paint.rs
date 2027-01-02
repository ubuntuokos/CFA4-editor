//! Strokes of the Paint effect (CFA4-IMAGE-INTELLIGENCE-001 K2): the project stores what was
//! drawn, never a bitmap. Coordinates are source pixels, times are source (media) time, so a
//! stroke stays in place when the clip is trimmed or its speed changes.
//!
//! A project file is untrusted: the renderer clamps every number and caps every count again, the
//! limits here are what the commands accept.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// The stroke format this build writes.
pub const PAINT_VERSION: u32 = 1;
/// Most points in one stroke (as the drawing tools, `DIGITAL-DRAWING-001`).
pub const MAX_POINTS_PER_STROKE: usize = 20_000;
/// Most strokes on one Paint effect.
pub const MAX_STROKES: usize = 5_000;
/// Largest brush diameter, source pixels.
pub const MAX_DIAMETER: f32 = 2_000.0;
/// Largest absolute coordinate of a point or clone source, source pixels.
pub const MAX_COORD: f32 = 1_000_000.0;
/// Scale range of a clone source.
pub const CLONE_SCALE: (f32, f32) = (0.01, 100.0);
/// Longest taper at either end of a stroke, source pixels.
pub const MAX_TAPER: f32 = 100_000.0;
/// Range of the pressure curve: the exponent applied to the pen pressure.
pub const PRESSURE_CURVE: (f32, f32) = (0.1, 10.0);
/// Range of the copies of a radial symmetry.
pub const RADIAL_COPIES: (u32, u32) = (2, 32);

/// The strokes of one Paint effect, in drawing order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PaintData {
    pub version: u32,
    /// The id the next stroke gets.
    pub next_id: u64,
    /// Each stroke is shared, so an edit copies the list and not the points.
    pub strokes: Vec<std::sync::Arc<PaintStroke>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintStroke {
    pub id: u64,
    pub tool: PaintTool,
    pub brush: PaintBrush,
    pub points: Vec<PaintPoint>,
    /// Source time span in which the stroke shows; `None` is the whole clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<PaintRange>,
    /// Where a clone stroke reads from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clone: Option<CloneSource>,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Mirrored or rotated copies of the stroke, drawn with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symmetry: Option<Symmetry>,
    /// The computed pixels of an AI patch ([`PaintTool::Patch`]); its `points` are empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<Box<PaintPatch>>,
}

/// Largest side of an AI patch, pixels.
pub const MAX_PATCH_SIDE: u32 = 8_192;
/// Longest model name or version of an AI patch, bytes.
pub const MAX_PATCH_NAME: usize = 200;
/// Longest settings text of an AI patch, bytes.
pub const MAX_PATCH_SETTINGS: usize = 4_096;

/// What an AI model computed for a part of the picture (CFA4-IMAGE-INTELLIGENCE-001 K5): the
/// project keeps the reference, the pixels are a cached PNG named by its SHA-256. The alpha of
/// that picture is the mask; nothing outside it changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintPatch {
    /// SHA-256 of the PNG file, lower-case hex.
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    /// Top left corner in source pixels; one patch pixel is one source pixel.
    pub x: f32,
    pub y: f32,
    pub model: String,
    pub model_version: String,
    /// The model's settings, as the caller wrote them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub settings: String,
}

/// The copies a symmetric stroke draws, around `center` (source pixels).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symmetry {
    pub center: [f32; 2],
    pub mode: SymmetryMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SymmetryMode {
    /// Mirrored left to right.
    Horizontal,
    /// Mirrored top to bottom.
    Vertical,
    /// This many copies in total, turned evenly around the centre.
    Radial(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaintTool {
    /// Copy pixels from elsewhere (or another frame) of the clip.
    Clone,
    /// Bring back the effect's input where earlier strokes painted over it.
    Erase,
    /// Lay an AI model's result over the picture; erase, clone and remove it as any stroke.
    Patch,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintBrush {
    /// Diameter, source pixels.
    pub size: f32,
    /// Fraction of the radius that is fully opaque (0..=1).
    pub hardness: f32,
    /// Ceiling of the whole stroke (0..=1).
    pub opacity: f32,
    /// How much one dab adds (0..=1).
    pub flow: f32,
    /// Distance between dabs as a fraction of the size.
    pub spacing: f32,
    #[serde(default)]
    pub pressure_size: bool,
    #[serde(default)]
    pub pressure_opacity: bool,
    /// Exponent on the pen pressure: below 1 reacts to a light touch, above 1 needs a firm one.
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub pressure_curve: f32,
    /// How much the path is evened out (0..=1).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub smoothing: f32,
    /// The size grows from nothing over this length at the start, source pixels.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub taper_in: f32,
    /// The size shrinks to nothing over this length at the end, source pixels.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub taper_out: f32,
}

impl Default for PaintBrush {
    fn default() -> Self {
        Self {
            size: 40.0,
            hardness: 0.5,
            opacity: 1.0,
            flow: 1.0,
            spacing: 0.15,
            pressure_size: false,
            pressure_opacity: false,
            pressure_curve: 1.0,
            smoothing: 0.0,
            taper_in: 0.0,
            taper_out: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintPoint {
    pub x: f32,
    pub y: f32,
    /// 0..=1; a mouse draws with 1.
    #[serde(default = "full")]
    pub pressure: f32,
    /// Time since the stroke's first point.
    #[serde(default)]
    pub time: Tick,
}

/// `start <= t < end`, source time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaintRange {
    pub start: Tick,
    pub end: Tick,
}

impl PaintRange {
    pub fn contains(&self, t: Tick) -> bool {
        t >= self.start && t < self.end
    }
}

/// The destination point `p` reads `source + R·S·M (p − anchor)`. Strokes that share `anchor` and
/// `source` are aligned; a fixed source has the stroke's first point as `anchor`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CloneSource {
    pub anchor: [f32; 2],
    pub source: [f32; 2],
    #[serde(default = "full")]
    pub scale: f32,
    /// Degrees, clockwise.
    #[serde(default)]
    pub rotation: f32,
    /// Mirrored left to right.
    #[serde(default)]
    pub mirror: bool,
    #[serde(default)]
    pub time: CloneTime,
    /// Read the picture including the earlier strokes, not only the effect's input. Has no effect
    /// with a time offset, which always reads the other frame's effect input.
    #[serde(default)]
    pub include_strokes: bool,
    /// Read from this project item instead of the clip (the "AI brush": an improved version of
    /// the same footage, timed like the source). `source` and `anchor` are then equal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<crate::ItemId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CloneTime {
    /// The frame being painted.
    #[default]
    Same,
    /// This many sequence frames later (negative: earlier).
    Offset(i32),
    /// Always the frame at this source time.
    Frame(Tick),
}

fn yes() -> bool {
    true
}
fn full() -> f32 {
    1.0
}
fn is_full(v: &f32) -> bool {
    *v == 1.0
}
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}
