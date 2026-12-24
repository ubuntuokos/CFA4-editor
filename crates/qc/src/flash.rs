//! Flash pre-screen (TV-F1, Q6 of CFA4-TV-EDITING-STUDIO-001): general flashes by the public
//! rule of ITU-R BT.1702 / Ofcom, measured on the whole picture's mean relative luminance.
//!
//! A *transition* is a swing of at least [`SWING`] of relative luminance; a *flash* is two opposing
//! transitions in a row whose darker level is below [`DARK`]; more than [`MAX_FLASHES`] flashes in
//! any one second is reported. This is information, **not** a certification; certified checking
//! needs an external tool.
//!
//! Three more pre-screens run on a coarse colour grid (CFA4-TV-EDITING-STUDIO-001 15.2, the PSE
//! follow-up): [`AreaTracker`] in [`AreaMode::General`] weights the general flash by screen area
//! (at least [`AREA`] of the picture must change), in [`AreaMode::Red`] it looks for saturated-red
//! flashes, and [`PatternTracker`] for regular stripes of more than [`PATTERN_PAIRS`] light-dark
//! pairs over [`AREA`] of the picture. They use the grid's cells, so stripes finer than a cell and
//! diagonal stripes are not seen; the thresholds follow the public ITU-R BT.1702 / Ofcom text.

/// Smallest luminance swing (relative luminance, 0..1) that counts as a transition.
pub const SWING: f64 = 0.10;
/// A flash counts only when the darker of its levels is below this.
pub const DARK: f64 = 0.80;
/// More flashes than this in [`WINDOW_MS`] are reported.
pub const MAX_FLASHES: usize = 3;
pub const WINDOW_MS: f64 = 1000.0;
/// Fallback picture duration when there are no presentation times.
const FALLBACK_MS: f64 = 40.0;
/// Share of the picture (0..1) that must change, or carry a pattern, to count (BT.1702: 25 %).
pub const AREA: f64 = 0.25;
/// Smallest change of the red measure `R - G - B` (linear, 0..1) that is a red transition
/// (BT.1702: the change of `(R - G - B) * 320` above 20).
pub const RED_SWING: f64 = 20.0 / 320.0;
/// A cell is saturated red when `R / (R + G + B)` is at least this (BT.1702).
pub const RED_SHARE: f64 = 0.8;
/// More light-dark stripe pairs than this in a line make a pattern.
pub const PATTERN_PAIRS: usize = 5;
/// A pattern must stay on screen at least this long to be reported (pre-screen parameter).
pub const PATTERN_MIN_MS: f64 = 500.0;

/// What kind of flash a [`FlashRun`] is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlashKind {
    /// General flash on the whole picture's mean luminance.
    #[default]
    General,
    /// General flash over at least [`AREA`] of the picture.
    Area,
    /// Saturated-red flash over at least [`AREA`] of the picture.
    Red,
}

/// A stretch with too many flashes.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FlashRun {
    pub first: u64,
    pub start_ms: Option<f64>,
    pub end_ms: Option<f64>,
    /// Most flashes seen in any one second of the run.
    pub flashes: u64,
    #[serde(default)]
    pub kind: FlashKind,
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
        window_add(&mut self.flashes, &mut self.runs, &mut self.runs_total, FlashKind::General, index, ms);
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

/// Record a flash at `ms`; more than [`MAX_FLASHES`] within [`WINDOW_MS`] open or extend a run.
fn window_add(flashes: &mut Vec<(u64, f64)>, runs: &mut Vec<FlashRun>, runs_total: &mut u64, kind: FlashKind, index: u64, ms: f64) {
    flashes.push((index, ms));
    let from = ms - WINDOW_MS;
    let inside: Vec<&(u64, f64)> = flashes.iter().filter(|f| f.1 > from).collect();
    let n = inside.len();
    if n > MAX_FLASHES
        && let Some(first) = inside.first().copied().copied()
    {
        match runs.last_mut() {
            Some(r) if r.end_ms.is_some_and(|e| first.1 <= e) => {
                r.end_ms = Some(ms);
                r.flashes = r.flashes.max(n as u64);
            }
            _ => {
                *runs_total = runs_total.saturating_add(1);
                if runs.len() < crate::inspect::MAX_KEPT {
                    runs.push(FlashRun { first: first.0, start_ms: Some(first.1), end_ms: Some(ms), flashes: n as u64, kind });
                }
            }
        }
    }
    // keep only what the window can still reach
    let keep = flashes.len().saturating_sub(MAX_FLASHES.saturating_mul(4));
    if keep > 0 {
        flashes.drain(..keep);
    }
}

