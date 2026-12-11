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
//! - MG7 E5 (plan chapter 4; D11, 6/14, 6/15, 6/23; parent plan 8.4, V-30, V-33, V-34):
//!   [`Hand`] resolves whether the system swaps `BTN_LEFT`/`BTN_RIGHT` for a device, in the
//!   order (a) the user's setting, (b) the Learn calibration ([`calibrate`]), (c) the desktop's
//!   setting ([`DesktopInfo`]); a change applies only with no button of the device held (V-34).
//!   [`evdev_role`] / [`qt_role`] give the logical role on each path: the Qt path is already
//!   logical, the evdev path maps through the resolved swap, side buttons are never swapped.
//!   [`MiddleEmulation`] keeps the three V-14 levels (sysfs, desktop, [`LrProbe`] in Learn).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{Value, json};

use cfa4_surface_model::ControlId;

use crate::control_surfaces::{ControlSurfacePrefs, DeviceSetting};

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

/// MG7 E5: the outer limit of the V-14 probe's time range and of a calibration pair (the pair
/// limit of 9.3).
pub const CALIBRATE_MAX_NS: u64 = PAIR_SAMPLE_MAX_NS;
/// MG7 E5: libinput's middle emulation delays a single left or right press by up to this
/// (`evdev-middle-button.c` `MIDDLEBUTTON_TIMEOUT`, 50 ms).
pub const EMULATION_DELAY_NS: u64 = 50_000_000;

/// MG7 E5: how far apart an evdev `BTN_LEFT/RIGHT` press and its Qt press may be in the
/// calibrating Learn: the device's pairing window plus the emulation delay, at most
/// [`CALIBRATE_MAX_NS`].
pub fn calibrate_tolerance(window_ns: u64) -> u64 {
    window_ns.saturating_add(EMULATION_DELAY_NS).min(CALIBRATE_MAX_NS)
}
/// MG7 E5: the V-14 probe's "together": both evdev presses within this time, below libinput's
/// 50 ms middle-emulation timeout (design value, P8 checks it).
pub const PROBE_TOGETHER_NS: u64 = 40_000_000;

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
    /// MG7 E5: the left/right swap of this device (8.4 (a)–(c), V-34).
    pub hand: Hand,
    /// MG7 E5: the V-14 middle-button emulation levels.
    pub middle: MiddleEmulation,
    /// MG7 E5: codes physically held now (every code, also `BTN_LEFT/RIGHT/MIDDLE`), for V-34.
    pub held: BTreeSet<u16>,
    /// MG7 E6 (3.8, decision 6/10): this device's own gesture profile (gesture `bindings`,
    /// `gestures`, `mirror_ergonomic`); `None` = the `pointer:seat` profile. Kept in the gesture
    /// sidecar, not in the parent preferences or `active-*.json` files (D13).
    pub profile: Option<DeviceSetting>,
}

impl EvdevDevice {
    /// MG7 E5: a button change of the node; a pending swap applies once nothing is held (V-34).
    pub fn note_held(&mut self, code: u16, down: bool) {
        if down {
            if self.held.len() < MAX_CODES || self.held.contains(&code) {
                self.held.insert(code);
            }
        } else {
            self.held.remove(&code);
        }
        self.hand.settle(self.held.is_empty());
    }

    /// MG7 E5: the logical role of `code` on this device's evdev path, with the applied swap.
    pub fn role(&self, code: u16) -> Role {
        evdev_role(code, self.hand.applied)
    }

