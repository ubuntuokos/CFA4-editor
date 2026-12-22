//! Flash pre-screen (TV-F1, Q6 of CFA4-TV-EDITING-STUDIO-001): general flashes by the public
//! rule of ITU-R BT.1702 / Ofcom, measured on the whole picture's mean relative luminance.
//!
//! A *transition* is a swing of at least [`SWING`] of relative luminance; a *flash* is two opposing
//! transitions in a row whose darker level is below [`DARK`]; more than [`MAX_FLASHES`] flashes in
//! any one second is reported. This is information, **not** a certification (no area weighting,
//! no red-flash or pattern test); certified checking needs an external tool.

/// Smallest luminance swing (relative luminance, 0..1) that counts as a transition.
pub const SWING: f64 = 0.10;
/// A flash counts only when the darker of its levels is below this.
pub const DARK: f64 = 0.80;
/// More flashes than this in [`WINDOW_MS`] are reported.
pub const MAX_FLASHES: usize = 3;
pub const WINDOW_MS: f64 = 1000.0;
/// Fallback picture duration when there are no presentation times.
const FALLBACK_MS: f64 = 40.0;

/// A stretch with too many flashes.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FlashRun {
    pub first: u64,
    pub start_ms: Option<f64>,
    pub end_ms: Option<f64>,
    /// Most flashes seen in any one second of the run.
    pub flashes: u64,
}

#[derive(Clone, Copy)]
struct Pt {
    lum: f64,
    index: u64,
    ms: f64,
}

#[derive(Clone, Copy)]
struct Transition {
    up: bool,
    from: f64,
    to: f64,
}

/// Online flash counter: feed every picture's relative luminance in presentation order.
#[derive(Default)]
pub struct FlashTracker {
    /// Seen so far while the direction is still unknown.
    lo: Option<Pt>,
    hi: Option<Pt>,
    /// Direction of the swing in progress (+1 rising, -1 falling, 0 unknown), its extreme so far and
    /// the level it started from.
    dir: i8,
    cand: Option<Pt>,
    from: f64,
    last: Option<Transition>,
    flashes: Vec<(u64, f64)>,
    pub runs: Vec<FlashRun>,
    pub runs_total: u64,
    pub flash_total: u64,
    stamped: bool,
    count: u64,
}

impl FlashTracker {
    /// One picture: `lum` is the mean relative luminance (0..1), `ms` its presentation time.
    pub fn push(&mut self, index: u64, ms: Option<f64>, lum: f64) {
        let lum = if lum.is_finite() { lum.clamp(0.0, 1.0) } else { 0.0 };
        self.stamped |= ms.is_some();
        let t = ms.filter(|m| m.is_finite()).unwrap_or(self.count as f64 * FALLBACK_MS);
        self.count = self.count.saturating_add(1);
        let p = Pt { lum, index, ms: t };
        match self.dir {
            0 => {
                if self.lo.is_none_or(|l| p.lum < l.lum) {
                    self.lo = Some(p);
                }
                if self.hi.is_none_or(|h| p.lum > h.lum) {
                    self.hi = Some(p);
                }
                if let (Some(lo), Some(hi)) = (self.lo, self.hi)
                    && hi.lum - lo.lum >= SWING
                {
                    if hi.index > lo.index {
                        self.dir = 1;
                        self.from = lo.lum;
                        self.cand = Some(hi);
                    } else {
                        self.dir = -1;
                        self.from = hi.lum;
                        self.cand = Some(lo);
                    }
                }
            }
            d => {
                let Some(c) = self.cand else { return };
                let beyond = if d > 0 { p.lum > c.lum } else { p.lum < c.lum };
                if beyond {
                    self.cand = Some(p);
                } else if (c.lum - p.lum).abs() >= SWING {
                    self.confirm();
                    self.from = c.lum;
                    self.dir = -d;
                    self.cand = Some(p);
                }
            }
        }
    }

    /// The swing in progress ended at its extreme: a transition; with the one before, maybe a flash.
    fn confirm(&mut self) {
        let Some(c) = self.cand else { return };
        let t = Transition { up: self.dir > 0, from: self.from, to: c.lum };
        if let Some(prev) = self.last
            && prev.up != t.up
            && prev.from.min(prev.to).min(t.to) < DARK
        {
            self.flash_total = self.flash_total.saturating_add(1);
            self.add_flash(c.index, c.ms);
        }
        self.last = Some(t);
    }