/// One cell of the colour grid: linear (display gamma undone) values, 0..1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cell {
    /// Relative luminance.
    pub lum: f32,
    /// The red measure `R - G - B`, floored at 0.
    pub red: f32,
    /// `R / (R + G + B)` is at least [`RED_SHARE`].
    pub sat_red: bool,
}

impl Cell {
    /// From 8-bit display-coded R'G'B' (BT.709 weights on the linear values).
    pub fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        let lin = |v: u8| (f64::from(v) / 255.0).powf(2.4);
        let (r, g, b) = (lin(r), lin(g), lin(b));
        let sum = r + g + b;
        Cell { lum: (0.2126 * r + 0.7152 * g + 0.0722 * b) as f32, red: (r - g - b).max(0.0) as f32, sat_red: sum > 0.0 && r / sum >= RED_SHARE }
    }
}

/// Which change an [`AreaTracker`] watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaMode {
    General,
    Red,
}

/// Flashes weighted by screen area: between two pictures at least [`AREA`] of the cells must
/// change by a transition; two opposing such changes within [`WINDOW_MS`] are a flash.
pub struct AreaTracker {
    mode: AreaMode,
    prev: Vec<Cell>,
    /// Direction (true: rising) and time of the last area transition.
    last: Option<(bool, f64)>,
    flashes: Vec<(u64, f64)>,
    pub runs: Vec<FlashRun>,
    pub runs_total: u64,
    pub flash_total: u64,
    stamped: bool,
    count: u64,
}

impl AreaTracker {
    pub fn new(mode: AreaMode) -> Self {
        AreaTracker { mode, prev: Vec::new(), last: None, flashes: Vec::new(), runs: Vec::new(), runs_total: 0, flash_total: 0, stamped: false, count: 0 }
    }

    /// One picture's grid, in presentation order.
    pub fn push(&mut self, index: u64, ms: Option<f64>, cells: &[Cell]) {
        self.stamped |= ms.is_some();
        let t = ms.filter(|m| m.is_finite()).unwrap_or(self.count as f64 * FALLBACK_MS);
        self.count = self.count.saturating_add(1);
        if !cells.is_empty() && self.prev.len() == cells.len() {
            let (mut changed, mut up, mut down) = (0usize, 0usize, 0usize);
            for (a, b) in self.prev.iter().zip(cells) {
                let (va, vb, hit) = match self.mode {
                    AreaMode::General => (a.lum, b.lum, f64::from((b.lum - a.lum).abs()) >= SWING && f64::from(a.lum.min(b.lum)) < DARK),
                    AreaMode::Red => (a.red, b.red, f64::from((b.red - a.red).abs()) >= RED_SWING && (a.sat_red || b.sat_red)),
                };
                if hit {
                    changed += 1;
                    if vb > va {
                        up += 1;
                    } else {
                        down += 1;
                    }
                }
            }
            if changed as f64 >= AREA * cells.len() as f64 {
                let rising = up >= down;
                if let Some((was, at)) = self.last
                    && was != rising
                    && t - at <= WINDOW_MS
                {
                    self.flash_total = self.flash_total.saturating_add(1);
                    let kind = if self.mode == AreaMode::Red { FlashKind::Red } else { FlashKind::Area };
                    window_add(&mut self.flashes, &mut self.runs, &mut self.runs_total, kind, index, t);
                }
                self.last = Some((rising, t));
            }
        }
        self.prev.clear();
        self.prev.extend_from_slice(cells);
    }

    /// Without presentation times the runs carry none.
    pub fn finish(mut self) -> Self {
        if !self.stamped {
            for r in &mut self.runs {
                r.start_ms = None;
                r.end_ms = None;
            }
        }
        self
    }
}

/// A stretch with a regular stripe pattern on screen.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PatternRun {
    pub first: u64,
    pub pictures: u64,
    pub start_ms: Option<f64>,
    pub end_ms: Option<f64>,
}

/// Most light-dark pairs in an alternating chain along `line` (cells `step` apart).
fn pairs_in_line(cells: &[Cell], start: usize, step: usize, len: usize) -> usize {
    let (mut chain, mut best, mut last_up) = (0usize, 0usize, None::<bool>);
    for i in 0..len.saturating_sub(1) {
        let (Some(a), Some(b)) = (cells.get(start + i * step), cells.get(start + (i + 1) * step)) else { break };
        let d = f64::from(b.lum - a.lum);
        if d.abs() >= SWING && f64::from(a.lum.min(b.lum)) < DARK {
            let up = d > 0.0;
            chain = if last_up == Some(!up) { chain + 1 } else { 1 };
            last_up = Some(up);
            best = best.max(chain);
        } else {
            chain = 0;
            last_up = None;
        }
    }
    best.div_ceil(2)
}

