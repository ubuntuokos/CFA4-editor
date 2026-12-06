//! The four preview qualities and the cost model behind them.

use cfa4_time::Tick;

/// Preview quality. `Draft`, `Standard` and `Hq` are for playback; `Frame` is one full-quality still.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Quality {
    /// Quarter resolution per axis, light effect quality. Reachable on every device.
    Draft,
    /// Half resolution per axis.
    Standard,
    /// Full resolution, full effect quality.
    Hq,
    /// A single frame at full resolution and full effect quality (never played back).
    Frame,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Quality::Draft, Quality::Standard, Quality::Hq, Quality::Frame];
    /// The qualities a playing preview may use, lowest first.
    pub const INTERACTIVE: [Quality; 3] = [Quality::Draft, Quality::Standard, Quality::Hq];

    /// Resolution scale per axis; this is the `scale` the engine's preview frame call takes.
    pub fn scale(self) -> f64 {
        match self {
            Quality::Draft => 0.25,
            Quality::Standard => 0.5,
            Quality::Hq | Quality::Frame => 1.0,
        }
    }

    /// Share of the full effect cost this quality pays (cheaper effect tiers at lower quality).
    ///
    /// Initial model constants. They are not yet measured on the reference machine; the cost model is
    /// only as good as the full-resolution cost it is given (R5.5: measure before relying on it).
    pub fn effect_factor(self) -> f64 {
        match self {
            Quality::Draft => 0.25,
            Quality::Standard => 0.6,
            Quality::Hq | Quality::Frame => 1.0,
        }
    }

    pub fn is_still(self) -> bool {
        self == Quality::Frame
    }

    pub fn name(self) -> &'static str {
        match self {
            Quality::Draft => "draft",
            Quality::Standard => "standard",
            Quality::Hq => "hq",
            Quality::Frame => "frame",
        }
    }

    /// Estimated cost of one frame in milliseconds, from the full-resolution cost of the same frame.
    /// Pixels fall with the square of the scale. A non-finite or negative input counts as unknown and
    /// gives `f64::INFINITY`, so a caller never mistakes "unknown" for "cheap".
    pub fn frame_cost_ms(self, full_cost_ms: f64) -> f64 {
        if !full_cost_ms.is_finite() || full_cost_ms < 0.0 {
            return f64::INFINITY;
        }
        full_cost_ms * self.scale() * self.scale() * self.effect_factor()
    }
}

/// Estimated time to render `frames` frames at `quality`; `Tick::ZERO` for no frames, saturating for
/// absurd inputs. An unknown cost (see [`Quality::frame_cost_ms`]) gives [`Tick::MAX`].
pub fn estimate_render_time(frames: i64, full_cost_ms: f64, quality: Quality) -> Tick {
    if frames <= 0 {
        return Tick::ZERO;
    }
    let count = if quality.is_still() { 1 } else { frames };
    let per_frame = quality.frame_cost_ms(full_cost_ms);
    if !per_frame.is_finite() {
        return Tick::MAX;
    }
    let seconds = per_frame * count as f64 / 1000.0;
    if !seconds.is_finite() || seconds >= Tick::MAX.seconds() {
        return Tick::MAX;
    }
    Tick::from_seconds_f64(seconds)
}
