//! The pen-stroke layer of a graphic (CFA4-DIGITAL-DRAWING-001 D4, plan 5.2): plain data only.
//!
//! A graphic's Ink layer keeps its strokes in `LayerExtra::ink`, so they are saved with the project,
//! copied with the clip and keyframable through the layer's own parameters (Opacity, Position...). This
//! module does not draw anything and depends on no drawing crate (the LINEART-001 IV.3 pattern); the
//! renderer reads these numbers (D5).
//!
//! Every number a stroke carries is hostile input (R2.4): [`InkStroke::sanitize`] drops non-finite points,
//! clamps pressure and tilt, and bounds the point count ([`MAX_POINTS_PER_STROKE`]); a layer holds at most
//! [`MAX_STROKES_PER_LAYER`] strokes. The values are the ones proposed by the D0 audit and approved on
//! 2026-12-23.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// Most points one stroke keeps (plan 14.2; the original points are kept, nothing is smoothed away).
pub const MAX_POINTS_PER_STROKE: usize = 20_000;
/// Most strokes one Ink layer holds.
pub const MAX_STROKES_PER_LAYER: usize = 5_000;
/// The schema of [`InkStroke`]; a newer number is not understood by this build.
pub const INK_SCHEMA: u32 = 1;
/// Largest absolute coordinate kept (image pixels): far outside any canvas, so larger is corrupt input.
pub const MAX_ABS_COORD: f32 = 1.0e7;
/// Widest brush (image pixels).
pub const MAX_BRUSH_WIDTH: f32 = 10_000.0;

/// How a stroke is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InkBrush {
    /// A round-ended pen: width (and, with pressure, opacity) follow the pen.
    #[default]
    Pen,
    /// Removes what the layer drew under it.
    Eraser,
}

/// One point of a stroke, in the **image** coordinate system (not screen pixels).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct InkPoint {
    pub x: f32,
    pub y: f32,
    /// 0..=1, or `None` when the device did not report pressure (a mouse never does): not 0, not 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f32>,
    /// Pen tilt in degrees (-90..=90), only when the device reported it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt: Option<(f32, f32)>,
}

/// One stroke: one pen-down to pen-up, one undo step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InkStroke {
    /// Stable id within the layer (0 = not assigned yet).
    #[serde(default)]
    pub id: u64,
    /// sRGB `#rrggbb`.
    pub color: String,
    /// Base width in image pixels.
    pub width: f32,
    /// Base opacity, 0..=1.
    pub opacity: f32,
    #[serde(default)]
    pub brush: InkBrush,
    /// When the stroke started, from the start of the clip (exact time, never seconds as a float).
    #[serde(default)]
    pub start: Tick,
    pub points: Vec<InkPoint>,
    /// Schema number ([`INK_SCHEMA`]).
    #[serde(default = "schema_one")]
    pub schema: u32,
}

fn schema_one() -> u32 {
    INK_SCHEMA
}

/// Why a stroke was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InkError {
    /// No valid point is left.
    Empty,
    /// The colour is not `#rrggbb`.
    BadColor,
    /// Written by a newer build.
    NewerSchema(u32),
    /// The layer already holds [`MAX_STROKES_PER_LAYER`] strokes.
    LayerFull,
}

impl std::fmt::Display for InkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InkError::Empty => write!(f, "the stroke has no valid point"),
            InkError::BadColor => write!(f, "the stroke colour must be #rrggbb"),
            InkError::NewerSchema(n) => write!(f, "the stroke was written by a newer version (schema {n})"),
            InkError::LayerFull => write!(f, "the layer holds the most strokes ({MAX_STROKES_PER_LAYER})"),
        }
    }
}

impl std::error::Error for InkError {}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

fn finite_coord(v: f32) -> Option<f32> {
    (v.is_finite() && v.abs() <= MAX_ABS_COORD).then_some(v)
}

impl InkPoint {
    /// The point with its numbers made safe, or `None` when its position is not a finite coordinate.
    /// A bad pressure or tilt is dropped (becomes "not reported"), the point stays.
    pub fn sanitized(&self) -> Option<InkPoint> {
        let pressure = self.pressure.filter(|p| p.is_finite()).map(|p| p.clamp(0.0, 1.0));
        let tilt = self.tilt.filter(|(a, b)| a.is_finite() && b.is_finite()).map(|(a, b)| (a.clamp(-90.0, 90.0), b.clamp(-90.0, 90.0)));
        Some(InkPoint { x: finite_coord(self.x)?, y: finite_coord(self.y)?, pressure, tilt })
    }
}

impl InkStroke {
    /// The stroke made safe: bad points dropped, the count bounded (the first points are kept), width and
    /// opacity clamped. `Err` when nothing usable is left, the colour is bad or the schema is newer.
    pub fn sanitize(&self) -> Result<InkStroke, InkError> {
        if self.schema > INK_SCHEMA {
            return Err(InkError::NewerSchema(self.schema));
        }
        if !is_hex_color(&self.color) {
            return Err(InkError::BadColor);
        }
        let points: Vec<InkPoint> = self.points.iter().filter_map(InkPoint::sanitized).take(MAX_POINTS_PER_STROKE).collect();
        if points.is_empty() {
            return Err(InkError::Empty);
        }
        let width = if self.width.is_finite() { self.width.clamp(0.0, MAX_BRUSH_WIDTH) } else { 0.0 };
        let opacity = if self.opacity.is_finite() { self.opacity.clamp(0.0, 1.0) } else { 1.0 };
        Ok(InkStroke {
            id: self.id,
            color: self.color.to_ascii_lowercase(),
            width,
            opacity,
            brush: self.brush,
            start: Tick(self.start.0.max(0)),
            points,
            schema: INK_SCHEMA,
        })
    }