/// Does the grid (`cols` x `rows`, row-major) carry stripes of more than [`PATTERN_PAIRS`] pairs
/// over at least [`AREA`] of its rows (vertical stripes) or columns (horizontal stripes)?
pub fn striped(cells: &[Cell], cols: usize, rows: usize) -> bool {
    if cols == 0 || rows == 0 || cells.len() < cols.saturating_mul(rows) {
        return false;
    }
    let hit_rows = (0..rows).filter(|y| pairs_in_line(cells, y * cols, 1, cols) > PATTERN_PAIRS).count();
    if hit_rows as f64 >= AREA * rows as f64 {
        return true;
    }
    let hit_cols = (0..cols).filter(|x| pairs_in_line(cells, *x, cols, rows) > PATTERN_PAIRS).count();
    hit_cols as f64 >= AREA * cols as f64
}

/// Stripe patterns that stay on screen for at least [`PATTERN_MIN_MS`].
#[derive(Default)]
pub struct PatternTracker {
    open: Option<(u64, f64, f64, u64)>,
    pub runs: Vec<PatternRun>,
    pub runs_total: u64,
    stamped: bool,
    count: u64,
}

impl PatternTracker {
    pub fn push(&mut self, index: u64, ms: Option<f64>, cells: &[Cell], cols: usize, rows: usize) {
        self.stamped |= ms.is_some();
        let t = ms.filter(|m| m.is_finite()).unwrap_or(self.count as f64 * FALLBACK_MS);
        self.count = self.count.saturating_add(1);
        if striped(cells, cols, rows) {
            match &mut self.open {
                Some((_, _, end, n)) => {
                    *end = t;
                    *n = n.saturating_add(1);
                }
                None => self.open = Some((index, t, t, 1)),
            }
        } else {
            self.close();
        }
    }

    fn close(&mut self) {
        if let Some((first, start, end, n)) = self.open.take()
            && end - start >= PATTERN_MIN_MS
        {
            self.runs_total = self.runs_total.saturating_add(1);
            if self.runs.len() < crate::inspect::MAX_KEPT {
                self.runs.push(PatternRun { first, pictures: n, start_ms: Some(start), end_ms: Some(end) });
            }
        }
    }

    pub fn finish(mut self) -> Self {
        self.close();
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

    const COLS: usize = 16;
    const ROWS: usize = 9;

    fn grid(f: impl Fn(usize, usize) -> (u8, u8, u8)) -> Vec<Cell> {
        (0..ROWS)
            .flat_map(|y| (0..COLS).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (r, g, b) = f(x, y);
                Cell::from_rgb8(r, g, b)
            })
            .collect()
    }

    fn area(mode: AreaMode, frames: impl Iterator<Item = Vec<Cell>>) -> AreaTracker {
        let mut t = AreaTracker::new(mode);
        for (i, g) in frames.enumerate() {
            t.push(i as u64, Some(i as f64 * 40.0), &g);
        }
        t.finish()
    }

    /// Alternating dark / bright pictures that change only the cells with `x < width`.
    fn blink(width: usize, dark: (u8, u8, u8), bright: (u8, u8, u8), n: usize) -> impl Iterator<Item = Vec<Cell>> {
        (0..n).map(move |i| {
            grid(|x, _| {
                if x < width && i % 2 == 1 {
                    bright
                } else if x < width {
                    dark
                } else {
                    (128, 128, 128)
                }
            })
        })
    }

    #[test]
    fn area_weighting_ignores_small_flashing_areas() {
        let (dark, bright) = ((20, 20, 20), (200, 200, 200));
        // the whole picture flashes: reported
        let full = area(AreaMode::General, blink(COLS, dark, bright, 60));
        assert_eq!(full.runs_total, 1, "{:?}", full.runs);
        assert_eq!(full.runs[0].kind, FlashKind::Area);
        // a third of the width: still over 25 %
        let third = area(AreaMode::General, blink(COLS / 3, dark, bright, 60));
        assert_eq!(third.runs_total, 1);
        // one sixth of the width (under 25 %): not reported
        let small = area(AreaMode::General, blink(COLS / 6, dark, bright, 60));
        assert_eq!(small.flash_total, 0);
        assert_eq!(small.runs_total, 0);
    }

