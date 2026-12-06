//! A curved motion path through waypoints, walked at constant speed.
//!
//! Between waypoints the path is a cubic Bézier. A waypoint without handles gets smooth automatic
//! ones (Catmull-Rom); a waypoint with handles uses them as given. The path is measured once
//! (arc-length table), so a position is asked for as a fraction of the *distance* travelled, which
//! gives constant speed whatever the waypoint spacing. [`MotionPath::bake`] samples the path into
//! plain position keys that the editor already understands.

use cfa4_geom::Vec2;
use cfa4_time::Tick;

use crate::error::MotionError;
use crate::limits::{MAX_BAKE_KEYS, MAX_COORD, MAX_WAYPOINTS, SEGMENT_STEPS};

/// One point of the path. Handles are offsets from the point: `handle_out` leads to the next
/// waypoint, `handle_in` comes from the previous one (so it usually points backwards).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waypoint {
    pub at: Vec2,
    pub handle_in: Option<Vec2>,
    pub handle_out: Option<Vec2>,
}

impl Waypoint {
    /// A waypoint with automatic smooth handles.
    pub fn new(x: f64, y: f64) -> Self {
        Self { at: Vec2::new(x, y), handle_in: None, handle_out: None }
    }
}

/// How the walk along the path is timed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PathEase {
    /// Constant speed.
    Linear,
    /// Starts slowly (quadratic).
    EaseIn,
    /// Ends slowly (quadratic).
    EaseOut,
    /// Starts and ends slowly (smoothstep).
    EaseInOut,
}

impl PathEase {
    fn apply(self, u: f64) -> f64 {
        match self {
            PathEase::Linear => u,
            PathEase::EaseIn => u * u,
            PathEase::EaseOut => u * (2.0 - u),
            PathEase::EaseInOut => u * u * (3.0 - 2.0 * u),
        }
    }
}

/// A position at a time, ready to become a position keyframe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BakedKey {
    pub time: Tick,
    pub value: Vec2,
}

#[derive(Clone, Copy, Debug)]
struct Cubic {
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    p3: Vec2,
}

impl Cubic {
    fn at(&self, t: f64) -> Vec2 {
        let m = 1.0 - t;
        self.p0 * (m * m * m) + self.p1 * (3.0 * m * m * t) + self.p2 * (3.0 * m * t * t) + self.p3 * (t * t * t)
    }
}

/// A measured path. Build with [`MotionPath::new`].
#[derive(Clone, Debug)]
pub struct MotionPath {
    segments: Vec<Cubic>,
    /// For each segment, the length from the path start to the end of each of its `SEGMENT_STEPS` steps.
    tables: Vec<Vec<f64>>,
    /// Length at the start of each segment, then the total at the end.
    starts: Vec<f64>,
}

fn finite_in_range(v: Vec2) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.x.abs() <= MAX_COORD && v.y.abs() <= MAX_COORD
}

impl MotionPath {
    /// Builds and measures a path of 2 to [`MAX_WAYPOINTS`] waypoints with finite, bounded coordinates.
    pub fn new(points: &[Waypoint]) -> Result<Self, MotionError> {
        if points.len() < 2 || points.len() > MAX_WAYPOINTS {
            return Err(MotionError::new("MOTION_PATH_POINTS", format!("a path needs 2..={MAX_WAYPOINTS} waypoints, got {}", points.len())));
        }
        for (i, p) in points.iter().enumerate() {
            let ok = finite_in_range(p.at) && p.handle_in.is_none_or(finite_in_range) && p.handle_out.is_none_or(finite_in_range);
            if !ok {
                return Err(MotionError::new("MOTION_PATH_COORD", format!("waypoint {i} has a non-finite or out-of-range value")));
            }
        }
        let last = points.len() - 1;
        let out_handle = |i: usize| -> Vec2 {
            let p = &points[i];
            if let Some(h) = p.handle_out {
                return h;
            }
            match (i.checked_sub(1).and_then(|j| points.get(j)), points.get(i + 1)) {
                (Some(prev), Some(next)) => (next.at - prev.at) * (1.0 / 6.0),
                (None, Some(next)) => (next.at - p.at) * (1.0 / 3.0),
                _ => Vec2::ZERO,
            }
        };
        let in_handle = |i: usize| -> Vec2 {
            let p = &points[i];
            if let Some(h) = p.handle_in {
                return h;
            }
            match (i.checked_sub(1).and_then(|j| points.get(j)), points.get(i + 1)) {
                (Some(prev), Some(next)) => (prev.at - next.at) * (1.0 / 6.0),
                (Some(prev), None) => (prev.at - p.at) * (1.0 / 3.0),
                _ => Vec2::ZERO,
            }
        };
        let mut segments = Vec::with_capacity(last);
        for i in 0..last {
            let (a, b) = (&points[i], &points[i + 1]);
            segments.push(Cubic { p0: a.at, p1: a.at + out_handle(i), p2: b.at + in_handle(i + 1), p3: b.at });
        }
        let mut tables = Vec::with_capacity(segments.len());
        let mut starts = Vec::with_capacity(segments.len() + 1);
        let mut total = 0.0f64;
        for seg in &segments {
            starts.push(total);
            let mut table = Vec::with_capacity(SEGMENT_STEPS);
            let mut prev = seg.p0;
            for s in 1..=SEGMENT_STEPS {
                let q = seg.at(s as f64 / SEGMENT_STEPS as f64);
                total += (q - prev).length();
                table.push(total);
                prev = q;
            }
            tables.push(table);
        }
        starts.push(total);
        Ok(Self { segments, tables, starts })
    }