    /// MG7 E5: the desktop's values from the last scan (6/14 levels 1–2, 8.4 (c)).
    pub fn set_desktop(&mut self, info: &DesktopInfo) {
        self.hand.desktop = info.left_handed;
        self.hand.desktop_origin.clone_from(&info.hand_origin);
        self.middle.forced = info.middle_forced;
        self.middle.desktop = info.middle_emulation;
        self.middle.desktop_origin.clone_from(&info.middle_origin);
        self.hand.settle(self.held.is_empty());
    }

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
            "hand": self.hand.to_json(),
            "middleEmulation": self.middle.to_json(),
            // MG7 E6 (3.8): the own profile (empty list = the `pointer:seat` profile is used)
            "ownProfile": self.profile.is_some(),
            "profileBindings": self.profile.iter().flat_map(|p| p.bindings.iter()).map(|b| match &b.control {
                ControlId::Gesture { id } => json!({"id": id, "context": b.context, "command": b.command}),
                _ => Value::Null,
            }).collect::<Vec<_>>(),
            "driver": DRIVER,
        });
        if let (Some(obj), Value::Object(w)) = (v.as_object_mut(), self.window.to_json()) {
            obj.extend(w);
        }
        v
    }
}

/// MG7 E6 (3.8): the `driver` value of an evdev device's stored entry.
pub const DRIVER: &str = "evdev-pointer";

/// MG7 E6: a stored device profile, bounded and checked as the preferences are (`clamp`): only
/// gesture bindings with an allowed command stay; an empty profile is `None`.
pub fn clean_profile(id: &str, mut p: DeviceSetting) -> Option<DeviceSetting> {
    p.device = id.to_string();
    p.enabled = true;
    p.profile.clear();
    p.unsupported.clear();
    p.bindings.retain(|b| matches!(b.control, ControlId::Gesture { .. }) && crate::control_surfaces::gesture_command_allowed(&b.command));
    p.bindings.truncate(MAX_PROFILE_BINDINGS);
    let mut one = ControlSurfacePrefs { devices: vec![p], ..ControlSurfacePrefs::default() };
    one.clamp();
    let p = one.devices.pop()?;
    (!p.bindings.is_empty() || !p.gestures.is_empty() || p.mirror_ergonomic).then_some(p)
}

/// MG7 E6: at most this many gesture bindings in one device profile.
pub const MAX_PROFILE_BINDINGS: usize = 512;

/// MG7 E6 (3.8, t149u): the longest stored device id; `DeviceId` strings are far shorter.
pub const MAX_ID_LEN: usize = 256;

/// MG7 E6: a usable stored evdev device id (`evdev:` prefix, bounded, no control characters).
pub fn valid_id(id: &str) -> bool {
    id.starts_with("evdev:") && id.len() > "evdev:".len() && id.len() <= MAX_ID_LEN && !id.chars().any(char::is_control)
}

impl EvdevDevice {
    /// MG7 E6 (3.8, 9.3, t149u): the `evdevDevices` sidecar entry. Only what the user chose or
    /// learned is stored; `connected`, `keyboardLike` and the desktop's values come from the scan.
    pub fn to_stored(&self, id: &str) -> Value {
        let mut v = json!({
            "device": id,
            "enabled": self.enabled,
            "learned": self.learned.iter().collect::<Vec<_>>(),
            "pairs": self.pairs.iter().map(|(c, q)| json!({"evdevCode": c, "qt": q})).collect::<Vec<_>>(),
            "manualSwap": self.hand.manual,
            "calibratedSwap": self.hand.calibrated,
            "middleProbe": self.middle.probe,
            "driver": DRIVER,
            "profile": self.profile.as_ref().and_then(|p| serde_json::to_value(p).ok()).unwrap_or(Value::Null),
        });
        if let (Some(obj), Value::Object(w)) = (v.as_object_mut(), self.window.to_json()) {
            obj.extend(w);
        }
        v
    }