    /// Whether any point carries a measured pressure (a mouse stroke does not).
    pub fn has_pressure(&self) -> bool {
        self.points.iter().any(|p| p.pressure.is_some())
    }
}

/// Adds `stroke` (sanitized) to `strokes` with the next free id; returns that id.
pub fn push_stroke(strokes: &mut Vec<InkStroke>, stroke: &InkStroke) -> Result<u64, InkError> {
    if strokes.len() >= MAX_STROKES_PER_LAYER {
        return Err(InkError::LayerFull);
    }
    let mut s = stroke.sanitize()?;
    let id = strokes.iter().map(|x| x.id).max().unwrap_or(0).saturating_add(1);
    s.id = id;
    strokes.push(s);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32, p: Option<f32>) -> InkPoint {
        InkPoint { x, y, pressure: p, tilt: None }
    }

    fn stroke(points: Vec<InkPoint>) -> InkStroke {
        InkStroke { id: 0, color: "#FF8800".into(), width: 6.0, opacity: 0.8, brush: InkBrush::Pen, start: Tick(100), points, schema: INK_SCHEMA }
    }

    #[test]
    fn a_stroke_round_trips_and_keeps_its_original_points() {
        let s = stroke(vec![pt(1.0, 2.0, Some(0.5)), pt(3.0, 4.0, None)]);
        let back: InkStroke = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        let clean = s.sanitize().unwrap();
        assert_eq!(clean.points, s.points, "no smoothing, nothing moved");
        assert_eq!(clean.color, "#ff8800");
        assert!(clean.has_pressure() && !stroke(vec![pt(0.0, 0.0, None)]).has_pressure());
    }

    #[test]
    fn hostile_numbers_are_dropped_or_clamped() {
        let mut s = stroke(vec![
            pt(f32::NAN, 1.0, Some(0.5)),
            pt(1.0, f32::INFINITY, None),
            pt(2.0e7, 0.0, None),
            InkPoint { x: 5.0, y: 6.0, pressure: Some(f32::NAN), tilt: Some((200.0, f32::NAN)) },
            pt(7.0, 8.0, Some(3.0)),
            pt(9.0, 9.0, Some(-1.0)),
        ]);
        s.width = f32::NAN;
        s.opacity = 9.0;
        s.start = Tick(-5);
        let c = s.sanitize().unwrap();
        assert_eq!(c.points.len(), 3, "only finite coordinates stay");
        assert_eq!((c.points[0].pressure, c.points[0].tilt), (None, None), "a bad pressure is 'not reported', not 0 or 1");
        assert_eq!((c.points[1].pressure, c.points[2].pressure), (Some(1.0), Some(0.0)));
        assert_eq!((c.width, c.opacity, c.start), (0.0, 1.0, Tick(0)));
    }

    #[test]
    fn refusals() {
        assert_eq!(stroke(vec![]).sanitize(), Err(InkError::Empty));
        assert_eq!(stroke(vec![pt(f32::NAN, 0.0, None)]).sanitize(), Err(InkError::Empty));
        let mut s = stroke(vec![pt(0.0, 0.0, None)]);
        s.color = "red".into();
        assert_eq!(s.sanitize(), Err(InkError::BadColor));
        s.color = "#12345g".into();
        assert_eq!(s.sanitize(), Err(InkError::BadColor));
        s.color = "#123456".into();
        s.schema = INK_SCHEMA + 1;
        assert_eq!(s.sanitize(), Err(InkError::NewerSchema(INK_SCHEMA + 1)));
    }

    #[test]
    fn the_point_count_is_bounded_and_the_first_points_stay() {
        let pts: Vec<InkPoint> = (0..MAX_POINTS_PER_STROKE + 50).map(|i| pt(i as f32, 0.0, None)).collect();
        let c = stroke(pts).sanitize().unwrap();
        assert_eq!(c.points.len(), MAX_POINTS_PER_STROKE);
        assert_eq!(c.points[0].x, 0.0);
        assert_eq!(c.points[MAX_POINTS_PER_STROKE - 1].x, (MAX_POINTS_PER_STROKE - 1) as f32);
    }

    #[test]
    fn a_layer_is_bounded_and_ids_grow() {
        let mut v = Vec::new();
        let s = stroke(vec![pt(0.0, 0.0, None)]);
        assert_eq!(push_stroke(&mut v, &s), Ok(1));
        assert_eq!(push_stroke(&mut v, &s), Ok(2));
        v.truncate(1);
        v.resize(MAX_STROKES_PER_LAYER, s.clone());
        assert_eq!(push_stroke(&mut v, &s), Err(InkError::LayerFull));
        assert_eq!(v.len(), MAX_STROKES_PER_LAYER);
    }
}