    /// Total length in pixels.
    pub fn length(&self) -> f64 {
        self.starts.last().copied().unwrap_or(0.0)
    }

    /// Position after walking the fraction `u` (clamped to `[0, 1]`; NaN counts as 0) of the length.
    pub fn position_at(&self, u: f64) -> Vec2 {
        let u = if u.is_finite() { u.clamp(0.0, 1.0) } else { 0.0 };
        let total = self.length();
        let first = self.segments.first().map(|s| s.p0).unwrap_or_default();
        if total <= 0.0 {
            return first;
        }
        let dist = u * total;
        // The segment holding `dist`: the last one that starts at or before it.
        let idx = self.starts.partition_point(|&s| s <= dist).saturating_sub(1).min(self.segments.len().saturating_sub(1));
        let (Some(seg), Some(table), Some(&seg_start)) = (self.segments.get(idx), self.tables.get(idx), self.starts.get(idx)) else {
            return first;
        };
        // The table holds distances from the start of the whole path, like `dist`.
        let step = table.partition_point(|&c| c < dist).min(SEGMENT_STEPS - 1);
        let lo = if step == 0 { seg_start } else { table.get(step - 1).copied().unwrap_or(seg_start) };
        let hi = table.get(step).copied().unwrap_or(lo);
        let frac = if hi > lo { ((dist - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        seg.at((step as f64 + frac) / SEGMENT_STEPS as f64)
    }

    /// Samples the path into `keys` position keys (2..=[`MAX_BAKE_KEYS`]) spread evenly over
    /// `duration` from `start`; `ease` shapes the speed. Key times are exact tick fractions.
    pub fn bake(&self, start: Tick, duration: Tick, ease: PathEase, keys: usize) -> Result<Vec<BakedKey>, MotionError> {
        if !(2..=MAX_BAKE_KEYS).contains(&keys) {
            return Err(MotionError::new("MOTION_BAKE_KEYS", format!("keys must be 2..={MAX_BAKE_KEYS}, got {keys}")));
        }
        if duration.0 <= 0 {
            return Err(MotionError::new("MOTION_BAKE_DURATION", "the duration must be positive"));
        }
        let steps = (keys - 1) as i64;
        Ok((0..keys)
            .map(|k| BakedKey { time: start + duration.mul_ratio(k as i64, steps), value: self.position_at(ease.apply(k as f64 / steps as f64)) })
            .collect())
    }

    /// Like [`MotionPath::bake`], but picks the fewest keys (2, 3, 5, 9, … up to [`MAX_BAKE_KEYS`])
    /// for which the straight line between neighbouring keys stays within `tolerance` pixels of the
    /// curve at the middle of every span.
    pub fn bake_within(&self, start: Tick, duration: Tick, ease: PathEase, tolerance: f64) -> Result<Vec<BakedKey>, MotionError> {
        if !tolerance.is_finite() || tolerance <= 0.0 {
            return Err(MotionError::new("MOTION_BAKE_TOLERANCE", "the tolerance must be a positive number"));
        }
        let mut keys = 2usize;
        loop {
            let baked = self.bake(start, duration, ease, keys)?;
            if keys >= MAX_BAKE_KEYS || self.chord_error(ease, keys) <= tolerance {
                return Ok(baked);
            }
            keys = (keys - 1) * 2 + 1;
        }
    }

    /// Largest distance between a span's midpoint on the curve and on its chord.
    fn chord_error(&self, ease: PathEase, keys: usize) -> f64 {
        let steps = (keys - 1) as f64;
        let mut worst = 0.0f64;
        for k in 0..keys - 1 {
            let (u0, u1) = (k as f64 / steps, (k + 1) as f64 / steps);
            let (a, b) = (self.position_at(ease.apply(u0)), self.position_at(ease.apply(u1)));
            let mid = self.position_at(ease.apply((u0 + u1) / 2.0));
            worst = worst.max((mid - a.lerp(b, 0.5)).length());
        }
        worst
    }
}
