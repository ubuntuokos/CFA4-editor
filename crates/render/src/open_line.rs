//! Open lines on the render path (CFA4-LINEART-001 L2b, plan XIV): a list of open strokes (point
//! lists with a width, optionally a width per point) drawn as a graphic-clip layer by the same
//! rasteriser that draws text and shapes ([`crate::graphic_clip::raster_open_lines`]), with round
//! caps and joins from `cfa4_text::pen`.
//!
//! This module is only the renderer-side input and its geometry; it has no project type and no
//! file format. The layer variants that will carry such data (`LineArt`, `Ink`) belong to later
//! phases of their own plans.
//!
//! Limits (hostile input, R2.4): at most [`MAX_STROKES`] strokes and [`MAX_STROKE_POINTS`]
//! points per stroke are drawn, the rest is ignored; non-finite points and widths are dropped.
//! Ink wobble moves the points by noise and needs one width per stroke, so a wobbling stroke is
//! drawn at its `width` and the per-point widths are ignored; the hatch of `cfa4_text::pen` fills
//! closed bodies and is not part of the open-line layer.

use cfa4_text::Path;
use cfa4_text::pen::{resample, stroke_polyline, stroke_polyline_var, wobble};

/// Strokes drawn per layer (the cap proposed in CFA4-DIGITAL-DRAWING-001 14.2).
pub const MAX_STROKES: usize = 5_000;
/// Points drawn per stroke (the cap proposed in CFA4-DIGITAL-DRAWING-001 14.2).
pub const MAX_STROKE_POINTS: usize = 20_000;

/// One point of a stroke, in layer pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    /// The stroke's width at this point; `None` = the stroke's own `width`.
    pub width: Option<f32>,
}

/// An open stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenStroke {
    pub points: Vec<StrokePoint>,
    /// Width in layer pixels where a point has none of its own.
    pub width: f32,
}

/// Ink wobble in the geometry (`cfa4_text::pen::wobble`): the same position always moves the same
/// way for a `seed`, so it is stable between frames and at any resolution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wobble {
    pub seed: u32,
    pub amplitude: f32,
    pub frequency: f32,
}

/// The open strokes of one layer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenLines {
    pub strokes: Vec<OpenStroke>,
    pub wobble: Option<Wobble>,
}

impl OpenLines {
    fn drawn(&self) -> impl Iterator<Item = &OpenStroke> {
        self.strokes.iter().take(MAX_STROKES)
    }

    /// The strokes as filled geometry (closed contours, positive orientation), in layer pixels.
    pub fn path(&self) -> Path {
        let mut out = Path::new();
        for s in self.drawn() {
            let pts = s.points.iter().take(MAX_STROKE_POINTS);
            let part = match self.wobble {
                Some(w) => {
                    let xy: Vec<(f32, f32)> = pts.map(|p| (p.x, p.y)).collect();
                    let step = if w.frequency.is_finite() && w.frequency > 0.0 { (0.5 / w.frequency).clamp(0.05, 4.0) } else { 4.0 };
                    stroke_polyline(&wobble(&resample(&xy, step), w.seed, w.amplitude, w.frequency), s.width)
                }
                None if s.points.iter().any(|p| p.width.is_some()) => {
                    let v: Vec<(f32, f32, f32)> = pts.map(|p| (p.x, p.y, p.width.unwrap_or(s.width))).collect();
                    stroke_polyline_var(&v)
                }
                None => {
                    let xy: Vec<(f32, f32)> = pts.map(|p| (p.x, p.y)).collect();
                    stroke_polyline(&xy, s.width)
                }
            };
            out.contours.extend(part.contours);
        }
        out
    }

    /// The ink's box `[x0, y0, x1, y1]` in layer pixels, wide enough for the widest line and the
    /// wobble; `[0; 4]` when nothing can be drawn.
    pub fn bounds(&self) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let mut reach = 0.0f32;
        for s in self.drawn() {
            let sw = if s.width.is_finite() { s.width.max(0.0) } else { 0.0 };
            for p in s.points.iter().take(MAX_STROKE_POINTS).filter(|p| p.x.is_finite() && p.y.is_finite()) {
                b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
                let own = p.width.filter(|w| w.is_finite()).map_or(sw, |w| w.max(0.0));
                let pw = if self.wobble.is_some() { sw } else { own };
                reach = reach.max(pw / 2.0);
            }
        }
        if b[0] > b[2] {
            return [0.0; 4];
        }
        if let Some(w) = self.wobble
            && w.amplitude.is_finite()
        {
            reach += w.amplitude.abs() / 2.0;
        }
        let reach = reach.min(1.0e6) + 1.0;
        [b[0] - reach, b[1] - reach, b[2] + reach, b[3] + reach]
    }
}