    /// Reads one stored entry back; an unusable id gives `None`, unusable codes are skipped and
    /// every list stays bounded (64 codes, 64 samples).
    pub fn from_stored(value: &Value) -> Option<(String, EvdevDevice)> {
        let id = value.get("device").and_then(Value::as_str).filter(|id| valid_id(id))?.to_string();
        let code = |v: &Value| v.as_u64().and_then(|n| u16::try_from(n).ok()).filter(|c| *c <= cfa4_surface_model::gesture::KEY_MAX);
        let mut d = EvdevDevice { enabled: value.get("enabled").and_then(Value::as_bool).unwrap_or(false), ..EvdevDevice::default() };
        for c in value.get("learned").and_then(Value::as_array).into_iter().flatten().filter_map(code) {
            if d.learned.len() < MAX_CODES {
                d.learned.insert(c);
            }
        }
        for row in value.get("pairs").and_then(Value::as_array).into_iter().flatten() {
            let Some(c) = row.get("evdevCode").and_then(code) else { continue };
            let Some(q) = row.get("qt").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).filter(|q| *q != 0) else { continue };
            if d.pairs.len() < MAX_CODES || d.pairs.contains_key(&c) {
                d.pairs.insert(c, q);
            }
        }
        d.window = PairWindow::from_json(value);
        d.hand.manual = value.get("manualSwap").and_then(Value::as_bool);
        d.hand.calibrated = value.get("calibratedSwap").and_then(Value::as_bool);
        d.hand.settle(true);
        d.middle.probe = value.get("middleProbe").and_then(Value::as_bool);
        d.profile = value
            .get("profile")
            .filter(|p| p.is_object())
            .and_then(|p| serde_json::from_value::<DeviceSetting>(p.clone()).ok())
            .and_then(|p| clean_profile(&id, p));
        Some((id, d))
    }

    /// Takes over what the scan knows (node, keyboard-likeness, desktop, held codes) from the
    /// entry this stored one replaces.
    pub fn keep_runtime(&mut self, old: &EvdevDevice) {
        self.connected = old.connected;
        self.keyboard_like = old.keyboard_like;
        self.held.clone_from(&old.held);
        self.hand.desktop = old.hand.desktop;
        self.hand.desktop_origin.clone_from(&old.hand.desktop_origin);
        self.middle.forced = old.middle.forced;
        self.middle.desktop = old.middle.desktop;
        self.middle.desktop_origin.clone_from(&old.middle.desktop_origin);
        self.hand.settle(self.held.is_empty());
    }
}

/// MG7 E5: a button's logical role (parent plan 8.4/2, GDR-21).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Primary,
    Secondary,
    Middle,
    /// Any other button: its learned role (side buttons are never swapped, V-33).
    Learned,
    /// `BTN_LEFT`/`BTN_RIGHT` while the swap is not known (8.4/4: the GUI asks).
    Unknown,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Primary => "primary",
            Role::Secondary => "secondary",
            Role::Middle => "middle",
            Role::Learned => "learned",
            Role::Unknown => "unknown",
        }
    }
}

/// MG7 E5 (8.4/4, V-30): the role of an evdev code. `swap` is whether the system swaps left and
/// right (libinput left-handed); the kernel code is the physical button, so it maps through it.
/// libinput swaps only left and right (`evdev.h` 661–670): middle and side buttons never move.
pub fn evdev_role(code: u16, swap: Option<bool>) -> Role {
    match (code, swap) {
        (BTN_LEFT, Some(false)) | (BTN_RIGHT, Some(true)) => Role::Primary,
        (BTN_LEFT, Some(true)) | (BTN_RIGHT, Some(false)) => Role::Secondary,
        (BTN_LEFT | BTN_RIGHT, None) => Role::Unknown,
        (BTN_MIDDLE, _) => Role::Middle,
        _ => Role::Learned,
    }
}

/// MG7 E5 (8.4/3): the Qt path already has the compositor's swap: `Left` is primary, `Right`
/// secondary, with no second swap.
pub fn qt_role(q: u32) -> Role {
    match q {
        0x1 => Role::Primary,
        0x2 => Role::Secondary,
        0x4 => Role::Middle,
        _ => Role::Learned,
    }
}

