//! The evdev pointer path of the gesture engine (CFA4-CONTROL-SURFACE-GESTURE-001, MG7 E4).
//!
//! Plan: `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md` 3.6, 3.7, 9.3, 9.4
//! (decisions D8, D10, 6/6–6/9, 6/19, 6/20). This module holds the pure parts; the wiring into
//! the recogniser is in [`crate::gesture_ui`]. Nothing here reads a device: the L5 reader in
//! `cfa4-surface` hands over `(device, code, down, at)` and this module decides what it means.
//!
//! - [`PairWindow`]: the learned, per-device pairing window (9.3): 50 ms until 8 samples, then
//!   `clamp(2·p95(|d|) + 5 ms, 20 ms, 120 ms)`; samples beyond 250 ms are not pairs; the last 64
//!   are kept.
//! - [`EvdevDevice`]: one device's switch, learned codes and `(evdev code → Qt code)` pairs.
//! - [`Dedup`]: the time-correlated duplicate rule (9.4 M1): a Qt press of a paired code is a copy
//!   when the evdev press of that pair came within the window; a Qt press that comes first waits
//!   at most the window, then goes the Qt way with its own time stamp.
//! - [`wayland_fallback`]: the Qt Wayland button table for codes that have no learned pair.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{Value, json};

/// `PAIR_WINDOW` before 8 samples (9.3).
pub const PAIR_DEFAULT_NS: u64 = 50_000_000;
/// The learned window's bounds (9.3; design values, P7 checks them).
pub const PAIR_MIN_NS: u64 = 20_000_000;
pub const PAIR_MAX_NS: u64 = 120_000_000;
/// A larger `|t_qt − t_ev|` is not a pair and is not counted.
pub const PAIR_SAMPLE_MAX_NS: u64 = 250_000_000;
/// Samples kept per device.
pub const PAIR_SAMPLES: usize = 64;
/// Samples needed before the window is learned.
pub const PAIR_MIN_SAMPLES: usize = 8;
/// The evdev pointer devices the engine keeps (bounded, R2.4).
pub const MAX_DEVICES: usize = 32;
/// Learned codes and pairs per device.
pub const MAX_CODES: usize = 64;
/// Qt presses held at once, and recent evdev presses remembered.
const MAX_PENDING: usize = 16;

/// Linux `BTN_LEFT`, `BTN_RIGHT`, `BTN_MIDDLE`: the Qt path gives these (D8); from evdev they
/// count only in the calibrating Learn.
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_MIDDLE: u16 = 0x112;
const BTN_MOUSE_LAST: u16 = 0x11f;

/// The recogniser's code for an evdev button that has no Qt pair and no fallback ("evdev only").
/// Qt `MouseButton` flags end at `0x0800_0000`, so these never collide with a Qt code.
pub const EVDEV_ONLY_BASE: u32 = 0x1000_0000;

pub fn evdev_only_code(code: u16) -> u32 {
    EVDEV_ONLY_BASE | u32::from(code)
}

/// The kernel name of a mouse button code, or the hex number (Button Test `evdevName`, 6/9).
pub fn evdev_name(code: u16) -> String {
    const NAMES: [&str; 16] = [
        "BTN_LEFT",
        "BTN_RIGHT",
        "BTN_MIDDLE",
        "BTN_SIDE",
        "BTN_EXTRA",
        "BTN_FORWARD",
        "BTN_BACK",
        "BTN_TASK",
        "0x118",
        "0x119",
        "0x11a",
        "0x11b",
        "0x11c",
        "0x11d",
        "0x11e",
        "0x11f",
    ];
    match code.checked_sub(BTN_LEFT).and_then(|i| NAMES.get(usize::from(i))) {
        Some(name) if code <= BTN_MOUSE_LAST => (*name).to_string(),
        _ => format!("0x{code:x}"),
    }
}

