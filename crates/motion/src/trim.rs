//! Trim path: show only a part of a [`MotionPath`], set by start, end and offset (all fractions of
//! the path length). Start, end and offset can be animated by blending two settings
//! ([`TrimPath::blend`]) with a progress taken from exact ticks.

use cfa4_geom::Vec2;

use crate::error::MotionError;
use crate::limits::MAX_TRIM_POINTS;
use crate::path::MotionPath;

/// A trim: the visible part runs from `start` to `end` (fractions `0..=1` of the length, `start <=
/// end`), moved by `offset` (also a fraction of the length). On a `closed` path the offset wraps
/// round, so the visible part can cross the join and comes back as two spans; on an open path the
/// part is moved and cut at the ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimPath {
    pub start: f64,
    pub end: f64,
    pub offset: f64,
    pub closed: bool,
}

/// A visible span, as fractions of the path length, `from <= to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub from: f64,
    pub to: f64,
}

impl TrimPath {
    /// The whole path.
    pub fn full(closed: bool) -> Self {
        Self { start: 0.0, end: 1.0, offset: 0.0, closed }
    }

    fn validate(&self) -> Result<(), MotionError> {
        let unit = |v: f64| v.is_finite() && (0.0..=1.0).contains(&v);
        if !unit(self.start) || !unit(self.end) || self.start > self.end {
            return Err(MotionError::new("MOTION_TRIM_RANGE", "start and end must be in 0..=1 with start <= end"));
        }
        if !self.offset.is_finite() || self.offset.abs() > 1_000.0 {
            return Err(MotionError::new("MOTION_TRIM_OFFSET", "the offset must be a finite fraction"));
        }
        Ok(())
    }

    /// The visible spans (none, one, or two when a closed path wraps).
    pub fn spans(&self) -> Result<Vec<Span>, MotionError> {
        self.validate()?;
        let (a, b) = (self.start + self.offset, self.end + self.offset);
        if self.closed {
            let len = b - a;
            if len <= 0.0 {
                return Ok(Vec::new());
            }
            if len >= 1.0 {
                return Ok(vec![Span { from: 0.0, to: 1.0 }]);
            }
            let from = a.rem_euclid(1.0);
            let to = from + len;
            return Ok(if to <= 1.0 { vec![Span { from, to }] } else { vec![Span { from, to: 1.0 }, Span { from: 0.0, to: to - 1.0 }] });
        }
        let (from, to) = (a.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
        Ok(if to > from { vec![Span { from, to }] } else { Vec::new() })
    }

    /// Blends two settings: `t = 0` is `self`, `t = 1` is `other` (`t` clamped; `closed` from `self`).
    pub fn blend(&self, other: &TrimPath, t: f64) -> TrimPath {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        let mix = |a: f64, b: f64| a + (b - a) * t;
        TrimPath { start: mix(self.start, other.start), end: mix(self.end, other.end), offset: mix(self.offset, other.offset), closed: self.closed }
    }

    /// The visible part of `path` as polylines (one per span), each with `points_per_span` points
    /// (2..=[`MAX_TRIM_POINTS`]) spread evenly over the span's length.
    pub fn sample(&self, path: &MotionPath, points_per_span: usize) -> Result<Vec<Vec<Vec2>>, MotionError> {
        if !(2..=MAX_TRIM_POINTS).contains(&points_per_span) {
            return Err(MotionError::new("MOTION_TRIM_POINTS", format!("points must be 2..={MAX_TRIM_POINTS}, got {points_per_span}")));
        }
        let steps = (points_per_span - 1) as f64;
        Ok(self.spans()?.into_iter().map(|s| (0..points_per_span).map(|k| path.position_at(s.from + (s.to - s.from) * (k as f64 / steps))).collect()).collect())
    }
}