/// MG7 E5 (8.4/4 (b)): one calibrating press seen on both paths gives the swap: `BTN_LEFT` with
/// Qt `Left` is no swap, with Qt `Right` a swap; the same for `BTN_RIGHT`. Anything else: `None`.
pub fn calibrate(code: u16, q: u32) -> Option<bool> {
    match (code, q) {
        (BTN_LEFT, 0x1) | (BTN_RIGHT, 0x2) => Some(false),
        (BTN_LEFT, 0x2) | (BTN_RIGHT, 0x1) => Some(true),
        _ => None,
    }
}

/// MG7 E5: where the device's swap came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HandSource {
    #[default]
    Unknown,
    /// (a) the user's setting for the device.
    Manual,
    /// (b) the calibrating Learn.
    Calibration,
    /// (c) the desktop's setting (KDE `kcminputrc`, GNOME `gsettings`).
    Desktop,
}

impl HandSource {
    pub fn as_str(self) -> &'static str {
        match self {
            HandSource::Unknown => "unknown",
            HandSource::Manual => "manual",
            HandSource::Calibration => "calibration",
            HandSource::Desktop => "desktop",
        }
    }
}

/// MG7 E5: the left/right swap of one device (8.4/4 (a)–(c)); `true` = the system swaps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hand {
    pub manual: Option<bool>,
    pub calibrated: Option<bool>,
    pub desktop: Option<bool>,
    /// `kde-device`, `kde-defaults`, `libinput-default`, `gnome` or `unknown`.
    pub desktop_origin: String,
    /// The swap in use (changes only with nothing held, V-34).
    pub applied: Option<bool>,
    pub applied_source: HandSource,
}

impl Hand {
    /// (a), then (b), then (c).
    pub fn resolved(&self) -> (Option<bool>, HandSource) {
        if let Some(v) = self.manual {
            (Some(v), HandSource::Manual)
        } else if let Some(v) = self.calibrated {
            (Some(v), HandSource::Calibration)
        } else if let Some(v) = self.desktop {
            (Some(v), HandSource::Desktop)
        } else {
            (None, HandSource::Unknown)
        }
    }

    /// Applies the resolved swap when `idle` (no button held, V-34); the same value with another
    /// source applies at once. `true` while a change waits.
    pub fn settle(&mut self, idle: bool) -> bool {
        let (value, source) = self.resolved();
        if value == self.applied || idle {
            self.applied = value;
            self.applied_source = source;
            return false;
        }
        true
    }

    pub fn pending(&self) -> bool {
        self.resolved().0 != self.applied
    }

    /// Two levels that both know the swap disagree (Button Test, V-30: "the two paths would give
    /// different roles").
    pub fn conflict(&self) -> bool {
        let known: Vec<bool> = [self.manual, self.calibrated, self.desktop].into_iter().flatten().collect();
        known.windows(2).any(|w| w.first() != w.get(1))
    }

    /// `hand: "follow"` (8.4/6): the hand the system's swap implies.
    pub fn follow(&self) -> Option<&'static str> {
        self.applied.map(|swap| if swap { "left" } else { "right" })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "swap": self.applied,
            "source": self.applied_source.as_str(),
            "manual": self.manual,
            "calibrated": self.calibrated,
            "desktop": self.desktop,
            "desktopOrigin": if self.desktop_origin.is_empty() { "unknown" } else { self.desktop_origin.as_str() },
            "pending": self.pending(),
            "conflict": self.conflict(),
            "follow": self.follow(),
        })
    }
}

/// MG7 E5 (6/14): the three V-14 levels of one device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MiddleEmulation {
    /// (1) sysfs: left and right but no `BTN_MIDDLE` → on, not switchable.
    pub forced: bool,
    /// (2) the desktop's `MiddleButtonEmulation`.
    pub desktop: Option<bool>,
    pub desktop_origin: String,
    /// (3) the Learn probe: both buttons together, one Qt `Middle`.
    pub probe: Option<bool>,
}