/// Plan 3.6/3: on Wayland, `0x110…0x11f` → `Left, Right, Middle, ExtraButton1…13` (Qt flags
/// `0x1, 0x2, 0x4, 0x8 … 0x8000`). X11 and other codes: no fallback.
pub fn wayland_fallback(code: u16) -> Option<u32> {
    match code {
        BTN_LEFT => Some(0x1),
        BTN_RIGHT => Some(0x2),
        BTN_MIDDLE => Some(0x4),
        0x113..=BTN_MOUSE_LAST => Some(0x8u32 << (code - 0x113)),
        _ => None,
    }
}

/// The learned pairing window of one device (9.3, decision 6/19).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PairWindow {
    /// Signed `t_qt − t_ev` in nanoseconds, oldest first.
    samples: VecDeque<i64>,
}

impl PairWindow {
    /// Adds one `d = t_qt − t_ev`; a sample beyond 250 ms is not a pair (false, not counted).
    pub fn add(&mut self, d_ns: i64) -> bool {
        if d_ns.unsigned_abs() > PAIR_SAMPLE_MAX_NS {
            return false;
        }
        self.samples.push_back(d_ns);
        while self.samples.len() > PAIR_SAMPLES {
            self.samples.pop_front();
        }
        true
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn last(&self) -> Option<i64> {
        self.samples.back().copied()
    }

    /// `w`: 50 ms under 8 samples, else `clamp(2·p95(|d|) + 5 ms, 20 ms, 120 ms)`, the p95 by
    /// the nearest rank (`rank = ceil(0.95·n)`).
    pub fn window_ns(&self) -> u64 {
        let n = self.samples.len();
        if n < PAIR_MIN_SAMPLES {
            return PAIR_DEFAULT_NS;
        }
        let mut abs: Vec<u64> = self.samples.iter().map(|d| d.unsigned_abs()).collect();
        abs.sort_unstable();
        let rank = (n * 95).div_ceil(100).max(1);
        let p95 = abs.get(rank - 1).copied().unwrap_or(0);
        p95.saturating_mul(2).saturating_add(5_000_000).clamp(PAIR_MIN_NS, PAIR_MAX_NS)
    }

    /// The stored form: `pairWindowMs` and `pairSamples` in milliseconds (9.3).
    pub fn to_json(&self) -> Value {
        let samples: Vec<Value> = self.samples.iter().map(|d| json!(ns_to_ms(*d))).collect();
        json!({"pairWindowMs": ns_to_ms(i64::try_from(self.window_ns()).unwrap_or(i64::MAX)), "pairSamples": samples})
    }

    /// Reads `pairSamples` back (the window is recomputed); unusable entries are skipped and at
    /// most the last 64 kept.
    pub fn from_json(value: &Value) -> Self {
        let mut w = PairWindow::default();
        for d in value.get("pairSamples").and_then(Value::as_array).into_iter().flatten() {
            if let Some(ms) = d.as_f64().filter(|ms| ms.is_finite() && ms.abs() <= 1e6) {
                // bounded above, so the cast cannot overflow
                #[allow(clippy::cast_possible_truncation)]
                let ns = (ms * 1e6).round() as i64;
                w.add(ns);
            }
        }
        w
    }
}

fn ns_to_ms(ns: i64) -> f64 {
    // µs precision; the value is bounded by the 250 ms sample limit or the 120 ms window
    #[allow(clippy::cast_precision_loss)]
    let ms = (ns / 1_000) as f64 / 1_000.0;
    ms
}

/// One evdev pointer device as the gesture engine sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EvdevDevice {
    /// The user switched it on (V-10): only then is its node read.
    pub enabled: bool,
    /// The node is there now (the last scan).
    pub connected: bool,
    /// A keyboard-like node: only learned codes pass (plan 3.2).
    pub keyboard_like: bool,
    /// Codes learned in Learn.
    pub learned: BTreeSet<u16>,
    /// `evdev code → Qt code` pairs from Learn.
    pub pairs: BTreeMap<u16, u32>,
    pub window: PairWindow,
}

impl EvdevDevice {
    /// The recogniser code of `code` (pair, then the Wayland table, then evdev-only).
    pub fn qt_code(&self, code: u16, wayland: bool) -> u32 {
        self.pairs.get(&code).copied().or_else(|| if wayland { wayland_fallback(code) } else { None }).unwrap_or_else(|| evdev_only_code(code))
    }