    #[test]
    fn slow_area_changes_are_not_flashes() {
        // opposing changes more than a second apart
        let mut t = AreaTracker::new(AreaMode::General);
        let (dark, bright) = (grid(|_, _| (20, 20, 20)), grid(|_, _| (200, 200, 200)));
        for i in 0..4u64 {
            let g = if i % 2 == 0 { &dark } else { &bright };
            t.push(i, Some(i as f64 * 2000.0), g);
            t.push(i, Some(i as f64 * 2000.0 + 40.0), g);
        }
        assert_eq!(t.flash_total, 0);
    }

    #[test]
    fn red_flashes_are_found_and_grey_ones_are_not() {
        let red = area(AreaMode::Red, blink(COLS, (20, 20, 20), (230, 10, 10), 60));
        assert_eq!(red.runs_total, 1, "{:?}", red.runs);
        assert_eq!(red.runs[0].kind, FlashKind::Red);
        // grey flashes have no red measure
        let grey = area(AreaMode::Red, blink(COLS, (20, 20, 20), (200, 200, 200), 60));
        assert_eq!(grey.flash_total, 0);
        // dark red to a slightly different red: under the red swing
        let calm = area(AreaMode::Red, blink(COLS, (120, 5, 5), (125, 5, 5), 60));
        assert_eq!(calm.flash_total, 0);
        // red against a pale, unsaturated colour is not a red flash
        let pale = area(AreaMode::Red, blink(COLS, (200, 160, 160), (210, 170, 170), 60));
        assert_eq!(pale.flash_total, 0);
    }

    #[test]
    fn stripes_are_a_pattern_only_with_enough_pairs_and_area() {
        // 7 light-dark pairs in a row of 16 cells? 16 cells give 8 pairs of 1-cell stripes
        let fine = grid(|x, _| if x % 2 == 0 { (20, 20, 20) } else { (220, 220, 220) });
        assert!(striped(&fine, COLS, ROWS));
        // horizontal stripes work too
        let horizontal = grid(|_, y| if y % 2 == 0 { (20, 20, 20) } else { (220, 220, 220) });
        assert!(!striped(&horizontal, COLS, ROWS), "9 rows give only 4 pairs");
        // 5 pairs (10 stripes) are not more than five
        let five = grid(|x, _| {
            if x >= 10 {
                (128, 128, 128)
            } else if x % 2 == 0 {
                (20, 20, 20)
            } else {
                (220, 220, 220)
            }
        });
        assert!(!striped(&five, COLS, ROWS));
        // stripes in under a quarter of the rows
        let few_rows = grid(|x, y| {
            if y < 2 && x % 2 == 0 {
                (20, 20, 20)
            } else if y < 2 {
                (220, 220, 220)
            } else {
                (128, 128, 128)
            }
        });
        assert!(!striped(&few_rows, COLS, ROWS));
        // a gradient and a flat picture are not patterns
        assert!(!striped(&grid(|x, _| ((x * 16) as u8, (x * 16) as u8, (x * 16) as u8)), COLS, ROWS));
        assert!(!striped(&grid(|_, _| (90, 90, 90)), COLS, ROWS));
        // hostile sizes do not crash
        assert!(!striped(&[], 0, 0));
        assert!(!striped(&fine[..5], COLS, ROWS));
    }

    #[test]
    fn a_pattern_is_reported_only_after_half_a_second() {
        let stripes = grid(|x, _| if x % 2 == 0 { (20, 20, 20) } else { (220, 220, 220) });
        let flat = grid(|_, _| (90, 90, 90));
        let mut t = PatternTracker::default();
        // 10 striped pictures at 40 ms: 360 ms, too short
        for i in 0..10u64 {
            t.push(i, Some(i as f64 * 40.0), &stripes, COLS, ROWS);
        }
        t.push(10, Some(400.0), &flat, COLS, ROWS);
        assert_eq!(t.runs_total, 0);
        // 20 pictures: 760 ms, reported; the run closes with the stream
        for i in 11..31u64 {
            t.push(i, Some(i as f64 * 40.0), &stripes, COLS, ROWS);
        }
        let t = t.finish();
        assert_eq!(t.runs_total, 1);
        assert_eq!(t.runs[0].first, 11);
        assert_eq!(t.runs[0].pictures, 20);
    }

    #[test]
    fn without_times_the_new_trackers_count_pictures_and_drop_the_times() {
        let stripes = grid(|x, _| if x % 2 == 0 { (20, 20, 20) } else { (220, 220, 220) });
        let mut t = PatternTracker::default();
        for i in 0..30u64 {
            t.push(i, None, &stripes, COLS, ROWS);
        }
        let t = t.finish();
        assert_eq!(t.runs_total, 1);
        assert_eq!(t.runs[0].start_ms, None);
        let a = area(AreaMode::General, std::iter::empty());
        assert_eq!(a.flash_total, 0);
    }
}