impl MiddleEmulation {
    /// On when any level says on (a warning is not a refusal, so the safe side is to warn); off
    /// when a level says off and none says on; else unknown.
    pub fn active(&self) -> Option<bool> {
        if self.forced || self.desktop == Some(true) || self.probe == Some(true) {
            Some(true)
        } else if self.desktop == Some(false) || self.probe == Some(false) {
            Some(false)
        } else {
            None
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "active": self.active(),
            "forced": self.forced,
            "desktop": self.desktop,
            "desktopOrigin": if self.desktop_origin.is_empty() { "unknown" } else { self.desktop_origin.as_str() },
            "probe": self.probe,
        })
    }
}

/// MG7 E5: the desktop's values for one device from the L5 reader (`cfa4-surface`
/// `pointer_desktop`), as plain data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopInfo {
    pub device: String,
    pub left_handed: Option<bool>,
    pub hand_origin: String,
    pub middle_emulation: Option<bool>,
    pub middle_origin: String,
    pub middle_forced: bool,
}

/// MG7 E5 (6/14 level 3): the "press left and right together" probe of one device in Learn.
/// With libinput's middle emulation the evdev path sees both buttons and the Qt path one
/// `Middle`; without it the Qt path sees `Left` and `Right`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LrProbe {
    down: BTreeSet<u16>,
    first: Option<u64>,
    both: Option<u64>,
    ev_middle: Option<u64>,
}

impl LrProbe {
    /// An evdev change of `BTN_LEFT/RIGHT/MIDDLE`. A press with neither left nor right held
    /// starts a new try, unless the last one is still waiting for its Qt presses.
    pub fn evdev(&mut self, code: u16, down: bool, t: u64) {
        match (code, down) {
            (BTN_LEFT | BTN_RIGHT, true) => {
                let fresh = !self.down.contains(&BTN_LEFT) && !self.down.contains(&BTN_RIGHT);
                if fresh && self.both.is_none_or(|b| t.saturating_sub(b) > CALIBRATE_MAX_NS) {
                    *self = LrProbe::default();
                }
                self.down.insert(code);
                self.first.get_or_insert(t);
                if self.both.is_none() && self.down.contains(&BTN_LEFT) && self.down.contains(&BTN_RIGHT) {
                    self.both = Some(t);
                }
            }
            (BTN_MIDDLE, true) => self.ev_middle = Some(t),
            (_, false) => {
                self.down.remove(&code);
            }
            _ => {}
        }
    }

    /// Both buttons were held together in this try.
    pub fn both(&self) -> bool {
        self.both.is_some()
    }

    /// The verdict from the Qt presses seen in Learn (`(code, t)`): `Some(true)` for one Qt
    /// `Middle` and no evdev `BTN_MIDDLE`, `Some(false)` for Qt `Left` and `Right` when the two
    /// evdev presses came within [`PROBE_TOGETHER_NS`]; else not yet.
    pub fn verdict(&self, qt: &[(u32, u64)]) -> Option<bool> {
        let (first, both) = (self.first?, self.both?);
        let lo = first.saturating_sub(CALIBRATE_MAX_NS);
        let hi = both.saturating_add(CALIBRATE_MAX_NS);
        let seen = |code: u32| qt.iter().any(|(q, t)| *q == code && (lo..=hi).contains(t));
        if seen(0x4) && self.ev_middle.is_none_or(|m| !(lo..=hi).contains(&m)) {
            return Some(true);
        }
        (seen(0x1) && seen(0x2) && !seen(0x4) && both.saturating_sub(first) <= PROBE_TOGETHER_NS).then_some(false)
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
        self.evdev_press_taking(q, t_ev, w).map(|(delta, _)| delta)
    }

