//! Repeater (Cloner): one layer becomes `count` copies placed by a layout and a per-copy step.
//!
//! The result is a plain list of [`Instance`]s (position, rotation, scale, opacity, start delay);
//! drawing them is the caller's job. Everything is a deterministic function of the settings (no clock,
//! no random generator), and the compounding steps are plain multiplications so the same numbers come
//! out on every machine.

use cfa4_geom::Vec2;
use cfa4_time::Tick;

use crate::effector::hash01;
use crate::error::MotionError;
use crate::limits::{MAX_COORD, MAX_COPIES, MAX_SPIRAL_TURNS};
use crate::stagger::{StaggerOrder, unit_progress, unit_rank};

/// Keeps the layout stream apart from an effector's `Random` field with the same seed.
const SCATTER_SALT: u64 = 0xA5A5_5A5A_C3C3_3C3C;

/// Where the copies are placed before the per-copy step is applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    /// Copy `i` sits at `i * step`.
    Linear { step: Vec2 },
    /// `columns` copies per row, row-major; `spacing` is the distance between neighbours.
    Grid { columns: usize, spacing: Vec2 },
    /// Copies on a circle of `radius` around the origin, starting at `start_deg` (0 = +x, clockwise
    /// on screen) and spread over `sweep_deg`; a sweep of 360 spaces them evenly round the full circle.
    Circle { radius: f64, start_deg: f64, sweep_deg: f64 },
    /// An Archimedean spiral: copy `i` of `n` sits at `t = i / (n - 1)` along `turns` full turns
    /// (negative turns wind the other way), its radius running linearly from `start_radius` to
    /// `end_radius`, starting at `start_deg`.
    Spiral { start_radius: f64, end_radius: f64, turns: f64, start_deg: f64 },
    /// Repeatable random scatter inside the box `[-half.x, half.x] x [-half.y, half.y]` around the
    /// origin. The positions come from `splitmix64(seed, index)`, so a render repeats exactly.
    Scatter { half: Vec2, seed: u64 },
}

/// A repeater. `scale_step` and `opacity_step` compound per copy (copy `i` is multiplied `i` times);
/// `rotation_step_deg` and the layout add up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repeater {
    pub count: usize,
    pub layout: Layout,
    pub rotation_step_deg: f64,
    pub scale_step: Vec2,
    pub opacity_step: f64,
    /// Start delay of one rank, in ticks (see [`Repeater::progress`]).
    pub delay: Tick,
    pub order: StaggerOrder,
}

/// One copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub index: usize,
    pub position: Vec2,
    pub rotation_deg: f64,
    pub scale: Vec2,
    /// `0..=1`.
    pub opacity: f64,
}

impl Repeater {
    /// `count` copies in a line, `step` apart, nothing else changing.
    pub fn line(count: usize, step: Vec2) -> Self {
        Self {
            count,
            layout: Layout::Linear { step },
            rotation_step_deg: 0.0,
            scale_step: Vec2::new(1.0, 1.0),
            opacity_step: 1.0,
            delay: Tick::ZERO,
            order: StaggerOrder::Forward,
        }
    }

    fn validate(&self) -> Result<(), MotionError> {
        if self.count == 0 || self.count > MAX_COPIES {
            return Err(MotionError::new("MOTION_REPEATER_COUNT", format!("count must be 1..={MAX_COPIES}, got {}", self.count)));
        }
        let ok_num = |v: f64| v.is_finite() && v.abs() <= MAX_COORD;
        let ok_vec = |v: Vec2| ok_num(v.x) && ok_num(v.y);
        let layout_ok = match self.layout {
            Layout::Linear { step } => ok_vec(step),
            Layout::Grid { columns, spacing } => (1..=MAX_COPIES).contains(&columns) && ok_vec(spacing),
            Layout::Circle { radius, start_deg, sweep_deg } => ok_num(radius) && ok_num(start_deg) && ok_num(sweep_deg),
            Layout::Spiral { start_radius, end_radius, turns, start_deg } => {
                ok_num(start_radius) && ok_num(end_radius) && ok_num(start_deg) && turns.is_finite() && turns.abs() <= MAX_SPIRAL_TURNS
            }
            Layout::Scatter { half, .. } => ok_vec(half) && half.x >= 0.0 && half.y >= 0.0,
        };
        if !layout_ok {
            return Err(MotionError::new("MOTION_REPEATER_LAYOUT", "the layout has a non-finite, out-of-range or empty value"));
        }
        if !(ok_num(self.rotation_step_deg)
            && ok_vec(self.scale_step)
            && self.opacity_step.is_finite()
            && self.opacity_step >= 0.0
            && self.opacity_step <= 1_000.0)
        {
            return Err(MotionError::new("MOTION_REPEATER_STEP", "a step is non-finite or out of range"));
        }
        Ok(())
    }

    /// All copies, in index order.
    pub fn instances(&self) -> Result<Vec<Instance>, MotionError> {
        self.validate()?;
        let n = self.count;
        let mut out = Vec::with_capacity(n);
        let mut scale = Vec2::new(1.0, 1.0);
        let mut opacity = 1.0f64;
        for i in 0..n {
            let position = match self.layout {
                Layout::Linear { step } => step * (i as f64),
                Layout::Grid { columns, spacing } => Vec2::new(spacing.x * (i % columns) as f64, spacing.y * (i / columns) as f64),
                Layout::Circle { radius, start_deg, sweep_deg } => {
                    // A full turn spreads the copies evenly without doubling the first one at the end.
                    let divisor = if (sweep_deg.abs() - 360.0).abs() < 1e-9 || n == 1 { n as f64 } else { (n - 1) as f64 };
                    let a = (start_deg + sweep_deg * (i as f64 / divisor)).to_radians();
                    Vec2::new(radius * a.cos(), radius * a.sin())
                }
                Layout::Spiral { start_radius, end_radius, turns, start_deg } => {
                    let t = if n == 1 { 0.0 } else { i as f64 / (n - 1) as f64 };
                    let r = start_radius + (end_radius - start_radius) * t;
                    let a = (start_deg + 360.0 * turns * t).to_radians();
                    Vec2::new(r * a.cos(), r * a.sin())
                }
                Layout::Scatter { half, seed } => {
                    // two independent hash streams per copy: x from the even, y from the odd index
                    let h = |k: u64| hash01(seed ^ SCATTER_SALT, 2 * i as u64 + k) * 2.0 - 1.0;
                    Vec2::new(half.x * h(0), half.y * h(1))
                }
            };
            out.push(Instance { index: i, position, rotation_deg: self.rotation_step_deg * i as f64, scale, opacity: opacity.clamp(0.0, 1.0) });
            scale = Vec2::new(scale.x * self.scale_step.x, scale.y * self.scale_step.y);
            opacity *= self.opacity_step;
            // A runaway compounding step must not reach infinity or NaN.
            if !scale.x.is_finite() || !scale.y.is_finite() {
                scale = Vec2::new(MAX_COORD, MAX_COORD);
            }
            if !opacity.is_finite() {
                opacity = 1.0;
            }
        }
        Ok(out)
    }

    /// Progress `0..=1` of copy `index` at `now`: it starts at `start + rank * delay` and runs for
    /// `duration`, the rank following [`Repeater::order`]. Exact tick arithmetic (R5.10).
    pub fn progress(&self, index: usize, now: Tick, start: Tick, duration: Tick) -> Result<f64, MotionError> {
        let rank = unit_rank(index, self.count, self.order)?;
        Ok(unit_progress(rank, now, start, duration, self.delay))
    }
}
