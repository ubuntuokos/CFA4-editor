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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaintTool {
    /// Copy pixels from elsewhere (or another frame) of the clip.
    Clone,
    /// Bring back the effect's input where earlier strokes painted over it.
    Erase,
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
}

impl Default for PaintBrush {
    fn default() -> Self {
        Self { size: 40.0, hardness: 0.5, opacity: 1.0, flow: 1.0, spacing: 0.15, pressure_size: false, pressure_opacity: false }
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