    /// [`Self::evdev_press`] that also hands back the dropped Qt copy's payload (MG8: the object
    /// under the pointer that only the Qt sample knows).
    pub fn evdev_press_taking(&mut self, q: u32, t_ev: u64, w: u64) -> Option<(i64, T)> {
        if let Some(i) = self.held.iter().position(|h| h.q == q && h.t_qt.abs_diff(t_ev) <= w) {
            let h = self.held.remove(i);
            if h.release.is_none() {
                self.absorbed.insert(q);
            }
            return Some((signed(h.t_qt, t_ev), h.press));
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

    /// AC-18 (1), V-30, V-36: system swap off/on × path Qt/evdev. The physical left and right
    /// buttons get the same logical role on both paths in all four cases; no double or missing
    /// swap. The evdev swap comes from the calibration of the same press.
    #[test]
    fn ac18_1_both_paths_give_the_same_role_in_all_four_cases() {
        let mut checked = 0;
        for system_swaps in [false, true] {
            // what each path reports for a physical button
            let qt_of = |physical: u16| match (physical, system_swaps) {
                (BTN_LEFT, false) | (BTN_RIGHT, true) => 0x1,
                _ => 0x2,
            };
            let mut dev = EvdevDevice::default();
            dev.hand.calibrated = calibrate(BTN_LEFT, qt_of(BTN_LEFT));
            dev.hand.settle(true);
            assert_eq!(dev.hand.applied, Some(system_swaps));
            for physical in [BTN_LEFT, BTN_RIGHT] {
                let qt = qt_role(qt_of(physical));
                let evdev = dev.role(physical);
                assert_eq!(qt, evdev, "swap {system_swaps}, button {physical:#x}");
                assert_ne!(evdev, Role::Unknown);
                checked += 1;
            }
            let expected_left = if system_swaps { Role::Secondary } else { Role::Primary };
            assert_eq!(dev.role(BTN_LEFT), expected_left, "a left-handed system: BTN_LEFT is secondary");
        }
        assert_eq!(checked, 4);
        assert_eq!(calibrate(BTN_RIGHT, 0x1), Some(true));
        assert_eq!(calibrate(BTN_MIDDLE, 0x4), None, "the middle button tells nothing");
        assert_eq!(calibrate(BTN_LEFT, 0x8), None);
    }

    /// V-33: side and extra buttons are never swapped; middle stays middle.
    #[test]
    fn side_buttons_and_middle_are_never_swapped() {
        for swap in [None, Some(false), Some(true)] {
            assert_eq!(evdev_role(BTN_MIDDLE, swap), Role::Middle);
            for side in [0x113u16, 0x114, 0x115, 0x116, 0x118, 0x2c0] {
                assert_eq!(evdev_role(side, swap), Role::Learned);
            }
        }
        assert_eq!(evdev_role(BTN_LEFT, None), Role::Unknown, "8.4/4: unknown until a level says");
        assert_eq!(qt_role(0x8), Role::Learned);
    }

    /// 8.4/4: (a) the user's setting, then (b) the calibration, then (c) the desktop; a conflict
    /// is shown, never resolved silently.
    #[test]
    fn hand_levels_resolve_in_order() {
        let mut h = Hand { desktop: Some(true), desktop_origin: "kde-device".into(), ..Hand::default() };
        assert_eq!(h.resolved(), (Some(true), HandSource::Desktop));
        h.calibrated = Some(false);
        assert_eq!(h.resolved(), (Some(false), HandSource::Calibration));
        assert!(h.conflict());
        h.manual = Some(true);
        assert_eq!(h.resolved(), (Some(true), HandSource::Manual));
        assert_eq!(Hand::default().resolved(), (None, HandSource::Unknown));
        h.settle(true);
        assert_eq!(h.follow(), Some("left"));
        assert_eq!(h.to_json()["source"], json!("manual"));
    }

    /// V-34: a swap change waits until no button of the device is held.
    #[test]
    fn v34_a_swap_change_waits_for_all_buttons_released() {
        let mut dev = EvdevDevice::default();
        dev.hand.desktop = Some(false);
        dev.hand.settle(true);
        dev.note_held(0x113, true);
        dev.note_held(BTN_LEFT, true);
        dev.set_desktop(&DesktopInfo { left_handed: Some(true), hand_origin: "kde-device".into(), ..DesktopInfo::default() });
        assert_eq!((dev.hand.applied, dev.hand.pending()), (Some(false), true), "held: the old mapping stays");
        assert_eq!(dev.role(BTN_LEFT), Role::Primary);
        dev.note_held(BTN_LEFT, false);
        assert!(dev.hand.pending(), "one button still held");
        dev.note_held(0x113, false);
        assert_eq!((dev.hand.applied, dev.hand.pending()), (Some(true), false));
        assert_eq!(dev.role(BTN_LEFT), Role::Secondary);
        let json = dev.to_json("d");
        assert_eq!((json["hand"]["swap"].clone(), json["hand"]["desktopOrigin"].clone()), (json!(true), json!("kde-device")));
    }

    const T0: u64 = 5_000_000_000;

    /// 6/14 level 3: with emulation the Qt path gets one Middle; without it Left and Right.
    #[test]
    fn the_lr_probe_tells_emulation_from_two_buttons() {
        let mut p = LrProbe::default();
        p.evdev(BTN_LEFT, true, T0);
        p.evdev(BTN_RIGHT, true, T0 + 15 * 1_000_000);
        assert!(p.both());
        assert_eq!(p.verdict(&[]), None, "no Qt press yet");
        assert_eq!(p.verdict(&[(0x4, T0 + 16 * 1_000_000)]), Some(true), "one Middle: emulation active");
        assert_eq!(p.verdict(&[(0x1, T0 + 1_000_000), (0x2, T0 + 16 * 1_000_000)]), Some(false), "Left and Right: inactive");
        // a real middle button pressed in the same try is not emulation
        let mut m = p.clone();
        m.evdev(BTN_MIDDLE, true, T0 + 16 * 1_000_000);
        assert_eq!(m.verdict(&[(0x4, T0 + 17 * 1_000_000)]), None);
        // presses too far apart: libinput would not emulate anyway, so Left+Right says nothing
        let mut slow = LrProbe::default();
        slow.evdev(BTN_LEFT, true, T0);
        slow.evdev(BTN_RIGHT, true, T0 + 80 * 1_000_000);
        assert_eq!(slow.verdict(&[(0x1, T0), (0x2, T0 + 80 * 1_000_000)]), None);
        // a single press is no try
        let mut single = LrProbe::default();
        single.evdev(BTN_LEFT, true, T0);
        single.evdev(BTN_LEFT, false, T0 + 1);
        assert!(!single.both());
        assert_eq!(single.verdict(&[(0x4, T0)]), None);
        // a later fresh press starts a new try
        p.evdev(BTN_LEFT, false, T0 + 100 * 1_000_000);
        p.evdev(BTN_RIGHT, false, T0 + 100 * 1_000_000);
        p.evdev(BTN_LEFT, true, T0 + 2_000_000_000);
        assert!(!p.both());
    }

    /// 6/14: any level saying "on" warns; the sysfs level cannot be switched off.
    #[test]
    fn middle_emulation_levels() {
        assert_eq!(MiddleEmulation::default().active(), None);
        assert_eq!(MiddleEmulation { forced: true, desktop: Some(false), ..MiddleEmulation::default() }.active(), Some(true));
        assert_eq!(MiddleEmulation { desktop: Some(false), probe: Some(true), ..MiddleEmulation::default() }.active(), Some(true));
        assert_eq!(MiddleEmulation { desktop: Some(false), ..MiddleEmulation::default() }.active(), Some(false));
        assert_eq!(MiddleEmulation { probe: Some(false), ..MiddleEmulation::default() }.to_json()["active"], json!(false));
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
        for c in 0..200u16 {
            dev.note_held(c, true);
        }
        assert_eq!(dev.held.len(), MAX_CODES);
    }
}