    fn add_flash(&mut self, index: u64, ms: f64) {
        self.flashes.push((index, ms));
        let from = ms - WINDOW_MS;
        let inside: Vec<&(u64, f64)> = self.flashes.iter().filter(|f| f.1 > from).collect();
        let n = inside.len();
        if n > MAX_FLASHES
            && let Some(first) = inside.first().copied().copied()
        {
            match self.runs.last_mut() {
                Some(r) if r.end_ms.is_some_and(|e| first.1 <= e) => {
                    r.end_ms = Some(ms);
                    r.flashes = r.flashes.max(n as u64);
                }
                _ => {
                    self.runs_total = self.runs_total.saturating_add(1);
                    if self.runs.len() < crate::inspect::MAX_KEPT {
                        self.runs.push(FlashRun { first: first.0, start_ms: Some(first.1), end_ms: Some(ms), flashes: n as u64 });
                    }
                }
            }
        }
        // keep only what the window can still reach
        let keep = self.flashes.len().saturating_sub(MAX_FLASHES.saturating_mul(4));
        if keep > 0 {
            self.flashes.drain(..keep);
        }
    }

    /// The last swing ends with the stream.
    pub fn finish(mut self) -> Self {
        if self.dir != 0 {
            self.confirm();
        }
        if !self.stamped {
            for r in &mut self.runs {
                r.start_ms = None;
                r.end_ms = None;
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(levels: impl Iterator<Item = f64>, step_ms: f64) -> FlashTracker {
        let mut t = FlashTracker::default();
        for (i, l) in levels.enumerate() {
            t.push(i as u64, Some(i as f64 * step_ms), l);
        }
        t.finish()
    }

    #[test]
    fn four_flashes_in_a_second_are_reported_three_are_not() {
        // 25 fps, a flash every 4 pictures (6.25 flashes a second): dark 0.1 / bright 0.5
        let many = run((0..100).map(|i| if (i / 2) % 2 == 0 { 0.1 } else { 0.5 }), 40.0);
        assert!(many.flash_total >= 6, "{}", many.flash_total);
        assert_eq!(many.runs_total, 1, "{:?}", many.runs);
        assert!(many.runs[0].flashes > 3);
        // three flashes (up/down x4 swings) then a long still stretch
        let mut v: Vec<f64> = (0..5).map(|i| if i % 2 == 0 { 0.1 } else { 0.5 }).collect();
        v.extend(std::iter::repeat_n(0.1, 100));
        let few = run(v.into_iter(), 40.0);
        assert_eq!(few.runs_total, 0);
    }

    #[test]
    fn small_swings_and_bright_pictures_are_not_flashes() {
        let small = run((0..100).map(|i| if i % 2 == 0 { 0.30 } else { 0.35 }), 40.0);
        assert_eq!(small.flash_total, 0);
        // both levels above the dark limit: not a flash under the rule
        let bright = run((0..100).map(|i| if i % 2 == 0 { 0.85 } else { 0.99 }), 40.0);
        assert_eq!(bright.flash_total, 0);
    }

    #[test]
    fn slow_fades_and_hostile_values_do_not_crash() {
        let fade = run((0..200).map(|i| (i as f64 / 199.0 * 2.0 - 1.0).abs()), 40.0);
        assert_eq!(fade.runs_total, 0);
        let mut t = FlashTracker::default();
        for (i, l) in [f64::NAN, f64::INFINITY, -3.0, 9.0].into_iter().enumerate() {
            t.push(i as u64, Some(f64::NAN), l);
        }
        let _ = t.finish();
    }

    #[test]
    fn no_presentation_times_still_counts_and_drops_the_times() {
        let mut t = FlashTracker::default();
        for i in 0..100u64 {
            t.push(i, None, if (i / 2) % 2 == 0 { 0.1 } else { 0.5 });
        }
        let t = t.finish();
        assert_eq!(t.runs_total, 1);
        assert_eq!(t.runs[0].start_ms, None);
    }
}
