//! The strokes of a drawing layer of a graphic clip (`graphic_ink`, CFA4-DIGITAL-DRAWING-001
//! D4): plain data only, drawn by the renderer. Points are in layer pixels, relative to the
//! layer's origin, like a shape layer's path.
//!
//! Every number here may come from a project file or a command: [`InkStroke::sanitized`] drops
//! non-finite points and clamps the rest, and the counts are bounded (R2.4).

use std::fmt;
use std::hash::{Hash, Hasher};

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// Points a stroke holds at most (plan 14.2, *N*).
pub const MAX_INK_POINTS: usize = 20_000;
/// Strokes a layer holds at most (plan 14.2, *M*).
pub const MAX_INK_STROKES: usize = 5_000;
/// Points a layer holds at most, over all its strokes (memory and drawing time stay bounded).
pub const MAX_INK_LAYER_POINTS: usize = 1_000_000;
/// The widest brush, in layer pixels.
pub const MAX_INK_WIDTH: f32 = 2_000.0;
/// Coordinates are kept within this distance of the layer origin.
const MAX_COORD: f32 = 1_000_000.0;
/// Version of the stroke data and of the way it is drawn.
pub const INK_VERSION: u32 = 1;

/// One pen sample.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct InkPoint {
    pub x: f32,
    pub y: f32,
    /// Pen pressure `0..=1`; `None` = the device reports none (a mouse), drawn at full width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p: Option<f32>,
}

/// The brush of a stroke. Only the round brush exists so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InkBrush {
    #[default]
    Round,
}

/// One drawn stroke.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InkStroke {
    pub id: u64,
    #[serde(default)]
    pub brush: InkBrush,
    /// sRGB-encoded straight RGBA.
    pub color: [f32; 4],
    /// Width at full pressure, in layer pixels.
    pub width: f32,
    /// `0..=1`.
    pub opacity: f32,
    /// Pressure narrows the line.
    #[serde(default)]
    pub pressure_width: bool,
    /// Pressure fades the line.
    #[serde(default)]
    pub pressure_opacity: bool,
    /// The width at no pressure, as a part of `width` (`0..=1`).
    #[serde(default)]
    pub min_width: f32,
    /// When the stroke was drawn, from the start of the clip (kept for a later draw-on replay).
    #[serde(default)]
    pub start: Tick,
    pub points: Vec<InkPoint>,
}

impl InkStroke {
    /// The stroke with every number made safe and at most [`MAX_INK_POINTS`] finite points;
    /// `None` when no point is left.
    pub fn sanitized(mut self) -> Option<Self> {
        let unit = |v: f32, d: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { d };
        self.points.retain(|p| p.x.is_finite() && p.y.is_finite());
        self.points.truncate(MAX_INK_POINTS);
        for p in &mut self.points {
            p.x = p.x.clamp(-MAX_COORD, MAX_COORD);
            p.y = p.y.clamp(-MAX_COORD, MAX_COORD);
            p.p = p.p.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
        }
        self.color = self.color.map(|c| unit(c, 1.0));
        self.width = if self.width.is_finite() { self.width.clamp(0.1, MAX_INK_WIDTH) } else { 1.0 };
        self.opacity = unit(self.opacity, 1.0);
        self.min_width = unit(self.min_width, 0.0);
        self.start = Tick(self.start.0.max(0));
        (!self.points.is_empty()).then_some(self)
    }
}

/// The strokes of one drawing layer, in paint order.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct InkData {
    pub version: u32,
    pub next_id: u64,
    pub strokes: Vec<InkStroke>,
}

impl Default for InkData {
    fn default() -> Self {
        Self { version: INK_VERSION, next_id: 1, strokes: Vec::new() }
    }
}

/// The renderer keys its caches on the `Debug` text of a layer, so this prints a hash of the
/// strokes instead of every point.
impl fmt::Debug for InkData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for s in &self.strokes {
            (s.id, s.pressure_width, s.pressure_opacity, s.points.len()).hash(&mut h);
            [s.width, s.opacity, s.min_width].map(f32::to_bits).hash(&mut h);
            s.color.map(f32::to_bits).hash(&mut h);
            for p in &s.points {
                (p.x.to_bits(), p.y.to_bits(), p.p.map(f32::to_bits)).hash(&mut h);
            }
        }
        write!(f, "InkData {{ version: {}, strokes: {}, hash: {:016x} }}", self.version, self.strokes.len(), h.finish())
    }
}