    /// Learns `code`, and its pair when a Qt press came with it; bounded.
    pub fn learn(&mut self, code: u16, qt: Option<(u32, i64)>) {
        if self.learned.len() < MAX_CODES || self.learned.contains(&code) {
            self.learned.insert(code);
        }
        if let Some((q, d)) = qt
            && self.window.add(d)
            && (self.pairs.len() < MAX_CODES || self.pairs.contains_key(&code))
        {
            self.pairs.insert(code, q);
        }
    }

    pub fn to_json(&self, id: &str) -> Value {
        let mut v = json!({
            "device": id,
            "enabled": self.enabled,
            "connected": self.connected,
            "keyboardLike": self.keyboard_like,
            "learned": self.learned.iter().collect::<Vec<_>>(),
            "pairs": self.pairs.iter().map(|(c, q)| json!({"evdevCode": c, "qt": q})).collect::<Vec<_>>(),
        });
        if let (Some(obj), Value::Object(w)) = (v.as_object_mut(), self.window.to_json()) {
            obj.extend(w);
        }
        v
    }
}

/// What the duplicate rule decided about one Qt press (Button Test `duplicate`, 6/9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QtPress {
    /// No switched-on, connected device has this Qt code as a pair: the Qt path as before.
    Plain,
    /// A copy of an evdev press within the window: only position and widget count.
    Absorbed { delta_ns: i64 },
    /// Held until the evdev press comes or the window ends.
    Held,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RecentEv {
    q: u32,
    t_ev: u64,
    w: u64,
}

/// A Qt sample held by the duplicate rule, with its payload.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldQt<T> {
    pub q: u32,
    pub t_qt: u64,
    pub deadline: u64,
    pub press: T,
    /// The release, when it came while the press was held.
    pub release: Option<T>,
}

/// The time-correlated duplicate rule (9.4 M1, decision 6/20). `T` is the held sample.
#[derive(Clone, Debug)]
pub struct Dedup<T> {
    recent: VecDeque<RecentEv>,
    held: Vec<HeldQt<T>>,
    /// Qt codes whose press was absorbed, so their release is absorbed too.
    absorbed: BTreeSet<u32>,
}

impl<T> Default for Dedup<T> {
    fn default() -> Self {
        Self { recent: VecDeque::new(), held: Vec::new(), absorbed: BTreeSet::new() }
    }
}

impl<T: Clone> Dedup<T> {
    /// Forget everything (focus lost, reset).
    pub fn clear(&mut self) {
        self.recent.clear();
        self.held.clear();
        self.absorbed.clear();
    }

    /// An evdev press that the recogniser sees as `q`, at `t_ev`, with the device's window `w`.
    /// A held Qt press of `q` within `w` is a copy and is dropped (returns its `t_qt − t_ev`).
    pub fn evdev_press(&mut self, q: u32, t_ev: u64, w: u64) -> Option<i64> {
        if let Some(i) = self.held.iter().position(|h| h.q == q && h.t_qt.abs_diff(t_ev) <= w) {
            let h = self.held.remove(i);
            if h.release.is_none() {
                self.absorbed.insert(q);
            }
            return Some(signed(h.t_qt, t_ev));
        }
        self.recent.push_back(RecentEv { q, t_ev, w });
        while self.recent.len() > MAX_PENDING {
            self.recent.pop_front();
        }
        None
    }

    /// A Qt press of `q` at `t_qt`. `paired_w` is the largest window among the switched-on,
    /// connected devices that pair some code with `q` (`None`: no such device).
    pub fn qt_press(&mut self, q: u32, t_qt: u64, paired_w: Option<u64>, press: T) -> QtPress {
        let Some(w) = paired_w else { return QtPress::Plain };
        if let Some(i) = self.recent.iter().position(|r| r.q == q && r.t_ev.abs_diff(t_qt) <= r.w.max(w)) {
            let r = self.recent.remove(i).unwrap_or(RecentEv { q, t_ev: t_qt, w });
            self.absorbed.insert(q);
            return QtPress::Absorbed { delta_ns: signed(t_qt, r.t_ev) };
        }
        if self.held.len() >= MAX_PENDING {
            return QtPress::Plain;
        }
        self.held.push(HeldQt { q, t_qt, deadline: t_qt.saturating_add(w), press, release: None });
        QtPress::Held
    }

