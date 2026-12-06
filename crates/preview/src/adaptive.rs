//! Adaptive quality: choose a quality from the estimated cost, then follow the measured frame times.

use cfa4_time::Tick;

use crate::quality::Quality;

/// What the machine can play back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceClass {
    /// No usable GPU path: up to `Standard`.
    Cpu,
    /// A weak GPU: up to `Hq`, but the cost estimate decides.
    WeakGpu,
    /// A capable GPU.
    Gpu,
}

impl DeviceClass {
    /// Highest quality the device is offered for playback. `Draft` is always offered.
    pub fn ceiling(self) -> Quality {
        match self {
            DeviceClass::Cpu => Quality::Standard,
            DeviceClass::WeakGpu | DeviceClass::Gpu => Quality::Hq,
        }
    }
}

/// The best playback quality whose estimated frame cost fits `budget_ms`, not above `wanted` and not
/// above what the device offers. Never worse than `Draft`, whatever the cost: a preview that is too
/// slow even at `Draft` still plays (late), it is not refused. `Frame` is not a playback quality; a
/// request for it plays at `Hq`.
pub fn choose(full_cost_ms: f64, budget_ms: f64, device: DeviceClass, wanted: Quality) -> Quality {
    let top = wanted.min(Quality::Hq).min(device.ceiling());
    Quality::INTERACTIVE.iter().rev().copied().filter(|q| *q <= top).find(|q| q.frame_cost_ms(full_cost_ms) <= budget_ms).unwrap_or(Quality::Draft)
}

/// Frames over budget in a row before stepping down one quality.
pub const DOWN_AFTER: u32 = 3;
/// Comfortable frames (under 70 % of the budget) in a row before stepping up one quality.
pub const UP_AFTER: u32 = 30;

/// Follows measured frame times during playback. Steps down quickly, up slowly, so the quality does not
/// flicker. Holds no clock: the caller passes the measured time of each frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdaptiveState {
    current: Quality,
    over: u32,
    under: u32,
}

impl AdaptiveState {
    /// Starts at `start`, clamped to a playback quality.
    pub fn new(start: Quality) -> Self {
        Self { current: start.min(Quality::Hq), over: 0, under: 0 }
    }

    pub fn current(&self) -> Quality {
        self.current
    }

    /// Reports the measured time of one frame against the frame budget; returns the quality for the
    /// next frame. `cap` is the highest quality allowed (see [`DeviceClass::ceiling`]). A zero or
    /// negative budget is treated as "no information": the quality stays.
    pub fn observe(&mut self, frame_time: Tick, budget: Tick, cap: Quality) -> Quality {
        let cap = cap.min(Quality::Hq);
        if self.current > cap {
            self.current = cap;
        }
        if budget.0 <= 0 {
            return self.current;
        }
        let (t, b) = (frame_time.0 as i128, budget.0 as i128);
        if t > 2 * b {
            // Far over budget: drop at once.
            self.step_down();
        } else if t > b {
            self.under = 0;
            self.over += 1;
            if self.over >= DOWN_AFTER {
                self.step_down();
            }
        } else if t * 10 < b * 7 {
            self.over = 0;
            self.under += 1;
            if self.under >= UP_AFTER && self.current < cap {
                self.current = Self::up(self.current);
                self.under = 0;
            }
        } else {
            self.over = 0;
            self.under = 0;
        }
        self.current
    }

    fn step_down(&mut self) {
        self.current = match self.current {
            Quality::Hq | Quality::Frame => Quality::Standard,
            _ => Quality::Draft,
        };
        self.over = 0;
        self.under = 0;
    }

    fn up(q: Quality) -> Quality {
        match q {
            Quality::Draft => Quality::Standard,
            _ => Quality::Hq,
        }
    }
}