    /// A Qt release of `q`: `true` when it is absorbed or kept with its held press.
    pub fn qt_release(&mut self, q: u32, release: T) -> bool {
        if self.absorbed.remove(&q) {
            return true;
        }
        if let Some(h) = self.held.iter_mut().find(|h| h.q == q && h.release.is_none()) {
            h.release = Some(release);
            return true;
        }
        false
    }

    /// Held Qt presses whose window ended by `now`, oldest first: they go the Qt way with their
    /// own time stamps. Old evdev presses are forgotten.
    pub fn expire(&mut self, now: u64) -> Vec<HeldQt<T>> {
        self.recent.retain(|r| now.saturating_sub(r.t_ev) <= r.w);
        let (due, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held).into_iter().partition(|h| h.deadline <= now);
        self.held = keep;
        due
    }

    pub fn held_count(&self) -> usize {
        self.held.len()
    }
}

fn signed(a: u64, b: u64) -> i64 {
    if a >= b { i64::try_from(a - b).unwrap_or(i64::MAX) } else { -i64::try_from(b - a).unwrap_or(i64::MAX) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    fn window(samples: &[i64]) -> PairWindow {
        let mut w = PairWindow::default();
        for d in samples {
            w.add(*d);
        }
        w
    }

    /// Plan 9.3 tests (1)–(8).
    #[test]
    fn pair_window_follows_plan_9_3() {
        assert_eq!(window(&[MS; 7]).window_ns(), 50_000_000, "(1) 7 samples → 50 ms");
        assert_eq!(window(&[3 * MS, 4 * MS, 5 * MS, 6 * MS, 7 * MS, 8 * MS, 10 * MS, 12 * MS]).window_ns(), 29_000_000, "(2) p95 12 → 29 ms");
        assert_eq!(window(&[MS; 8]).window_ns(), 20_000_000, "(3) p95 1 → 7 → 20 ms");
        assert_eq!(window(&[80 * MS; 8]).window_ns(), 120_000_000, "(4) p95 80 → 165 → 120 ms");
        let mut w = window(&[MS; 7]);
        assert!(!w.add(400 * MS), "(5) a 400 ms outlier is not a sample");
        assert_eq!((w.len(), w.window_ns()), (7, 50_000_000));
        let mut w = window(&[200 * MS; 64]);
        w.add(MS);
        assert_eq!(w.len(), 64, "(6) the 65th sample pushes the oldest out");
        assert_eq!(w.samples.front(), Some(&(200 * MS)));
        assert_eq!(w.last(), Some(MS));
        assert_eq!(window(&[-12 * MS, 3 * MS, -4 * MS, 5 * MS, 6 * MS, -7 * MS, 8 * MS, 10 * MS]).window_ns(), 29_000_000, "(7) signed: |d| counts");
        let w = window(&[-12 * MS, 3 * MS + 250_000, 4 * MS, 5 * MS, 6 * MS, 7 * MS, 8 * MS, 10 * MS, 11 * MS]);
        let stored = w.to_json();
        assert_eq!(stored["pairWindowMs"], json!(29.0));
        assert_eq!(PairWindow::from_json(&stored), w, "(8) save/load round trip");
        assert_eq!(PairWindow::from_json(&json!({"pairSamples": ["x", 1e300, -3.5]})).len(), 1, "hostile stored samples are skipped");
    }

    #[test]
    fn codes_map_through_pairs_then_the_wayland_table() {
        let mut d = EvdevDevice::default();
        d.learn(0x113, Some((0x40, 4 * MS)));
        d.learn(0x118, None);
        assert_eq!(d.qt_code(0x113, false), 0x40, "a learned pair wins");
        assert_eq!(d.qt_code(0x114, true), 0x10, "Wayland: BTN_EXTRA → ExtraButton2");
        assert_eq!(d.qt_code(0x114, false), evdev_only_code(0x114), "X11: no fallback");
        assert_eq!(d.qt_code(0x1e, true), evdev_only_code(0x1e), "a key code: no fallback");
        assert_eq!(wayland_fallback(BTN_MOUSE_LAST), Some(0x8000), "0x11f → ExtraButton13");
        assert_eq!((evdev_name(0x113), evdev_name(0x11e), evdev_name(0x2c0)), ("BTN_SIDE".into(), "0x11e".into(), "0x2c0".into()));
        assert!(d.learned.contains(&0x118) && !d.pairs.contains_key(&0x118), "no Qt press: evdev only");
        assert!(evdev_only_code(0x2ff) > 0x0800_0000);
    }

    /// Plan 9.4 tests: evdev first, Qt first, no evdev, outside the window, two devices; the
    /// delay is at most `w`.
    #[test]
    fn duplicates_are_time_correlated() {
        let w = 50_000_000u64;
        let t = 10_000_000_000u64;
        // evdev first: the Qt copy is absorbed, and so is its release
        let mut d: Dedup<&str> = Dedup::default();
        assert_eq!(d.evdev_press(0x8, t, w), None);
        assert_eq!(d.qt_press(0x8, t + 3_000_000, Some(w), "p"), QtPress::Absorbed { delta_ns: 3 * MS });
        assert!(d.qt_release(0x8, "r"));
        assert!(!d.qt_release(0x8, "r"), "only one release is absorbed");
        // Qt first: held, then the evdev press absorbs it
        assert_eq!(d.qt_press(0x8, t, Some(w), "p"), QtPress::Held);
        assert_eq!(d.evdev_press(0x8, t + 4_000_000, w), Some(-4 * MS));
        assert!(d.qt_release(0x8, "r"), "its release is absorbed");
        assert!(d.expire(t + w + 1).is_empty());
        // no evdev press: the Qt press waits at most w, then goes the Qt way with its own time
        assert_eq!(d.qt_press(0x8, t, Some(w), "p"), QtPress::Held);
        assert!(d.qt_release(0x8, "r"));
        assert!(d.expire(t + w - 1).is_empty(), "not before w");
        let due = d.expire(t + w);
        assert_eq!(due.len(), 1);
        assert_eq!((due[0].t_qt, due[0].press, due[0].release), (t, "p", Some("r")));
        // outside the window: not a copy
        assert_eq!(d.evdev_press(0x8, t, w), None);
        assert_eq!(d.qt_press(0x8, t + w + 1, Some(w), "p"), QtPress::Held);
        assert_eq!(d.expire(t + 2 * w + 1).len(), 1);
        // another mouse's same Qt code with no evdev press nearby: Qt path after w
        assert_eq!(d.qt_press(0x10, t, Some(w), "p"), QtPress::Held);
        assert_eq!(d.evdev_press(0x8, t + 1, w), None, "a different pair does not absorb it");
        assert_eq!(d.expire(t + w).len(), 1);
        // no paired device: the plain Qt path
        assert_eq!(d.qt_press(0x8, t, None, "p"), QtPress::Plain);
        assert_eq!(d.held_count(), 0);
    }

    #[test]
    fn dedup_is_bounded() {
        let mut d: Dedup<u8> = Dedup::default();
        for i in 0..100u64 {
            let _ = d.evdev_press(0x8, i, 50);
            let _ = d.qt_press(0x10, i, Some(1_000), 0);
        }
        assert!(d.recent.len() <= MAX_PENDING && d.held_count() <= MAX_PENDING);
        let mut dev = EvdevDevice::default();
        for c in 0..200u16 {
            dev.learn(c, Some((1, 0)));
        }
        assert_eq!((dev.learned.len(), dev.pairs.len()), (MAX_CODES, MAX_CODES));
    }
}
