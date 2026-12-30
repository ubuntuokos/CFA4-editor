//! Qt6 gesture editor (CFA4-CONTROL-SURFACE-GESTURE-001, MG3).
//!
//! The recogniser stays in [`crate::gesture_runtime`]. These commands feed it samples, keep the
//! pointer profile the MG2 path already stores, and put a finished gesture on `surface.inject`.
//! A binding there is one `surfaceAction`. Nothing here opens `/dev/input`, and nothing here
//! changes MIDI or HID lookup or [`crate::control_surfaces::Triggers`].
//!
//! HUD, thresholds, handedness, input access and combinations are not fields of the version-2
//! profile (`additionalProperties: false`). They live in `gesture-ui.json` beside the profiles.
//! A stored combination or hold dispatches one `surfaceAction` from here. MIDI and HID lookup
//! and [`crate::control_surfaces::Triggers`] stay on the press edge.
//!
//! Timeline and Media Browser are contexts (plan §8.1), not a second profile schema. The
//! Timeline context has a built-in spatial map. A narrower context that the user configured
//! does not fall back to a wider one.
//!
//! MG5 (plan §10–§13) adds the advanced triggers to the same sidecar combinations: a wheel
//! step, a rocker (two buttons in order), a multi-button gesture and an area selection. They
//! never touch [`Binding`] triggers, so MIDI and HID lookup stay as they were (MG0 decision 3).

use std::collections::HashMap;
use std::path::PathBuf;

use cfa4_surface_model::gesture::{self, Direction, MAX_TEMPLATE_POINTS, Recognize, Thresholds};
use cfa4_surface_model::{ControlId, SurfaceInput};
use serde_json::{Value, json};
use web_time::Instant;

use crate::commands::{CommandSpec, always};
use crate::control_surfaces::{Binding, ControlSurfacePrefs, DeviceSetting, StoredGesture, gesture_command_allowed, gesture_context_key, gesture_id_ok};
use crate::gesture_evdev::{self, Dedup, DesktopInfo, EvdevDevice, LrProbe, QtPress};
use crate::gesture_runtime::{ButtonView, GestureRuntime, LogicalRole, Motion};
use crate::{EngineError, Result, Session};

const SIDECAR: &str = "gesture-ui.json";
/// MG6 D3 (István, 2026-12-01): the HUD trail keeps the latest points, this many.
const HUD_TRAIL: usize = 64;
/// MG6 D1: at most this many stored learned buttons are read back.
const MAX_LEARNED_ROWS: usize = 128;
const MAX_COMBOS: usize = 64;
const MAX_NAME: usize = 64;
const MAX_BUTTON_NAMES: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Off,
    ButtonLearn,
    GestureLearn,
    ButtonTest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Hud {
    show: bool,
    trail: bool,
    direction: bool,
    preview: bool,
    hint: bool,
    execution: bool,
    error: bool,
    cancel: bool,
    reduced: bool,
    contrast: bool,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            show: true,
            trail: true,
            direction: true,
            preview: true,
            hint: true,
            execution: true,
            error: true,
            cancel: true,
            reduced: false,
            contrast: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trigger {
    Chord,
    Hold,
    /// MG5 (plan §10): one wheel step, with the roles (possibly none) and modifiers held.
    Wheel,
    /// MG5 (plan §11): the second role pressed while the first is down, in this order.
    Rocker,
    /// MG5: a recognised stroke drawn with two or more roles down.
    Gesture,
    /// MG5 (plan §13): a drag that selects an area. Qt applies it to the panel's own selection.
    Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WheelDir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AreaOp {
    Select,
    Add,
    Deselect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Combo {
    /// Sorted, except for a rocker, where it is `[first, second]` in press order.
    roles: Vec<u32>,
    modifiers: u8,
    /// Empty for an area selection, which runs no command.
    command: String,
    context: String,
    trigger: Trigger,
    wheel: Option<WheelDir>,
    /// Wheel and rocker: an optional gesture (before the wheel, or drawn before the second
    /// rocker button). Multi-button gesture: the required gesture id.
    gesture: String,
    /// Rocker: the longest gap between the two presses. Wheel with a gesture: how long after
    /// the gesture the wheel still counts. 0 is the default.
    timeout_ms: u64,
    /// Rocker activation: on the second button's release instead of its press.
    on_release: bool,
    area: Option<AreaOp>,
    params: Value,
}

/// One wheel step is a notch: 120 in Qt `angleDelta` units (1/8 degree).
const WHEEL_STEP: i32 = 120;
/// A single sample fires at most this many steps, however large its delta is.
const MAX_WHEEL_STEPS: u32 = 8;
const MAX_WHEEL_DELTA: i64 = 100_000;
const DEFAULT_ROCKER_MS: u64 = 400;
const DEFAULT_SEQUENCE_MS: u64 = 1_500;
const MAX_TIMEOUT_MS: u64 = 10_000;
const MAX_PARAMS_BYTES: usize = 4_096;

#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingPress {
    code: u32,
    x: i32,
    y: i32,
    t_ns: u64,
    target: Value,
}

/// Qt codes of the GUI's own buttons and their roles (left, right, middle).
const GUI_BUTTONS: [(u32, u32); 3] = [(1, 0), (2, 1), (4, 2)];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Suppressed {
    id: String,
    context: String,
}

#[derive(Debug)]
struct UiState {
    runtime: GestureRuntime,
    mode: Mode,
    armed: bool,
    hand: String,
    context: String,
    hud: Hud,
    evdev_requested: bool,
    evdev_device: String,
    names: HashMap<u32, String>,
    combos: Vec<Combo>,
    suppressed: Vec<Suppressed>,
    active_context: String,
    blocked: bool,
    latched: bool,
    fired_chords: Vec<String>,
    hold_sent: Vec<u32>,
    learn_points: Vec<(i32, i32)>,
    learn_down: bool,
    trail: Vec<(i32, i32)>,
    /// MG5: roles pressed in this button sequence, in order, with their press time.
    press_log: Vec<(u32, u64)>,
    /// MG5: every role that was down during the open stroke.
    stroke_roles: Vec<u32>,
    rocker_pending: Option<(Combo, u32)>,
    /// MG5: a chord that waits for a release without travel, because the same roles also
    /// have a multi-button gesture.
    pending_chord: Option<Combo>,
    last_gesture: Option<(String, u64)>,
    wheel_acc: (i32, i32),
    /// MG5 (plan §12): the object under the pointer when the sequence started. MG8: a keyframe
    /// target carries `at`, its timeline time as the engine found it in the project.
    target: Value,
    /// MG8: the sequence began on an evdev press without a target; its Qt copy may give one.
    target_open: bool,
    /// MG8 [DÖNTÉS 9, t155u]: the HUD error of the open sequence (empty: none).
    hud_error: String,
    /// MG5 §2.10 exception (István, 2026-12-01): a window primary press that only waits. The
    /// runtime does not see it until a press that completes a combination claims it.
    pending_primary: Option<PendingPress>,
    /// Roles of primary, secondary or middle presses the window path took for a combination.
    gui_owned: Vec<u32>,
    clock: u64,
    status: String,
    loaded: bool,
    /// MG7 E4 (plan 3.6, decision 6/6): the CFA4 window is active. False until `activate`
    /// (fail-closed); `focus` makes it false. Only then can an evdev button reach the recogniser.
    window_active: bool,
    /// MG7: evdev pointer devices by `DeviceId` (switch, learned codes, pairs, window).
    evdev: std::collections::BTreeMap<String, EvdevDevice>,
    /// MG7 (9.4 M1): the time-correlated duplicate rule.
    dedup: Dedup<HeldSample>,
    /// MG7: the Qt Wayland fallback table applies (plan 3.6/3; the session is Wayland).
    wayland: bool,
    /// MG7: evdev presses that reached the recogniser, as `(device, code) → Qt code`.
    evdev_down: std::collections::BTreeMap<(String, u16), u32>,
    /// MG7 Learn: an evdev press waiting for its Qt copy, and the last Qt press.
    learn_ev: Option<(String, u16, u64)>,
    learn_qt: Option<(u32, u64)>,
    /// MG7: the last pointer position, widget and modifiers from Qt (D6: the position is Qt's).
    last_pos: (i32, i32),
    last_widget: String,
    last_modifiers: u8,
    /// MG7: the Button Test fields of the last evdev-related button (6/9).
    evdev_mark: Option<Value>,
    /// MG7: evdev presses dropped because the window was not active (V-10).
    evdev_dropped: u64,
    /// MG7 E5 (8.4/4 (b), 6/14 level 3): the calibrating Learn's Qt `Left/Right/Middle`
    /// presses (bounded; `true` once a calibration used it), the evdev `BTN_LEFT/RIGHT` press
    /// waiting for its Qt press, and the left+right probe of one device.
    calib_qt: std::collections::VecDeque<(u32, u64, bool)>,
    calib_ev: Option<(String, u16, u64)>,
    lr_probe: Option<(String, LrProbe)>,
    /// MG7 E6 (3.8, decision 6/10): the device whose profile the open gesture uses, set when
    /// the first evdev button of a sequence goes down; empty = `pointer:seat` (Qt-only buttons).
    active_device: String,
}

/// A Qt sample the duplicate rule holds (9.4 M1), owned.
#[derive(Clone, Debug, PartialEq)]
struct HeldSample {
    op: String,
    code: Option<u32>,
    x: i32,
    y: i32,
    modifiers: u8,
    t_ns: u64,
    conflict: bool,
    widget: String,
    explicit: Option<String>,
    target: Value,
    claimed: bool,
}

impl HeldSample {
    fn of(sample: &PointerSampleIn<'_>) -> Self {
        Self {
            op: sample.op.to_string(),
            code: sample.code,
            x: sample.x,
            y: sample.y,
            modifiers: sample.modifiers,
            t_ns: sample.t_ns,
            conflict: sample.conflict,
            widget: sample.widget.to_string(),
            explicit: sample.explicit.map(str::to_string),
            target: sample.target.clone(),
            claimed: sample.claimed,
        }
    }

    fn sample(&self) -> PointerSampleIn<'_> {
        PointerSampleIn {
            op: &self.op,
            code: self.code,
            x: self.x,
            y: self.y,
            dx: 0,
            dy: 0,
            modifiers: self.modifiers,
            t_ns: self.t_ns,
            conflict: self.conflict,
            widget: &self.widget,
            explicit: self.explicit.as_deref(),
            target: &self.target,
            probe: false,
            claimed: self.claimed,
        }
    }
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            runtime: GestureRuntime::new(default_thresholds()),
            mode: Mode::Off,
            armed: false,
            hand: "follow".into(),
            context: "global".into(),
            hud: Hud::default(),
            evdev_requested: false,
            evdev_device: String::new(),
            names: HashMap::new(),
            combos: Vec::new(),
            suppressed: Vec::new(),
            active_context: "global".into(),
            blocked: false,
            latched: false,
            fired_chords: Vec::new(),
            hold_sent: Vec::new(),
            learn_points: Vec::new(),
            learn_down: false,
            trail: Vec::new(),
            press_log: Vec::new(),
            stroke_roles: Vec::new(),
            rocker_pending: None,
            pending_chord: None,
            last_gesture: None,
            wheel_acc: (0, 0),
            target: Value::Null,
            target_open: false,
            hud_error: String::new(),
            pending_primary: None,
            gui_owned: Vec::new(),
            clock: 1_000_000_000,
            status: "idle".into(),
            loaded: false,
            window_active: false,
            evdev: std::collections::BTreeMap::new(),
            dedup: Dedup::default(),
            wayland: false,
            evdev_down: std::collections::BTreeMap::new(),
            learn_ev: None,
            learn_qt: None,
            last_pos: (0, 0),
            last_widget: String::new(),
            last_modifiers: 0,
            evdev_mark: None,
            evdev_dropped: 0,
            calib_qt: std::collections::VecDeque::new(),
            calib_ev: None,
            lr_probe: None,
            active_device: String::new(),
        }
    }
}

fn default_thresholds() -> Thresholds {
    Thresholds { min_length_px: 40, max_length_px: 2_000, slop_px: 8, min_ms: 20, max_ms: 1_500, angle_milli_deg: 20_000, hold_ms: 300 }
}

thread_local! {
    static UI: std::cell::RefCell<UiState> = std::cell::RefCell::new(UiState::default());
}

fn with_ui<T>(f: impl FnOnce(&mut UiState) -> T) -> T {
    UI.with(|ui| f(&mut ui.borrow_mut()))
}

/// Test helper. Drops the editor state on this thread.
pub fn reset() {
    with_ui(|ui| *ui = UiState::default());
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run: fn(&mut Session, &Value) -> Result<Value>| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        spec("surface.gesture.inspect", "Inspect Mouse Gestures", "{}", inspect),
        spec(
            "surface.gesture.configure",
            "Configure Mouse Gestures",
            r#"{"enabled?":bool,"armed?":bool,"hand?":str,"mirror?":bool,"context?":str,"thresholds?":object,"hud?":object,"evdevRequested?":bool,"evdevDevice?":str,"buttonCode?":int,"buttonName?":str}"#,
            configure,
        ),
        spec(
            "surface.gesture.sample",
            "Mouse Gesture Sample",
            r#"{"op":"press"|"move"|"release"|"cancel"|"focus"|"activate"|"tick"|"wheel"|"native","fingers?":int,"zoom?":int,"rotate?":int,"panX?":int,"panY?":int,"code?":int,"x?":int,"y?":int,"dx?":int,"dy?":int,"tNs?":int,"modifiers?":int,"from?":"editor"|"window","context?":str,"widget?":str,"conflict?":bool,"target?":{"kind":"mediaAsset","path":str}|{"kind":"timelineClip","clip":int}|{"kind":"keyframe","clip":int,"effect":int|str,"param":str,"mask?":int,"mediaTime":int}|{"kind":"trackKeyframe","strip":str,"lane":str,"time":int}}"#,
            sample,
        ),
        spec(
            "surface.gesture.learn",
            "Mouse Gesture Learn",
            r#"{"mode":"button"|"gesture"|"test"|"off","phase":"begin"|"end"|"save","id?":str,"spatial?":bool}"#,
            learn,
        ),
        spec("surface.gesture.template", "Mouse Gesture Template", r#"{"op":"set"|"remove","id":str,"points?":[[int,int]],"spatial?":bool}"#, template),
        spec(
            "surface.gesture.map",
            "Map Mouse Gesture",
            r#"{"op":"set"|"remove","id":str,"command?":str,"context?":str,"params?":object,"device?":str}"#,
            map_gesture,
        ),
        spec(
            "surface.gesture.combo",
            "Mouse Gesture Combination",
            r#"{"op":"set"|"remove","roles":[int],"modifiers?":int,"command?":str,"context?":str,"trigger?":"chord"|"hold"|"wheel"|"rocker"|"gesture"|"area","wheel?":"up"|"down"|"left"|"right","gesture?":str,"timeoutMs?":int,"activation?":"press"|"release","area?":"select"|"add"|"deselect","params?":object}"#,
            combo,
        ),
        spec("surface.gesture.profile", "Mouse Gesture Profile", r#"{"op":"export"|"import"|"save"|"load"|"delete","document?":object}"#, profile),
        spec("surface.gesture.restore", "Restore Mouse Gestures", r#"{"state":object}"#, restore),
        // MG7 E6 (3.8, t149u): the per-device switch beside the read-only single-device fields
        spec(
            "surface.gesture.evdevDevice",
            "Mouse Gesture evdev Device",
            r#"{"device":str,"enabled?":bool,"swap?":"auto"|"swaps"|"keeps","takeOver?":str}"#,
            evdev_device_cmd,
        ),
    ]
}

fn inspect(s: &mut Session, _p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let prefs = s.prefs.control_surfaces.clone();
    Ok(with_ui(|ui| {
        ui.runtime.set_enabled(pointer_enabled(&prefs));
        view(ui, &prefs)
    }))
}

fn configure(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let mut ui = with_ui(|ui| ui.clone_config());
    if let Some(enabled) = p.get("enabled").and_then(Value::as_bool) {
        ui.enabled = enabled;
    }
    if let Some(armed) = p.get("armed").and_then(Value::as_bool) {
        ui.armed = armed;
    }
    if let Some(hand) = p.get("hand").and_then(Value::as_str) {
        if !matches!(hand, "follow" | "right" | "left") {
            return Err(bad("hand is follow, right or left"));
        }
        ui.hand = hand.to_string();
    }
    if let Some(context) = p.get("context").and_then(Value::as_str) {
        ui.context = take_context(context)?;
    }
    if let Some(thresholds) = p.get("thresholds") {
        ui.thresholds = read_thresholds(thresholds)?;
    }
    if let Some(hud) = p.get("hud") {
        ui.hud = read_hud(&ui.hud, hud)?;
    }
    // MG7 E6 [DÖNTÉS, t149u]: the single-device fields are read-only now; a sent value is not
    // an error (old clients keep working), it is ignored and named in `readOnly`
    let read_only: Vec<&str> = ["evdevRequested", "evdevDevice"].into_iter().filter(|key| p.get(*key).is_some()).collect();
    if p.get("buttonCode").is_some() || p.get("buttonName").is_some() {
        let code = u32_field(p, "buttonCode")?;
        let name = p.get("buttonName").and_then(Value::as_str).unwrap_or("").trim();
        if name.chars().any(|c| c.is_control()) || name.chars().count() > MAX_NAME {
            return Err(bad("button name is not usable"));
        }
        if name.is_empty() {
            ui.names.remove(&code);
        } else {
            if ui.names.len() >= MAX_BUTTON_NAMES && !ui.names.contains_key(&code) {
                return Err(bad("too many button names"));
            }
            ui.names.insert(code, name.to_string());
        }
    }
    let mirror = p.get("mirror").and_then(Value::as_bool);
    apply_config(s, &ui, mirror)?;
    persist(s)?;
    let prefs = s.prefs.control_surfaces.clone();
    let mut out = with_ui(|live| view(live, &prefs));
    if !read_only.is_empty()
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("readOnly".into(), json!(read_only));
    }
    Ok(out)
}

/// MG7 E6 (3.8, t149u): switch one evdev device on or off, or set its manual left/right swap
/// (8.4/4 (a); `auto` clears it). Switching off forgets nothing learned (9.2 R6). Saved at once.
fn evdev_device_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let device = p.get("device").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if !gesture_evdev::valid_id(&device) {
        return Err(bad("device is an evdev device id"));
    }
    let enabled = p.get("enabled").and_then(Value::as_bool);
    let swap = match p.get("swap").and_then(Value::as_str) {
        None => None,
        Some("auto") => Some(None),
        Some("swaps") => Some(Some(true)),
        Some("keeps") => Some(Some(false)),
        Some(_) => return Err(bad("swap is auto, swaps or keeps")),
    };
    let take_over = p.get("takeOver").and_then(Value::as_str).map(str::trim).map(str::to_string);
    if enabled.is_none() && swap.is_none() && take_over.is_none() {
        return Err(bad("enabled, swap or takeOver is required"));
    }
    if let Some(old) = take_over {
        // E7, plan 9.2 R3: the user took the offer "the same device in another port"
        if !gesture_evdev::valid_id(&old) || old == device {
            return Err(bad("takeOver is another evdev device id"));
        }
        with_ui(|ui| evdev_take_over(ui, &old, &device))?;
    }
    if let Some(enabled) = enabled
        && !evdev_set_device(&device, enabled)
    {
        return Err(bad("too many evdev devices"));
    }
    if let Some(swap) = swap
        && !evdev_set_swap(&device, swap)
    {
        return Err(bad("unknown evdev device"));
    }
    persist(s)?;
    let prefs = s.prefs.control_surfaces.clone();
    Ok(with_ui(|ui| view(ui, &prefs)))
}

fn sample(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let op = p.get("op").and_then(Value::as_str).unwrap_or("");
    let from = p.get("from").and_then(Value::as_str).unwrap_or("editor");
    if from != "editor" && from != "window" {
        return Err(bad("from is editor or window"));
    }
    let code = p.get("code").map(|_| u32_field(p, "code")).transpose()?;
    let x = i32_field(p, "x").unwrap_or(0);
    let y = i32_field(p, "y").unwrap_or(0);
    let modifiers = u8_field(p, "modifiers")?;
    let given = p.get("tNs").map(|_| u64_field(p, "tNs")).transpose()?;
    let context = p.get("context").and_then(Value::as_str).map(str::to_string);
    if let Some(context) = context.as_deref() {
        let _ = take_context(context)?;
    }
    let widget = p.get("widget").and_then(Value::as_str).unwrap_or("");
    if widget.chars().any(|c| c.is_control()) || widget.len() > 128 {
        return Err(bad("widget is not usable"));
    }
    let conflict = p.get("conflict").and_then(Value::as_bool).unwrap_or(false);
    let probe = p.get("probe").and_then(Value::as_bool).unwrap_or(false);
    let claimed = p.get("claimed").and_then(Value::as_bool).unwrap_or(false);
    let dx = wheel_delta(p, "dx")?;
    let dy = wheel_delta(p, "dy")?;
    let native = (op == "native").then(|| NativeGesture::read(p));
    let target = resolve_target(s, read_target(p.get("target"))?);
    let prefs = s.prefs.control_surfaces.clone();
    let reply = with_ui(|ui| {
        ui.runtime.set_enabled(pointer_enabled(&prefs));
        // MG7 E4 (6/6): the window-active signal does not depend on `armed`.
        if op == "activate" {
            ui.window_active = true;
            return Ok(view(ui, &prefs));
        }
        if op == "focus" {
            ui.window_active = false;
            evdev_reset(ui);
        }
        if from == "window" && !ui.armed {
            ui.status = "idle".into();
            return Ok(view(ui, &prefs));
        }
        if let Some(context) = context.as_deref() {
            ui.context = take_context(context)?;
        }
        let t_ns = match given {
            Some(t) => {
                ui.clock = ui.clock.max(t);
                t
            }
            None => {
                ui.clock = ui.clock.saturating_add(20_000_000);
                ui.clock
            }
        };
        if let Some(native) = native {
            return feed_native(ui, &prefs, native, widget, context.as_deref(), &target);
        }
        let sample =
            PointerSampleIn { op, code, x, y, dx, dy, modifiers, t_ns, conflict, widget, explicit: context.as_deref(), target: &target, probe, claimed };
        feed_qt(ui, &prefs, &sample)
    })?;
    Ok(reply)
}

fn learn(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let mode = p.get("mode").and_then(Value::as_str).unwrap_or("");
    let phase = p.get("phase").and_then(Value::as_str).unwrap_or("");
    let id = p.get("id").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let spatial = p.get("spatial").and_then(Value::as_bool).unwrap_or(false);
    let saved = with_ui(|ui| begin_learn(ui, mode, phase, &id, spatial))?;
    if let Some(template) = saved {
        store_template(s, template)?;
        persist(s)?;
    } else if mode == "button" && phase == "end" && with_ui(|ui| !ui.evdev.is_empty()) {
        // MG7 E6 (9.3): the evdev codes, pairs and samples learned now are kept
        persist(s)?;
    }
    let prefs = s.prefs.control_surfaces.clone();
    Ok(with_ui(|ui| view(ui, &prefs)))
}

fn template(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let op = p.get("op").and_then(Value::as_str).unwrap_or("");
    let id = required_id(p)?;
    match op {
        "remove" => {
            pointer_mut(&mut s.prefs.control_surfaces).gestures.retain(|template| template.id != id);
        }
        "set" => {
            let points = read_points(p.get("points"))?;
            let spatial = p.get("spatial").and_then(Value::as_bool).ok_or_else(|| bad("spatial is required"))?;
            store_template(s, StoredGesture { id, points, spatial })?;
        }
        _ => return Err(bad("op is set or remove")),
    }
    s.prefs.control_surfaces.clamp();
    persist(s)?;
    let prefs = s.prefs.control_surfaces.clone();
    Ok(with_ui(|ui| view(ui, &prefs)))
}

fn map_gesture(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let op = p.get("op").and_then(Value::as_str).unwrap_or("");
    let id = required_id(p)?;
    let context = take_context(p.get("context").and_then(Value::as_str).unwrap_or("global"))?;
    // MG7 E6 (3.8, AC-11, GDR-18): `device` maps on one evdev device's own profile
    match p.get("device").and_then(Value::as_str).map(str::trim) {
        None | Some("") => {}
        Some(device) if device == gesture::POINTER_SEAT => {}
        Some(device) if gesture_evdev::valid_id(device) => {
            map_on_device(device, op, &id, &context, p)?;
            persist(s)?;
            let prefs = s.prefs.control_surfaces.clone();
            return Ok(with_ui(|ui| view(ui, &prefs)));
        }
        Some(_) => return Err(bad("device is pointer:seat or an evdev device id")),
    }
    let device = pointer_mut(&mut s.prefs.control_surfaces);
    match op {
        "remove" => {
            let had_user = device.bindings.iter().any(|binding| gesture_key_is(binding, &id, &context));
            device.bindings.retain(|binding| !gesture_key_is(binding, &id, &context));
            if !had_user && builtin_command(&context, &id).is_some() {
                with_ui(|ui| suppress(ui, &id, &context));
            }
        }
        "set" => {
            let command = p.get("command").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if !gesture_command_allowed(&command) {
                return Err(bad(crate::control_surfaces::GESTURE_COMMAND_REFUSAL));
            }
            let params = p.get("params").cloned().unwrap_or(Value::Null);
            device.bindings.retain(|binding| !gesture_key_is(binding, &id, &context));
            device.bindings.push(Binding { control: ControlId::Gesture { id: id.clone() }, command, params, context: context.clone() });
            with_ui(|ui| ui.suppressed.retain(|row| row.id != id || row.context != context));
        }
        _ => return Err(bad("op is set or remove")),
    }
    s.prefs.control_surfaces.clamp();
    persist(s)?;
    let prefs = s.prefs.control_surfaces.clone();
    Ok(with_ui(|ui| view(ui, &prefs)))
}

/// MG7 E6 (3.8): one binding on an evdev device's own profile. The device entry is created
/// (switched off) when unknown, within `MAX_DEVICES`; the seat's suppressions are not touched.
fn map_on_device(device: &str, op: &str, id: &str, context: &str, p: &Value) -> Result<()> {
    let binding = match op {
        "remove" => None,
        "set" => {
            let command = p.get("command").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if !gesture_command_allowed(&command) {
                return Err(bad(crate::control_surfaces::GESTURE_COMMAND_REFUSAL));
            }
            let params = p.get("params").cloned().unwrap_or(Value::Null);
            Some(Binding { control: ControlId::Gesture { id: id.to_string() }, command, params, context: context.to_string() })
        }
        _ => return Err(bad("op is set or remove")),
    };
    with_ui(|ui| {
        if !ui.evdev.contains_key(device) && ui.evdev.len() >= gesture_evdev::MAX_DEVICES {
            return Err(bad("too many evdev devices"));
        }
        let d = ui.evdev.entry(device.to_string()).or_default();
        let mut own = d.profile.take().unwrap_or_else(|| DeviceSetting { device: device.to_string(), enabled: true, ..DeviceSetting::default() });
        own.bindings.retain(|binding| !gesture_key_is(binding, id, context));
        if let Some(binding) = binding {
            if own.bindings.len() >= gesture_evdev::MAX_PROFILE_BINDINGS {
                d.profile = Some(own);
                return Err(bad("too many bindings on this device"));
            }
            own.bindings.push(binding);
        }
        d.profile = gesture_evdev::clean_profile(device, own);
        Ok(())
    })
}

fn combo(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let op = p.get("op").and_then(Value::as_str).unwrap_or("");
    let wanted = read_combo(p, op == "set")?;
    with_ui(|ui| match op {
        "remove" => {
            ui.combos.retain(|combo| !same_combo(combo, &wanted));
            Ok(())
        }
        "set" => {
            if ui.combos.len() >= MAX_COMBOS && !ui.combos.iter().any(|combo| same_combo(combo, &wanted)) {
                return Err(bad("too many combinations"));
            }
            ui.combos.retain(|combo| !same_combo(combo, &wanted));
            ui.combos.push(wanted);
            Ok(())
        }
        _ => Err(bad("op is set or remove")),
    })?;
    persist(s)?;
    let prefs = s.prefs.control_surfaces.clone();
    Ok(with_ui(|ui| view(ui, &prefs)))
}

fn profile(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let op = p.get("op").and_then(Value::as_str).unwrap_or("");
    match op {
        "export" => {
            let prefs = s.prefs.control_surfaces.clone();
            let device = prefs.device(gesture::POINTER_SEAT);
            let document = crate::surface_profile::document(&device);
            let ui = with_ui(|ui| sidecar_of(ui));
            Ok(json!({"document": {"format": "cfa4-gesture-bundle", "version": 1, "profile": document, "ui": ui}}))
        }
        "import" => {
            let document = p.get("document").ok_or_else(|| bad("document is required"))?;
            import_document(s, document)?;
            persist(s)?;
            let prefs = s.prefs.control_surfaces.clone();
            Ok(with_ui(|ui| view(ui, &prefs)))
        }
        "save" => {
            persist(s)?;
            let prefs = s.prefs.control_surfaces.clone();
            Ok(with_ui(|ui| view(ui, &prefs)))
        }
        "load" => {
            with_ui(|ui| ui.loaded = false);
            ensure_loaded(s);
            let prefs = s.prefs.control_surfaces.clone();
            Ok(with_ui(|ui| view(ui, &prefs)))
        }
        "delete" => {
            let device = pointer_mut(&mut s.prefs.control_surfaces);
            device.gestures.clear();
            device.bindings.retain(|binding| !matches!(binding.control, ControlId::Gesture { .. }));
            device.mirror_ergonomic = false;
            with_ui(|ui| {
                ui.combos.clear();
                ui.suppressed.clear();
                ui.names.clear();
                // MG6 D1: the learned roles go with the profile, at once
                ui.runtime.clear_learned();
                ui.fired_chords.clear();
                ui.hold_sent.clear();
                ui.latched = false;
                ui.blocked = false;
                ui.mode = Mode::Off;
                ui.status = "idle".into();
            });
            persist(s)?;
            let prefs = s.prefs.control_surfaces.clone();
            Ok(with_ui(|ui| view(ui, &prefs)))
        }
        _ => Err(bad("op is export, import, save, load or delete")),
    }
}

fn restore(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_loaded(s);
    let state = p.get("state").ok_or_else(|| bad("state is required"))?;
    apply_state(s, state)?;
    persist(s)?;
    let prefs = s.prefs.control_surfaces.clone();
    Ok(with_ui(|ui| view(ui, &prefs)))
}

#[derive(Clone, Debug)]
struct ConfigPatch {
    enabled: bool,
    armed: bool,
    hand: String,
    context: String,
    thresholds: Thresholds,
    hud: Hud,
    evdev_requested: bool,
    evdev_device: String,
    names: HashMap<u32, String>,
}

impl UiState {
    fn clone_config(&self) -> ConfigPatch {
        ConfigPatch {
            enabled: self.runtime.enabled(),
            armed: self.armed,
            hand: self.hand.clone(),
            context: self.context.clone(),
            thresholds: self.runtime.thresholds(),
            hud: self.hud.clone(),
            evdev_requested: self.evdev_requested,
            evdev_device: self.evdev_device.clone(),
            names: self.names.clone(),
        }
    }
}

fn apply_config(s: &mut Session, patch: &ConfigPatch, mirror: Option<bool>) -> Result<()> {
    let device = pointer_mut(&mut s.prefs.control_surfaces);
    device.enabled = patch.enabled;
    if let Some(mirror) = mirror {
        device.mirror_ergonomic = mirror;
    }
    s.prefs.control_surfaces.clamp();
    with_ui(|ui| {
        ui.runtime.set_enabled(patch.enabled);
        ui.runtime.set_thresholds(patch.thresholds);
        ui.armed = patch.armed;
        ui.hand = patch.hand.clone();
        ui.context = patch.context.clone();
        ui.hud = patch.hud.clone();
        ui.evdev_requested = patch.evdev_requested;
        ui.evdev_device = patch.evdev_device.clone();
        ui.names = patch.names.clone();
        ui.status = "idle".into();
    });
    Ok(())
}

fn begin_learn(ui: &mut UiState, mode: &str, phase: &str, id: &str, spatial: bool) -> Result<Option<StoredGesture>> {
    calib_reset(ui);
    match (mode, phase) {
        ("off", "end") | ("off", "begin") => {
            ui.runtime.learn_end();
            ui.mode = Mode::Off;
            ui.learn_down = false;
            ui.learn_points.clear();
            ui.status = "idle".into();
            Ok(None)
        }
        ("button", "begin") => {
            ui.runtime.learn_begin();
            ui.mode = Mode::ButtonLearn;
            ui.status = "learning".into();
            Ok(None)
        }
        ("button", "end") => {
            ui.runtime.learn_end();
            ui.mode = Mode::Off;
            ui.status = "idle".into();
            Ok(None)
        }
        ("gesture", "begin") => {
            ui.runtime.learn_end();
            ui.mode = Mode::GestureLearn;
            ui.learn_points.clear();
            ui.learn_down = false;
            ui.status = "learning".into();
            Ok(None)
        }
        ("gesture", "end") => {
            ui.mode = Mode::Off;
            ui.learn_down = false;
            ui.status = "idle".into();
            Ok(None)
        }
        ("gesture", "save") => {
            if !gesture_id_ok(id) {
                return Err(bad("gesture id is not usable"));
            }
            if ui.learn_points.is_empty() {
                return Err(bad("draw a gesture first"));
            }
            let points = fit_points(&ui.learn_points);
            ui.mode = Mode::Off;
            ui.learn_down = false;
            ui.learn_points.clear();
            ui.status = "idle".into();
            Ok(Some(StoredGesture { id: id.to_string(), points, spatial }))
        }
        ("test", "begin") => {
            ui.runtime.learn_end();
            ui.mode = Mode::ButtonTest;
            ui.status = "test".into();
            Ok(None)
        }
        ("test", "end") => {
            ui.mode = Mode::Off;
            ui.status = "idle".into();
            Ok(None)
        }
        _ => Err(bad("learn mode or phase is not usable")),
    }
}

/// CFA4-INPUT-ADAPTER-001 G3: what one finished touchpad or touch screen gesture moved, as Qt
/// summed it up. Zoom is in thousandths of the starting size, rotation in thousandths of a degree
/// (clockwise positive), the pan in pixels.
#[derive(Clone, Copy)]
struct NativeGesture {
    fingers: i32,
    zoom: i32,
    rotate: i32,
    pan_x: i32,
    pan_y: i32,
}

/// Below these a touch is not a gesture: 15 % size change, 15 degrees, 100 px with three fingers.
const NATIVE_MIN_ZOOM: u32 = 150;
const NATIVE_MIN_ROTATE: u32 = 15_000;
const NATIVE_MIN_PAN: u32 = 100;

impl NativeGesture {
    fn read(p: &Value) -> Self {
        let field = |key: &str| i32_field(p, key).unwrap_or(0);
        Self { fingers: field("fingers"), zoom: field("zoom"), rotate: field("rotate"), pan_x: field("panX"), pan_y: field("panY") }
    }

    /// The gesture id. A three-finger swipe is the same id as the mouse stroke in that
    /// direction; two fingers moving together stay the panels' scroll.
    fn id(self) -> Option<&'static str> {
        if self.zoom.unsigned_abs() >= NATIVE_MIN_ZOOM {
            return Some(if self.zoom > 0 { "native.pinch.out" } else { "native.pinch.in" });
        }
        if self.rotate.unsigned_abs() >= NATIVE_MIN_ROTATE {
            return Some(if self.rotate > 0 { "native.rotate.right" } else { "native.rotate.left" });
        }
        let (x, y) = (self.pan_x.unsigned_abs(), self.pan_y.unsigned_abs());
        if self.fingers < 3 || x.max(y) < NATIVE_MIN_PAN {
            return None;
        }
        Some(match (x >= y, self.pan_x > 0, self.pan_y > 0) {
            (true, true, _) => "direction.right",
            (true, false, _) => "direction.left",
            (false, _, true) => "direction.down",
            (false, _, false) => "direction.up",
        })
    }
}

/// A native gesture runs through the same binding, context and built-in lookup as a mouse stroke.
fn feed_native(ui: &mut UiState, prefs: &ControlSurfacePrefs, native: NativeGesture, widget: &str, explicit: Option<&str>, target: &Value) -> Result<Value> {
    begin_sample(ui, prefs, false, widget, explicit);
    let capturing = !matches!(ui.mode, Mode::Off);
    let id = native.id();
    let mut delivered = None;
    if let Some(id) = id {
        let held = std::mem::replace(&mut ui.target, target.clone());
        let input = SurfaceInput::Gesture { id: id.to_string(), context: String::new() };
        let result = deliver_if_live(ui, prefs, Some(input), capturing);
        ui.target = held;
        delivered = result?;
    }
    let mut body = view_with_button(ui, prefs, &held_view(ui, None), Some((delivered, ui.runtime.hold_count())));
    if let Some(obj) = body.as_object_mut() {
        obj.insert("native".into(), json!({"id": id}));
    }
    Ok(body)
}

struct PointerSampleIn<'a> {
    op: &'a str,
    code: Option<u32>,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    modifiers: u8,
    t_ns: u64,
    conflict: bool,
    widget: &'a str,
    explicit: Option<&'a str>,
    target: &'a Value,
    /// A window primary press reported only so a following press can claim it.
    probe: bool,
    /// The window took this press for a combination the reply before announced
    /// (`buttonClaims`). A waiting primary press joins the sequence first.
    claimed: bool,
}

fn feed(ui: &mut UiState, prefs: &ControlSurfacePrefs, sample: &PointerSampleIn<'_>) -> Result<Value> {
    let capturing = !matches!(ui.mode, Mode::Off);
    // A conflicting wheel sample only skips itself; it does not block the held buttons.
    begin_sample(ui, prefs, sample.conflict && sample.op != "wheel", sample.widget, sample.explicit);
    match sample.op {
        "press" => {
            let code = sample.code.ok_or_else(|| bad("code is required"))?;
            if sample.probe {
                // Only remembered: the runtime, the stroke and the HUD do not change, so a plain
                // click stays the GUI's (MG4 behaviour). The reply names the claimable presses.
                let idle = !ui.runtime.buttons().iter().any(|button| button.pressed);
                ui.pending_primary = (idle && !capturing && code == 1 && sample.modifiers == 0 && !sample.conflict).then(|| PendingPress {
                    code,
                    x: sample.x,
                    y: sample.y,
                    t_ns: sample.t_ns,
                    target: sample.target.clone(),
                });
                return Ok(view(ui, prefs));
            }
            let mut first = None;
            if sample.claimed
                && let Some(pending) = ui.pending_primary.take()
            {
                let (_, delivered) = press_one(ui, prefs, capturing, &pending, sample.modifiers, true)?;
                first = delivered;
            }
            let gui = sample.claimed && GUI_BUTTONS.iter().any(|(gui_code, _)| *gui_code == code);
            let this = PendingPress { code, x: sample.x, y: sample.y, t_ns: sample.t_ns, target: sample.target.clone() };
            let (view, delivered) = press_one(ui, prefs, capturing, &this, sample.modifiers, gui)?;
            finish_flags(ui);
            Ok(view_with_button(ui, prefs, &view, Some((delivered.or(first), ui.runtime.hold_count()))))
        }
        "move" => {
            let motion = ui.runtime.move_to(sample.x, sample.y, sample.t_ns, sample.modifiers);
            if ui.mode == Mode::GestureLearn && ui.learn_down && ui.learn_points.last().is_none_or(|last| *last != (sample.x, sample.y)) {
                ui.learn_points.push((sample.x, sample.y));
                ui.learn_points.truncate(4_096);
            }
            if ui.trail.last().is_none_or(|last| *last != (sample.x, sample.y)) {
                ui.trail.push((sample.x, sample.y));
                if ui.trail.len() > HUD_TRAIL {
                    // MG6 D3: a rolling window, the latest points, bounded memory
                    let extra = ui.trail.len() - HUD_TRAIL;
                    ui.trail.drain(..extra);
                }
            }
            if motion == Motion::Ended {
                ui.status = "cancelled".into();
            }
            let delivered = dispatch_buttons(ui, prefs, capturing)?;
            let button = held_view(ui, sample.code);
            finish_flags(ui);
            Ok(view_with_button(ui, prefs, &button, Some((delivered, ui.runtime.hold_count()))))
        }
        "release" => {
            let code = sample.code.ok_or_else(|| bad("code is required"))?;
            if ui.pending_primary.as_ref().is_some_and(|pending| pending.code == code) && !ui.runtime.is_pressed(code) {
                // a plain click: the waiting primary press is dropped, nothing ran
                ui.pending_primary = None;
                return Ok(view(ui, prefs));
            }
            let hold = ui.runtime.hold_count();
            let blocked = ui.blocked;
            let latched = ui.latched;
            let moved = ui.runtime.moved_past_slop();
            let role = held_view(ui, Some(code)).role.map(LogicalRole::index);
            let templates = crate::gesture_runtime::templates_from_profile(prefs);
            let input = ui.runtime.release(code, sample.t_ns, &templates).map_err(|e| bad(&e.to_string()))?;
            if ui.mode == Mode::GestureLearn {
                ui.learn_down = false;
            }
            let live = !capturing && !blocked && ui.runtime.enabled() && prefs.enabled;
            let finished = !ui.runtime.buttons().iter().any(|button| button.pressed && button.role.is_some());
            if let Some(role) = role {
                ui.press_log.retain(|(logged, _)| *logged != role);
            }
            let mut delivered = None;
            let mut area = None;
            if let Some((combo, second)) = ui.rocker_pending.clone()
                && role == Some(second)
            {
                ui.rocker_pending = None;
                if live {
                    delivered = Some(emit_combo(ui, combo));
                }
            } else if let Some(combo) = ui.pending_chord.take()
                && live
                && !latched
                && !moved
            {
                ui.latched = true;
                ui.fired_chords.push(chord_key(&combo));
                delivered = Some(emit_combo(ui, combo));
            }
            if delivered.is_none() && !blocked && !latched && !ui.latched {
                let end = StrokeEnd { moved, finished, x: sample.x, y: sample.y, t_ns: sample.t_ns };
                (delivered, area) = finish_stroke(ui, prefs, input, capturing, &end)?;
            }
            finish_flags(ui);
            ui.status = status_of(ui, None);
            let mut body = view_with_button(ui, prefs, &held_view(ui, Some(code)), Some((delivered, hold)));
            if let (Some(area), Some(obj)) = (area, body.as_object_mut()) {
                obj.insert("area".into(), area);
            }
            Ok(body)
        }
        "wheel" => {
            ui.runtime.set_modifiers(sample.modifiers);
            let (direction, steps) = wheel_steps(ui, sample.dx, sample.dy);
            let mut sent = Vec::new();
            let live = !capturing && !sample.conflict && !ui.blocked && ui.runtime.enabled() && prefs.enabled;
            if let Some(direction) = direction
                && steps > 0
                && live
            {
                let held = ui.runtime.combination();
                if let Some(combo) = find_wheel(ui, &held.roles, held.modifiers, direction, sample.t_ns) {
                    for _ in 0..steps {
                        sent.push(emit_combo(ui, combo.clone()));
                    }
                    if !held.roles.is_empty() {
                        // The buttons were used for the wheel: their release runs no stroke.
                        ui.latched = true;
                        ui.rocker_pending = None;
                        ui.pending_chord = None;
                    }
                }
            }
            finish_flags(ui);
            let dispatched = sent.len();
            let mut body = view_with_button(ui, prefs, &held_view(ui, sample.code), Some((sent.pop(), ui.runtime.hold_count())));
            if let Some(obj) = body.as_object_mut() {
                obj.insert("wheel".into(), json!({"direction": direction.map(wheel_name), "steps": steps, "dispatched": dispatched}));
            }
            Ok(body)
        }
        "cancel" => {
            let cancelled = ui.runtime.cancel();
            ui.learn_down = false;
            ui.status = if cancelled { "cancelled".into() } else { ui.status.clone() };
            Ok(view_with_button(ui, prefs, &held_view(ui, sample.code), None))
        }
        "focus" => {
            let released = ui.runtime.release_stuck();
            ui.learn_down = false;
            ui.blocked = false;
            ui.latched = false;
            ui.fired_chords.clear();
            ui.hold_sent.clear();
            ui.press_log.clear();
            ui.stroke_roles.clear();
            ui.rocker_pending = None;
            ui.pending_chord = None;
            ui.target = Value::Null;
            ui.pending_primary = None;
            ui.gui_owned.clear();
            ui.wheel_acc = (0, 0);
            ui.status = "idle".into();
            let mut body = view(ui, prefs);
            if let Some(obj) = body.as_object_mut() {
                obj.insert("released".into(), json!(released));
            }
            Ok(body)
        }
        "tick" => {
            let _ = ui.runtime.move_to(sample.x, sample.y, sample.t_ns, sample.modifiers);
            let delivered = dispatch_buttons(ui, prefs, capturing)?;
            let button = held_view(ui, sample.code);
            finish_flags(ui);
            Ok(view_with_button(ui, prefs, &button, Some((delivered, ui.runtime.hold_count()))))
        }
        _ => Err(bad("op is press, move, release, cancel, focus, activate, tick or wheel")),
    }
}

/// MG7 E4: a Qt sample through the duplicate rule (9.4 M1), then [`feed`].
fn feed_qt(ui: &mut UiState, prefs: &ControlSurfacePrefs, sample: &PointerSampleIn<'_>) -> Result<Value> {
    ui.last_pos = (sample.x, sample.y);
    if !sample.widget.is_empty() {
        ui.last_widget = sample.widget.to_string();
    }
    ui.last_modifiers = sample.modifiers;
    run_due(ui, prefs, sample.t_ns)?;
    if sample.probe {
        return feed(ui, prefs, sample);
    }
    if ui.mode == Mode::ButtonLearn {
        if sample.op == "press"
            && let Some(q) = sample.code
        {
            calib_qt_press(ui, q, sample.t_ns);
            learn_qt_press(ui, q, sample.t_ns);
        }
        return feed(ui, prefs, sample);
    }
    match (sample.op, sample.code) {
        ("press", Some(q)) => match ui.dedup.qt_press(q, sample.t_ns, paired_window(ui, q), HeldSample::of(sample)) {
            QtPress::Plain => feed(ui, prefs, sample),
            QtPress::Absorbed { delta_ns } => {
                // MG8: the evdev press that opened the sequence had no target; its copy has one
                if ui.target_open && !sample.target.is_null() {
                    ui.target = sample.target.clone();
                    ui.target_open = false;
                }
                if let Some(mark) = ui.evdev_mark.as_mut().and_then(Value::as_object_mut) {
                    mark.insert("duplicate".into(), json!("absorbed"));
                    mark.insert("deltaMs".into(), json!(ns_ms(delta_ns)));
                }
                note_delta(ui, q, delta_ns);
                absorbed(ui, prefs, sample)
            }
            QtPress::Held => {
                let mut body = view(ui, prefs);
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("held".into(), json!(true));
                }
                Ok(body)
            }
        },
        ("release", Some(q)) if ui.dedup.qt_release(q, HeldSample::of(sample)) => absorbed(ui, prefs, sample),
        _ => feed(ui, prefs, sample),
    }
}

/// A Qt copy of an evdev button: only the position and the widget count (3.6/1).
fn absorbed(ui: &mut UiState, prefs: &ControlSurfacePrefs, sample: &PointerSampleIn<'_>) -> Result<Value> {
    let moved = PointerSampleIn { op: "move", code: None, ..*sample };
    let mut body = feed(ui, prefs, &moved)?;
    if let Some(obj) = body.as_object_mut() {
        obj.insert("duplicate".into(), json!("absorbed"));
        if let Some(mark) = ui.evdev_mark.clone() {
            obj.insert("evdevButton".into(), mark);
        }
    }
    Ok(body)
}

/// Held Qt samples whose window ended go the Qt way with their own time; an evdev press that
/// waited in Learn for its Qt copy becomes an evdev-only button.
fn run_due(ui: &mut UiState, prefs: &ControlSurfacePrefs, now: u64) -> Result<()> {
    for held in ui.dedup.expire(now) {
        let _ = feed(ui, prefs, &held.press.sample())?;
        if let Some(release) = held.release {
            let _ = feed(ui, prefs, &release.sample())?;
        }
    }
    if let Some((device, code, t_ev)) = ui.learn_ev.clone() {
        let w = ui.evdev.get(&device).map_or(gesture_evdev::PAIR_DEFAULT_NS, |d| d.window.window_ns());
        if now.saturating_sub(t_ev) > w {
            ui.learn_ev = None;
            if let Some(d) = ui.evdev.get_mut(&device) {
                d.learn(code, None);
            }
            let pseudo = gesture_evdev::evdev_only_code(code);
            let _ = ui.runtime.press(pseudo, t_ev);
            let _ = ui.runtime.release(pseudo, t_ev, &[]);
        }
    }
    Ok(())
}

/// The largest window among switched-on, connected devices pairing a code with `q` (the GUI's
/// own left, right and middle buttons are never paired: D8).
fn paired_window(ui: &UiState, q: u32) -> Option<u64> {
    if GUI_BUTTONS.iter().any(|(gui, _)| *gui == q) {
        return None;
    }
    ui.evdev
        .values()
        .filter(|d| d.enabled && d.connected)
        .filter(|d| d.learned.iter().any(|c| d.qt_code(*c, ui.wayland) == q))
        .map(|d| d.window.window_ns())
        .max()
}

fn note_delta(ui: &mut UiState, q: u32, delta_ns: i64) {
    let wayland = ui.wayland;
    for d in ui.evdev.values_mut().filter(|d| d.enabled && d.connected) {
        if d.learned.iter().any(|c| d.qt_code(*c, wayland) == q) {
            d.window.add(delta_ns);
        }
    }
}

fn learn_qt_press(ui: &mut UiState, q: u32, t_qt: u64) {
    if GUI_BUTTONS.iter().any(|(gui, _)| *gui == q) {
        return;
    }
    if let Some((device, code, t_ev)) = ui.learn_ev.clone()
        && let Some(d) = ui.evdev.get_mut(&device)
        && t_qt.abs_diff(t_ev) <= d.window.window_ns()
    {
        d.learn(code, Some((q, signed_ns(t_qt, t_ev))));
        ui.learn_ev = None;
        ui.learn_qt = None;
        return;
    }
    ui.learn_qt = Some((q, t_qt));
}

fn signed_ns(a: u64, b: u64) -> i64 {
    if a >= b { i64::try_from(a - b).unwrap_or(i64::MAX) } else { -i64::try_from(b - a).unwrap_or(i64::MAX) }
}

fn ns_ms(ns: i64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let ms = (ns / 1_000) as f64 / 1_000.0;
    ms
}

/// Focus lost or reset: the duplicate rule and the evdev buttons start over; held buttons are
/// released without a command (the `focus` rule).
fn evdev_reset(ui: &mut UiState) {
    calib_reset(ui);
    ui.dedup.clear();
    ui.learn_ev = None;
    ui.learn_qt = None;
    ui.active_device.clear();
    if !ui.evdev_down.is_empty() {
        ui.evdev_down.clear();
        let _ = ui.runtime.release_stuck();
    }
}

fn evdev_mark(ui: &UiState, device: &str, d: &EvdevDevice, code: u16, delta: Option<i64>, read_lag_ns: Option<u64>) -> Value {
    let paired = d.pairs.get(&code).copied().or_else(|| if ui.wayland { gesture_evdev::wayland_fallback(code) } else { None });
    let duplicate = match (paired, delta) {
        (None, _) => "unpaired",
        (Some(_), Some(_)) => "absorbed",
        (Some(_), None) => "none",
    };
    json!({
        "path": "evdev",
        "device": device,
        "evdevCode": code,
        "evdevName": gesture_evdev::evdev_name(code),
        "pairedQt": paired,
        "duplicate": duplicate,
        "deltaMs": delta.or(d.window.last()).map(ns_ms),
        "readLagMs": read_lag_ns.map(|n| ns_ms(i64::try_from(n).unwrap_or(i64::MAX))),
        "logicalRole": d.role(code).as_str(),
        "handSource": d.hand.applied_source.as_str(),
        "handConflict": d.hand.conflict(),
    })
}

fn calib_reset(ui: &mut UiState) {
    ui.calib_qt.clear();
    ui.calib_ev = None;
    ui.lr_probe = None;
}

/// MG7 E5: the V-14 probe's verdict, once there is one, goes to the device (6/14 level 3).
fn probe_settle(ui: &mut UiState) {
    let qt: Vec<(u32, u64)> = ui.calib_qt.iter().map(|(q, t, _)| (*q, *t)).collect();
    if let Some((device, probe)) = &ui.lr_probe
        && let Some(active) = probe.verdict(&qt)
    {
        let device = device.clone();
        if let Some(d) = ui.evdev.get_mut(&device) {
            d.middle.probe = Some(active);
        }
        ui.lr_probe = None;
        ui.calib_qt.clear();
    }
}

/// MG7 E5 (8.4/4 (b), D8): an evdev `BTN_LEFT/RIGHT/MIDDLE` change in the calibrating Learn.
/// Never a command, never a learned code or pair: it only calibrates the swap and runs the
/// V-14 probe. A press while the other of left/right is held is the probe's, not a calibration.
fn calib_evdev(ui: &mut UiState, device: &str, code: u16, down: bool, t: u64) {
    if ui.lr_probe.as_ref().is_none_or(|(id, _)| id != device) {
        ui.lr_probe = Some((device.to_string(), LrProbe::default()));
    }
    let mut both = false;
    if let Some((_, probe)) = ui.lr_probe.as_mut() {
        probe.evdev(code, down, t);
        both = probe.both();
    }
    let tol = ui.evdev.get(device).map_or(gesture_evdev::PAIR_DEFAULT_NS, |d| d.window.window_ns());
    let tol = gesture_evdev::calibrate_tolerance(tol);
    if down && matches!(code, gesture_evdev::BTN_LEFT | gesture_evdev::BTN_RIGHT) {
        if both {
            ui.calib_ev = None;
        } else {
            // the nearest Qt left/right press no calibration has used yet
            let nearest = ui
                .calib_qt
                .iter_mut()
                .filter(|(q, tq, used)| !*used && matches!(q, 0x1 | 0x2) && tq.abs_diff(t) <= tol)
                .min_by_key(|(_, tq, _)| tq.abs_diff(t));
            let swap = nearest.and_then(|(q, _, used)| {
                *used = true;
                gesture_evdev::calibrate(code, *q)
            });
            match swap {
                Some(swap) => set_calibrated(ui, device, swap),
                None => ui.calib_ev = Some((device.to_string(), code, t)),
            }
        }
    }
    probe_settle(ui);
}

/// MG7 E5: a Qt `Left/Right/Middle` press in the calibrating Learn.
fn calib_qt_press(ui: &mut UiState, q: u32, t: u64) {
    if !matches!(q, 0x1 | 0x2 | 0x4) {
        return;
    }
    if ui.calib_qt.len() >= 8 {
        ui.calib_qt.pop_front();
    }
    let mut used = false;
    if let Some((device, code, t_ev)) = ui.calib_ev.clone()
        && t.abs_diff(t_ev) <= gesture_evdev::calibrate_tolerance(ui.evdev.get(&device).map_or(gesture_evdev::PAIR_DEFAULT_NS, |d| d.window.window_ns()))
        && let Some(swap) = gesture_evdev::calibrate(code, q)
    {
        set_calibrated(ui, &device, swap);
        used = true;
    }
    ui.calib_qt.push_back((q, t, used));
    probe_settle(ui);
}

fn set_calibrated(ui: &mut UiState, device: &str, swap: bool) {
    ui.calib_ev = None;
    if let Some(d) = ui.evdev.get_mut(device) {
        d.hand.calibrated = Some(swap);
        let idle = d.held.is_empty();
        d.hand.settle(idle);
    }
}

fn with_mark(mut body: Value, mark: &Value) -> Value {
    if let Some(button) = body.get_mut("button").and_then(Value::as_object_mut)
        && let Some(fields) = mark.as_object()
    {
        button.extend(fields.clone());
    }
    if let Some(obj) = body.as_object_mut() {
        obj.insert("evdevButton".into(), mark.clone());
    }
    body
}

/// MG7 E4 (plan 3.6, decision 6/7): one evdev button change from the L5 reader, on its own path,
/// never through the parent's `rt.handle` or MIDI Learn. `at_ns` is `CLOCK_MONOTONIC`, the clock
/// of the Qt samples' `tNs`. Dropped (`null`): a device not switched on, `BTN_LEFT/RIGHT/MIDDLE`
/// outside the calibrating Learn (D8, E5), an unlearned code of a keyboard-like node, and any
/// press while the window is not active (V-10).
pub fn evdev_button(s: &Session, device: &str, code: u16, down: bool, at_ns: u64, read_lag_ns: Option<u64>) -> Result<Value> {
    ensure_loaded(s);
    let prefs = s.prefs.control_surfaces.clone();
    with_ui(|ui| {
        ui.runtime.set_enabled(pointer_enabled(&prefs));
        run_due(ui, &prefs, at_ns)?;
        if ui.evdev.get(device).is_none_or(|d| !d.enabled) {
            return Ok(Value::Null);
        }
        // E5, V-34: the physical state of every code, so a swap change waits for a release
        if let Some(dev) = ui.evdev.get_mut(device) {
            dev.note_held(code, down);
        }
        if matches!(code, gesture_evdev::BTN_LEFT | gesture_evdev::BTN_RIGHT | gesture_evdev::BTN_MIDDLE) {
            // D8: only the calibrating Learn reads them, and never as a command (E5)
            if ui.mode != Mode::ButtonLearn {
                return Ok(Value::Null);
            }
            calib_evdev(ui, device, code, down, at_ns);
            if !down {
                return Ok(Value::Null);
            }
            let Some(d) = ui.evdev.get(device).cloned() else { return Ok(Value::Null) };
            ui.evdev_mark = Some(evdev_mark(ui, device, &d, code, None, read_lag_ns));
            return Ok(view(ui, &prefs));
        }
        let Some(d) = ui.evdev.get(device).filter(|d| d.enabled).cloned() else { return Ok(Value::Null) };
        let key = (device.to_string(), code);
        let (x, y) = ui.last_pos;
        let widget = ui.last_widget.clone();
        let t = at_ns.max(ui.clock);
        if !down {
            let Some(q) = ui.evdev_down.remove(&key) else { return Ok(Value::Null) };
            ui.clock = t;
            let used = device_prefs(&prefs, ui);
            let sample = PointerSampleIn {
                op: "release",
                code: Some(q),
                x,
                y,
                dx: 0,
                dy: 0,
                modifiers: ui.last_modifiers,
                t_ns: t,
                conflict: false,
                widget: &widget,
                explicit: None,
                target: &Value::Null,
                probe: false,
                claimed: false,
            };
            let body = feed(ui, &used, &sample)?;
            if ui.evdev_down.is_empty() {
                ui.active_device.clear();
            }
            let mark = evdev_mark(ui, device, &d, code, None, read_lag_ns);
            return Ok(with_mark(body, &mark));
        }
        if ui.mode == Mode::ButtonLearn {
            match ui.learn_qt {
                Some((q, t_qt)) if t_qt.abs_diff(at_ns) <= d.window.window_ns() => {
                    if let Some(dev) = ui.evdev.get_mut(device) {
                        dev.learn(code, Some((q, signed_ns(t_qt, at_ns))));
                    }
                    ui.learn_qt = None;
                }
                _ => ui.learn_ev = Some((device.to_string(), code, at_ns)),
            }
            ui.evdev_mark = Some(evdev_mark(ui, device, &d, code, None, read_lag_ns));
            return Ok(view(ui, &prefs));
        }
        if d.keyboard_like && !d.learned.contains(&code) {
            return Ok(Value::Null);
        }
        if !ui.window_active || !(ui.armed || ui.mode == Mode::ButtonTest) {
            ui.evdev_dropped = ui.evdev_dropped.saturating_add(1);
            return Ok(Value::Null);
        }
        if ui.evdev_down.contains_key(&key) {
            return Ok(Value::Null);
        }
        let q = d.qt_code(code, ui.wayland);
        let taken = ui.dedup.evdev_press_taking(q, at_ns, d.window.window_ns());
        let delta = taken.as_ref().map(|(delta, _)| *delta);
        if let Some(delta) = delta {
            note_delta(ui, q, delta);
        }
        // MG8: only the Qt copy knows the object under the pointer (`target`, plan §12)
        let target = taken.map(|(_, held)| held.target).unwrap_or(Value::Null);
        let fresh = !ui.runtime.buttons().iter().any(|button| button.pressed);
        if ui.evdev_down.is_empty() {
            ui.active_device = device.to_string();
        }
        ui.evdev_down.insert(key, q);
        ui.clock = t;
        let used = device_prefs(&prefs, ui);
        let sample = PointerSampleIn {
            op: "press",
            code: Some(q),
            x,
            y,
            dx: 0,
            dy: 0,
            modifiers: ui.last_modifiers,
            t_ns: t,
            conflict: false,
            widget: &widget,
            explicit: None,
            target: &target,
            probe: false,
            claimed: false,
        };
        let body = feed(ui, &used, &sample)?;
        if fresh {
            ui.target_open = ui.target.is_null();
        }
        let mark = evdev_mark(ui, device, &d, code, delta, read_lag_ns);
        ui.evdev_mark = Some(mark.clone());
        Ok(with_mark(body, &mark))
    })
}

/// MG7 E4: held Qt samples and Learn waits whose window ended by `now_ns` (`CLOCK_MONOTONIC`).
pub fn evdev_tick(s: &Session, now_ns: u64) -> Result<()> {
    ensure_loaded(s);
    let prefs = s.prefs.control_surfaces.clone();
    with_ui(|ui| run_due(ui, &prefs, now_ns))
}

/// MG7 E4: switch an evdev device on or off (bounded); switching off forgets nothing learned.
/// E6: `surface.gesture.evdevDevice` calls it and the `evdevDevices` sidecar entry keeps it.
pub fn evdev_set_device(device: &str, enabled: bool) -> bool {
    with_ui(|ui| {
        if !ui.evdev.contains_key(device) && ui.evdev.len() >= gesture_evdev::MAX_DEVICES {
            return false;
        }
        let d = ui.evdev.entry(device.to_string()).or_default();
        d.enabled = enabled;
        if !enabled {
            ui.evdev_down.retain(|(id, _), _| id != device);
            if ui.active_device == device {
                ui.active_device.clear();
            }
        }
        true
    })
}

/// MG7 E6 (3.8, 9.3): reads the gesture sidecar once, so the stored `evdevDevices` switches
/// apply before the first gesture command (the lane calls it; later calls read nothing).
pub fn evdev_load(s: &Session) {
    if !with_ui(|ui| ui.loaded) {
        ensure_loaded(s);
    }
}

/// MG7 E4: the devices present at the last scan, with whether each is keyboard-like.
pub fn evdev_present(present: &[(String, bool)]) {
    with_ui(|ui| {
        for (id, d) in &mut ui.evdev {
            match present.iter().find(|(p, _)| p == id) {
                Some((_, keyboard_like)) => {
                    d.connected = true;
                    d.keyboard_like = *keyboard_like;
                }
                None => d.connected = false,
            }
        }
    });
}

/// MG7 E4: the switched-on devices (only their nodes may be opened, V-10).
pub fn evdev_wanted() -> Vec<String> {
    with_ui(|ui| ui.evdev.iter().filter(|(_, d)| d.enabled).map(|(id, _)| id.clone()).collect())
}

/// MG7 E4: the reader's code gate for `device`: every code during button Learn, else the learned
/// codes (`None` when the device is unknown).
pub fn evdev_gate(device: &str) -> Option<(bool, std::collections::BTreeSet<u16>)> {
    with_ui(|ui| ui.evdev.get(device).map(|d| (ui.mode == Mode::ButtonLearn, d.learned.clone())))
}

/// MG7 E5 (8.4 (c), 6/14 levels 1–2): the desktop's values for the scanned devices; only
/// devices the engine knows are updated. A changed swap applies once nothing is held (V-34).
pub fn evdev_desktop(entries: &[DesktopInfo]) {
    with_ui(|ui| {
        for info in entries {
            if let Some(d) = ui.evdev.get_mut(&info.device) {
                d.set_desktop(info);
            }
        }
    });
}

/// MG7 E5 (8.4/4 (a)): the user's own setting for a device ("the system swaps" / "does not";
/// `None` clears it). The GUI command and the stored form come with E6/E7. `false` for an
/// unknown device.
pub fn evdev_set_swap(device: &str, swap: Option<bool>) -> bool {
    with_ui(|ui| match ui.evdev.get_mut(device) {
        Some(d) => {
            d.hand.manual = swap;
            let idle = d.held.is_empty();
            d.hand.settle(idle);
            true
        }
        None => false,
    })
}

/// MG7 E4: whether the Qt Wayland fallback table applies (the session is Wayland).
pub fn evdev_set_wayland(wayland: bool) {
    with_ui(|ui| ui.wayland = wayland);
}

fn evdev_json(ui: &UiState) -> Value {
    json!({
        "windowActive": ui.window_active,
        "wayland": ui.wayland,
        "devices": ui.evdev.iter().map(|(id, d)| d.to_json(id)).collect::<Vec<_>>(),
        "dropped": ui.evdev_dropped,
        "held": ui.dedup.held_count(),
        "last": ui.evdev_mark.clone().unwrap_or(Value::Null),
    })
}

fn deliver_if_live(ui: &mut UiState, prefs: &ControlSurfacePrefs, input: Option<SurfaceInput>, capturing: bool) -> Result<Option<Value>> {
    if capturing || ui.blocked || ui.latched || !ui.runtime.enabled() || !prefs.enabled {
        return Ok(None);
    }
    let Some(input) = input else { return Ok(None) };
    let SurfaceInput::Gesture { id, .. } = &input else { return Ok(None) };
    let context = ui.active_context.clone();
    let id = id.clone();
    let target = ui.target.clone();
    let value = crate::surface_runtime::with(|surfaces| {
        surfaces.set_gesture_target(target.clone());
        let value = ui.runtime.deliver_in(surfaces, prefs, &input, &context, Instant::now());
        surfaces.set_gesture_target(Value::Null);
        value
    })?;
    let status = value.pointer("/feedback/status").and_then(Value::as_str).unwrap_or("");
    if status == NO_TARGET {
        ui.hud_error = value.pointer("/feedback/reason").and_then(Value::as_str).unwrap_or(NO_KEYFRAME).to_string();
    }
    if status != "unbound" {
        return Ok(Some(value));
    }
    if ui.suppressed.iter().any(|row| row.id == id && row.context == context) {
        return Ok(Some(value));
    }
    let Some(command) = builtin_command(&context, &id) else { return Ok(Some(value)) };
    if !gestures_live(prefs) {
        return Ok(Some(value));
    }
    let control = ControlId::Gesture { id };
    let params = match target_params(command, Value::Null, &target) {
        Ok(params) => params,
        Err(reason) => return Ok(Some(no_target(ui, command, &context, reason))),
    };
    let emitted = crate::surface_runtime::with(|surfaces| surfaces.emit_gesture_action(gesture::POINTER_SEAT, control, command, params, &context));
    ui.runtime.note_dispatched();
    Ok(Some(emitted))
}

fn held_view(ui: &UiState, code: Option<u32>) -> ButtonView {
    let code = code.unwrap_or(0);
    ui.runtime.buttons().into_iter().find(|button| button.code == code).unwrap_or(ButtonView {
        code,
        control: ControlId::Hid { name: format!("qt-button-{code}"), usage_page: 0, usage: 0 },
        role: None,
        fresh: false,
        pressed: ui.runtime.is_pressed(code),
    })
}

fn view_with_button(ui: &UiState, prefs: &ControlSurfacePrefs, button: &ButtonView, extra: Option<(Option<Value>, usize)>) -> Value {
    let mut body = view(ui, prefs);
    if let Some(obj) = body.as_object_mut() {
        obj.insert("button".into(), button_json(ui, button));
        if let Some((delivered, hold)) = extra {
            obj.insert("hold".into(), json!(hold > 0));
            if let Some(delivered) = delivered {
                obj.insert("injected".into(), delivered);
            }
        }
    }
    body
}

fn status_of(ui: &UiState, button: Option<&ButtonView>) -> String {
    if ui.mode == Mode::ButtonTest {
        if button.is_some_and(|b| b.pressed) { "press".into() } else { "release".into() }
    } else if ui.mode == Mode::ButtonLearn || ui.mode == Mode::GestureLearn {
        "learning".into()
    } else if matches!(ui.runtime.last_outcome(), Some(Recognize::Cancelled)) {
        "cancelled".into()
    } else {
        "idle".into()
    }
}

fn view(ui: &UiState, prefs: &ControlSurfacePrefs) -> Value {
    let device = prefs.device(gesture::POINTER_SEAT);
    let templates: Vec<Value> =
        device.gestures.iter().map(|template| json!({"id": template.id, "spatial": template.spatial, "points": template.points})).collect();
    let mappings: Vec<Value> = device
        .bindings
        .iter()
        .filter_map(|binding| match &binding.control {
            ControlId::Gesture { id } => {
                Some(json!({"id": id, "command": binding.command, "context": gesture_context_key(&binding.context), "params": binding.params}))
            }
            _ => None,
        })
        .collect();
    let buttons: Vec<Value> = ui.runtime.buttons().iter().map(|button| button_json(ui, button)).collect();
    let learned: Vec<Value> = ui.runtime.learned().iter().map(|button| button_json(ui, button)).collect();
    let combinations: Vec<Value> = ui.combos.iter().map(combo_json).collect();
    let thresholds = ui.runtime.thresholds();
    let outcome = outcome_json(ui.runtime.last_outcome());
    json!({
        "enabled": pointer_enabled(prefs),
        "surfacesEnabled": prefs.enabled,
        "armed": ui.armed,
        "hand": ui.hand,
        "mirror": device.mirror_ergonomic,
        "context": ui.context,
        "activeContext": ui.active_context,
        "profiles": profiles_json(ui, prefs),
        "commandRules": command_rules(),
        "path": "qt",
        "evdevRequested": ui.evdev_requested,
        "evdevDevice": ui.evdev_device,
        // MG7 E6 [DÖNTÉS, t149u]: shown as stored, never written by `configure`
        "evdevLegacyReadOnly": true,
        "evdev": "not-opened",
        "mode": mode_name(ui.mode),
        "status": ui.status,
        "thresholds": {
            "minLengthPx": thresholds.min_length_px,
            "maxLengthPx": thresholds.max_length_px,
            "slopPx": thresholds.slop_px,
            "minMs": thresholds.min_ms,
            "maxMs": thresholds.max_ms,
            "angleMilliDeg": thresholds.angle_milli_deg,
            "holdMs": thresholds.hold_ms,
        },
        "hud": hud_json(&ui.hud),
        "hudFrame": hud_frame(ui, &device),
        "templates": templates,
        "mappings": mappings,
        "buttons": buttons,
        "learned": learned,
        "combinations": combinations,
        "wheelClaims": wheel_claims(ui),
        "buttonClaims": button_claims(ui),
        "probeCodes": probe_codes(ui),
        "comboWarnings": combo_warnings(ui),
        "outcome": outcome,
        "warning": if ui.evdev_requested { "evdev is stored and is not opened; the Qt path stays" } else { "" },
        "state": state_blob(ui, &device, pointer_enabled(prefs)),
        "evdevPath": evdev_json(ui),
    })
}

fn hud_frame(ui: &UiState, device: &DeviceSetting) -> Value {
    let outcome = ui.runtime.last_outcome();
    let hint = outcome.and_then(|item| {
        let id = match item {
            Recognize::Direction(direction) => direction.as_id(),
            Recognize::Match { id, .. } => id.as_str(),
            Recognize::None | Recognize::Cancelled => return None,
        };
        command_for(ui, device, id, &ui.active_context)
    });
    json!({
        "show": ui.hud.show,
        "trail": if ui.hud.trail && !ui.hud.reduced { ui.trail.clone() } else { Vec::<(i32, i32)>::new() },
        "direction": outcome.and_then(direction_name).unwrap_or_default(),
        "preview": outcome_json(outcome),
        "hint": hint.unwrap_or_default(),
        "cancelled": matches!(outcome, Some(Recognize::Cancelled)),
        "error": if ui.hud.error { ui.hud_error.as_str() } else { "" },
        "reduced": ui.hud.reduced,
        "contrast": ui.hud.contrast,
        "hand": ui.hand,
    })
}

fn state_blob(ui: &UiState, device: &DeviceSetting, enabled: bool) -> Value {
    json!({
        "ui": sidecar_of(ui),
        "gestures": device.gestures,
        "bindings": device.bindings.iter().filter(|binding| matches!(binding.control, ControlId::Gesture { .. })).cloned().collect::<Vec<_>>(),
        "mirror": device.mirror_ergonomic,
        "enabled": enabled,
    })
}

fn sidecar_of(ui: &UiState) -> Value {
    let names: Vec<Value> = ui.names.iter().map(|(code, name)| json!({"code": code, "name": name})).collect();
    json!({
        "format": "cfa4-gesture-ui",
        "version": 1,
        "thresholds": {
            "minLengthPx": ui.runtime.thresholds().min_length_px,
            "maxLengthPx": ui.runtime.thresholds().max_length_px,
            "slopPx": ui.runtime.thresholds().slop_px,
            "minMs": ui.runtime.thresholds().min_ms,
            "maxMs": ui.runtime.thresholds().max_ms,
            "angleMilliDeg": ui.runtime.thresholds().angle_milli_deg,
            "holdMs": ui.runtime.thresholds().hold_ms,
        },
        "hud": hud_json(&ui.hud),
        "armed": ui.armed,
        "hand": ui.hand,
        "context": ui.context,
        "evdevRequested": ui.evdev_requested,
        "evdevDevice": ui.evdev_device,
        // MG7 E6 (3.8, 9.3, t149u): additive; files without it still load
        "evdevDevices": ui.evdev.iter().map(|(id, d)| d.to_stored(id)).collect::<Vec<_>>(),
        "buttonNames": names,
        // MG6 D1: additive; files without it still load
        "learnedButtons": ui.runtime.learned_table().iter().map(|(code, n)| json!({"code": code, "role": n.saturating_add(3)})).collect::<Vec<_>>(),
        "combinations": ui.combos.iter().map(combo_json).collect::<Vec<_>>(),
        "suppressed": ui.suppressed.iter().map(|row| json!({"id": row.id, "context": row.context})).collect::<Vec<_>>(),
    })
}

fn apply_state(s: &mut Session, state: &Value) -> Result<()> {
    let ui_doc = state.get("ui").cloned().unwrap_or_else(|| state.clone());
    apply_sidecar(&ui_doc)?;
    let device = pointer_mut(&mut s.prefs.control_surfaces);
    if let Some(enabled) = state.get("enabled").and_then(Value::as_bool) {
        device.enabled = enabled;
    }
    if let Some(mirror) = state.get("mirror").and_then(Value::as_bool) {
        device.mirror_ergonomic = mirror;
    }
    if let Some(gestures) = state.get("gestures").and_then(Value::as_array) {
        device.gestures = gestures.iter().filter_map(stored_of).collect();
    }
    if let Some(bindings) = state.get("bindings").and_then(Value::as_array) {
        device.bindings.retain(|binding| !matches!(binding.control, ControlId::Gesture { .. }));
        for binding in bindings {
            if let Some(binding) = binding_of(binding) {
                device.bindings.push(binding);
            }
        }
    }
    s.prefs.control_surfaces.clamp();
    let enabled = s.prefs.control_surfaces.device(gesture::POINTER_SEAT).enabled;
    with_ui(|ui| ui.runtime.set_enabled(enabled));
    Ok(())
}

fn import_document(s: &mut Session, document: &Value) -> Result<()> {
    let format = document.get("format").and_then(Value::as_str).unwrap_or("");
    match format {
        "cfa4-gesture-bundle" => {
            let profile = document.get("profile").ok_or_else(|| bad("profile is missing"))?;
            import_profile(s, profile)?;
            if let Some(ui) = document.get("ui") {
                apply_sidecar(ui)?;
            }
            Ok(())
        }
        "cfa4-surface-profile" => import_profile(s, document),
        "cfa4-gesture-ui" => apply_sidecar(document),
        _ => Err(bad("document format is not a gesture profile")),
    }
}

fn import_profile(s: &mut Session, document: &Value) -> Result<()> {
    let device_id = crate::surface_profile::validate(document).map_err(|e| bad(&format!("{e:?}")))?;
    if device_id != gesture::POINTER_SEAT && !device_id.starts_with("pointer:") {
        return Err(bad("the file is not a pointer profile"));
    }
    let gestures: Vec<StoredGesture> =
        document.get("gestures").and_then(Value::as_array).map(|rows| rows.iter().filter_map(stored_of).collect()).unwrap_or_default();
    let bindings: Vec<Binding> =
        document.get("controls").and_then(Value::as_array).map(|rows| rows.iter().filter_map(control_binding).collect()).unwrap_or_default();
    let mirror = document.get("mirrorErgonomic").and_then(Value::as_bool).unwrap_or(false);
    let device = pointer_mut(&mut s.prefs.control_surfaces);
    device.gestures = gestures;
    device.mirror_ergonomic = mirror;
    device.bindings.retain(|binding| !matches!(binding.control, ControlId::Gesture { .. }));
    device.bindings.extend(bindings);
    s.prefs.control_surfaces.clamp();
    Ok(())
}

fn ensure_loaded(s: &Session) {
    let bytes = profile_dir(s).and_then(|dir| std::fs::read(dir.join(SIDECAR)).ok());
    with_ui(|ui| {
        if ui.loaded {
            return;
        }
        ui.loaded = true;
        if let Some(bytes) = &bytes
            && let Ok(value) = serde_json::from_slice::<Value>(bytes)
        {
            let _ = apply_sidecar_to(ui, &value);
        }
    });
}

fn pointer_enabled(prefs: &ControlSurfacePrefs) -> bool {
    prefs.devices.iter().any(|device| device.device == gesture::POINTER_SEAT && device.enabled)
}

fn apply_sidecar(document: &Value) -> Result<()> {
    with_ui(|ui| apply_sidecar_to(ui, document))
}

fn apply_sidecar_to(ui: &mut UiState, document: &Value) -> Result<()> {
    let thresholds = document.get("thresholds").map(read_thresholds).transpose()?.unwrap_or_else(default_thresholds);
    let hand = document.get("hand").and_then(Value::as_str).unwrap_or("follow");
    if !matches!(hand, "follow" | "right" | "left") {
        return Err(bad("hand is follow, right or left"));
    }
    let hand = hand.to_string();
    let context = take_context(document.get("context").and_then(Value::as_str).unwrap_or("global"))?;
    let mut names = HashMap::new();
    for row in document.get("buttonNames").and_then(Value::as_array).into_iter().flatten() {
        let Some(code) = row.get("code").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()) else { continue };
        let Some(name) = row.get("name").and_then(Value::as_str) else { continue };
        if name.chars().any(|c| c.is_control()) || name.chars().count() > MAX_NAME || names.len() >= MAX_BUTTON_NAMES {
            continue;
        }
        names.insert(code, name.to_string());
    }
    let mut combos = Vec::new();
    for row in document.get("combinations").and_then(Value::as_array).into_iter().flatten() {
        if combos.len() >= MAX_COMBOS {
            break;
        }
        let Some(combo) = combo_of(row) else { continue };
        combos.push(combo);
    }
    let mut suppressed = Vec::new();
    for row in document.get("suppressed").and_then(Value::as_array).into_iter().flatten() {
        if suppressed.len() >= MAX_COMBOS {
            break;
        }
        let Some(id) = row.get("id").and_then(Value::as_str) else { continue };
        if !gesture_id_ok(id) {
            continue;
        }
        let Ok(context) = take_context(row.get("context").and_then(Value::as_str).unwrap_or("global")) else { continue };
        suppressed.push(Suppressed { id: id.to_string(), context });
    }
    let armed = document.get("armed").and_then(Value::as_bool).unwrap_or(false);
    let evdev_requested = document.get("evdevRequested").and_then(Value::as_bool).unwrap_or(false);
    let evdev_device = document.get("evdevDevice").and_then(Value::as_str).unwrap_or("").to_string();
    let hud = document.get("hud").map(|hud| read_hud(&ui.hud, hud)).transpose()?.unwrap_or_else(|| ui.hud.clone());
    ui.runtime.set_thresholds(thresholds);
    ui.hud = hud;
    ui.hand = hand;
    ui.context = context;
    ui.names = names;
    ui.combos = combos;
    ui.suppressed = suppressed;
    ui.armed = armed;
    ui.evdev_requested = evdev_requested;
    ui.evdev_device = evdev_device;
    if let Some(rows) = document.get("learnedButtons").and_then(Value::as_array) {
        restore_learned_rows(ui, rows);
    }
    if let Some(rows) = document.get("evdevDevices").and_then(Value::as_array) {
        restore_evdev_rows(ui, rows);
    }
    Ok(())
}

/// MG7 E7 (9.2 R3): moves what the user set and learned on `old` (unplugged) to `new`; what the
/// scan knows about `new` stays. Never automatic: only the GUI's take-over sends it.
fn evdev_take_over(ui: &mut UiState, old: &str, new: &str) -> Result<()> {
    let Some(from) = ui.evdev.get(old).cloned() else { return Err(bad("unknown evdev device")) };
    if from.connected {
        return Err(bad("the old device is still plugged in"));
    }
    if !ui.evdev.contains_key(new) && ui.evdev.len() >= gesture_evdev::MAX_DEVICES {
        return Err(bad("too many evdev devices"));
    }
    let mut moved = EvdevDevice::from_stored(&from.to_stored(new)).map(|(_, d)| d).unwrap_or_default();
    if let Some(current) = ui.evdev.get(new) {
        moved.keep_runtime(current);
    }
    ui.evdev.remove(old);
    ui.evdev_down.retain(|(id, _), _| id != old && id != new);
    if ui.active_device == old || ui.active_device == new {
        ui.active_device.clear();
    }
    ui.evdev.insert(new.to_string(), moved);
    Ok(())
}

/// MG7 E7: every known evdev device as `(id, enabled, connected)`, for the device list.
pub fn evdev_known() -> Vec<(String, bool, bool)> {
    with_ui(|ui| ui.evdev.iter().map(|(id, d)| (id.clone(), d.enabled, d.connected)).collect())
}

/// MG7 E6 (3.8, 9.2 R6, 9.3): the stored evdev devices replace the known ones; what the scan
/// knows (node, keyboard-likeness, desktop) stays. A document without `evdevDevices` changes
/// nothing. Bounded by `MAX_DEVICES`.
fn restore_evdev_rows(ui: &mut UiState, rows: &[Value]) {
    let mut next = std::collections::BTreeMap::new();
    for (id, mut d) in rows.iter().filter_map(EvdevDevice::from_stored) {
        if next.len() >= gesture_evdev::MAX_DEVICES || next.contains_key(&id) {
            continue;
        }
        if let Some(old) = ui.evdev.get(&id) {
            d.keep_runtime(old);
        }
        next.insert(id, d);
    }
    ui.evdev_down.retain(|(id, _), _| next.get(id).is_some_and(|d| d.enabled));
    if !ui.active_device.is_empty() && !next.contains_key(&ui.active_device) {
        ui.active_device.clear();
    }
    ui.evdev = next;
}

/// MG6 D1: put a stored learned table back. Only called when the file has the field, so an
/// older file leaves the running table alone. Suspicious rows are skipped: not a code / role
/// pair, a fixed button, a role under 3 (left, right, middle), a code or role seen twice, and
/// anything past [`MAX_LEARNED_ROWS`].
fn restore_learned_rows(ui: &mut UiState, rows: &[Value]) {
    ui.runtime.clear_learned();
    for row in rows.iter().take(MAX_LEARNED_ROWS) {
        let Some(code) = row.get("code").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()) else { continue };
        let Some(role) = row.get("role").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()) else { continue };
        if code == 0 || role < 3 {
            continue;
        }
        let _ = ui.runtime.restore_learned(code, role - 3);
    }
}

fn store_template(s: &mut Session, template: StoredGesture) -> Result<()> {
    if !gesture_id_ok(&template.id) || template.points.is_empty() || template.points.len() > MAX_TEMPLATE_POINTS {
        return Err(bad("gesture template is not usable"));
    }
    let device = pointer_mut(&mut s.prefs.control_surfaces);
    device.gestures.retain(|known| known.id != template.id);
    device.gestures.push(template);
    s.prefs.control_surfaces.clamp();
    Ok(())
}

fn persist(s: &Session) -> Result<()> {
    let Some(dir) = profile_dir(s) else { return Ok(()) };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return Err(EngineError::Other(format!("gesture profiles: cannot create {}: {e}", dir.display())));
    }
    let prefs = &s.prefs.control_surfaces;
    let warnings = crate::surface_profile::save_all(prefs, &dir);
    if warnings.iter().any(|warning| warning.contains("pointer")) {
        return Err(EngineError::Other(warnings.join("; ")));
    }
    let body = with_ui(|ui| sidecar_of(ui));
    let bytes = serde_json::to_vec_pretty(&body).map_err(|e| EngineError::Other(e.to_string()))?;
    cfa4_format::atomic_write(&dir.join(SIDECAR), &bytes).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(())
}

fn profile_dir(s: &Session) -> Option<PathBuf> {
    s.prefs_path.as_ref().and_then(|path| path.parent()).map(crate::surface_profile::dir_for)
}

/// MG7 E6 (3.8, decision 6/10; AC-11, GDR-18): the prefs a gesture begun on `device` uses.
/// One recogniser; for the dispatch the `pointer:seat` entry carries the active device's own
/// gesture bindings, templates and mirror (the stored profile; the preferences do not change). A device without an own gesture binding or template uses the
/// seat's profile (the E5 behaviour), and so does a Qt-only button (`device` empty).
fn device_prefs(prefs: &ControlSurfacePrefs, ui: &UiState) -> ControlSurfacePrefs {
    let mut out = prefs.clone();
    let Some(own) = ui.evdev.get(&ui.active_device).and_then(|d| d.profile.as_ref()) else { return out };
    let own_bindings: Vec<Binding> = own.bindings.iter().filter(|b| matches!(b.control, ControlId::Gesture { .. })).cloned().collect();
    if own_bindings.is_empty() && own.gestures.is_empty() {
        return out;
    }
    if let Some(seat) = out.devices.iter_mut().find(|d| d.device == gesture::POINTER_SEAT) {
        seat.bindings.retain(|b| !matches!(b.control, ControlId::Gesture { .. }));
        seat.bindings.extend(own_bindings);
        if !own.gestures.is_empty() {
            seat.gestures.clone_from(&own.gestures);
        }
        seat.mirror_ergonomic = own.mirror_ergonomic;
    }
    out
}

fn pointer_mut(prefs: &mut ControlSurfacePrefs) -> &mut DeviceSetting {
    let id = gesture::POINTER_SEAT;
    if !prefs.devices.iter().any(|device| device.device == id) {
        prefs.devices.push(DeviceSetting { device: id.to_string(), enabled: false, ..DeviceSetting::default() });
    }
    let index = prefs.devices.iter().position(|device| device.device == id).unwrap_or(0);
    if index < prefs.devices.len() {
        return &mut prefs.devices[index];
    }
    prefs.devices.push(DeviceSetting { device: id.to_string(), enabled: false, ..DeviceSetting::default() });
    let last = prefs.devices.len().saturating_sub(1);
    &mut prefs.devices[last]
}

fn gesture_key_is(binding: &Binding, id: &str, context: &str) -> bool {
    matches!(&binding.control, ControlId::Gesture { id: bound } if bound == id && gesture_context_key(&binding.context) == context)
}

fn button_json(ui: &UiState, button: &ButtonView) -> Value {
    json!({
        "code": button.code,
        "role": role_name(button.role),
        "roleIndex": button.role.map(LogicalRole::index),
        "pressed": button.pressed,
        "fresh": button.fresh,
        "name": ui.names.get(&button.code).cloned().unwrap_or_default(),
        "path": "qt",
        "label": button_label(ui.hand.as_str(), button.role, ui.names.get(&button.code).map(String::as_str)),
    })
}

fn combo_json(combo: &Combo) -> Value {
    let key = combo.roles.iter().map(|role| role.to_string()).collect::<Vec<_>>().join(",");
    let mut row = json!({
        "roles": combo.roles,
        "modifiers": combo.modifiers,
        "command": combo.command,
        "context": combo.context,
        "trigger": trigger_name(combo.trigger),
        "key": format!("{key}+{}", combo.modifiers),
    });
    if let Some(obj) = row.as_object_mut() {
        if let Some(wheel) = combo.wheel {
            obj.insert("wheel".into(), json!(wheel_name(wheel)));
        }
        if !combo.gesture.is_empty() {
            obj.insert("gesture".into(), json!(combo.gesture));
        }
        if combo.timeout_ms > 0 {
            obj.insert("timeoutMs".into(), json!(combo.timeout_ms));
        }
        if combo.trigger == Trigger::Rocker {
            obj.insert("activation".into(), json!(if combo.on_release { "release" } else { "press" }));
        }
        if let Some(area) = combo.area {
            obj.insert("area".into(), json!(area_name(area)));
        }
        if !combo.params.is_null() {
            obj.insert("params".into(), combo.params.clone());
        }
    }
    row
}

fn combo_of(row: &Value) -> Option<Combo> {
    // A row without `command` is not a combination, unless it is an area selection.
    let trigger = read_trigger(row.get("trigger").and_then(Value::as_str)).ok()?;
    if trigger != Trigger::Area && row.get("command").and_then(Value::as_str).is_none() {
        return None;
    }
    read_combo(row, true).ok()
}

/// One combination from a `surface.gesture.combo` request or a sidecar row. `need_command`
/// is false for `remove`, which only needs the key.
fn read_combo(p: &Value, need_command: bool) -> Result<Combo> {
    let trigger = read_trigger(p.get("trigger").and_then(Value::as_str))?;
    let roles = match trigger {
        Trigger::Hold => read_hold_roles(p.get("roles"))?,
        Trigger::Chord | Trigger::Gesture => read_roles(p.get("roles"))?,
        Trigger::Wheel => read_role_list(p.get("roles"), 0, "a wheel takes 0 to 8 roles")?,
        Trigger::Area => read_role_list(p.get("roles"), 1, "an area selection takes 1 to 8 roles")?,
        Trigger::Rocker => read_rocker_roles(p.get("roles"))?,
    };
    let modifiers = u8_field(p, "modifiers")?;
    let context = take_context(p.get("context").and_then(Value::as_str).unwrap_or("global"))?;
    let wheel = p.get("wheel").and_then(Value::as_str).map(read_wheel).transpose()?;
    if (trigger == Trigger::Wheel) != wheel.is_some() {
        return Err(bad("a wheel trigger needs wheel up, down, left or right, and only a wheel trigger takes one"));
    }
    let gesture = p.get("gesture").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if !gesture.is_empty() && !gesture_id_ok(&gesture) {
        return Err(bad("gesture id is not usable"));
    }
    if trigger == Trigger::Gesture && gesture.is_empty() {
        return Err(bad("a multi-button gesture needs a gesture id"));
    }
    if matches!(trigger, Trigger::Chord | Trigger::Hold | Trigger::Area) && !gesture.is_empty() {
        return Err(bad("gesture belongs to a wheel, rocker or gesture trigger"));
    }
    let timeout_ms = p.get("timeoutMs").map(|_| u64_field(p, "timeoutMs")).transpose()?.unwrap_or(0);
    if timeout_ms > MAX_TIMEOUT_MS {
        return Err(bad("timeoutMs is at most 10000"));
    }
    let on_release = match p.get("activation").and_then(Value::as_str).unwrap_or("press") {
        "press" => false,
        "release" => true,
        _ => return Err(bad("activation is press or release")),
    };
    if on_release && trigger != Trigger::Rocker {
        return Err(bad("activation on release is for a rocker"));
    }
    let area = p.get("area").and_then(Value::as_str).map(read_area).transpose()?;
    if (trigger == Trigger::Area) != area.is_some() {
        return Err(bad("an area trigger needs area select, add or deselect, and only an area trigger takes one"));
    }
    let params = p.get("params").cloned().unwrap_or(Value::Null);
    if !(params.is_null() || params.is_object()) {
        return Err(bad("params is an object"));
    }
    if serde_json::to_string(&params).map_or(usize::MAX, |text| text.len()) > MAX_PARAMS_BYTES {
        return Err(bad("params are too long"));
    }
    let command = p.get("command").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if trigger == Trigger::Area {
        if !command.is_empty() {
            return Err(bad("an area selection runs no command; the panel applies it to its own selection"));
        }
    } else if need_command && !gesture_command_allowed(&command) {
        return Err(bad(crate::control_surfaces::GESTURE_COMMAND_REFUSAL));
    }
    Ok(Combo { roles, modifiers, command, context, trigger, wheel, gesture, timeout_ms, on_release, area, params })
}

fn stored_of(row: &Value) -> Option<StoredGesture> {
    let id = row.get("id").and_then(Value::as_str)?.to_string();
    if !gesture_id_ok(&id) {
        return None;
    }
    let spatial = row.get("spatial").and_then(Value::as_bool).unwrap_or(false);
    let points = read_points(row.get("points")).ok()?;
    Some(StoredGesture { id, points, spatial })
}

fn binding_of(row: &Value) -> Option<Binding> {
    control_binding(row)
}

fn control_binding(row: &Value) -> Option<Binding> {
    let control = if let Some(id) = row.get("id").and_then(Value::as_str) {
        ControlId::Gesture { id: id.to_string() }
    } else {
        serde_json::from_value(row.get("control")?.clone()).ok()?
    };
    let ControlId::Gesture { id } = &control else { return None };
    if !gesture_id_ok(id) {
        return None;
    }
    let command = row.get("command").and_then(Value::as_str)?.trim().to_string();
    if !gesture_command_allowed(&command) {
        return None;
    }
    let params = row.get("params").cloned().unwrap_or(Value::Null);
    let context = take_context(row.get("context").and_then(Value::as_str).unwrap_or("global")).ok()?;
    Some(Binding { control, command, params, context })
}

/// Spatial directions on the Timeline. Time runs left to right, so these ids are not mirrored.
const TIMELINE_PROFILE: &[(&str, &str)] = &[
    ("direction.right", "playhead.nextEdit"),
    ("direction.left", "playhead.prevEdit"),
    ("direction.up-right", "playhead.end"),
    ("direction.down-left", "playhead.start"),
    ("direction.up", "playback.forward"),
    ("direction.down", "playback.reverse"),
    ("direction.up-left", "playback.toggle"),
    ("direction.down-right", "playback.stop"),
];

/// Media Browser commands a gesture may run since MG0 decision 6 was amended (V-19, option C,
/// István Horváth, 2026-11-29). The Media Browser context has no built-in map: the user binds them.
const MEDIA_BROWSER_COMMANDS: &[&str] =
    &["mediaBrowser.navigate", "mediaBrowser.select", "mediaBrowser.openInSource", "mediaBrowser.favorite", "mediaBrowser.import"];

/// What a gesture may run, for the editor's command lists: the namespaces of MG0 decision 6 and
/// the exact ids of its V-19 amendment (option C, István Horváth, 2026-11-29).
fn command_rules() -> Value {
    json!({
        "namespaces": ["playback", "playhead", "window"],
        "targeted": crate::control_surfaces::GESTURE_TARGETED_COMMANDS,
        "free": crate::control_surfaces::GESTURE_FREE_COMMANDS,
        "amendment": "MG0 decision 6, V-19 option C, 2026-11-29",
    })
}

/// Effects and VFX contexts (plan §19). No built-in map: an effect is applied only by a mapping the
/// user made (`effects.apply` needs its `effect` parameter there).
/// MG8 [DÖNTÉS 3, 4, 7, t155u]: `playhead.set` takes its time from a keyframe under the pointer;
/// the keyframe navigation takes its clip.
const EFFECTS_COMMANDS: &[&str] = &[
    "effects.apply",
    "effects.remove",
    "window.panel.Effects",
    "window.panel.EffectControls",
    "playhead.set",
    "playhead.nextKeyframe",
    "playhead.prevKeyframe",
];

/// MG8: commands the Timeline offers beside its built-in map, for a target under the pointer
/// (a Volume or track automation keyframe gives `playhead.set` its time; a clip or a clip's key
/// gives the keyframe navigation its clip).
const TIMELINE_COMMANDS: &[&str] = &["playhead.set", "playhead.nextKeyframe", "playhead.prevKeyframe"];

/// Audio context (plan §20). No built-in map. MIDI stays the main path for faders and knobs.
const AUDIO_COMMANDS: &[&str] = &[
    "timeline.toggleMuteTargetedAudio",
    "timeline.toggleSoloTargetedAudio",
    "audio.toggleScrubbing",
    "window.panel.AudioTrackMixer",
    "window.panel.AudioClipMixer",
    "playhead.set",
    "playhead.nextKeyframe",
    "playhead.prevKeyframe",
];

/// MG10 [DÖNTÉS 7, t163u]: the Project context (the Project panel, its bin tabs and windows). No
/// built-in map: `source.open` takes the project item under the pointer (`projectItem`).
const PROJECT_COMMANDS: &[&str] = &["source.open", "window.panel.Project"];

/// MG11 [DÖNTÉS 12] (István, 2026-12-10): the Text context (the Text panel). No built-in map:
/// `playhead.set` takes the caption (`caption`) or graphics clip (`timelineClip`) under the
/// pointer ([DÖNTÉS 10, 11]). No new V-19 command.
const TEXT_COMMANDS: &[&str] = &["playhead.set", "window.panel.Text"];

fn take_context(context: &str) -> Result<String> {
    let canonical = canonical_context(context);
    if canonical != "global" && !gesture_id_ok(&canonical) {
        return Err(bad("context is not usable"));
    }
    Ok(canonical)
}

fn canonical_context(context: &str) -> String {
    let key = gesture_context_key(context.trim());
    match key.to_ascii_lowercase().as_str() {
        "timeline" => "Timeline".into(),
        "mediabrowser" | "media-browser" | "media browser" => "MediaBrowser".into(),
        "effects" | "effect controls" | "effectcontrols" => "Effects".into(),
        "vfx" => "VFX".into(),
        "audio" => "Audio".into(),
        // MG10 [DÖNTÉS 7, t163u]
        "project" => "Project".into(),
        // MG11 [DÖNTÉS 12]
        "text" => "Text".into(),
        _ => key.to_string(),
    }
}

fn builtin_command<'a>(context: &str, id: &str) -> Option<&'a str> {
    if context != "Timeline" {
        return None;
    }
    TIMELINE_PROFILE.iter().find(|(gesture, _)| *gesture == id).map(|(_, command)| *command)
}

fn gestures_live(prefs: &ControlSurfacePrefs) -> bool {
    prefs.enabled && prefs.devices.iter().any(|device| device.device == gesture::POINTER_SEAT && device.enabled)
}

/// The key of a combination: everything but the command, its params and its timing.
fn same_combo(combo: &Combo, other: &Combo) -> bool {
    combo.roles == other.roles
        && combo.modifiers == other.modifiers
        && combo.context == other.context
        && combo.trigger == other.trigger
        && combo.wheel == other.wheel
        && combo.gesture == other.gesture
        && combo.area == other.area
}

fn read_trigger(value: Option<&str>) -> Result<Trigger> {
    match value.unwrap_or("chord") {
        "chord" => Ok(Trigger::Chord),
        "hold" => Ok(Trigger::Hold),
        "wheel" => Ok(Trigger::Wheel),
        "rocker" => Ok(Trigger::Rocker),
        "gesture" => Ok(Trigger::Gesture),
        "area" => Ok(Trigger::Area),
        _ => Err(bad("trigger is chord, hold, wheel, rocker, gesture or area")),
    }
}

fn trigger_name(trigger: Trigger) -> &'static str {
    match trigger {
        Trigger::Chord => "chord",
        Trigger::Hold => "hold",
        Trigger::Wheel => "wheel",
        Trigger::Rocker => "rocker",
        Trigger::Gesture => "gesture",
        Trigger::Area => "area",
    }
}

fn read_wheel(value: &str) -> Result<WheelDir> {
    match value {
        "up" => Ok(WheelDir::Up),
        "down" => Ok(WheelDir::Down),
        "left" => Ok(WheelDir::Left),
        "right" => Ok(WheelDir::Right),
        _ => Err(bad("wheel is up, down, left or right")),
    }
}

fn wheel_name(wheel: WheelDir) -> &'static str {
    match wheel {
        WheelDir::Up => "up",
        WheelDir::Down => "down",
        WheelDir::Left => "left",
        WheelDir::Right => "right",
    }
}

fn read_area(value: &str) -> Result<AreaOp> {
    match value {
        "select" => Ok(AreaOp::Select),
        "add" => Ok(AreaOp::Add),
        "deselect" => Ok(AreaOp::Deselect),
        _ => Err(bad("area is select, add or deselect")),
    }
}

fn area_name(area: AreaOp) -> &'static str {
    match area {
        AreaOp::Select => "select",
        AreaOp::Add => "add",
        AreaOp::Deselect => "deselect",
    }
}

fn suppress(ui: &mut UiState, id: &str, context: &str) {
    if ui.suppressed.iter().any(|row| row.id == id && row.context == context) {
        return;
    }
    if ui.suppressed.len() >= MAX_COMBOS {
        return;
    }
    ui.suppressed.push(Suppressed { id: id.to_string(), context: context.to_string() });
}

fn context_configured(ui: &UiState, prefs: &ControlSurfacePrefs, context: &str) -> bool {
    if context.is_empty() {
        return false;
    }
    if ui.combos.iter().any(|combo| combo.context == context) || ui.suppressed.iter().any(|row| row.context == context) {
        return true;
    }
    let device = prefs.device(gesture::POINTER_SEAT);
    device.bindings.iter().any(|binding| matches!(&binding.control, ControlId::Gesture { .. } if gesture_context_key(&binding.context) == context))
}

fn module_of(widget: &str) -> Option<&'static str> {
    let widget = widget.trim();
    if widget == "panel.Timeline" || widget.starts_with("timeline.") || widget.starts_with("panel.menu.Timeline") {
        return Some("Timeline");
    }
    if widget == "panel.MediaBrowser" || widget.starts_with("mediaBrowser.") || widget.starts_with("panel.menu.MediaBrowser") {
        return Some("MediaBrowser");
    }
    // MG5 (plan §19): the Effects panel and Effect Controls. The Qt GUI has no separate VFX
    // panel, so `VFX` is a context the user names; no widget resolves to it.
    if ["panel.Effects", "panel.EffectControls"].contains(&widget) || widget.starts_with("effects.") || widget.starts_with("effectControls.") {
        return Some("Effects");
    }
    // MG5 (plan §20): the mixers, the meters and Essential Sound.
    if ["panel.AudioTrackMixer", "panel.AudioClipMixer", "panel.AudioMeters", "panel.EssentialSound"].contains(&widget)
        || widget.starts_with("mixer.")
        || widget.starts_with("clipMixer.")
        || widget.starts_with("essentialSound.")
    {
        return Some("Audio");
    }
    // MG10 [DÖNTÉS 7, t163u]: the Project panel, its views and its bin tabs and windows
    // (`projectBin.<k>.*`). `panel.ProjectNotes` is another panel.
    if widget == "panel.Project" || widget.starts_with("project.") || widget.starts_with("projectBin.") {
        return Some("Project");
    }
    // MG11 [DÖNTÉS 12]: the Text panel and its tabs, lists and fields (`text.*`).
    if widget == "panel.Text" || widget.starts_with("text.") {
        return Some("Text");
    }
    None
}

fn resolve_context(ui: &UiState, prefs: &ControlSurfacePrefs, widget: &str, explicit: Option<&str>) -> String {
    if let Some(explicit) = explicit
        && let Ok(context) = take_context(explicit)
    {
        return context;
    }
    let widget = widget.trim();
    if context_configured(ui, prefs, widget)
        && let Ok(context) = take_context(widget)
    {
        return context;
    }
    if let Some(module) = module_of(widget) {
        return module.to_string();
    }
    if widget.is_empty() { ui.context.clone() } else { "global".into() }
}

fn begin_sample(ui: &mut UiState, prefs: &ControlSurfacePrefs, conflict: bool, widget: &str, explicit: Option<&str>) {
    if conflict {
        ui.blocked = true;
    }
    ui.active_context = resolve_context(ui, prefs, widget, explicit);
}

fn finish_flags(ui: &mut UiState) {
    if !ui.runtime.buttons().iter().any(|button| button.pressed) {
        ui.blocked = false;
        ui.latched = false;
        ui.fired_chords.clear();
        ui.hold_sent.clear();
        ui.press_log.clear();
        ui.stroke_roles.clear();
        ui.rocker_pending = None;
        ui.pending_chord = None;
        ui.target = Value::Null;
        ui.gui_owned.clear();
        return;
    }
    let down = ui.runtime.combination().roles;
    ui.hold_sent.retain(|role| down.contains(role));
}

fn command_for(ui: &UiState, device: &DeviceSetting, id: &str, context: &str) -> Option<String> {
    if ui.suppressed.iter().any(|row| row.id == id && row.context == context) {
        return None;
    }
    if let Some(binding) = device.bindings.iter().find(|binding| gesture_key_is(binding, id, context)) {
        return Some(binding.command.clone());
    }
    builtin_command(context, id).map(str::to_string)
}

fn profiles_json(ui: &UiState, prefs: &ControlSurfacePrefs) -> Vec<Value> {
    let device = prefs.device(gesture::POINTER_SEAT);
    let timeline: Vec<Value> = TIMELINE_PROFILE
        .iter()
        .map(|(id, builtin)| {
            let source = if ui.suppressed.iter().any(|row| row.id == *id && row.context == "Timeline") {
                "off"
            } else if device.bindings.iter().any(|binding| gesture_key_is(binding, id, "Timeline")) {
                "user"
            } else {
                "builtin"
            };
            json!({"id": id, "command": command_for(ui, &device, id, "Timeline").unwrap_or_default(), "context": "Timeline", "source": source, "builtinCommand": builtin})
        })
        .collect();
    vec![
        json!({"context": "Timeline", "panel": "Timeline", "builtin": true, "mappings": timeline, "commands": TIMELINE_COMMANDS}),
        json!({"context": "MediaBrowser", "panel": "Media Browser", "builtin": true, "mappings": [], "commands": MEDIA_BROWSER_COMMANDS}),
        json!({"context": "Effects", "panel": "Effects", "builtin": true, "mappings": [], "commands": EFFECTS_COMMANDS}),
        json!({"context": "VFX", "panel": "", "builtin": true, "mappings": [], "commands": EFFECTS_COMMANDS}),
        json!({"context": "Audio", "panel": "Audio Track Mixer", "builtin": true, "mappings": [], "commands": AUDIO_COMMANDS}),
        json!({"context": "Project", "panel": "Project", "builtin": true, "mappings": [], "commands": PROJECT_COMMANDS}),
        json!({"context": "Text", "panel": "Text", "builtin": true, "mappings": [], "commands": TEXT_COMMANDS}),
    ]
}

fn dispatch_buttons(ui: &mut UiState, prefs: &ControlSurfacePrefs, capturing: bool) -> Result<Option<Value>> {
    if capturing || ui.blocked || !ui.runtime.enabled() || !prefs.enabled || ui.runtime.moved_past_slop() {
        return Ok(None);
    }
    let live = ui.runtime.combination();
    let chord = if live.roles.len() >= 2 { find_combo(ui, &live.roles, live.modifiers, Trigger::Chord) } else { None };
    if let Some(combo) = chord {
        let key = chord_key(&combo);
        if !ui.fired_chords.iter().any(|fired| fired == &key) {
            if has_gesture_combos(ui, &live.roles, live.modifiers) {
                // MG5: the same roles also draw a multi-button gesture. The chord waits for a
                // release without travel (see `feed`, release), so one press is never both.
                ui.pending_chord = Some(combo);
                return Ok(None);
            }
            ui.fired_chords.push(key);
            ui.latched = true;
            return Ok(Some(emit_combo(ui, combo)));
        }
    }
    let held = ui.runtime.held_roles();
    if held.len() == 1 && live.roles == held {
        let role = held[0];
        // a GUI button taken by the window is never a hold on its own
        let hold = if ui.hold_sent.contains(&role) || ui.gui_owned.contains(&role) { None } else { find_combo(ui, &held, live.modifiers, Trigger::Hold) };
        if let Some(combo) = hold {
            ui.hold_sent.push(role);
            ui.latched = true;
            return Ok(Some(emit_combo(ui, combo)));
        }
    }
    Ok(None)
}

fn find_combo(ui: &UiState, roles: &[u32], modifiers: u8, trigger: Trigger) -> Option<Combo> {
    let context = ui.active_context.as_str();
    ui.combos.iter().find(|combo| combo.trigger == trigger && combo.roles == roles && combo.modifiers == modifiers && combo.context == context).cloned()
}

fn chord_key(combo: &Combo) -> String {
    chord_key_of(&combo.context, combo.trigger, &combo.roles, combo.modifiers)
}

fn chord_key_of(context: &str, trigger: Trigger, roles: &[u32], modifiers: u8) -> String {
    let roles = roles.iter().map(|role| role.to_string()).collect::<Vec<_>>().join(".");
    format!("{context}:{}:{roles}:{modifiers}", trigger_name(trigger))
}

fn emit_combo(ui: &mut UiState, combo: Combo) -> Value {
    let control = ControlId::Gesture { id: combo_control_id(&combo) };
    let context = combo.context.clone();
    let command = combo.command.clone();
    let params = match target_params(&command, combo.params.clone(), &ui.target) {
        Ok(params) => params,
        Err(reason) => return no_target(ui, &command, &context, reason),
    };
    let value = crate::surface_runtime::with(|surfaces| surfaces.emit_gesture_action(gesture::POINTER_SEAT, control, &command, params, &context));
    ui.runtime.note_dispatched();
    value
}

fn combo_control_id(combo: &Combo) -> String {
    let roles = combo.roles.iter().map(|role| role.to_string()).collect::<Vec<_>>().join(".");
    let mut id = format!("{}.{roles}.m{}", trigger_name(combo.trigger), combo.modifiers);
    if let Some(wheel) = combo.wheel {
        id.push('.');
        id.push_str(wheel_name(wheel));
    }
    if !combo.gesture.is_empty() {
        id.push('.');
        id.push_str(&combo.gesture);
    }
    id
}

/// One button press into the runtime: the MG3/MG4 press path, plus the MG5 sequence state.
/// `gui` marks a GUI button the window took for a combination.
fn press_one(
    ui: &mut UiState,
    prefs: &ControlSurfacePrefs,
    capturing: bool,
    press: &PendingPress,
    modifiers: u8,
    gui: bool,
) -> Result<(ButtonView, Option<Value>)> {
    ui.runtime.set_modifiers(modifiers);
    let fresh_sequence = !ui.runtime.buttons().iter().any(|button| button.pressed);
    let view = ui.runtime.press(press.code, press.t_ns);
    if fresh_sequence {
        ui.press_log.clear();
        ui.stroke_roles.clear();
        ui.rocker_pending = None;
        ui.pending_chord = None;
        ui.gui_owned.clear();
        ui.target = press.target.clone();
        ui.target_open = false;
        ui.hud_error.clear();
    }
    if let Some(role) = view.role.map(LogicalRole::index) {
        if gui && !ui.gui_owned.contains(&role) {
            ui.gui_owned.push(role);
        }
        if !ui.press_log.iter().any(|(logged, _)| *logged == role) {
            ui.press_log.push((role, press.t_ns));
            if !ui.stroke_roles.contains(&role) {
                ui.stroke_roles.push(role);
                ui.stroke_roles.sort_unstable();
            }
        }
    }
    if ui.mode == Mode::GestureLearn {
        ui.learn_down = true;
        ui.learn_points.clear();
        ui.learn_points.push((press.x, press.y));
    }
    ui.trail.clear();
    ui.trail.push((press.x, press.y));
    ui.status = status_of(ui, Some(&view));
    let rocker = rocker_on_press(ui, prefs, capturing)?;
    let delivered = if rocker.is_some() || ui.rocker_pending.is_some() { rocker } else { dispatch_buttons(ui, prefs, capturing)? };
    Ok((view, delivered))
}

/// Can `combo` run when `role` is pressed now, with `held` down? Only combinations of two or
/// more roles without modifiers (the window sends none) claim a press.
fn completes(combo: &Combo, held: &[u32], role: u32) -> bool {
    if combo.modifiers != 0 || combo.roles.len() < 2 || held.contains(&role) {
        return false;
    }
    match combo.trigger {
        Trigger::Rocker => combo.roles[1] == role && held.contains(&combo.roles[0]),
        Trigger::Chord | Trigger::Gesture | Trigger::Area => {
            let mut wanted: Vec<u32> = held.to_vec();
            wanted.push(role);
            wanted.sort_unstable();
            wanted == combo.roles
        }
        Trigger::Hold | Trigger::Wheel => false,
    }
}

/// MG5 §2.10 exception (István, 2026-12-01; V-12): the Qt codes whose next press completes a
/// combination in the active context, with the buttons down now and a waiting primary press.
/// The window takes such a press of a GUI button from the GUI; any other press stays the GUI's.
fn button_claims(ui: &UiState) -> Vec<u32> {
    let mut held = ui.runtime.combination().roles;
    if ui.pending_primary.is_some() && !held.contains(&0) {
        held.push(0);
        held.sort_unstable();
    }
    if held.is_empty() {
        return Vec::new();
    }
    let context = ui.active_context.as_str();
    let mut candidates: Vec<(u32, u32)> = GUI_BUTTONS.to_vec();
    candidates.extend(ui.runtime.buttons().iter().filter_map(|button| button.role.map(|role| (button.code, role.index()))));
    let mut claims: Vec<u32> = candidates
        .into_iter()
        .filter(|(_, role)| ui.combos.iter().any(|combo| combo.context == context && completes(combo, &held, *role)))
        .map(|(code, _)| code)
        .collect();
    claims.sort_unstable();
    claims.dedup();
    claims
}

/// Qt codes the window reports as a waiting press: the primary, when some combination of two
/// or more roles can start with it. Any context: the press itself changes nothing.
fn probe_codes(ui: &UiState) -> Vec<u32> {
    let starts = ui.combos.iter().any(|combo| {
        combo.modifiers == 0
            && combo.roles.len() >= 2
            && match combo.trigger {
                Trigger::Rocker => combo.roles[0] == 0,
                Trigger::Chord | Trigger::Gesture | Trigger::Area => combo.roles.contains(&0),
                Trigger::Hold | Trigger::Wheel => false,
            }
    });
    if starts { vec![1] } else { Vec::new() }
}

fn timeout_ns(timeout_ms: u64, default_ms: u64) -> u64 {
    let ms = if timeout_ms == 0 { default_ms } else { timeout_ms };
    ms.saturating_mul(1_000_000)
}

/// MG5 rocker (plan §11): the role just pressed is the second button, and a role still down
/// that was pressed before it, within the timeout, is the first. A rocker takes the chord on
/// the same roles: the chord does not fire after it.
fn rocker_on_press(ui: &mut UiState, prefs: &ControlSurfacePrefs, capturing: bool) -> Result<Option<Value>> {
    if capturing || ui.blocked || ui.latched || !ui.runtime.enabled() || !prefs.enabled {
        return Ok(None);
    }
    let Some(&(second, pressed_at)) = ui.press_log.last() else { return Ok(None) };
    let live = ui.runtime.combination();
    let templates = crate::gesture_runtime::templates_from_profile(prefs);
    let drawn = ui.runtime.peek(&templates);
    let moved = ui.runtime.moved_past_slop();
    let context = ui.active_context.clone();
    let found = ui.press_log.iter().rev().skip(1).filter(|(first, _)| live.roles.contains(first)).find_map(|&(first, first_at)| {
        ui.combos
            .iter()
            .find(|combo| {
                combo.trigger == Trigger::Rocker
                    && combo.roles == [first, second]
                    && combo.modifiers == live.modifiers
                    && combo.context == context
                    && pressed_at.saturating_sub(first_at) <= timeout_ns(combo.timeout_ms, DEFAULT_ROCKER_MS)
                    && if combo.gesture.is_empty() { !moved } else { drawn.as_deref() == Some(combo.gesture.as_str()) }
            })
            .cloned()
    });
    let Some(combo) = found else { return Ok(None) };
    ui.latched = true;
    ui.fired_chords.push(chord_key_of(&context, Trigger::Chord, &live.roles, live.modifiers));
    if combo.on_release {
        ui.rocker_pending = Some((combo, second));
        ui.status = "rocker".into();
        return Ok(None);
    }
    Ok(Some(emit_combo(ui, combo)))
}

struct StrokeEnd {
    moved: bool,
    finished: bool,
    x: i32,
    y: i32,
    t_ns: u64,
}

/// The last role-button of a stroke is up. In order: an area selection (MG5, plan §13), a
/// multi-button gesture (MG5), then the MG3/MG4 single gesture path. Returns the dispatched
/// action and the area instruction for Qt.
fn finish_stroke(
    ui: &mut UiState,
    prefs: &ControlSurfacePrefs,
    input: Option<SurfaceInput>,
    capturing: bool,
    end: &StrokeEnd,
) -> Result<(Option<Value>, Option<Value>)> {
    if !end.finished {
        return Ok((None, None));
    }
    let all_gui = !ui.stroke_roles.is_empty() && ui.stroke_roles.iter().all(|role| ui.gui_owned.contains(role));
    if !capturing
        && !all_gui
        && let Some(SurfaceInput::Gesture { id, .. }) = &input
    {
        ui.last_gesture = Some((id.clone(), end.t_ns));
    }
    let roles = ui.stroke_roles.clone();
    let modifiers = ui.runtime.combination().modifiers;
    let live = !capturing && !ui.blocked && ui.runtime.enabled() && prefs.enabled;
    if live
        && end.moved
        && let Some(combo) = find_combo(ui, &roles, modifiers, Trigger::Area)
    {
        let from = ui.trail.first().copied().unwrap_or((end.x, end.y));
        ui.status = "area".into();
        let op = area_name(combo.area.unwrap_or(AreaOp::Select));
        return Ok((None, Some(json!({"op": op, "context": combo.context, "from": [from.0, from.1], "to": [end.x, end.y]}))));
    }
    if roles.len() >= 2 && has_gesture_combos(ui, &roles, modifiers) {
        // These roles have multi-button gestures: only those run. No fallback to the single
        // gesture binding, so the same stroke never means two things.
        let Some(SurfaceInput::Gesture { id, .. }) = &input else { return Ok((None, None)) };
        if !live {
            return Ok((None, None));
        }
        let context = ui.active_context.clone();
        let found = ui
            .combos
            .iter()
            .find(|combo| {
                combo.trigger == Trigger::Gesture && combo.roles == roles && combo.modifiers == modifiers && combo.context == context && combo.gesture == *id
            })
            .cloned();
        return Ok((found.map(|combo| emit_combo(ui, combo)), None));
    }
    if all_gui {
        // only GUI buttons: a combination, never a single gesture binding (§2.10, V-12)
        return Ok((None, None));
    }
    Ok((deliver_if_live(ui, prefs, input, capturing)?, None))
}

fn has_gesture_combos(ui: &UiState, roles: &[u32], modifiers: u8) -> bool {
    let context = ui.active_context.as_str();
    ui.combos.iter().any(|combo| combo.trigger == Trigger::Gesture && combo.roles == roles && combo.modifiers == modifiers && combo.context == context)
}

/// Whole wheel steps in this sample. The dominant axis wins; a change of direction drops the
/// remainder, so a reversed flick does not fire a step the old way.
fn wheel_steps(ui: &mut UiState, dx: i32, dy: i32) -> (Option<WheelDir>, u32) {
    let vertical = dy.unsigned_abs() >= dx.unsigned_abs();
    let delta = if vertical { dy } else { dx };
    if delta == 0 {
        return (None, 0);
    }
    let (acc, other) = if vertical { (&mut ui.wheel_acc.1, &mut ui.wheel_acc.0) } else { (&mut ui.wheel_acc.0, &mut ui.wheel_acc.1) };
    *other = 0;
    if *acc != 0 && (*acc > 0) != (delta > 0) {
        *acc = 0;
    }
    *acc = acc.saturating_add(delta);
    let steps = *acc / WHEEL_STEP;
    *acc -= steps * WHEEL_STEP;
    let direction = match (vertical, delta > 0) {
        (true, true) => WheelDir::Up,
        (true, false) => WheelDir::Down,
        (false, true) => WheelDir::Left,
        (false, false) => WheelDir::Right,
    };
    (Some(direction), steps.unsigned_abs().min(MAX_WHEEL_STEPS))
}

/// A wheel combination for these roles and modifiers. One that names the gesture just drawn,
/// within its timeout, wins over a plain one.
fn find_wheel(ui: &UiState, roles: &[u32], modifiers: u8, direction: WheelDir, t_ns: u64) -> Option<Combo> {
    let context = ui.active_context.as_str();
    let mut plain = None;
    for combo in ui.combos.iter().filter(|combo| {
        combo.trigger == Trigger::Wheel && combo.roles == roles && combo.modifiers == modifiers && combo.context == context && combo.wheel == Some(direction)
    }) {
        if combo.gesture.is_empty() {
            plain.get_or_insert(combo);
            continue;
        }
        if let Some((id, at)) = ui.last_gesture.as_ref()
            && *id == combo.gesture
            && t_ns.saturating_sub(*at) <= timeout_ns(combo.timeout_ms, DEFAULT_SEQUENCE_MS)
        {
            return Some(combo.clone());
        }
    }
    plain.cloned()
}

/// Modifier values for which the held roles have a wheel combination in the active context.
/// Qt takes a wheel event from the GUI only when its modifiers are in this list.
fn wheel_claims(ui: &UiState) -> Vec<u8> {
    let held = ui.runtime.combination();
    // the window wheel needs a gesture button: a GUI button the window took does not count
    if held.roles.is_empty() || held.roles.iter().any(|role| ui.gui_owned.contains(role)) {
        return Vec::new();
    }
    let context = ui.active_context.as_str();
    let mut claims: Vec<u8> = ui
        .combos
        .iter()
        .filter(|combo| combo.trigger == Trigger::Wheel && combo.roles == held.roles && combo.context == context)
        .map(|combo| combo.modifiers)
        .collect();
    claims.sort_unstable();
    claims.dedup();
    claims
}

fn combo_warnings(ui: &UiState) -> Vec<Value> {
    // MG7 E5 (plan 4, 6/14): connected evdev devices whose middle-button emulation is on
    let emulating: Vec<&String> = ui.evdev.iter().filter(|(_, d)| d.connected && d.middle.active() == Some(true)).map(|(id, _)| id).collect();
    ui.combos
        .iter()
        .filter_map(|combo| {
            let base = combo_warning(combo);
            let left_right = matches!(combo.trigger, Trigger::Rocker | Trigger::Chord) && combo.roles.contains(&0) && combo.roles.contains(&1);
            let concrete = left_right && !emulating.is_empty() && base.as_deref().is_none_or(|w| w.starts_with("V-14"));
            let warning = if concrete { Some(middle_emulation_warning(&emulating)) } else { base }?;
            let mut row = json!({"key": combo_control_id(combo), "context": combo.context, "warning": warning});
            if concrete && let Some(obj) = row.as_object_mut() {
                obj.insert("middleEmulation".into(), json!(emulating));
            }
            Some(row)
        })
        .collect()
}

/// MG7 E5 (plan 4, 6/14): the V-14 text when a mouse's middle emulation is known to be on.
fn middle_emulation_warning(devices: &[&String]) -> String {
    let names: Vec<&str> = devices.iter().map(|d| d.as_str()).collect();
    format!(
        "V-14: middle-button emulation is active on this mouse ({}): the system turns a primary + secondary rocker or two-button combination into a middle click. Switch it off in System Settings ▸ Mouse, or use an extra button",
        names.join(", ")
    )
}

/// GUI conflicts of a combination (plan §10 V-12, §11 V-14), in the style of the shortcut
/// editor's conflict list. A warning does not refuse the combination.
fn combo_warning(combo: &Combo) -> Option<String> {
    const EDITOR_ONLY: &str = "V-12: the window leaves this button's own press to the GUI (its click, its menu, the middle-button tab close). This runs only in the stroke editor; use a learned button in the window";
    let gui_roles: Vec<u32> = combo.roles.iter().copied().filter(|role| *role <= 2).collect();
    // §2.10 (István, 2026-12-01): in the window a GUI button can be the second button of a
    // combination; the first press must be the primary (it waits) or a learned button.
    let window_start = match combo.trigger {
        Trigger::Rocker => combo.roles.first().is_some_and(|first| *first == 0 || *first > 2),
        _ => combo.roles.iter().any(|role| *role == 0 || *role > 2),
    };
    match combo.trigger {
        Trigger::Wheel if combo.roles.is_empty() => Some(format!(
            "V-12: the wheel without a gesture button {} in the GUI. Only the stroke editor sends it; the window keeps the GUI's wheel",
            wheel_gui_use(&combo.context, combo.modifiers)
        )),
        Trigger::Area if combo.roles == [0] => {
            Some("a primary-button drag is the panel's own rubber-band selection. It runs only in the stroke editor; the window path leaves the primary button to the GUI".into())
        }
        _ if gui_roles.is_empty() => None,
        Trigger::Wheel | Trigger::Hold => Some(EDITOR_ONLY.into()),
        _ if combo.roles.len() < 2 || combo.modifiers != 0 || !window_start => Some(EDITOR_ONLY.into()),
        Trigger::Rocker if combo.roles.contains(&0) && combo.roles.contains(&1) => Some(
            "V-14: the system's middle-button emulation can turn a primary + secondary rocker into a middle click. In the window (§2.10, 2026-12-01) the primary waits and the secondary press is taken from the GUI only for this rocker"
                .into(),
        ),
        _ => None,
    }
}

fn wheel_gui_use(context: &str, modifiers: u8) -> &'static str {
    let zoom = modifiers & (gesture::MOD_CTRL | gesture::MOD_ALT) != 0;
    match context {
        "Timeline" if modifiers == 0 => "scrolls the Timeline",
        "Timeline" if zoom => "zooms the Timeline",
        "Timeline" if modifiers & gesture::MOD_SHIFT != 0 => "scrolls the Timeline tracks",
        _ if modifiers == 0 => "scrolls the panel under the pointer",
        _ => "may be used by the panel under the pointer",
    }
}

/// MG8 [DÖNTÉS 9, t155u]: the HUD error when a binding needs a keyframe target and none is valid.
pub(crate) const NO_KEYFRAME: &str = "No keyframe under the pointer";
/// MG9 [DÖNTÉS 11, t159u]: `playhead.set` without a position and no target that gives a time
/// (nothing under the pointer, a media asset, a catalog effect, or the object is gone).
pub(crate) const NOTHING_TO_JUMP: &str = "Nothing to jump to under the pointer";
/// MG9 [DÖNTÉS 6, 11, t159u]: `effects.apply` without an `effect` and no catalog effect under the
/// pointer.
pub(crate) const NO_EFFECT: &str = "No effect under the pointer";
/// MG10 [DÖNTÉS 8, t163u]: `source.open` without an `item` (or `clip`) and no project item under
/// the pointer (nothing there, a bin, empty space, or the item is gone).
pub(crate) const NO_PROJECT_ITEM: &str = "No project item under the pointer";
/// MG11 [DÖNTÉS 4, 5] (István, 2026-12-10): `effects.toggleEnabled` without a `clip` and no applied
/// effect under the pointer (nothing there, another object, or the clip, the index or the effect
/// id no longer match).
pub(crate) const NO_APPLIED_EFFECT: &str = "No applied effect under the pointer";
/// MG8: the feedback status of a gesture that ran nothing because its target is missing.
pub(crate) const NO_TARGET: &str = "noTarget";
/// MG8 [DÖNTÉS 4, t155u]: limits of a keyframe target (R2.4).
const MAX_TARGET_ID: usize = 64;
const MAX_TARGET_INDEX: u64 = 4_096;
const MAX_TARGET_TIME: i64 = 1 << 62;
/// `playhead.set` parameters that name a position; a binding with one runs unchanged.
const PLAYHEAD_POSITION: [&str; 4] = ["time", "frame", "seconds", "timecode"];

/// MG5 context-aware drag (plan §12): the object under the pointer when the sequence started
/// fills the parameter the command needs, when the mapping does not set it. A media asset (Media
/// Browser), a timeline clip and, since MG8, a keyframe (`keyframe`, `trackKeyframe`).
///
/// MG8 [DÖNTÉS 4, 5, 9, t155u]: `playhead.set` without a position takes the keyframe's timeline
/// time (`at`, found by [`resolve_target`]); without a valid keyframe it is `Err(NO_KEYFRAME)` and
/// nothing is sent. A keyframe on a clip gives that clip to `effects.apply` / `effects.remove`.
///
/// MG9 [DÖNTÉS 4, 5, 6, 11, t159u]: `playhead.set` without a position also takes the start of a
/// transition, a caption or a timeline clip (`at`, found by [`resolve_target`]); without any time
/// it is `Err(NOTHING_TO_JUMP)` (the keyframe kinds keep `NO_KEYFRAME`). A catalog effect
/// (`effect`) fills `effects.apply`'s `effect`; the clips come from the selection, as from the
/// menu. `effects.apply` without an `effect` and without a known effect under the pointer is
/// `Err(NO_EFFECT)`, except over a clip or a key on a clip, which keep their MG5 / MG8 behaviour
/// (the clip is filled and the command reports what it lacks).
///
/// MG10 [DÖNTÉS 2, 3, 8, t163u]: a project item (`projectItem`, a Project panel row or card)
/// fills `source.open`'s `item`, when the binding names neither an `item` nor a `clip`; without a
/// project item that is there it is `Err(NO_PROJECT_ITEM)`. `playhead.set` over a project item has
/// no time (`Err(NOTHING_TO_JUMP)`).
///
/// MG11 [DÖNTÉS 4, 5] (István, 2026-12-10): an applied effect (`appliedEffect`, an Effect Controls
/// header) fills `effects.toggleEnabled`'s `clip` and `index`, when the binding names no `clip` /
/// `clips`; only when [`resolve_target`] found the clip, the index and the same effect id there
/// (`known`), else it is `Err(NO_APPLIED_EFFECT)`. No other command takes anything from it:
/// `effects.remove` gets no index from an applied effect.
pub(crate) fn target_params(command: &str, params: Value, target: &Value) -> std::result::Result<Value, &'static str> {
    let kind = target.get("kind").and_then(Value::as_str).unwrap_or("");
    if command == "playhead.set" {
        let positioned = match &params {
            Value::Null => false,
            Value::Object(obj) => PLAYHEAD_POSITION.iter().any(|key| obj.contains_key(*key)),
            _ => true,
        };
        if positioned {
            return Ok(params);
        }
        return match (kind, target.get("at").and_then(Value::as_i64)) {
            ("keyframe" | "trackKeyframe" | "transition" | "caption" | "timelineClip", Some(at)) => Ok(fill_param(params, "time", json!(at))),
            ("keyframe" | "trackKeyframe", None) => Err(NO_KEYFRAME),
            _ => Err(NOTHING_TO_JUMP),
        };
    }
    if command == "source.open" && params.get("item").is_none() && params.get("clip").is_none() {
        if kind == "projectItem" && target.get("known").and_then(Value::as_bool) == Some(true) {
            let Some(item) = target.get("item").cloned() else { return Err(NO_PROJECT_ITEM) };
            return Ok(fill_param(params, "item", item));
        }
        return Err(NO_PROJECT_ITEM);
    }
    if command == "effects.toggleEnabled" && params.get("clip").is_none() && params.get("clips").is_none() {
        if kind == "appliedEffect" && target.get("known").and_then(Value::as_bool) == Some(true) {
            let (Some(clip), Some(index)) = (target.get("clip").cloned(), target.get("index").cloned()) else { return Err(NO_APPLIED_EFFECT) };
            let params = fill_param(params, "clip", clip);
            let named = ["index", "indices", "effect", "all"].iter().any(|key| params.get(*key).is_some());
            return Ok(if named { params } else { fill_param(params, "index", index) });
        }
        return Err(NO_APPLIED_EFFECT);
    }
    if command == "effects.apply" && params.get("effect").is_none() {
        match kind {
            "timelineClip" | "keyframe" => {}
            "effect" if target.get("known").and_then(Value::as_bool) == Some(true) => {
                let Some(effect) = target.get("effect").cloned() else { return Err(NO_EFFECT) };
                return Ok(fill_param(params, "effect", effect));
            }
            _ => return Err(NO_EFFECT),
        }
    }
    let (key, value) = match (kind, command) {
        ("mediaAsset", "mediaBrowser.openInSource" | "mediaBrowser.favorite") => ("path", target.get("path").cloned()),
        ("mediaAsset", "mediaBrowser.select" | "mediaBrowser.import") => ("paths", target.get("path").map(|path| json!([path]))),
        ("timelineClip" | "keyframe", "effects.apply") => ("clips", target.get("clip").map(|clip| json!([clip]))),
        ("timelineClip" | "keyframe", "effects.remove") => ("clip", target.get("clip").cloned()),
        // MG8 [DÖNTÉS 7, t155u]: keyframe navigation on the clip under the pointer
        ("timelineClip" | "keyframe", "playhead.nextKeyframe" | "playhead.prevKeyframe") => ("clip", target.get("clip").cloned()),
        _ => return Ok(params),
    };
    let Some(value) = value else { return Ok(params) };
    Ok(fill_param(params, key, value))
}

fn fill_param(params: Value, key: &str, value: Value) -> Value {
    let mut params = match params {
        Value::Null => json!({}),
        Value::Object(_) => params,
        other => return other,
    };
    if let Some(obj) = params.as_object_mut()
        && !obj.contains_key(key)
    {
        obj.insert(key.into(), value);
    }
    params
}

/// A gesture whose binding needs a keyframe target that is not there: no `surfaceAction`, the
/// HUD names it (MG8 [DÖNTÉS 9, t155u]).
fn no_target(ui: &mut UiState, command: &str, context: &str, reason: &str) -> Value {
    ui.hud_error = reason.to_string();
    json!({"feedback": {"status": NO_TARGET, "command": command, "context": gesture_context_key(context), "reason": reason}})
}

fn read_target(value: Option<&Value>) -> Result<Value> {
    let Some(value) = value.filter(|value| !value.is_null()) else { return Ok(Value::Null) };
    match value.get("kind").and_then(Value::as_str) {
        Some("mediaAsset") => {
            let path = value.get("path").and_then(Value::as_str).ok_or_else(|| bad("a media asset target needs path"))?;
            if path.is_empty() || path.len() > 4_096 || path.chars().any(char::is_control) {
                return Err(bad("target path is not usable"));
            }
            Ok(json!({"kind": "mediaAsset", "path": path}))
        }
        Some("timelineClip") => {
            let clip = value.get("clip").and_then(Value::as_u64).ok_or_else(|| bad("a timeline clip target needs clip"))?;
            Ok(json!({"kind": "timelineClip", "clip": clip}))
        }
        Some("keyframe") => {
            only_target_fields(value, &["kind", "clip", "effect", "param", "mask", "mediaTime"])?;
            let clip = value.get("clip").and_then(Value::as_u64).ok_or_else(|| bad("a keyframe target needs clip"))?;
            let effect = match value.get("effect") {
                Some(Value::String(id)) => json!(target_id(id, "effect")?),
                Some(index) => json!(target_index(index, "effect")?),
                None => return Err(bad("a keyframe target needs effect")),
            };
            let param = target_id(value.get("param").and_then(Value::as_str).ok_or_else(|| bad("a keyframe target needs param"))?, "param")?;
            let media_time = target_time(value, "mediaTime")?;
            let mut out = json!({"kind": "keyframe", "clip": clip, "effect": effect, "param": param, "mediaTime": media_time});
            if let Some(mask) = value.get("mask").filter(|mask| !mask.is_null())
                && let Some(obj) = out.as_object_mut()
            {
                obj.insert("mask".into(), json!(target_index(mask, "mask")?));
            }
            Ok(out)
        }
        Some("trackKeyframe") => {
            only_target_fields(value, &["kind", "strip", "lane", "time"])?;
            let strip = target_id(value.get("strip").and_then(Value::as_str).ok_or_else(|| bad("a track keyframe target needs strip"))?, "strip")?;
            let lane = target_id(value.get("lane").and_then(Value::as_str).ok_or_else(|| bad("a track keyframe target needs lane"))?, "lane")?;
            let time = target_time(value, "time")?;
            Ok(json!({"kind": "trackKeyframe", "strip": strip, "lane": lane, "time": time}))
        }
        // MG9 [DÖNTÉS 3, t159u]: a transition and a caption by their ids, a catalog effect by its id
        Some("transition") => {
            only_target_fields(value, &["kind", "transition"])?;
            let transition = value.get("transition").and_then(Value::as_u64).ok_or_else(|| bad("a transition target needs transition"))?;
            Ok(json!({"kind": "transition", "transition": transition}))
        }
        Some("caption") => {
            only_target_fields(value, &["kind", "caption"])?;
            let caption = value.get("caption").and_then(Value::as_u64).ok_or_else(|| bad("a caption target needs caption"))?;
            Ok(json!({"kind": "caption", "caption": caption}))
        }
        Some("effect") => {
            only_target_fields(value, &["kind", "effect"])?;
            let effect = target_id(value.get("effect").and_then(Value::as_str).ok_or_else(|| bad("an effect target needs effect"))?, "effect")?;
            Ok(json!({"kind": "effect", "effect": effect}))
        }
        // MG10 [DÖNTÉS 2, t163u]: a Project panel item by its id
        Some("projectItem") => {
            only_target_fields(value, &["kind", "item"])?;
            let item = value.get("item").and_then(Value::as_u64).ok_or_else(|| bad("a project item target needs item"))?;
            Ok(json!({"kind": "projectItem", "item": item}))
        }
        // MG11 [DÖNTÉS 4] (István, 2026-12-10): an effect applied to a clip (an Effect Controls header):
        // the clip, the effect's index on it, and its effect id as a guard
        Some("appliedEffect") => {
            only_target_fields(value, &["kind", "clip", "index", "effect"])?;
            let clip = value.get("clip").and_then(Value::as_u64).ok_or_else(|| bad("an applied effect target needs clip"))?;
            let index = target_index(value.get("index").ok_or_else(|| bad("an applied effect target needs index"))?, "index")?;
            let effect = target_id(value.get("effect").and_then(Value::as_str).ok_or_else(|| bad("an applied effect target needs effect"))?, "effect")?;
            Ok(json!({"kind": "appliedEffect", "clip": clip, "index": index, "effect": effect}))
        }
        _ => Err(bad("target kind is mediaAsset, timelineClip, keyframe, trackKeyframe, transition, caption, effect, projectItem or appliedEffect")),
    }
}

/// MG8 [DÖNTÉS 4, t155u]: an unknown field in a keyframe target is an error (MG9: in a transition,
/// caption or effect target too; MG10: in a project item target).
fn only_target_fields(value: &Value, allowed: &[&str]) -> Result<()> {
    let obj = value.as_object().ok_or_else(|| bad("a target is an object"))?;
    if obj.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(bad("a target has an unknown field"));
    }
    Ok(())
}

/// At most 64 bytes of `[A-Za-z0-9_.-]`.
fn target_id<'a>(id: &'a str, what: &str) -> Result<&'a str> {
    if id.is_empty() || id.len() > MAX_TARGET_ID || !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')) {
        return Err(bad(&format!("target {what} is not usable")));
    }
    Ok(id)
}

fn target_index(value: &Value, what: &str) -> Result<u64> {
    value.as_u64().filter(|index| *index <= MAX_TARGET_INDEX).ok_or_else(|| bad(&format!("target {what} is an index of at most 4096")))
}

fn target_time(value: &Value, key: &str) -> Result<i64> {
    value
        .get(key)
        .and_then(Value::as_i64)
        .filter(|t| t.unsigned_abs() < MAX_TARGET_TIME.unsigned_abs())
        .ok_or_else(|| bad(&format!("target {key} is a time below 2^62")))
}

/// MG8 [DÖNTÉS 4, t155u]: the engine, not Qt, finds where a keyframe target is on the timeline.
/// `at` is the timeline time of the key, or `null` when it is not there (no such clip, effect,
/// parameter or key, a frame hold or a zero speed; a track lane without a key at `time`).
///
/// MG9 [DÖNTÉS 3, 4, 5, t159u]: a transition, a caption and a timeline clip get their timeline
/// start as `at` (`null` when the object is gone); a catalog effect gets `known` (whether the
/// catalog has that id).
///
/// MG10 [DÖNTÉS 2, t163u]: a project item gets `known` (whether the project has that item; a bin
/// id or a deleted item is not one).
fn resolve_target(s: &Session, mut target: Value) -> Value {
    let at = match target.get("kind").and_then(Value::as_str) {
        Some("keyframe") => keyframe_time(s, &target),
        Some("trackKeyframe") => track_keyframe_time(s, &target),
        Some("transition") => transition_start(s, &target),
        Some("caption") => caption_start(s, &target),
        Some("timelineClip") => clip_start(s, &target),
        Some("effect") => {
            let known = target.get("effect").and_then(Value::as_str).is_some_and(|id| cfa4_project::find_effect(id).is_some());
            if let Some(obj) = target.as_object_mut() {
                obj.insert("known".into(), json!(known));
            }
            return target;
        }
        Some("projectItem") => {
            let known = target.get("item").and_then(Value::as_u64).is_some_and(|id| s.project.item(cfa4_project::ItemId(id)).is_some());
            if let Some(obj) = target.as_object_mut() {
                obj.insert("known".into(), json!(known));
            }
            return target;
        }
        Some("appliedEffect") => {
            let known = applied_effect_known(s, &target);
            if let Some(obj) = target.as_object_mut() {
                obj.insert("known".into(), json!(known));
            }
            return target;
        }
        _ => return target,
    };
    if let Some(obj) = target.as_object_mut() {
        obj.insert("at".into(), at.map_or(Value::Null, |at| json!(at)));
    }
    target
}

fn keyframe_time(s: &Session, target: &Value) -> Option<i64> {
    let q = s.active_sequence()?;
    let (_, item) = q.find_item(cfa4_project::ClipId(target.get("clip")?.as_u64()?))?;
    let effect = match target.get("effect")? {
        Value::String(id) => item.effects.iter().find(|effect| &effect.effect == id),
        index => item.effects.get(usize::try_from(index.as_u64()?).ok()?),
    }?;
    let param = target.get("param")?.as_str()?;
    let param = match target.get("mask").and_then(Value::as_u64) {
        Some(mask) => effect.masks.get(usize::try_from(mask).ok()?)?.param(param),
        None => effect.params.get(param),
    }?;
    let media = cfa4_time::Tick(target.get("mediaTime")?.as_i64()?);
    if !param.keyframes.iter().any(|key| key.time == media) {
        return None;
    }
    crate::commands::timeline_time_of(item, media).map(|at| at.0)
}

/// MG9: the timeline start of a transition on any track.
fn transition_start(s: &Session, target: &Value) -> Option<i64> {
    let q = s.active_sequence()?;
    let id = cfa4_project::TransitionId(target.get("transition")?.as_u64()?);
    q.all_tracks().find_map(|track| track.transitions.iter().find(|x| x.id == id)).map(|x| x.start.0)
}

/// MG11 [DÖNTÉS 4] (István, 2026-12-10): the clip is in the active sequence, it has an effect at the
/// index, and that effect has the id the header showed (an effect removed or moved in between
/// makes it stale).
fn applied_effect_known(s: &Session, target: &Value) -> bool {
    let Some(q) = s.active_sequence() else { return false };
    let Some(clip) = target.get("clip").and_then(Value::as_u64) else { return false };
    let Some(index) = target.get("index").and_then(Value::as_u64).and_then(|index| usize::try_from(index).ok()) else { return false };
    let Some(effect) = target.get("effect").and_then(Value::as_str) else { return false };
    q.find_item(cfa4_project::ClipId(clip)).and_then(|(_, item)| item.effects.get(index)).is_some_and(|applied| applied.effect == effect)
}

/// MG9: the timeline start of a caption block.
fn caption_start(s: &Session, target: &Value) -> Option<i64> {
    let q = s.active_sequence()?;
    q.find_caption(cfa4_project::ClipId(target.get("caption")?.as_u64()?)).map(|(_, caption)| caption.start.0)
}

/// MG9 [DÖNTÉS 5, t159u]: the timeline start of a clip (a title is a graphic clip, an audio asset
/// on the timeline an audio-track clip).
fn clip_start(s: &Session, target: &Value) -> Option<i64> {
    let q = s.active_sequence()?;
    q.find_item(cfa4_project::ClipId(target.get("clip")?.as_u64()?)).map(|(_, item)| item.start.0)
}

fn track_keyframe_time(s: &Session, target: &Value) -> Option<i64> {
    let q = s.active_sequence()?;
    let strip = crate::mixer::strip_ref(q, target.get("strip")?)?;
    let time = target.get("time")?.as_i64()?;
    let track = q.strip(strip)?;
    let lane = track.lane(target.get("lane")?.as_str()?)?;
    lane.keyframes.iter().any(|key| key.time.0 == time).then_some(time)
}

fn wheel_delta(p: &Value, key: &str) -> Result<i32> {
    let Some(value) = p.get(key) else { return Ok(0) };
    value
        .as_i64()
        .filter(|n| n.abs() <= MAX_WHEEL_DELTA)
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| bad("a wheel delta is an integer of at most 100000"))
}

fn read_role_list(value: Option<&Value>, min: usize, message: &str) -> Result<Vec<u32>> {
    let rows = match value {
        None if min == 0 => return Ok(Vec::new()),
        None => return Err(bad("roles are required")),
        Some(value) => value.as_array().ok_or_else(|| bad("roles are a list"))?,
    };
    if rows.len() > 8 {
        return Err(bad(message));
    }
    let mut roles = Vec::new();
    for row in rows {
        roles.push(row.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad("a role is not a number"))?);
    }
    roles.sort_unstable();
    roles.dedup();
    if roles.len() < min {
        return Err(bad(message));
    }
    Ok(roles)
}

/// A rocker is two different roles, first then second. The order is kept.
fn read_rocker_roles(value: Option<&Value>) -> Result<Vec<u32>> {
    let Some(rows) = value.and_then(Value::as_array) else { return Err(bad("roles are required")) };
    let roles: Vec<u32> = rows.iter().filter_map(|row| row.as_u64().and_then(|n| u32::try_from(n).ok())).collect();
    if rows.len() != 2 || roles.len() != 2 || roles[0] == roles[1] {
        return Err(bad("a rocker needs two different roles, first then second"));
    }
    Ok(roles)
}

fn read_points(value: Option<&Value>) -> Result<Vec<(i32, i32)>> {
    let Some(rows) = value.and_then(Value::as_array) else { return Err(bad("points are required")) };
    if rows.is_empty() || rows.len() > MAX_TEMPLATE_POINTS {
        return Err(bad("points are empty or too long"));
    }
    let mut points = Vec::new();
    for row in rows {
        let pair = row.as_array().ok_or_else(|| bad("a point is not a pair"))?;
        if pair.len() != 2 {
            return Err(bad("a point is not a pair"));
        }
        let x = pair.first().and_then(Value::as_i64).ok_or_else(|| bad("a point is not an integer"))?;
        let y = pair.get(1).and_then(Value::as_i64).ok_or_else(|| bad("a point is not an integer"))?;
        points.push((i32::try_from(x).map_err(|_| bad("a point is out of range"))?, i32::try_from(y).map_err(|_| bad("a point is out of range"))?));
    }
    Ok(points)
}

fn read_hold_roles(value: Option<&Value>) -> Result<Vec<u32>> {
    let Some(rows) = value.and_then(Value::as_array) else { return Err(bad("roles are required")) };
    if rows.is_empty() || rows.len() > 8 {
        return Err(bad("a hold needs one role"));
    }
    let mut roles = Vec::new();
    for row in rows {
        let role = row.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad("a role is not a number"))?;
        roles.push(role);
    }
    roles.sort_unstable();
    roles.dedup();
    if roles.len() != 1 {
        return Err(bad("a hold needs one role"));
    }
    Ok(roles)
}

fn read_roles(value: Option<&Value>) -> Result<Vec<u32>> {
    let Some(rows) = value.and_then(Value::as_array) else { return Err(bad("roles are required")) };
    if rows.len() < 2 || rows.len() > 8 {
        return Err(bad("a combination needs 2 to 8 roles"));
    }
    let mut roles = Vec::new();
    for row in rows {
        let role = row.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad("a role is not a number"))?;
        roles.push(role);
    }
    roles.sort_unstable();
    roles.dedup();
    if roles.len() < 2 {
        return Err(bad("a combination needs 2 roles"));
    }
    Ok(roles)
}

fn read_thresholds(value: &Value) -> Result<Thresholds> {
    let min_length = u32_of(value, "minLengthPx", 40)?;
    let max_length = u32_of(value, "maxLengthPx", 2_000)?;
    let slop = u32_of(value, "slopPx", 8)?;
    let min_ms = u64_of(value, "minMs", 20)?;
    let max_ms = u64_of(value, "maxMs", 1_500)?;
    let angle = u32_of(value, "angleMilliDeg", 20_000)?;
    let hold = u64_of(value, "holdMs", 300)?;
    if min_length == 0
        || max_length < min_length
        || max_length > 100_000
        || slop > 10_000
        || min_ms == 0
        || max_ms <= min_ms
        || max_ms > 60_000
        || angle > 180_000
        || hold == 0
        || hold > 60_000
    {
        return Err(bad("thresholds are out of range"));
    }
    Ok(Thresholds { min_length_px: min_length, max_length_px: max_length, slop_px: slop, min_ms, max_ms, angle_milli_deg: angle, hold_ms: hold })
}

fn read_hud(current: &Hud, value: &Value) -> Result<Hud> {
    if !value.is_object() {
        return Err(bad("hud is not an object"));
    }
    let flag = |key, default| value.get(key).and_then(Value::as_bool).unwrap_or(default);
    Ok(Hud {
        show: flag("show", current.show),
        trail: flag("trail", current.trail),
        direction: flag("direction", current.direction),
        preview: flag("preview", current.preview),
        hint: flag("hint", current.hint),
        execution: flag("execution", current.execution),
        error: flag("error", current.error),
        cancel: flag("cancel", current.cancel),
        reduced: flag("reduced", current.reduced),
        contrast: flag("contrast", current.contrast),
    })
}

fn hud_json(hud: &Hud) -> Value {
    json!({"show": hud.show, "trail": hud.trail, "direction": hud.direction, "preview": hud.preview, "hint": hud.hint, "execution": hud.execution, "error": hud.error, "cancel": hud.cancel, "reduced": hud.reduced, "contrast": hud.contrast})
}

fn fit_points(points: &[(i32, i32)]) -> Vec<(i32, i32)> {
    if points.len() <= MAX_TEMPLATE_POINTS {
        return points.to_vec();
    }
    let last = points.len().saturating_sub(1);
    (0..MAX_TEMPLATE_POINTS).filter_map(|i| points.get(i.saturating_mul(last) / (MAX_TEMPLATE_POINTS - 1)).copied()).collect()
}

fn outcome_json(outcome: Option<&Recognize>) -> Value {
    match outcome {
        None => Value::Null,
        Some(Recognize::None) => json!({"kind": "none"}),
        Some(Recognize::Cancelled) => json!({"kind": "cancelled"}),
        Some(Recognize::Direction(direction)) => json!({"kind": "direction", "id": direction.as_id()}),
        Some(Recognize::Match { id, confidence_milli }) => json!({"kind": "match", "id": id, "confidence": confidence_milli}),
    }
}

fn direction_name(outcome: &Recognize) -> Option<String> {
    match outcome {
        Recognize::Direction(direction) => Some(
            match direction {
                Direction::Right => "right",
                Direction::Left => "left",
                Direction::Up => "up",
                Direction::Down => "down",
                Direction::UpLeft => "up-left",
                Direction::UpRight => "up-right",
                Direction::DownLeft => "down-left",
                Direction::DownRight => "down-right",
            }
            .to_string(),
        ),
        _ => None,
    }
}

fn role_name(role: Option<LogicalRole>) -> String {
    match role {
        None => String::new(),
        Some(LogicalRole::Primary) => "primary".into(),
        Some(LogicalRole::Secondary) => "secondary".into(),
        Some(LogicalRole::Middle) => "middle".into(),
        Some(LogicalRole::Learned(n)) => format!("learned-{n}"),
    }
}

fn button_label(hand: &str, role: Option<LogicalRole>, name: Option<&str>) -> String {
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        return name.to_string();
    }
    let left_handed = hand == "left";
    match role {
        Some(LogicalRole::Primary) => {
            if left_handed {
                "right button".into()
            } else {
                "left button".into()
            }
        }
        Some(LogicalRole::Secondary) => {
            if left_handed {
                "left button".into()
            } else {
                "right button".into()
            }
        }
        Some(LogicalRole::Middle) => "middle button".into(),
        Some(LogicalRole::Learned(n)) => format!("learned button {n}"),
        None => "unknown button".into(),
    }
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Off => "off",
        Mode::ButtonLearn => "button",
        Mode::GestureLearn => "gesture",
        Mode::ButtonTest => "test",
    }
}

fn required_id(p: &Value) -> Result<String> {
    let id = p.get("id").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if !gesture_id_ok(&id) {
        return Err(bad("gesture id is not usable"));
    }
    Ok(id)
}

fn u32_of(value: &Value, key: &str, default: u32) -> Result<u32> {
    match value.get(key).and_then(Value::as_u64) {
        None => Ok(default),
        Some(n) => u32::try_from(n).map_err(|_| bad("a threshold is out of range")),
    }
}

fn u64_of(value: &Value, key: &str, default: u64) -> Result<u64> {
    Ok(value.get(key).and_then(Value::as_u64).unwrap_or(default))
}

fn u32_field(p: &Value, key: &str) -> Result<u32> {
    let n = p.get(key).and_then(Value::as_u64).ok_or_else(|| bad(&format!("{key} is required")))?;
    u32::try_from(n).map_err(|_| bad(&format!("{key} is out of range")))
}

fn u64_field(p: &Value, key: &str) -> Result<u64> {
    p.get(key).and_then(Value::as_u64).ok_or_else(|| bad(&format!("{key} is required")))
}

fn i32_field(p: &Value, key: &str) -> Option<i32> {
    i32::try_from(p.get(key)?.as_i64()?).ok()
}

fn u8_field(p: &Value, key: &str) -> Result<u8> {
    match p.get(key).and_then(Value::as_u64) {
        None => Ok(0),
        Some(n) => u8::try_from(n).map_err(|_| bad(&format!("{key} is out of range"))),
    }
}

fn bad(msg: &str) -> EngineError {
    EngineError::BadParams { cmd: "surface.gesture".into(), msg: msg.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture_runtime::{QT_LEFT, QT_MIDDLE, QT_RIGHT};
    use cfa4_surface_model::MidiKind;

    fn session() -> Session {
        crate::surface_runtime::reset();
        reset();
        Session::default()
    }

    fn no_action(events: &[Value]) -> bool {
        events.iter().all(|event| event.get("event").and_then(Value::as_str) != Some("surfaceAction"))
    }

    fn stroke(s: &mut Session, code: u32) -> Value {
        s.execute("surface.gesture.sample", json!({"op": "press", "code": code, "x": 0, "y": 0, "tNs": 8_000_000_000u64, "from": "editor"})).unwrap();
        for (i, x) in [40, 80, 120].into_iter().enumerate() {
            s.execute("surface.gesture.sample", json!({"op": "move", "x": x, "y": 0, "tNs": 8_000_000_000u64 + 40_000_000 * (i as u64 + 1), "from": "editor"}))
                .unwrap();
        }
        s.execute("surface.gesture.sample", json!({"op": "release", "code": code, "x": 120, "y": 0, "tNs": 8_200_000_000u64, "from": "editor"})).unwrap()
    }

    #[test]
    fn inspect_starts_on_the_qt_path_and_does_not_open_evdev() {
        let mut s = session();
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        assert_eq!(view["path"], "qt");
        assert_eq!(view["evdev"], "not-opened");
        assert_eq!(view["evdevRequested"], false);
        assert_eq!(view["enabled"], false);
        assert_eq!(view["armed"], false);
        assert!(view["buttons"].as_array().unwrap().is_empty());
        assert!(crate::surface_runtime::with(|rt| no_action(&rt.events)));
    }

    #[test]
    fn a_mapped_stroke_is_one_surface_action_and_midi_is_unchanged() {
        let mut s = session();
        let midi = "midi:nano:1";
        let control = ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 41 };
        s.prefs.control_surfaces.devices.push(DeviceSetting {
            device: midi.into(),
            bindings: vec![Binding { control: control.clone(), command: "edit.undo".into(), params: Value::Null, context: String::new() }],
            ..DeviceSetting::default()
        });
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle", "context": "global"})).unwrap();
        let reply = stroke(&mut s, QT_RIGHT);
        assert_eq!(reply["outcome"]["id"], "direction.right");
        assert_eq!(reply["injected"]["feedback"]["status"], "dispatched");
        let events = crate::surface_runtime::with(|rt| rt.take_events());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "surfaceAction");
        assert_eq!(events[0]["command"], "playback.toggle");
        assert_eq!(events[0]["device"], "pointer:seat");
        assert_eq!(s.prefs.control_surfaces.action(midi, &control).map(|a| a.command), Some("edit.undo".into()));
        let midi_in = json!({"device": midi, "input": {"type": "button", "control": {"midi": {"channel": 0, "kind": "cc", "number": 41}}, "pressed": true}});
        crate::surface_runtime::with(|rt| crate::surface_runtime::inject(rt, &s.prefs.control_surfaces, &midi_in, Instant::now())).unwrap();
        let midi_events = crate::surface_runtime::with(|rt| rt.take_events());
        assert_eq!(midi_events[0]["command"], "edit.undo");
        assert!(s.prefs.control_surfaces.devices.iter().any(|d| d.device == midi && d.bindings.len() == 1));
    }

    #[test]
    fn learn_and_test_record_buttons_and_dispatch_nothing() {
        let mut s = session();
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        let learned = s.execute("surface.gesture.sample", json!({"op": "press", "code": 64, "tNs": 1_000, "from": "editor"})).unwrap();
        assert_eq!(learned["button"]["role"], "learned-0");
        assert_eq!(learned["button"]["path"], "qt");
        assert!(learned.get("injected").is_none());
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 64, "tNs": 2_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "end"})).unwrap();
        s.execute("surface.gesture.configure", json!({"buttonCode": 64, "buttonName": "thumb"})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "test", "phase": "begin"})).unwrap();
        let press = s.execute("surface.gesture.sample", json!({"op": "press", "code": 64, "tNs": 3_000, "from": "editor"})).unwrap();
        assert_eq!(press["status"], "press");
        assert_eq!(press["button"]["name"], "thumb");
        let held = s.execute("surface.gesture.sample", json!({"op": "tick", "code": 64, "tNs": 3_000 + 400_000_000, "from": "editor"})).unwrap();
        assert_eq!(held["button"]["pressed"], true);
        let release = s.execute("surface.gesture.sample", json!({"op": "release", "code": 64, "tNs": 3_500_000_000u64, "from": "editor"})).unwrap();
        assert_eq!(release["status"], "release");
        assert!(release.get("injected").is_none());
        let buttons = release["buttons"].as_array().unwrap();
        assert!(!buttons.is_empty());
        assert!(buttons.iter().any(|button| button["code"] == 64));
        assert!(crate::surface_runtime::with(|rt| no_action(&rt.events)));
    }

    #[test]
    fn twelve_buttons_stay_a_list_and_a_combination_dispatches_once() {
        let mut s = session();
        let midi = "midi:nano:1";
        let control = ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 41 };
        s.prefs.control_surfaces.devices.push(DeviceSetting {
            device: midi.into(),
            bindings: vec![Binding { control: control.clone(), command: "edit.undo".into(), params: Value::Null, context: String::new() }],
            ..DeviceSetting::default()
        });
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        for code in 0..12u32 {
            s.execute("surface.gesture.sample", json!({"op": "press", "code": 32 + code, "tNs": code, "from": "editor"})).unwrap();
        }
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        assert!(view["buttons"].as_array().unwrap().len() >= 12);
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [0, 1], "modifiers": 0, "command": "playback.stop", "context": "global"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_LEFT, "tNs": 10_000, "from": "editor"})).unwrap();
        let press = s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_RIGHT, "tNs": 11_000, "from": "editor"})).unwrap();
        assert!(press["combinations"].as_array().unwrap().iter().any(|combo| combo["command"] == "playback.stop" && combo["trigger"] == "chord"));
        assert_eq!(press["injected"]["feedback"]["command"], "playback.stop");
        let again = s.execute("surface.gesture.sample", json!({"op": "tick", "code": QT_RIGHT, "tNs": 12_000, "from": "editor"})).unwrap();
        assert!(again.get("injected").is_none());
        let release = s.execute("surface.gesture.sample", json!({"op": "release", "code": QT_LEFT, "tNs": 13_000, "from": "editor"})).unwrap();
        assert!(release.get("injected").is_none());
        let events = crate::surface_runtime::with(|rt| rt.take_events());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "surfaceAction");
        assert_eq!(events[0]["command"], "playback.stop");
        let midi_in = json!({"device": midi, "input": {"type": "button", "control": {"midi": {"channel": 0, "kind": "cc", "number": 41}}, "pressed": true}});
        crate::surface_runtime::with(|rt| crate::surface_runtime::inject(rt, &s.prefs.control_surfaces, &midi_in, Instant::now())).unwrap();
        let midi_events = crate::surface_runtime::with(|rt| rt.take_events());
        assert_eq!(midi_events[0]["command"], "edit.undo");
    }

    #[test]
    fn cancel_timeout_and_a_window_sample_while_disarmed_do_not_dispatch() {
        let mut s = session();
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_RIGHT, "x": 0, "y": 0, "tNs": 1_000_000_000u64, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "move", "x": 80, "y": 0, "tNs": 1_040_000_000u64, "from": "editor"})).unwrap();
        let cancelled = s.execute("surface.gesture.sample", json!({"op": "cancel", "from": "editor"})).unwrap();
        assert_eq!(cancelled["status"], "cancelled");
        s.execute("surface.gesture.sample", json!({"op": "release", "code": QT_RIGHT, "tNs": 1_080_000_000u64, "from": "editor"})).unwrap();
        let ignored = s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_RIGHT, "from": "window", "tNs": 2_000_000_000u64})).unwrap();
        assert_eq!(ignored["status"], "idle");
        assert!(crate::surface_runtime::with(|rt| no_action(&rt.events)));
    }

    #[test]
    fn thresholds_hud_and_evdev_are_configurable_and_evdev_stays_closed() {
        let mut s = session();
        let view = s
            .execute(
                "surface.gesture.configure",
                json!({
                    "thresholds": {"minLengthPx": 400, "maxLengthPx": 1500, "slopPx": 4, "minMs": 30, "maxMs": 900, "angleMilliDeg": 10000, "holdMs": 200},
                    "hud": {"show": false, "reduced": true, "contrast": true},
                    "evdevRequested": true,
                    "evdevDevice": "event5",
                    "hand": "left",
                    "mirror": true,
                }),
            )
            .unwrap();
        assert_eq!(view["thresholds"]["minLengthPx"], 400);
        assert_eq!(view["hud"]["show"], false);
        assert_eq!(view["hud"]["reduced"], true);
        assert_eq!(view["path"], "qt");
        assert_eq!(view["evdev"], "not-opened");
        // MG7 E6 [DÖNTÉS, t149u]: the single-device fields are read-only; the rest still applies
        assert_eq!(view["evdevRequested"], false);
        assert_eq!(view["evdevDevice"], "");
        assert_eq!(view["readOnly"], json!(["evdevRequested", "evdevDevice"]));
        assert_eq!(view["evdevLegacyReadOnly"], true);
        assert_eq!(view["warning"], "");
        assert_eq!(view["hand"], "left");
        assert_eq!(view["mirror"], true);
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        let short = stroke(&mut s, QT_RIGHT);
        assert_ne!(short["outcome"]["id"], "direction.right");
    }

    #[test]
    fn a_native_gesture_runs_the_bound_command_and_the_timeline_built_in() {
        let mut s = session();
        s.execute("surface.gesture.configure", json!({"enabled": true, "armed": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "native.pinch.out", "command": "playback.toggle"})).unwrap();
        let count = || crate::surface_runtime::with(|rt| rt.events.iter().filter(|e| e["event"] == "surfaceAction").count());
        let send = |s: &mut Session, extra: Value| {
            let mut body = json!({"op": "native", "from": "window", "fingers": 2, "context": "global"});
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            s.execute("surface.gesture.sample", body).unwrap()
        };
        let view = send(&mut s, json!({"zoom": 500}));
        assert_eq!(view["native"]["id"], "native.pinch.out");
        assert_eq!(count(), 1);
        let view = send(&mut s, json!({"zoom": 10}));
        assert!(view["native"]["id"].is_null());
        let _ = send(&mut s, json!({"fingers": 3, "panX": 200, "context": "Timeline"}));
        assert_eq!(count(), 2);
    }

    #[test]
    fn native_gestures_are_recognized_in_the_engine() {
        let n = |fingers, zoom, rotate, pan_x, pan_y| super::NativeGesture { fingers, zoom, rotate, pan_x, pan_y }.id();
        assert_eq!(n(2, 400, 0, 0, 0), Some("native.pinch.out"));
        assert_eq!(n(2, -400, 90_000, 0, 0), Some("native.pinch.in"));
        assert_eq!(n(2, 10, 20_000, 0, 0), Some("native.rotate.right"));
        assert_eq!(n(2, 0, -20_000, 0, 0), Some("native.rotate.left"));
        assert_eq!(n(3, 0, 0, 150, 20), Some("direction.right"));
        assert_eq!(n(4, 0, 0, -10, -150), Some("direction.up"));
        assert_eq!(n(2, 0, 0, 500, 0), None, "two fingers keep scrolling");
        assert_eq!(n(3, 100, 10_000, 50, 50), None);
        assert_eq!(n(3, i32::MIN, i32::MIN, i32::MIN, i32::MIN), Some("native.pinch.in"));
    }

    #[test]
    fn gesture_learn_saves_a_template_and_import_export_round_trips() {
        let mut s = session();
        s.execute("surface.gesture.learn", json!({"mode": "gesture", "phase": "begin"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_RIGHT, "x": 0, "y": 0, "tNs": 1, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "move", "x": 0, "y": 40, "tNs": 2, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "move", "x": 40, "y": 40, "tNs": 3, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": QT_RIGHT, "tNs": 4, "from": "editor"})).unwrap();
        let saved = s.execute("surface.gesture.learn", json!({"mode": "gesture", "phase": "save", "id": "hook", "spatial": false})).unwrap();
        assert!(saved["templates"].as_array().unwrap().iter().any(|template| template["id"] == "hook"));
        assert!(crate::surface_runtime::with(|rt| no_action(&rt.events)));
        let exported = s.execute("surface.gesture.profile", json!({"op": "export"})).unwrap();
        s.execute("surface.gesture.profile", json!({"op": "delete"})).unwrap();
        let empty = s.execute("surface.gesture.inspect", json!({})).unwrap();
        assert!(empty["templates"].as_array().unwrap().is_empty());
        let imported = s.execute("surface.gesture.profile", json!({"op": "import", "document": exported["document"].clone()})).unwrap();
        assert!(imported["templates"].as_array().unwrap().iter().any(|template| template["id"] == "hook"));
    }

    #[test]
    fn a_midi_profile_is_refused_and_hostile_parameters_do_not_panic() {
        let mut s = session();
        let midi = json!({"format": "cfa4-surface-profile", "version": 1, "id": "u.nano", "name": "Nano", "driver": "generic-midi", "match": {"midiPortName": "midi:nano:1"}, "controls": []});
        assert!(s.execute("surface.gesture.profile", json!({"op": "import", "document": midi})).is_err());
        assert!(s.execute("surface.gesture.configure", json!({"thresholds": {"minLengthPx": 0}})).is_err());
        assert!(s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "edit.undo"})).is_err());
        assert!(s.execute("surface.gesture.sample", json!({"op": "nope"})).is_err());
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "roles": [1], "command": "playback.stop"})).is_err());
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        assert_eq!(view["path"], "qt");
        assert!(s.prefs.control_surfaces.devices.iter().all(|d| d.device != "midi:nano:1" || d.bindings.is_empty()));
    }

    #[test]
    fn restore_puts_the_snapshot_back() {
        let mut s = session();
        let before = s.execute("surface.gesture.inspect", json!({})).unwrap();
        s.execute("surface.gesture.configure", json!({"enabled": true, "hand": "left"})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.up", "command": "playhead.start"})).unwrap();
        let back = s.execute("surface.gesture.restore", json!({"state": before["state"].clone()})).unwrap();
        assert_eq!(back["enabled"], false);
        assert_eq!(back["hand"], "follow");
        assert!(back["mappings"].as_array().unwrap().is_empty());
    }

    fn line(s: &mut Session, code: u32, dx: i32, widget: &str, conflict: bool, from: &str, t0: u64) -> Value {
        s.execute(
            "surface.gesture.sample",
            json!({"op": "press", "code": code, "x": 0, "y": 0, "tNs": t0, "from": from, "widget": widget, "conflict": conflict}),
        )
        .unwrap();
        for step in 1..=3 {
            let x = dx / 3 * step;
            s.execute(
                "surface.gesture.sample",
                json!({"op": "move", "x": x, "y": 0, "tNs": t0 + 40_000_000 * step as u64, "from": from, "widget": widget, "conflict": conflict}),
            )
            .unwrap();
        }
        s.execute(
            "surface.gesture.sample",
            json!({"op": "release", "code": code, "x": dx, "y": 0, "tNs": t0 + 200_000_000, "from": from, "widget": widget, "conflict": conflict}),
        )
        .unwrap()
    }

    fn action_commands(events: &[Value]) -> Vec<&str> {
        events
            .iter()
            .filter(|event| event.get("event").and_then(Value::as_str) == Some("surfaceAction"))
            .filter_map(|event| event.get("command").and_then(Value::as_str))
            .collect()
    }

    #[test]
    fn timeline_profile_follows_the_widget_and_does_not_fall_back() {
        let mut s = session();
        s.execute("surface.gesture.configure", json!({"enabled": true, "mirror": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle", "context": "global"})).unwrap();
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        assert_eq!(view["profiles"][0]["context"], "Timeline");
        assert_eq!(view["profiles"][1]["context"], "MediaBrowser");
        assert_eq!(view["profiles"][1]["panel"], "Media Browser");
        assert!(view["profiles"][1]["commands"].as_array().unwrap().iter().any(|row| row == "mediaBrowser.navigate"));
        // MG10 [DÖNTÉS 3, t163u]: `source.open` joined the targeted list (8 → 9); MG11 [DÖNTÉS 5]:
        // `effects.toggleEnabled` (9 → 10)
        assert_eq!(view["commandRules"]["targeted"].as_array().unwrap().len(), 10);
        assert_eq!(view["commandRules"]["free"].as_array().unwrap().len(), 5);
        let contexts: Vec<&str> = view["profiles"].as_array().unwrap().iter().filter_map(|row| row["context"].as_str()).collect();
        // MG10 [DÖNTÉS 7, t163u]: the Project context is the sixth built-in row; MG11 [DÖNTÉS 12]:
        // the Text context the seventh
        assert_eq!(contexts, ["Timeline", "MediaBrowser", "Effects", "VFX", "Audio", "Project", "Text"]);
        assert_eq!(module_of("panel.EffectControls"), Some("Effects"));
        assert_eq!(module_of("mixer.strip.A1"), Some("Audio"));
        assert_eq!(canonical_context("vfx"), "VFX");
        assert!(view["profiles"][0]["mappings"].as_array().unwrap().iter().any(|row| row["id"] == "direction.right" && row["source"] == "builtin"));
        let timeline = line(&mut s, QT_RIGHT, 120, "timeline.canvas", false, "editor", 9_000_000_000);
        assert_eq!(timeline["activeContext"], "Timeline");
        assert_eq!(timeline["injected"]["feedback"]["command"], "playhead.nextEdit");
        let conflict = line(&mut s, QT_RIGHT, 120, "timeline.canvas", true, "editor", 10_000_000_000);
        assert!(conflict.get("injected").is_none());
        let click = s
            .execute(
                "surface.gesture.sample",
                json!({"op": "press", "code": QT_RIGHT, "x": 0, "y": 0, "tNs": 11_000_000_000u64, "widget": "timeline.canvas", "from": "editor"}),
            )
            .unwrap();
        let click = s
            .execute(
                "surface.gesture.sample",
                json!({"op": "release", "code": QT_RIGHT, "x": 0, "y": 0, "tNs": 11_050_000_000u64, "widget": "timeline.canvas", "from": "editor"}),
            )
            .unwrap_or(click);
        assert!(click.get("injected").is_none() || click["injected"]["feedback"]["status"] != "dispatched");
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.stop", "context": "timeline.canvas"})).unwrap();
        let widget = line(&mut s, QT_RIGHT, 120, "timeline.canvas", false, "editor", 12_000_000_000);
        assert_eq!(widget["activeContext"], "timeline.canvas");
        assert_eq!(widget["injected"]["feedback"]["command"], "playback.stop");
        let tabs = line(&mut s, QT_RIGHT, 120, "timeline.tabs", false, "editor", 13_000_000_000);
        assert_eq!(tabs["activeContext"], "Timeline");
        assert_eq!(tabs["injected"]["feedback"]["command"], "playhead.nextEdit");
        s.execute("surface.gesture.map", json!({"op": "remove", "id": "direction.right", "context": "Timeline"})).unwrap();
        let hidden = line(&mut s, QT_RIGHT, 120, "timeline.tabs", false, "editor", 14_000_000_000);
        assert!(hidden.get("injected").is_none() || hidden["injected"]["feedback"]["status"] != "dispatched");
        let elsewhere = line(&mut s, QT_RIGHT, 120, "program.monitor", false, "editor", 15_000_000_000);
        assert_eq!(elsewhere["activeContext"], "global");
        assert_eq!(elsewhere["injected"]["feedback"]["command"], "playback.toggle");
        let events = crate::surface_runtime::with(|rt| rt.take_events());
        let commands = action_commands(&events);
        assert!(commands.contains(&"playhead.nextEdit"));
        assert!(!commands.iter().any(|command| command.starts_with("mediaBrowser")));
    }

    #[test]
    fn media_browser_context_uses_only_its_own_mapping() {
        let mut s = session();
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.left", "command": "playhead.stepBack", "context": "Media Browser"})).unwrap();
        let browser = line(&mut s, QT_RIGHT, -120, "mediaBrowser.list", false, "editor", 9_000_000_000);
        assert_eq!(browser["activeContext"], "MediaBrowser");
        assert_eq!(browser["injected"]["feedback"]["command"], "playhead.stepBack");
        let timeline = line(&mut s, QT_RIGHT, -120, "timeline.canvas", false, "editor", 10_000_000_000);
        assert_eq!(timeline["activeContext"], "Timeline");
        assert_eq!(timeline["injected"]["feedback"]["command"], "playhead.prevEdit");
        let armed = s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        assert_eq!(armed["armed"], true);
        let window = line(&mut s, QT_RIGHT, -120, "mediaBrowser.tree", false, "window", 11_000_000_000);
        assert_eq!(window["injected"]["feedback"]["command"], "playhead.stepBack");
    }

    #[test]
    fn hold_and_a_three_button_chord_dispatch_once_each() {
        let mut s = session();
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "hold", "roles": [0], "command": "playback.stop", "context": "global"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_LEFT, "x": 4, "y": 4, "tNs": 2_000_000_000u64, "from": "editor"})).unwrap();
        let held =
            s.execute("surface.gesture.sample", json!({"op": "tick", "code": QT_LEFT, "x": 4, "y": 4, "tNs": 2_400_000_000u64, "from": "editor"})).unwrap();
        assert_eq!(held["injected"]["feedback"]["command"], "playback.stop");
        let again =
            s.execute("surface.gesture.sample", json!({"op": "tick", "code": QT_LEFT, "x": 4, "y": 4, "tNs": 2_500_000_000u64, "from": "editor"})).unwrap();
        assert!(again.get("injected").is_none());
        s.execute("surface.gesture.sample", json!({"op": "release", "code": QT_LEFT, "x": 4, "y": 4, "tNs": 2_600_000_000u64, "from": "editor"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [0, 1], "command": "playback.toggle", "context": "global"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [0, 1, 2], "command": "playhead.end", "context": "global"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_LEFT, "tNs": 3_000_000_000u64, "from": "editor"})).unwrap();
        let two = s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_RIGHT, "tNs": 3_010_000_000u64, "from": "editor"})).unwrap();
        assert_eq!(two["injected"]["feedback"]["command"], "playback.toggle");
        let three = s.execute("surface.gesture.sample", json!({"op": "press", "code": QT_MIDDLE, "tNs": 3_020_000_000u64, "from": "editor"})).unwrap();
        assert_eq!(three["injected"]["feedback"]["command"], "playhead.end");
        s.execute("surface.gesture.sample", json!({"op": "release", "code": QT_MIDDLE, "tNs": 3_030_000_000u64, "from": "editor"})).unwrap();
        let repeat = s.execute("surface.gesture.sample", json!({"op": "tick", "tNs": 3_040_000_000u64, "from": "editor"})).unwrap();
        assert!(repeat.get("injected").is_none() || repeat["injected"]["feedback"]["command"] != "playhead.end");
        let events = crate::surface_runtime::with(|rt| rt.take_events());
        let commands = action_commands(&events);
        assert_eq!(commands.iter().filter(|command| **command == "playback.stop").count(), 1);
        assert_eq!(commands.iter().filter(|command| **command == "playhead.end").count(), 1);
    }

    #[test]
    fn a_learned_side_button_runs_the_timeline_profile_and_a_chord() {
        let mut s = session();
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "tNs": 1_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": 16, "tNs": 2_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "tNs": 3_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 16, "tNs": 4_000, "from": "editor"})).unwrap();
        let drawn = line(&mut s, 8, 120, "timeline.canvas", false, "editor", 9_000_000_000);
        assert_eq!(drawn["injected"]["feedback"]["command"], "playhead.nextEdit");
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": "playback.stop", "context": "Timeline"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "tNs": 10_000_000_000u64, "widget": "timeline.canvas", "from": "editor"}))
            .unwrap();
        let chord = s
            .execute("surface.gesture.sample", json!({"op": "press", "code": 16, "tNs": 10_010_000_000u64, "widget": "timeline.canvas", "from": "editor"}))
            .unwrap();
        assert_eq!(chord["activeContext"], "Timeline");
        assert_eq!(chord["injected"]["feedback"]["command"], "playback.stop");
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 16, "tNs": 10_020_000_000u64, "widget": "timeline.canvas", "from": "editor"}))
            .unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "tNs": 10_030_000_000u64, "widget": "timeline.canvas", "from": "editor"}))
            .unwrap();
        let blocked = s
            .execute(
                "surface.gesture.sample",
                json!({"op": "press", "code": 8, "tNs": 11_000_000_000u64, "widget": "timeline.canvas", "conflict": true, "from": "editor"}),
            )
            .unwrap();
        let blocked = s
            .execute(
                "surface.gesture.sample",
                json!({"op": "press", "code": 16, "tNs": 11_010_000_000u64, "widget": "timeline.canvas", "conflict": true, "from": "editor"}),
            )
            .unwrap_or(blocked);
        assert!(blocked.get("injected").is_none());
    }

    // ---------------------------------------------------------------- MG5 advanced input

    fn learn_side_buttons(s: &mut Session) {
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "tNs": 1_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": 16, "tNs": 2_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "tNs": 3_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 16, "tNs": 4_000, "from": "editor"})).unwrap();
    }

    fn sample(s: &mut Session, body: Value) -> Value {
        s.execute("surface.gesture.sample", body).unwrap()
    }

    fn taken() -> Vec<Value> {
        crate::surface_runtime::with(|rt| rt.take_events())
    }

    fn taken_commands() -> Vec<String> {
        action_commands(&taken()).into_iter().map(str::to_string).collect()
    }

    #[test]
    fn wheel_steps_follow_the_held_button_and_the_gesture_before_them() {
        let mut s = session();
        learn_side_buttons(&mut s);
        for (wheel, command) in [("up", "view.zoomIn"), ("down", "view.zoomOut")] {
            s.execute(
                "surface.gesture.combo",
                json!({"op": "set", "trigger": "wheel", "roles": [3], "wheel": wheel, "command": command, "context": "Timeline"}),
            )
            .unwrap();
        }
        let _ = taken();
        let t = 20_000_000_000u64;
        let pressed = sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(pressed["wheelClaims"], json!([]), "the window path is not armed");
        s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        sample(&mut s, json!({"op": "focus", "from": "editor"}));
        let pressed = sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(pressed["wheelClaims"], json!([0]));
        let one = sample(&mut s, json!({"op": "wheel", "dy": 120, "tNs": t + 1, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(one["wheel"], json!({"direction": "up", "steps": 1, "dispatched": 1}));
        assert_eq!(taken_commands(), ["view.zoomIn"]);
        // half notches add up; a reversed flick drops the remainder
        sample(&mut s, json!({"op": "wheel", "dy": 60, "tNs": t + 2, "widget": "timeline.canvas", "from": "window"}));
        assert!(taken_commands().is_empty());
        sample(&mut s, json!({"op": "wheel", "dy": 60, "tNs": t + 3, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(taken_commands(), ["view.zoomIn"]);
        sample(&mut s, json!({"op": "wheel", "dy": 60, "tNs": t + 4, "widget": "timeline.canvas", "from": "window"}));
        let back = sample(&mut s, json!({"op": "wheel", "dy": -360, "tNs": t + 5, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(back["wheel"]["steps"], 3);
        assert_eq!(taken_commands(), ["view.zoomOut"; 3]);
        let flood = sample(&mut s, json!({"op": "wheel", "dy": -12_000, "tNs": t + 6, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(flood["wheel"]["steps"], MAX_WHEEL_STEPS);
        assert_eq!(taken_commands().len(), MAX_WHEEL_STEPS as usize);
        // the button was used for the wheel: its stroke does not run the Timeline profile
        for (i, x) in [40, 80, 120].into_iter().enumerate() {
            sample(&mut s, json!({"op": "move", "x": x, "y": 0, "tNs": t + 40_000_000 * (i as u64 + 1), "widget": "timeline.canvas", "from": "window"}));
        }
        sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 200_000_000, "widget": "timeline.canvas", "from": "window"}));
        assert!(taken_commands().is_empty());
        // no button held: the wheel is the GUI's, nothing is claimed or sent
        let free = sample(&mut s, json!({"op": "wheel", "dy": 120, "tNs": t + 300_000_000, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(free["wheelClaims"], json!([]));
        assert!(taken_commands().is_empty());
        // a conflicting wheel sample is skipped and does not block the held button
        sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 400_000_000, "widget": "timeline.canvas", "from": "window"}));
        sample(&mut s, json!({"op": "wheel", "dy": 120, "tNs": t + 400_000_001, "conflict": true, "widget": "timeline.canvas", "from": "window"}));
        assert!(taken_commands().is_empty());
        sample(&mut s, json!({"op": "wheel", "dy": 120, "tNs": t + 400_000_002, "widget": "timeline.canvas", "from": "window"}));
        assert_eq!(taken_commands(), ["view.zoomIn"]);
        sample(&mut s, json!({"op": "release", "code": 8, "x": 0, "y": 0, "tNs": t + 400_000_003, "widget": "timeline.canvas", "from": "window"}));
    }

    #[test]
    fn a_plain_wheel_and_a_gesture_then_wheel_warn_and_dispatch_from_the_editor() {
        let mut s = session();
        learn_side_buttons(&mut s);
        let view = s
            .execute(
                "surface.gesture.combo",
                json!({"op": "set", "trigger": "wheel", "roles": [], "modifiers": 1, "wheel": "up", "command": "view.zoomIn", "context": "Timeline"}),
            )
            .unwrap();
        let warnings = view["comboWarnings"].as_array().unwrap();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0]["warning"].as_str().unwrap().contains("zooms the Timeline"), "{warnings:?}");
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "trigger": "wheel", "wheel": "right", "gesture": "direction.right", "timeoutMs": 1000, "command": "playback.toggle", "context": "Timeline"}),
        )
        .unwrap();
        let _ = taken();
        let t = 30_000_000_000u64;
        sample(&mut s, json!({"op": "wheel", "dy": 120, "modifiers": 1, "tNs": t, "widget": "timeline.canvas", "from": "editor"}));
        assert_eq!(taken_commands(), ["view.zoomIn"]);
        sample(&mut s, json!({"op": "wheel", "dy": 120, "modifiers": 0, "tNs": t + 1, "widget": "timeline.canvas", "from": "editor"}));
        assert!(taken_commands().is_empty(), "plain wheel has no combination");
        // gesture, then the wheel within the timeout
        line(&mut s, 8, 120, "timeline.canvas", false, "editor", t + 1_000_000);
        assert_eq!(taken_commands(), ["playhead.nextEdit"]);
        let after = t + 1_000_000 + 200_000_000;
        sample(&mut s, json!({"op": "wheel", "dx": -120, "tNs": after + 500_000_000, "widget": "timeline.canvas", "from": "editor"}));
        assert_eq!(taken_commands(), ["playback.toggle"]);
        sample(&mut s, json!({"op": "wheel", "dx": -120, "tNs": after + 1_500_000_000, "widget": "timeline.canvas", "from": "editor"}));
        assert!(taken_commands().is_empty(), "past the timeout the sequence is over");
        // the key is checked, and hostile deltas are refused
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "wheel", "roles": [3], "command": "view.zoomIn"})).is_err());
        assert!(
            s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "chord", "roles": [3, 4], "wheel": "up", "command": "view.zoomIn"})).is_err()
        );
        assert!(
            s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "wheel", "roles": [3], "wheel": "up", "command": "file.save"})).is_err(),
            "the MG0/V-19 command rule still holds"
        );
        assert!(s.execute("surface.gesture.sample", json!({"op": "wheel", "dy": 200_000, "from": "editor"})).is_err());
        assert!(s.execute("surface.gesture.sample", json!({"op": "wheel", "dy": "up", "from": "editor"})).is_err());
    }

    #[test]
    fn a_rocker_keeps_its_order_and_timeout_and_takes_the_chord() {
        let mut s = session();
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [3, 4], "command": "playback.stop"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": "playback.toggle"})).unwrap();
        let _ = taken();
        let both = |s: &mut Session, first: u32, second: u32, t: u64, gap: u64| {
            sample(s, json!({"op": "press", "code": first, "tNs": t, "from": "editor"}));
            let reply = sample(s, json!({"op": "press", "code": second, "tNs": t + gap, "from": "editor"}));
            sample(s, json!({"op": "move", "x": 0, "y": 0, "tNs": t + gap + 1, "from": "editor"}));
            sample(s, json!({"op": "release", "code": second, "tNs": t + gap + 2, "from": "editor"}));
            sample(s, json!({"op": "release", "code": first, "tNs": t + gap + 3, "from": "editor"}));
            reply
        };
        let t = 40_000_000_000u64;
        let rocked = both(&mut s, 8, 16, t, 100_000_000);
        assert_eq!(rocked["injected"]["feedback"]["command"], "playback.stop");
        assert_eq!(taken_commands(), ["playback.stop"], "the chord on the same roles does not fire too");
        both(&mut s, 16, 8, t + 1_000_000_000, 100_000_000);
        assert_eq!(taken_commands(), ["playback.toggle"], "the other order is the chord");
        both(&mut s, 8, 16, t + 2_000_000_000, 600_000_000);
        assert_eq!(taken_commands(), ["playback.toggle"], "past 400 ms it is the chord");
        // activation on the second button's release
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "trigger": "rocker", "roles": [4, 3], "activation": "release", "timeoutMs": 1000, "command": "playhead.nextEdit"}),
        )
        .unwrap();
        let t = t + 4_000_000_000;
        sample(&mut s, json!({"op": "press", "code": 16, "tNs": t, "from": "editor"}));
        let armed = sample(&mut s, json!({"op": "press", "code": 8, "tNs": t + 700_000_000, "from": "editor"}));
        assert!(armed.get("injected").is_none());
        assert!(taken_commands().is_empty());
        let fired = sample(&mut s, json!({"op": "release", "code": 8, "tNs": t + 800_000_000, "from": "editor"}));
        assert_eq!(fired["injected"]["feedback"]["command"], "playhead.nextEdit");
        sample(&mut s, json!({"op": "release", "code": 16, "tNs": t + 900_000_000, "from": "editor"}));
        assert_eq!(taken_commands(), ["playhead.nextEdit"]);
        // gesture + rocker: the second button counts only after the stroke is drawn
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "trigger": "rocker", "roles": [3, 4], "gesture": "direction.right", "timeoutMs": 2000, "command": "playhead.end"}),
        )
        .unwrap();
        let t = t + 2_000_000_000;
        sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "from": "editor"}));
        for (i, x) in [40, 80, 120].into_iter().enumerate() {
            sample(&mut s, json!({"op": "move", "x": x, "y": 0, "tNs": t + 40_000_000 * (i as u64 + 1), "from": "editor"}));
        }
        let drawn = sample(&mut s, json!({"op": "press", "code": 16, "x": 120, "y": 0, "tNs": t + 200_000_000, "from": "editor"}));
        assert_eq!(drawn["injected"]["feedback"]["command"], "playhead.end");
        sample(&mut s, json!({"op": "release", "code": 16, "x": 120, "y": 0, "tNs": t + 210_000_000, "from": "editor"}));
        sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 220_000_000, "from": "editor"}));
        assert_eq!(taken_commands(), ["playhead.end"], "the stroke itself is not delivered after the rocker");
        // V-14, and the key
        let view = s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop"})).unwrap();
        assert!(view["comboWarnings"].as_array().unwrap().iter().any(|row| row["warning"].as_str().unwrap().starts_with("V-14")));
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [3, 3], "command": "playback.stop"})).is_err());
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [3], "command": "playback.stop"})).is_err());
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "activation": "release", "command": "playback.stop"})).is_err());
        assert!(
            s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [3, 4], "timeoutMs": 60_000, "command": "playback.stop"}))
                .is_err()
        );
    }

    #[test]
    fn a_multi_button_gesture_and_its_chord_never_fire_together() {
        let mut s = session();
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.left", "command": "playhead.prevEdit", "context": "global"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": "playback.stop"})).unwrap();
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "trigger": "gesture", "roles": [4, 3], "gesture": "direction.right", "command": "playback.toggle"}),
        )
        .unwrap();
        let _ = taken();
        let draw = |s: &mut Session, t: u64, dx: i32| {
            sample(s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "from": "editor"}));
            sample(s, json!({"op": "press", "code": 16, "x": 0, "y": 0, "tNs": t + 10_000_000, "from": "editor"}));
            for step in 1..=3 {
                sample(s, json!({"op": "move", "x": dx / 3 * step, "y": 0, "tNs": t + 10_000_000 + 40_000_000 * step as u64, "from": "editor"}));
            }
            sample(s, json!({"op": "release", "code": 16, "x": dx, "y": 0, "tNs": t + 190_000_000, "from": "editor"}));
            sample(s, json!({"op": "release", "code": 8, "x": dx, "y": 0, "tNs": t + 200_000_000, "from": "editor"}))
        };
        let t = 50_000_000_000u64;
        let drawn = draw(&mut s, t, 120);
        assert_eq!(drawn["injected"]["feedback"]["command"], "playback.toggle");
        assert_eq!(taken_commands(), ["playback.toggle"]);
        draw(&mut s, t + 1_000_000_000, -120);
        assert!(taken_commands().is_empty(), "these roles have multi-button gestures: no fallback to the single binding");
        // a press and release without travel is the chord, once, on the first release
        sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 2_000_000_000, "from": "editor"}));
        let held = sample(&mut s, json!({"op": "press", "code": 16, "x": 0, "y": 0, "tNs": t + 2_010_000_000, "from": "editor"}));
        assert!(held.get("injected").is_none());
        sample(&mut s, json!({"op": "tick", "x": 0, "y": 0, "tNs": t + 2_020_000_000, "from": "editor"}));
        let first = sample(&mut s, json!({"op": "release", "code": 16, "x": 0, "y": 0, "tNs": t + 2_030_000_000, "from": "editor"}));
        assert_eq!(first["injected"]["feedback"]["command"], "playback.stop");
        sample(&mut s, json!({"op": "release", "code": 8, "x": 0, "y": 0, "tNs": t + 2_040_000_000, "from": "editor"}));
        assert_eq!(taken_commands(), ["playback.stop"]);
        // without a gesture combination the MG4 chord still fires on press
        s.execute("surface.gesture.combo", json!({"op": "remove", "trigger": "gesture", "roles": [3, 4], "gesture": "direction.right"})).unwrap();
        sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 3_000_000_000, "from": "editor"}));
        let chord = sample(&mut s, json!({"op": "press", "code": 16, "x": 0, "y": 0, "tNs": t + 3_010_000_000, "from": "editor"}));
        assert_eq!(chord["injected"]["feedback"]["command"], "playback.stop");
        sample(&mut s, json!({"op": "release", "code": 16, "x": 0, "y": 0, "tNs": t + 3_020_000_000, "from": "editor"}));
        sample(&mut s, json!({"op": "release", "code": 8, "x": 0, "y": 0, "tNs": t + 3_030_000_000, "from": "editor"}));
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "gesture", "roles": [3, 4], "command": "playback.stop"})).is_err());
        assert!(
            s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "gesture", "roles": [3], "gesture": "direction.up", "command": "playback.stop"}))
                .is_err()
        );
    }

    #[test]
    fn the_object_under_the_pointer_fills_the_missing_parameter_only() {
        let mut s = session();
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "mediaBrowser.openInSource", "context": "MediaBrowser"}))
            .unwrap();
        s.execute(
            "surface.gesture.map",
            json!({"op": "set", "id": "direction.left", "command": "mediaBrowser.favorite", "context": "MediaBrowser", "params": {"path": "/kept"}}),
        )
        .unwrap();
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "roles": [3, 4], "command": "effects.apply", "context": "Timeline", "params": {"effect": "Gaussian Blur"}}),
        )
        .unwrap();
        let _ = taken();
        let asset = json!({"kind": "mediaAsset", "path": "/media/a.mov"});
        let t = 60_000_000_000u64;
        let drag = |s: &mut Session, t: u64, dx: i32, target: &Value| {
            sample(s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "widget": "mediaBrowser.list", "target": target, "from": "editor"}));
            for step in 1..=3 {
                sample(
                    s,
                    json!({"op": "move", "x": dx / 3 * step, "y": 0, "tNs": t + 40_000_000 * step as u64, "widget": "mediaBrowser.list", "from": "editor"}),
                );
            }
            sample(s, json!({"op": "release", "code": 8, "x": dx, "y": 0, "tNs": t + 200_000_000, "widget": "mediaBrowser.list", "from": "editor"}));
        };
        drag(&mut s, t, 120, &asset);
        let events = taken();
        assert_eq!(action_commands(&events), ["mediaBrowser.openInSource"]);
        assert_eq!(events[0]["params"], json!({"path": "/media/a.mov"}));
        drag(&mut s, t + 1_000_000_000, -120, &asset);
        let events = taken();
        assert_eq!(events[0]["params"], json!({"path": "/kept"}), "a parameter the mapping sets is kept");
        drag(&mut s, t + 2_000_000_000, 120, &Value::Null);
        let events = taken();
        assert_eq!(events[0]["params"], json!({}), "no target, no parameter");
        // a clip under the pointer on the Timeline
        let clip = json!({"kind": "timelineClip", "clip": 42});
        sample(&mut s, json!({"op": "press", "code": 8, "tNs": t + 3_000_000_000, "widget": "timeline.canvas", "target": clip, "from": "editor"}));
        sample(
            &mut s,
            json!({"op": "press", "code": 16, "tNs": t + 3_010_000_000, "widget": "timeline.canvas", "target": {"kind": "timelineClip", "clip": 7}, "from": "editor"}),
        );
        sample(&mut s, json!({"op": "release", "code": 16, "tNs": t + 3_020_000_000, "widget": "timeline.canvas", "from": "editor"}));
        sample(&mut s, json!({"op": "release", "code": 8, "tNs": t + 3_030_000_000, "widget": "timeline.canvas", "from": "editor"}));
        let events = taken();
        assert_eq!(action_commands(&events), ["effects.apply"]);
        assert_eq!(events[0]["params"], json!({"effect": "Gaussian Blur", "clips": [42]}), "the target is the one under the first press");
        // the Timeline built-in has no target parameter
        let drawn = line(&mut s, 8, 120, "timeline.canvas", false, "editor", t + 4_000_000_000);
        assert_eq!(drawn["injected"]["feedback"]["command"], "playhead.nextEdit");
        assert_eq!(taken()[0]["params"], json!({}));
        // MG8 [DÖNTÉS 4, t155u]: an incomplete keyframe target is still an error
        assert!(s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": {"kind": "keyframe"}, "from": "editor"})).is_err());
        assert!(
            s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": {"kind": "mediaAsset", "path": "a\nb"}, "from": "editor"})).is_err()
        );
        assert_eq!(target_params("playback.toggle", Value::Null, &clip), Ok(Value::Null));
        assert_eq!(target_params("mediaBrowser.import", json!({"bin": 3}), &asset), Ok(json!({"bin": 3, "paths": ["/media/a.mov"]})));
        assert_eq!(target_params("mediaBrowser.select", Value::Null, &asset), Ok(json!({"paths": ["/media/a.mov"]})));
        assert_eq!(target_params("effects.remove", json!({"index": 0}), &clip), Ok(json!({"index": 0, "clip": 42})));
        assert_eq!(target_params("mediaBrowser.navigate", Value::Null, &asset), Ok(Value::Null));
    }

    #[test]
    fn an_area_drag_is_handed_to_the_panel_and_runs_no_command() {
        let mut s = session();
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "mediaBrowser.favorite", "context": "MediaBrowser"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [3], "area": "add", "context": "MediaBrowser"})).unwrap();
        let _ = taken();
        let t = 70_000_000_000u64;
        sample(&mut s, json!({"op": "press", "code": 8, "x": 10, "y": 20, "tNs": t, "widget": "mediaBrowser.thumbnails", "from": "editor"}));
        for step in 1..=3 {
            sample(
                &mut s,
                json!({"op": "move", "x": 10 + 40 * step, "y": 20 + 30 * step, "tNs": t + 40_000_000 * step as u64, "widget": "mediaBrowser.thumbnails", "from": "editor"}),
            );
        }
        let done = sample(
            &mut s,
            json!({"op": "release", "code": 8, "x": 130, "y": 110, "tNs": t + 200_000_000, "widget": "mediaBrowser.thumbnails", "from": "editor"}),
        );
        assert_eq!(done["area"], json!({"op": "add", "context": "MediaBrowser", "from": [10, 20], "to": [130, 110]}));
        assert!(done.get("injected").is_none());
        assert!(taken_commands().is_empty(), "the area wins over the gesture mapped in the same context");
        // a click without travel is not an area
        sample(&mut s, json!({"op": "press", "code": 8, "x": 10, "y": 20, "tNs": t + 1_000_000_000, "widget": "mediaBrowser.thumbnails", "from": "editor"}));
        let click = sample(
            &mut s,
            json!({"op": "release", "code": 8, "x": 10, "y": 20, "tNs": t + 1_100_000_000, "widget": "mediaBrowser.thumbnails", "from": "editor"}),
        );
        assert!(click.get("area").is_none());
        // the Timeline is not an area context unless the user names it; there it is only a gesture
        let drawn = line(&mut s, 8, 120, "timeline.canvas", false, "editor", t + 2_000_000_000);
        assert!(drawn.get("area").is_none());
        assert_eq!(drawn["injected"]["feedback"]["command"], "playhead.nextEdit");
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [3], "area": "add", "command": "playback.stop"})).is_err());
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [3]})).is_err());
        let view =
            s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [0], "area": "select", "context": "MediaBrowser"})).unwrap();
        assert!(view["comboWarnings"].as_array().unwrap().iter().any(|row| row["warning"].as_str().unwrap().contains("rubber-band")));
        // the combinations survive export and import
        let exported = s.execute("surface.gesture.profile", json!({"op": "export"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "remove", "trigger": "area", "roles": [3], "area": "add", "context": "MediaBrowser"})).unwrap();
        let back = s.execute("surface.gesture.profile", json!({"op": "import", "document": exported["document"].clone()})).unwrap();
        let rows = back["combinations"].as_array().unwrap();
        assert!(rows.iter().any(|row| row["trigger"] == "area" && row["area"] == "add" && row["roles"] == json!([3])), "{rows:?}");
    }

    // ------------------------------------------- §2.10 exception: GUI buttons in the window

    fn window(s: &mut Session, body: Value) -> Value {
        let mut body = body;
        body["from"] = json!("window");
        if body.get("widget").is_none() {
            body["widget"] = json!("timeline.canvas");
        }
        s.execute("surface.gesture.sample", body).unwrap()
    }

    fn armed_with_side_buttons() -> Session {
        let mut s = session();
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        let _ = taken();
        s
    }

    #[test]
    fn a_waiting_primary_press_changes_nothing_until_a_combination_claims_it() {
        let mut s = armed_with_side_buttons();
        let idle = window(&mut s, json!({"op": "focus"}));
        assert_eq!(idle["probeCodes"], json!([]), "no combination starts with the primary");
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop", "context": "Timeline"}))
            .unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [0, 3], "command": "playback.toggle", "context": "Timeline"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "hold", "roles": [0], "command": "playhead.end", "context": "Timeline"})).unwrap();
        let t = 80_000_000_000u64;
        let probed = window(&mut s, json!({"op": "press", "code": 1, "x": 10, "y": 10, "tNs": t, "probe": true}));
        assert_eq!(probed["probeCodes"], json!([1]));
        assert_eq!(probed["buttonClaims"], json!([2, 8]), "the secondary completes the rocker, the side button the chord");
        assert!(probed["buttons"].as_array().unwrap().iter().all(|b| b["pressed"] == false), "the runtime did not see it");
        // a plain click and a held primary: nothing runs, not even the hold on the primary
        let released = window(&mut s, json!({"op": "release", "code": 1, "x": 10, "y": 10, "tNs": t + 900_000_000}));
        assert_eq!(released["buttonClaims"], json!([]));
        assert!(taken_commands().is_empty());
        // the side button alone while the primary waits: the MG4 stroke, from its own press
        window(&mut s, json!({"op": "press", "code": 1, "x": 0, "y": 0, "tNs": t + 1_000_000_000, "probe": true}));
        let drawn = line(&mut s, 8, 120, "timeline.canvas", false, "window", t + 1_100_000_000);
        assert_eq!(drawn["injected"]["feedback"]["command"], "playhead.nextEdit");
        window(&mut s, json!({"op": "release", "code": 1, "tNs": t + 1_400_000_000}));
        assert_eq!(taken_commands(), ["playhead.nextEdit"]);
        // the claimed secondary: the primary joins first, and the rocker runs once
        window(&mut s, json!({"op": "press", "code": 1, "x": 0, "y": 0, "tNs": t + 2_000_000_000, "probe": true}));
        let rocked = window(&mut s, json!({"op": "press", "code": 2, "x": 0, "y": 0, "tNs": t + 2_100_000_000, "claimed": true}));
        assert_eq!(rocked["injected"]["feedback"]["command"], "playback.stop");
        window(&mut s, json!({"op": "release", "code": 2, "tNs": t + 2_200_000_000}));
        window(&mut s, json!({"op": "release", "code": 1, "tNs": t + 2_300_000_000}));
        assert_eq!(taken_commands(), ["playback.stop"]);
        // the claimed side button after the waiting primary: the chord
        window(&mut s, json!({"op": "press", "code": 1, "x": 0, "y": 0, "tNs": t + 3_000_000_000, "probe": true}));
        let chord = window(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 3_100_000_000, "claimed": true}));
        assert_eq!(chord["injected"]["feedback"]["command"], "playback.toggle");
        assert_eq!(chord["wheelClaims"], json!([]), "a GUI button down: the window keeps the wheel");
        window(&mut s, json!({"op": "release", "code": 8, "tNs": t + 3_200_000_000}));
        window(&mut s, json!({"op": "release", "code": 1, "tNs": t + 3_300_000_000}));
        assert_eq!(taken_commands(), ["playback.toggle"]);
        // another context: nothing is claimed
        let elsewhere = window(&mut s, json!({"op": "press", "code": 1, "tNs": t + 4_000_000_000, "probe": true, "widget": "mediaBrowser.list"}));
        assert_eq!(elsewhere["buttonClaims"], json!([]));
        window(&mut s, json!({"op": "release", "code": 1, "tNs": t + 4_100_000_000, "widget": "mediaBrowser.list"}));
        // a modified or conflicting primary press does not wait
        let modified = window(&mut s, json!({"op": "press", "code": 1, "tNs": t + 5_000_000_000, "probe": true, "modifiers": 1}));
        assert_eq!(modified["buttonClaims"], json!([]));
        assert!(taken_commands().is_empty());
    }

    #[test]
    fn gui_buttons_taken_by_the_window_run_only_their_combination() {
        let mut s = armed_with_side_buttons();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.left", "command": "playhead.prevEdit", "context": "Timeline"})).unwrap();
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "trigger": "gesture", "roles": [0, 1], "gesture": "direction.right", "command": "playback.toggle", "context": "Timeline"}),
        )
        .unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [0, 2], "area": "select", "context": "MediaBrowser"})).unwrap();
        let draw = |s: &mut Session, t: u64, dx: i32, second: u32, widget: &str| {
            window(s, json!({"op": "press", "code": 1, "x": 0, "y": 0, "tNs": t, "probe": true, "widget": widget}));
            let claims = window(s, json!({"op": "move", "x": 0, "y": 0, "tNs": t + 1, "widget": widget}))["buttonClaims"].clone();
            window(s, json!({"op": "press", "code": second, "x": 0, "y": 0, "tNs": t + 10_000_000, "claimed": true, "widget": widget}));
            for step in 1..=3 {
                window(s, json!({"op": "move", "x": dx / 3 * step, "y": 0, "tNs": t + 10_000_000 + 40_000_000 * step as u64, "widget": widget}));
            }
            window(s, json!({"op": "release", "code": second, "x": dx, "y": 0, "tNs": t + 190_000_000, "widget": widget}));
            (claims, window(s, json!({"op": "release", "code": 1, "x": dx, "y": 0, "tNs": t + 200_000_000, "widget": widget})))
        };
        let t = 90_000_000_000u64;
        let (_, drawn) = draw(&mut s, t, 120, 2, "timeline.canvas");
        assert_eq!(drawn["injected"]["feedback"]["command"], "playback.toggle");
        assert_eq!(taken_commands(), ["playback.toggle"]);
        draw(&mut s, t + 1_000_000_000, -120, 2, "timeline.canvas");
        assert!(taken_commands().is_empty(), "two GUI buttons never fall back to the single binding");
        let (claims, area) = draw(&mut s, t + 2_000_000_000, 90, 4, "mediaBrowser.thumbnails");
        assert_eq!(claims, json!([4]));
        assert_eq!(area["area"]["op"], "select");
        assert!(taken_commands().is_empty());
        // the MG4 paths are as before: a secondary press is a conflict and nothing runs
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playhead.end", "context": "Timeline"})).unwrap();
        line(&mut s, 2, 120, "timeline.canvas", true, "window", t + 3_000_000_000);
        assert!(taken_commands().is_empty());
        // warnings: a GUI button first that is not the primary stays in the stroke editor
        let view = s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [1, 0], "command": "playback.stop"})).unwrap();
        let rows = view["comboWarnings"].as_array().unwrap();
        assert!(rows.iter().any(|row| row["key"] == "rocker.1.0.m0" && row["warning"].as_str().unwrap().contains("only in the stroke editor")), "{rows:?}");
        assert!(!rows.iter().any(|row| row["key"] == "gesture.0.1.m0.direction.right"), "{rows:?}");
        let probe = window(&mut s, json!({"op": "press", "code": 1, "tNs": t + 4_000_000_000, "probe": true}));
        assert!(probe["buttonClaims"].as_array().unwrap().iter().all(|code| *code != json!(1)));
    }

    // ------------------------------------------------------------ MG6: validation

    /// MG6 persistence: every MG5 trigger, the names, thresholds, HUD and arming come back
    /// after a restart (a new session that reads the profile directory and the sidecar).
    #[test]
    fn mg6_the_whole_setup_survives_a_restart() {
        let dir = crate::media_test_util::tmp_dir("gesture-mg6-restart");
        let prefs_path = dir.join("preferences.json");
        crate::surface_runtime::reset();
        reset();
        let mut s = Session { prefs_path: Some(prefs_path.clone()), ..Session::default() };
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.configure", json!({"armed": true, "hand": "left", "buttonCode": 8, "buttonName": "Thumb"})).unwrap();
        s.execute("surface.gesture.configure", json!({"thresholds": {"minLengthPx": 40, "holdMs": 650}, "hud": {"contrast": true, "reduced": true}})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.left", "command": "playhead.prevEdit", "context": "Timeline"})).unwrap();
        for combo in [
            json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop", "context": "Timeline", "timeoutMs": 300, "activation": "release"}),
            json!({"op": "set", "trigger": "wheel", "roles": [3], "wheel": "up", "command": "view.zoomIn", "context": "Timeline"}),
            json!({"op": "set", "trigger": "gesture", "roles": [0, 3], "gesture": "direction.right", "command": "playback.toggle", "context": "Timeline"}),
            json!({"op": "set", "trigger": "area", "roles": [0, 2], "area": "add", "context": "MediaBrowser"}),
            json!({"op": "set", "trigger": "hold", "roles": [4], "command": "playhead.end", "modifiers": 1}),
            json!({"op": "set", "roles": [3, 4], "command": "effects.apply", "params": {"effect": "blur"}, "context": "Effects"}),
        ] {
            s.execute("surface.gesture.combo", combo).unwrap();
        }
        let before = s.execute("surface.gesture.profile", json!({"op": "save"})).unwrap();
        assert!(dir.join(crate::surface_profile::dir_for(&dir)).exists() || crate::surface_profile::dir_for(&dir).join(SIDECAR).exists());
        // a new process: fresh state, the profiles read back from disk
        crate::surface_runtime::reset();
        reset();
        let mut again = Session { prefs_path: Some(prefs_path), ..Session::default() };
        let warnings = crate::surface_profile::load_into(&mut again.prefs.control_surfaces, &crate::surface_profile::dir_for(&dir));
        assert!(warnings.is_empty(), "{warnings:?}");
        let after = again.execute("surface.gesture.inspect", json!({})).unwrap();
        for key in ["enabled", "armed", "hand", "thresholds", "hud", "mappings", "combinations", "comboWarnings", "templates"] {
            assert_eq!(after[key], before[key], "{key} after a restart");
        }
        let names = |view: &Value| view["learned"].as_array().unwrap().iter().map(|b| (b["code"].clone(), b["name"].clone())).collect::<Vec<_>>();
        assert_eq!(names(&after), names(&before), "learned buttons and their names");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// AC-05 (engine side, synthetic): release → `surfaceAction` for a mapped stroke. The plan's
    /// p95 ≤ 10 ms is measured on the reference machine (deferred); this keeps the same bound
    /// as a CI guard and prints the figure for the MG6 report.
    #[test]
    fn mg6_release_to_surface_action_p95_stays_within_the_bound() {
        let mut s = session();
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle", "context": "Timeline"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop", "context": "Timeline"}))
            .unwrap();
        let _ = taken();
        let mut micros: Vec<u128> = Vec::new();
        for round in 0..400u64 {
            let t = 100_000_000_000 + round * 1_000_000_000;
            sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "timeline.canvas"}));
            for step in 1..=8u64 {
                sample(&mut s, json!({"op": "move", "x": 15 * step, "y": 0, "tNs": t + 20_000_000 * step, "from": "window", "widget": "timeline.canvas"}));
            }
            let start = Instant::now();
            let reply =
                sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 200_000_000, "from": "window", "widget": "timeline.canvas"}));
            micros.push(start.elapsed().as_micros());
            assert_eq!(reply["injected"]["feedback"]["command"], "playback.toggle");
        }
        assert_eq!(taken_commands().len(), 400);
        micros.sort_unstable();
        let p95 = micros[micros.len() * 95 / 100 - 1];
        eprintln!("MG6 engine release→surfaceAction: median {} µs, p95 {} µs, max {} µs (n=400)", micros[200], p95, micros[399]);
        assert!(p95 <= 10_000, "p95 {p95} µs");
    }

    /// Plan §16 focus loss and device disconnect (the Qt path has one pointer; a disconnect
    /// reaches the engine as a focus loss): held, waiting and GUI-owned buttons all go up with
    /// no command, and the next plain click is MG4's again.
    #[test]
    fn mg6_focus_loss_in_every_state_leaves_nothing_held() {
        let mut s = armed_with_side_buttons();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop", "context": "Timeline"}))
            .unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": "playback.toggle", "context": "Timeline"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "hold", "roles": [3], "command": "playhead.end", "context": "Timeline"})).unwrap();
        let t = 200_000_000_000u64;
        let states: Vec<Vec<Value>> = vec![
            vec![json!({"op": "press", "code": 1, "tNs": t, "probe": true})],
            vec![json!({"op": "press", "code": 1, "tNs": t, "probe": true}), json!({"op": "press", "code": 2, "tNs": t + 10, "claimed": true})],
            vec![json!({"op": "press", "code": 8, "tNs": t})],
            vec![json!({"op": "press", "code": 8, "tNs": t}), json!({"op": "move", "x": 50, "y": 0, "tNs": t + 50_000_000})],
        ];
        for (index, steps) in states.into_iter().enumerate() {
            let base = t + index as u64 * 10_000_000_000;
            for mut step in steps {
                step["tNs"] = json!(step["tNs"].as_u64().unwrap() + index as u64 * 10_000_000_000);
                window(&mut s, step);
            }
            let _ = taken();
            let lost = window(&mut s, json!({"op": "focus", "tNs": base + 300_000_000}));
            assert!(lost["buttons"].as_array().unwrap().iter().all(|b| b["pressed"] == false), "state {index}: {lost}");
            assert_eq!(lost["buttonClaims"], json!([]), "state {index}");
            assert!(taken().is_empty(), "state {index}: the focus loss runs nothing");
            // late releases of the buttons that were down, and a long wait: still nothing
            for code in [1, 2, 8] {
                window(&mut s, json!({"op": "release", "code": code, "tNs": base + 400_000_000}));
            }
            window(&mut s, json!({"op": "tick", "tNs": base + 5_000_000_000}));
            assert!(taken().is_empty(), "state {index}: nothing after the focus loss");
        }
    }

    /// Plan §23 "hosszú használat" and §26 "input state beragadás": a long pseudo-random stream
    /// of window and editor samples, probes and claims never panics, keeps the trail bounded,
    /// and a focus loss always leaves every button up and nothing claimed.
    #[test]
    fn mg6_a_long_random_stream_never_sticks() {
        let mut s = armed_with_side_buttons();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop", "context": "Timeline"}))
            .unwrap();
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "trigger": "gesture", "roles": [0, 3], "gesture": "direction.right", "command": "playback.toggle", "context": "Timeline"}),
        )
        .unwrap();
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "trigger": "wheel", "roles": [3], "wheel": "up", "command": "view.zoomIn", "context": "Timeline"}),
        )
        .unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.left", "command": "playhead.prevEdit", "context": "Timeline"})).unwrap();
        let mut seed: u64 = 0x5eed_cfa4;
        let mut next = |bound: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % bound
        };
        let mut t = 300_000_000_000u64;
        let widgets = ["timeline.canvas", "mediaBrowser.list", "panel.Effects", "settings.controlSurfaces.gesture.pad"];
        for round in 0..20_000u32 {
            t += 1_000_000 + next(40_000_000);
            let code = [1u64, 2, 4, 8, 16, 32][next(6) as usize];
            let op = ["press", "release", "move", "move", "move", "wheel", "tick", "cancel"][next(8) as usize];
            let mut body = json!({
                "op": op, "x": next(800) as i64 - 400, "y": next(600) as i64 - 300, "tNs": t,
                "from": if next(5) == 0 { "editor" } else { "window" },
                "widget": widgets[next(widgets.len() as u64) as usize],
                "conflict": next(10) == 0,
                "modifiers": if next(8) == 0 { 1 } else { 0 },
            });
            if matches!(op, "press" | "release") {
                body["code"] = json!(code);
            }
            if op == "press" && code == 1 && next(2) == 0 {
                body["probe"] = json!(true);
            }
            if op == "press" && next(3) == 0 {
                body["claimed"] = json!(true);
            }
            if op == "wheel" {
                body["dy"] = json!([120, -120, 240, 960][next(4) as usize]);
            }
            let reply = s.execute("surface.gesture.sample", body);
            if let Ok(view) = &reply {
                assert!(view["hudFrame"]["trail"].as_array().map_or(0, Vec::len) <= 64, "round {round}");
            }
            if round % 97 == 96 {
                let _ = taken();
                let lost = window(&mut s, json!({"op": "focus", "tNs": t}));
                assert!(lost["buttons"].as_array().unwrap().iter().all(|b| b["pressed"] == false), "round {round}: {lost}");
                assert_eq!(lost["buttonClaims"], json!([]), "round {round}");
                assert_eq!(lost["wheelClaims"], json!([]), "round {round}");
                assert!(taken().is_empty(), "round {round}: a focus loss runs nothing");
            }
        }
        let _ = taken();
    }

    /// MG6 D1: the learned table is stored (`learnedButtons`), an older file without it loads
    /// and leaves the table alone, suspicious rows are skipped, and a profile delete drops it.
    #[test]
    fn mg6_learned_buttons_load_from_old_and_hostile_files_and_go_with_delete() {
        let dir = crate::media_test_util::tmp_dir("gesture-mg6-learned");
        let prefs_path = dir.join("preferences.json");
        crate::surface_runtime::reset();
        reset();
        let mut s = Session { prefs_path: Some(prefs_path.clone()), ..Session::default() };
        learn_side_buttons(&mut s);
        s.execute("surface.gesture.profile", json!({"op": "save"})).unwrap();
        let sidecar = crate::surface_profile::dir_for(&dir).join(SIDECAR);
        let saved: Value = serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
        assert_eq!(saved["learnedButtons"], json!([{"code": 8, "role": 3}, {"code": 16, "role": 4}]));

        // a new process reads the table back: code 8 is learned-0 again without a Learn
        crate::surface_runtime::reset();
        reset();
        let mut again = Session { prefs_path: Some(prefs_path), ..Session::default() };
        again.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        let pressed = sample(&mut again, json!({"op": "press", "code": 8, "tNs": 5_000, "from": "editor"}));
        assert_eq!(pressed["button"]["role"], "learned-0");
        sample(&mut again, json!({"op": "release", "code": 8, "tNs": 6_000, "from": "editor"}));
        assert_eq!(with_ui(|ui| ui.runtime.learned_table()), vec![(8, 0), (16, 1)]);

        // an older file without the field: the running table stays
        let mut old = saved.clone();
        old.as_object_mut().unwrap().remove("learnedButtons");
        with_ui(|ui| apply_sidecar_to(ui, &old)).unwrap();
        assert_eq!(with_ui(|ui| ui.runtime.learned_table()), vec![(8, 0), (16, 1)]);

        // a hostile file: only the sound rows come back
        let mut rows = vec![
            json!({"code": 8, "role": 3}),
            json!({"code": 1, "role": 5}),
            json!({"code": 32, "role": 2}),
            json!({"code": 8, "role": 6}),
            json!({"code": 64, "role": 3}),
            json!({"code": "x", "role": 7}),
            json!({"code": 0, "role": 8}),
            json!({"code": 128, "role": 4}),
        ];
        rows.extend((0..300u32).map(|i| json!({"code": 1_000 + i, "role": 100 + i})));
        let mut hostile = saved.clone();
        hostile["learnedButtons"] = Value::Array(rows);
        with_ui(|ui| apply_sidecar_to(ui, &hostile)).unwrap();
        let table = with_ui(|ui| ui.runtime.learned_table());
        assert_eq!(table[..2], [(8, 0), (128, 1)]);
        assert_eq!(table.len(), 2 + (MAX_LEARNED_ROWS - 8), "rows past the limit are not read");

        // delete: the roles go at once, and the stored table is empty
        let deleted = again.execute("surface.gesture.profile", json!({"op": "delete"})).unwrap();
        assert!(deleted["learned"].as_array().unwrap().is_empty());
        assert!(with_ui(|ui| ui.runtime.learned_table()).is_empty());
        let stored: Value = serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
        assert_eq!(stored["learnedButtons"], json!([]));
        let plain = sample(&mut again, json!({"op": "press", "code": 8, "tNs": 9_000, "from": "editor"}));
        assert_ne!(plain["button"]["role"], "learned-0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MG6 D3: the HUD trail is a rolling window of the latest 64 points, it does not stop.
    #[test]
    fn mg6_the_hud_trail_follows_the_latest_points() {
        let mut s = armed_with_side_buttons();
        let t = 400_000_000_000u64;
        window(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t}));
        let mut last = Value::Null;
        for step in 1..=200i64 {
            last = window(&mut s, json!({"op": "move", "x": step, "y": 0, "tNs": t + 1_000_000 * step as u64}));
        }
        let trail = last["hudFrame"]["trail"].as_array().unwrap().clone();
        assert_eq!(trail.len(), HUD_TRAIL);
        assert_eq!(trail.last().unwrap(), &json!([200, 0]));
        assert_eq!(trail.first().unwrap(), &json!([137, 0]));
        window(&mut s, json!({"op": "release", "code": 8, "x": 200, "y": 0, "tNs": t + 300_000_000}));
    }

    /// MG6 D2 (engine side): the window now sends window coordinates. Recognition is relative,
    /// so the same stroke gives the same command wherever it starts.
    #[test]
    fn mg6_recognition_does_not_depend_on_the_coordinate_origin() {
        let mut s = armed_with_side_buttons();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle", "context": "Timeline"})).unwrap();
        let _ = taken();
        for (round, (ox, oy)) in [(0i64, 0i64), (640, 360), (-300, -200)].into_iter().enumerate() {
            let t = 500_000_000_000u64 + round as u64 * 10_000_000_000;
            window(&mut s, json!({"op": "press", "code": 8, "x": ox, "y": oy, "tNs": t}));
            for step in 1..=8i64 {
                window(&mut s, json!({"op": "move", "x": ox + 15 * step, "y": oy, "tNs": t + 20_000_000 * step as u64}));
            }
            let reply = window(&mut s, json!({"op": "release", "code": 8, "x": ox + 120, "y": oy, "tNs": t + 200_000_000}));
            assert_eq!(reply["injected"]["feedback"]["command"], "playback.toggle", "origin ({ox}, {oy})");
        }
        assert_eq!(taken_commands(), ["playback.toggle", "playback.toggle", "playback.toggle"]);
    }
}

/// MG7 E4 (plan 3.6, 3.7, 3.9, 9.3, 9.4): the evdev path into the recogniser.
#[cfg(test)]
mod mg7_tests {
    use super::*;

    const DEV: &str = "evdev:3:046d:c08b:s:ABC:i0:mouse";
    const SIDE: u16 = 0x113;
    const T0: u64 = 50_000_000_000;

    fn s_new() -> Session {
        crate::surface_runtime::reset();
        reset();
        Session::default()
    }

    fn q(s: &mut Session, body: Value) -> Value {
        s.execute("surface.gesture.sample", body).unwrap()
    }

    fn ev(s: &Session, code: u16, down: bool, at: u64) -> Value {
        evdev_button(s, DEV, code, down, at, Some(2_000_000)).unwrap()
    }

    fn actions() -> Vec<String> {
        crate::surface_runtime::with(|rt| rt.take_events())
            .iter()
            .filter(|e| e["event"] == "surfaceAction")
            .filter_map(|e| e["command"].as_str().map(str::to_string))
            .collect()
    }

    /// Learn pairs BTN_SIDE with Qt 8 (Qt first, evdev 3 ms later), maps a stroke and arms.
    fn paired() -> Session {
        let mut s = s_new();
        assert!(evdev_set_device(DEV, true));
        evdev_present(&[(DEV.to_string(), false)]);
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        q(&mut s, json!({"op": "press", "code": 8, "tNs": 1_000_000_000u64}));
        ev(&s, SIDE, true, 1_003_000_000);
        q(&mut s, json!({"op": "release", "code": 8, "tNs": 1_100_000_000u64}));
        ev(&s, SIDE, false, 1_100_000_000);
        s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
        s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle", "context": "Timeline"})).unwrap();
        let _ = actions();
        s
    }

    fn moves(s: &mut Session, t: u64) {
        for step in 1..=8u64 {
            q(s, json!({"op": "move", "x": 15 * step, "y": 0, "tNs": t + 20_000_000 * step, "from": "window", "widget": "timeline.canvas"}));
        }
    }

    #[test]
    fn learn_pairs_the_evdev_button_with_its_qt_copy_and_dispatches_nothing() {
        let s = paired();
        let view = with_ui(|ui| evdev_json(ui));
        let dev = &view["devices"][0];
        assert_eq!(dev["device"], DEV);
        assert_eq!(dev["learned"], json!([SIDE]));
        assert_eq!(dev["pairs"], json!([{"evdevCode": SIDE, "qt": 8}]));
        assert_eq!(dev["pairSamples"], json!([-3.0]), "d = t_qt − t_ev");
        assert_eq!(evdev_gate(DEV), Some((false, [SIDE].into())));
        drop(s);
    }

    /// AC-09: an evdev button with no Qt copy becomes an evdev-only learned button; Learn runs
    /// nothing.
    #[test]
    fn ac09_an_unpaired_evdev_button_is_learned_and_nothing_runs() {
        let mut s = s_new();
        evdev_set_device(DEV, true);
        evdev_present(&[(DEV.to_string(), false)]);
        s.execute("surface.gesture.configure", json!({"enabled": true, "armed": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        assert_eq!(evdev_gate(DEV), Some((true, Default::default())), "Learn opens the gate");
        ev(&s, 0x118, true, T0);
        evdev_tick(&s, T0 + 60_000_000).unwrap();
        let learned = with_ui(|ui| ui.runtime.learned_table());
        assert!(learned.contains(&(gesture_evdev::evdev_only_code(0x118), 0)), "{learned:?}");
        let view = with_ui(|ui| evdev_json(ui));
        assert_eq!(view["devices"][0]["pairs"], json!([]));
        assert_eq!(view["last"]["duplicate"], "unpaired");
        assert!(actions().is_empty());
    }

    /// AC-04 / V-10 (decision 6/6): fail-closed until `activate`; `focus` closes again.
    #[test]
    fn ac04_v10_evdev_counts_only_while_the_window_is_active() {
        let mut s = paired();
        assert_eq!(ev(&s, SIDE, true, T0), Value::Null, "no activate yet");
        assert_eq!(ev(&s, SIDE, false, T0 + 1), Value::Null);
        assert_eq!(with_ui(|ui| ui.evdev_dropped), 1);
        q(&mut s, json!({"op": "activate", "from": "window"}));
        q(&mut s, json!({"op": "move", "x": 0, "y": 0, "tNs": T0, "from": "window", "widget": "timeline.canvas"}));
        let press = ev(&s, SIDE, true, T0 + 1_000_000);
        assert_eq!(press["button"]["path"], "evdev");
        assert_eq!(press["button"]["evdevName"], "BTN_SIDE");
        assert_eq!(press["button"]["pairedQt"], 8);
        assert_eq!(press["button"]["readLagMs"], json!(2.0));
        moves(&mut s, T0 + 1_000_000);
        let release = ev(&s, SIDE, false, T0 + 200_000_000);
        assert_eq!(release["injected"]["feedback"]["command"], "playback.toggle");
        assert_eq!(actions(), ["playback.toggle"]);
        q(&mut s, json!({"op": "focus", "from": "window"}));
        assert_eq!(ev(&s, SIDE, true, T0 + 1_000_000_000), Value::Null, "focus lost: closed again");
        assert!(actions().is_empty());
    }

    /// V-11 (6/8, 6/20): one button, one source. Evdev first: the Qt copy only moves.
    #[test]
    fn v11_the_qt_copy_of_an_evdev_press_is_absorbed() {
        let mut s = paired();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        q(&mut s, json!({"op": "move", "x": 0, "y": 0, "tNs": T0, "from": "window", "widget": "timeline.canvas"}));
        ev(&s, SIDE, true, T0 + 1_000_000);
        let copy = q(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": T0 + 4_000_000, "from": "window", "widget": "timeline.canvas"}));
        assert_eq!(copy["duplicate"], "absorbed");
        assert_eq!(copy["evdevButton"]["deltaMs"], json!(3.0));
        moves(&mut s, T0 + 4_000_000);
        let qt_up = q(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": T0 + 199_000_000, "from": "window", "widget": "timeline.canvas"}));
        assert_eq!(qt_up["duplicate"], "absorbed");
        ev(&s, SIDE, false, T0 + 200_000_000);
        assert_eq!(actions(), ["playback.toggle"], "one command, not two");
        assert_eq!(with_ui(|ui| ui.evdev["evdev:3:046d:c08b:s:ABC:i0:mouse"].window.len()), 2, "the copy added a sample");
    }

    /// 9.4 M1: Qt first, then evdev within w: the held Qt press is the copy.
    #[test]
    fn a_qt_press_that_comes_first_waits_and_is_absorbed() {
        let mut s = paired();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        let held = q(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": T0, "from": "window", "widget": "timeline.canvas"}));
        assert_eq!(held["held"], true);
        let press = ev(&s, SIDE, true, T0 + 5_000_000);
        assert_eq!(press["button"]["duplicate"], "absorbed");
        assert_eq!(press["button"]["deltaMs"], json!(-5.0));
        moves(&mut s, T0 + 5_000_000);
        q(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": T0 + 199_000_000, "from": "window", "widget": "timeline.canvas"}));
        ev(&s, SIDE, false, T0 + 200_000_000);
        assert_eq!(actions(), ["playback.toggle"]);
    }

    /// 9.4 M1: no evdev press (another mouse, or KWin): the Qt press goes the Qt way after at
    /// most w, with its own time stamp, not lost.
    #[test]
    fn a_qt_press_without_an_evdev_press_goes_the_qt_way_after_the_window() {
        let mut s = paired();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        assert_eq!(q(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": T0, "from": "window", "widget": "timeline.canvas"}))["held"], true);
        evdev_tick(&s, T0 + 49_000_000).unwrap();
        assert!(with_ui(|ui| !ui.runtime.is_pressed(8)), "not before w (50 ms)");
        evdev_tick(&s, T0 + 50_000_000).unwrap();
        assert!(with_ui(|ui| ui.runtime.is_pressed(8)), "after w: the Qt path");
        moves(&mut s, T0);
        let up = q(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": T0 + 200_000_000, "from": "window", "widget": "timeline.canvas"}));
        assert!(up.get("duplicate").is_none());
        assert_eq!(actions(), ["playback.toggle"]);
    }

    /// D8 and plan 3.2: evdev left/right/middle and unlearned keyboard-node codes do nothing;
    /// a switched-off device is not read; a device that is not connected absorbs nothing.
    #[test]
    fn evdev_gives_only_learned_extra_buttons() {
        let mut s = paired();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        assert_eq!(ev(&s, gesture_evdev::BTN_LEFT, true, T0), Value::Null);
        assert_eq!(ev(&s, gesture_evdev::BTN_RIGHT, true, T0), Value::Null);
        evdev_present(&[(DEV.to_string(), true)]);
        assert_eq!(ev(&s, 0x1e, true, T0), Value::Null, "keyboard-like node: KEY_A was not learned");
        evdev_set_device(DEV, false);
        assert_eq!(evdev_wanted(), Vec::<String>::new());
        assert_eq!(ev(&s, SIDE, true, T0), Value::Null);
        evdev_set_device(DEV, true);
        evdev_present(&[]);
        let plain = q(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": T0, "from": "window"}));
        assert!(plain.get("held").is_none(), "an unplugged device holds no Qt press");
        assert!(actions().is_empty());
        assert!(!evdev_set_device("evdev:other", true) || with_ui(|ui| ui.evdev.len()) <= gesture_evdev::MAX_DEVICES);
    }

    /// Focus lost with an evdev button down: released with no command, nothing stays held.
    #[test]
    fn focus_loss_releases_evdev_buttons() {
        let mut s = paired();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        ev(&s, SIDE, true, T0);
        assert!(with_ui(|ui| ui.runtime.is_pressed(8)));
        q(&mut s, json!({"op": "focus", "from": "window"}));
        assert!(with_ui(|ui| !ui.runtime.is_pressed(8) && ui.evdev_down.is_empty()));
        assert_eq!(ev(&s, SIDE, false, T0 + 1), Value::Null, "its late release is ignored");
        assert!(actions().is_empty());
    }

    /// AC-05 S1 (3.9, decision 6/11): evdev release → `surfaceAction`, p95 ≤ 10 ms on the box
    /// (synthetic; the reference machine runs the same test, P11).
    #[test]
    fn mg7_evdev_release_to_surface_action_p95_stays_within_the_bound() {
        let mut s = paired();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        let mut micros: Vec<u128> = Vec::new();
        for round in 0..400u64 {
            let t = 100_000_000_000 + round * 1_000_000_000;
            q(&mut s, json!({"op": "move", "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "timeline.canvas"}));
            ev(&s, SIDE, true, t + 1_000_000);
            moves(&mut s, t + 1_000_000);
            let start = Instant::now();
            let reply = ev(&s, SIDE, false, t + 200_000_000);
            micros.push(start.elapsed().as_micros());
            assert_eq!(reply["injected"]["feedback"]["command"], "playback.toggle");
        }
        assert_eq!(actions().len(), 400);
        micros.sort_unstable();
        let p95 = micros[micros.len() * 95 / 100 - 1];
        eprintln!("MG7 engine evdev release→surfaceAction: median {} µs, p95 {} µs, max {} µs (n=400)", micros[200], p95, micros[399]);
        assert!(p95 <= 10_000, "p95 {p95} µs");
    }
    // ---- MG7 E5: handedness on evdev and V-14 (plan chapter 4; D11, 6/14, 6/15, 6/23) ----

    const L: u16 = gesture_evdev::BTN_LEFT;
    const R: u16 = gesture_evdev::BTN_RIGHT;
    const MS: u64 = 1_000_000;

    fn learning() -> Session {
        let mut s = s_new();
        assert!(evdev_set_device(DEV, true));
        evdev_present(&[(DEV.to_string(), false)]);
        s.execute("surface.gesture.configure", json!({"enabled": true, "armed": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        s
    }

    fn hand() -> Value {
        with_ui(|ui| ui.evdev.get(DEV).map(|d| d.hand.to_json()).unwrap_or(Value::Null))
    }

    /// 8.4/4 (b), AC-18 (1) through the engine: the calibrating Learn sees the same press on
    /// both paths and finds the swap, for both system settings and both orders; the evdev role
    /// then equals the Qt role. `BTN_LEFT/RIGHT` are never learned or paired and run nothing (D8).
    #[test]
    fn e5_ac18_learn_calibrates_the_swap_and_both_paths_agree() {
        let mut s = learning();
        // right-handed system, Qt first: physical left = Qt Left
        q(&mut s, json!({"op": "press", "code": 1, "tNs": T0}));
        let press = ev(&s, L, true, T0 + 2 * MS);
        assert_eq!(press["evdevPath"]["last"]["evdevName"], "BTN_LEFT");
        assert_eq!(press["evdevPath"]["last"]["logicalRole"], "unknown", "V-34: applies after the release");
        assert_eq!((hand()["calibrated"].clone(), hand()["pending"].clone()), (json!(false), json!(true)));
        ev(&s, L, false, T0 + 90 * MS);
        assert_eq!((hand()["swap"].clone(), hand()["source"].clone()), (json!(false), json!("calibration")));
        let again = ev(&s, L, true, T0 + 200 * MS);
        assert_eq!(again["evdevPath"]["last"]["logicalRole"], "primary", "Button Learn shows physical → logical (V-30)");
        ev(&s, L, false, T0 + 250 * MS);
        // the physical right button soon after: the used Qt Left press is not taken again
        ev(&s, R, true, T0 + 300 * MS);
        q(&mut s, json!({"op": "press", "code": 2, "tNs": T0 + 303 * MS}));
        ev(&s, R, false, T0 + 380 * MS);
        q(&mut s, json!({"op": "release", "code": 2, "tNs": T0 + 380 * MS}));
        assert_eq!((hand()["swap"].clone(), hand()["calibrated"].clone()), (json!(false), json!(false)), "no cross pairing");
        // an unanswered evdev left press, then a Qt Right more than w + 50 ms later: no pair
        ev(&s, L, true, T0 + 500 * MS);
        ev(&s, L, false, T0 + 530 * MS);
        q(&mut s, json!({"op": "press", "code": 2, "tNs": T0 + 601 * MS}));
        assert_eq!(hand()["calibrated"], json!(false), "beyond the calibration tolerance");
        q(&mut s, json!({"op": "release", "code": 1, "tNs": T0 + 90 * MS}));
        // the user switches the system to left-handed; evdev first: physical left = Qt Right
        let t1 = T0 + 1_000 * MS;
        ev(&s, L, true, t1);
        q(&mut s, json!({"op": "press", "code": 2, "tNs": t1 + 3 * MS}));
        assert_eq!(hand()["calibrated"], json!(true));
        assert_eq!((hand()["swap"].clone(), hand()["pending"].clone()), (json!(false), json!(true)), "V-34: held, the old mapping stays");
        ev(&s, L, false, t1 + 80 * MS);
        assert_eq!((hand()["swap"].clone(), hand()["pending"].clone()), (json!(true), json!(false)), "released: the new mapping");
        q(&mut s, json!({"op": "release", "code": 2, "tNs": t1 + 80 * MS}));
        let roles = with_ui(|ui| {
            let d = &ui.evdev[DEV];
            (d.role(L), d.role(R), gesture_evdev::qt_role(2), gesture_evdev::qt_role(1))
        });
        assert_eq!((roles.0, roles.1), (roles.2, roles.3), "physical left → Qt Right → secondary on both paths");
        assert_eq!(roles.0, gesture_evdev::Role::Secondary);
        let dev = with_ui(|ui| evdev_json(ui))["devices"][0].clone();
        assert_eq!((dev["learned"].clone(), dev["pairs"].clone()), (json!([]), json!([])), "D8: never learned or paired");
        assert_eq!(dev["hand"]["follow"], "left", "hand: follow → left");
        assert!(actions().is_empty(), "Learn runs nothing");
    }

    /// D8: outside the calibrating Learn evdev left/right/middle do nothing, but the held state
    /// is kept so a swap change still waits for the release (V-34).
    #[test]
    fn e5_outside_learn_left_right_stay_dropped_and_v34_waits() {
        let mut s = paired();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        evdev_desktop(&[DesktopInfo { device: DEV.into(), left_handed: Some(false), hand_origin: "kde-device".into(), ..DesktopInfo::default() }]);
        assert_eq!(hand()["swap"], json!(false));
        assert_eq!(ev(&s, R, true, T0), Value::Null);
        evdev_desktop(&[DesktopInfo { device: DEV.into(), left_handed: Some(true), hand_origin: "kde-device".into(), ..DesktopInfo::default() }]);
        assert_eq!((hand()["swap"].clone(), hand()["pending"].clone()), (json!(false), json!(true)), "a button is held");
        assert_eq!(ev(&s, R, false, T0 + 50 * MS), Value::Null);
        assert_eq!((hand()["swap"].clone(), hand()["source"].clone()), (json!(true), json!("desktop")));
        assert!(actions().is_empty());
    }

    /// 8.4/4: (a) the user's setting, (b) the calibration, (c) the desktop; disagreement is
    /// shown (V-30). Unknown devices are not created by desktop values.
    #[test]
    fn e5_the_three_levels_and_a_conflict() {
        let mut s = learning();
        assert_eq!(hand()["swap"], Value::Null, "nothing known: unknown");
        evdev_desktop(&[
            DesktopInfo { device: DEV.into(), left_handed: Some(true), hand_origin: "kde-device".into(), ..DesktopInfo::default() },
            DesktopInfo { device: "evdev:other".into(), left_handed: Some(true), ..DesktopInfo::default() },
        ]);
        assert_eq!((hand()["swap"].clone(), hand()["source"].clone(), hand()["desktopOrigin"].clone()), (json!(true), json!("desktop"), json!("kde-device")));
        assert!(with_ui(|ui| !ui.evdev.contains_key("evdev:other")));
        q(&mut s, json!({"op": "press", "code": 1, "tNs": T0}));
        ev(&s, L, true, T0 + MS);
        ev(&s, L, false, T0 + 50 * MS);
        assert_eq!((hand()["swap"].clone(), hand()["source"].clone(), hand()["conflict"].clone()), (json!(false), json!("calibration"), json!(true)));
        assert!(evdev_set_swap(DEV, Some(true)));
        assert_eq!((hand()["swap"].clone(), hand()["source"].clone()), (json!(true), json!("manual")));
        assert!(evdev_set_swap(DEV, None));
        assert_eq!(hand()["source"], "calibration");
        assert!(!evdev_set_swap("evdev:other", Some(true)), "unknown device");
    }

    /// V-14 (6/14): the Learn probe finds middle emulation (one Qt Middle for left+right) and
    /// the rocker/two-button warning becomes concrete; without emulation the old text stays
    /// and a two-button chord has no warning. Levels 1 and 2 come from the desktop values.
    #[test]
    fn e5_v14_probe_and_the_concrete_warning() {
        let mut s = learning();
        ev(&s, L, true, T0);
        ev(&s, R, true, T0 + 12 * MS);
        q(&mut s, json!({"op": "press", "code": 4, "tNs": T0 + 13 * MS}));
        ev(&s, L, false, T0 + 100 * MS);
        ev(&s, R, false, T0 + 100 * MS);
        q(&mut s, json!({"op": "release", "code": 4, "tNs": T0 + 100 * MS}));
        let middle = with_ui(|ui| ui.evdev[DEV].middle.to_json());
        assert_eq!((middle["probe"].clone(), middle["active"].clone()), (json!(true), json!(true)));
        assert_eq!(hand()["calibrated"], Value::Null, "a left+right try is no calibration");
        s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop"})).unwrap();
        let view = s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "chord", "roles": [0, 1], "command": "playback.toggle"})).unwrap();
        let rows = view["comboWarnings"].as_array().cloned().unwrap_or_default();
        assert_eq!(rows.len(), 2, "{rows:?}");
        for row in &rows {
            assert!(row["warning"].as_str().unwrap().contains("active on this mouse"), "{row}");
            assert_eq!(row["middleEmulation"], json!([DEV]));
        }
        assert!(actions().is_empty());
        // without emulation: Qt Left and Right; the old V-14 text, no chord warning
        let mut s = learning();
        ev(&s, L, true, T0);
        q(&mut s, json!({"op": "press", "code": 1, "tNs": T0 + MS}));
        ev(&s, R, true, T0 + 12 * MS);
        q(&mut s, json!({"op": "press", "code": 2, "tNs": T0 + 13 * MS}));
        assert_eq!(with_ui(|ui| ui.evdev[DEV].middle.probe), Some(false));
        s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
        s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "rocker", "roles": [0, 1], "command": "playback.stop"})).unwrap();
        let view = s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "chord", "roles": [0, 1], "command": "playback.toggle"})).unwrap();
        let rows = view["comboWarnings"].as_array().cloned().unwrap_or_default();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0]["warning"].as_str().unwrap().starts_with("V-14: the system's middle-button emulation can turn"));
        assert!(rows[0].get("middleEmulation").is_none());
        // levels 1 and 2: the sysfs and desktop values make it active as well
        evdev_desktop(&[DesktopInfo { device: DEV.into(), middle_forced: true, ..DesktopInfo::default() }]);
        assert_eq!(with_ui(|ui| ui.evdev[DEV].middle.active()), Some(true));
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        assert!(view["comboWarnings"].as_array().unwrap().iter().all(|row| row["middleEmulation"] == json!([DEV])));
        evdev_present(&[]);
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        assert_eq!(view["comboWarnings"].as_array().unwrap().len(), 1, "an unplugged mouse does not warn");
    }

    // ---- MG7 E6: per-device profile (3.8, AC-11, GDR-18), evdevDevices, t149u ----

    const DEV2: &str = "evdev:3:1532:0084:s:XYZ:i0:mouse";

    fn ev_on(s: &Session, device: &str, code: u16, down: bool, at: u64) -> Value {
        evdev_button(s, device, code, down, at, Some(2_000_000)).unwrap()
    }

    /// Two synthetic mice, both with BTN_SIDE paired to Qt 8; the seat maps
    /// `direction.right` → `playback.toggle`, the first mouse's own profile → `playhead.start`.
    fn two_mice() -> Session {
        let mut s = s_new();
        s.execute("surface.gesture.evdevDevice", json!({"device": DEV, "enabled": true})).unwrap();
        s.execute("surface.gesture.evdevDevice", json!({"device": DEV2, "enabled": true})).unwrap();
        evdev_present(&[(DEV.to_string(), false), (DEV2.to_string(), false)]);
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        for (i, device) in [DEV, DEV2].into_iter().enumerate() {
            let t = 1_000_000_000 + 500_000_000 * i as u64;
            q(&mut s, json!({"op": "press", "code": 8, "tNs": t}));
            ev_on(&s, device, SIDE, true, t + 3_000_000);
            q(&mut s, json!({"op": "release", "code": 8, "tNs": t + 100_000_000}));
            ev_on(&s, device, SIDE, false, t + 100_000_000);
        }
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "end"})).unwrap();
        s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle", "context": "Timeline"})).unwrap();
        s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playhead.start", "context": "Timeline", "device": DEV}))
            .unwrap();
        q(&mut s, json!({"op": "activate", "from": "window"}));
        let _ = actions();
        s
    }

    fn stroke_on(s: &mut Session, device: &str, t: u64) -> Vec<String> {
        q(s, json!({"op": "move", "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "timeline.canvas"}));
        ev_on(s, device, SIDE, true, t + 1_000_000);
        moves(s, t + 1_000_000);
        ev_on(s, device, SIDE, false, t + 200_000_000);
        evdev_tick(s, t + 400_000_000).unwrap();
        actions()
    }

    /// AC-11 / GDR-18 (3.8, decision 6/10): two synthetic devices, separate profiles; the
    /// device of the first evdev press chooses the profile until the gesture ends.
    #[test]
    fn ac11_two_synthetic_devices_use_their_own_profiles() {
        let mut s = two_mice();
        assert_eq!(stroke_on(&mut s, DEV, T0), ["playhead.start"], "the first mouse's own profile");
        assert_eq!(stroke_on(&mut s, DEV2, T0 + 1_000_000_000), ["playback.toggle"], "no own profile: the seat's");
        assert_eq!(stroke_on(&mut s, DEV, T0 + 2_000_000_000), ["playhead.start"]);
        assert_eq!(with_ui(|ui| ui.active_device.clone()), "", "cleared once nothing is held");
        // the preferences are not changed: the seat keeps its own binding, no evdev entry appears
        let prefs = &s.prefs.control_surfaces;
        assert_eq!(prefs.gesture_binding(gesture::POINTER_SEAT, "direction.right", "Timeline").map(|b| b.command.as_str()), Some("playback.toggle"));
        assert!(prefs.devices.iter().all(|d| !d.device.starts_with("evdev:")));
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        let dev = view["evdevPath"]["devices"].as_array().unwrap().iter().find(|d| d["device"] == DEV).unwrap().clone();
        assert_eq!(dev["ownProfile"], true);
        assert_eq!(dev["driver"], "evdev-pointer");
        assert_eq!(dev["profileBindings"], json!([{"id": "direction.right", "context": "Timeline", "command": "playhead.start"}]));
    }

    /// GDR-18: the device-specific profile exists only on the evdev path; the Qt path (no
    /// device) always uses `pointer:seat`, also right after an evdev gesture.
    #[test]
    fn gdr18_the_qt_path_keeps_the_seat_profile() {
        let mut s = two_mice();
        assert_eq!(stroke_on(&mut s, DEV, T0), ["playhead.start"]);
        let prefs = s.prefs.control_surfaces.clone();
        let used = with_ui(|ui| {
            assert!(ui.active_device.is_empty());
            device_prefs(&prefs, ui)
        });
        assert_eq!(used, prefs, "no active device: the seat's profile, unchanged");
        with_ui(|ui| ui.active_device = DEV.to_string());
        let used = with_ui(|ui| device_prefs(&prefs, ui));
        assert_eq!(used.gesture_binding(gesture::POINTER_SEAT, "direction.right", "Timeline").map(|b| b.command.as_str()), Some("playhead.start"));
        with_ui(|ui| ui.active_device.clear());
    }

    /// A per-device remove only touches that device; the seat's built-in suppressions stay.
    #[test]
    fn a_device_mapping_never_changes_the_seat() {
        let mut s = two_mice();
        let err = s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.left", "command": "playback.stop", "device": "event5"}));
        assert!(err.is_err(), "only an evdev device id");
        let err = s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.left", "command": "edit.delete", "device": DEV}));
        assert!(err.is_err(), "the gesture command rule holds on a device too");
        s.execute("surface.gesture.map", json!({"op": "remove", "id": "direction.up", "device": DEV})).unwrap();
        assert!(with_ui(|ui| ui.suppressed.is_empty()), "no seat suppression from a device remove");
        s.execute("surface.gesture.map", json!({"op": "remove", "id": "direction.right", "context": "Timeline", "device": DEV})).unwrap();
        assert_eq!(with_ui(|ui| ui.evdev[DEV].profile.clone()), None, "an empty profile falls back to the seat");
        assert_eq!(stroke_on(&mut s, DEV, T0), ["playback.toggle"]);
    }

    /// t149u (1): the per-device command; switching off forgets nothing (9.2 R6); the manual
    /// swap is the 8.4/4 (a) level.
    #[test]
    fn t149u_the_per_device_command_switches_and_sets_the_swap() {
        let mut s = two_mice();
        assert!(s.execute("surface.gesture.evdevDevice", json!({"device": "pointer:seat", "enabled": true})).is_err());
        assert!(s.execute("surface.gesture.evdevDevice", json!({"device": DEV})).is_err(), "nothing to change");
        assert!(s.execute("surface.gesture.evdevDevice", json!({"device": DEV, "swap": "maybe"})).is_err());
        let view = s.execute("surface.gesture.evdevDevice", json!({"device": DEV, "enabled": false})).unwrap();
        let dev = view["evdevPath"]["devices"].as_array().unwrap().iter().find(|d| d["device"] == DEV).unwrap().clone();
        assert_eq!(dev["enabled"], false);
        assert_eq!(dev["learned"], json!([SIDE]), "switching off forgets nothing");
        assert_eq!(dev["ownProfile"], true);
        assert!(stroke_on(&mut s, DEV, T0).is_empty(), "a switched-off device runs nothing");
        let view = s.execute("surface.gesture.evdevDevice", json!({"device": DEV, "enabled": true, "swap": "swaps"})).unwrap();
        let dev = view["evdevPath"]["devices"].as_array().unwrap().iter().find(|d| d["device"] == DEV).unwrap().clone();
        assert_eq!(dev["hand"]["manual"], true);
        assert_eq!(dev["hand"]["source"], "manual");
        s.execute("surface.gesture.evdevDevice", json!({"device": DEV, "swap": "auto"})).unwrap();
        assert_eq!(with_ui(|ui| ui.evdev[DEV].hand.manual), None);
        assert!(s.execute("surface.gesture.evdevDevice", json!({"device": "evdev:3:0000:0000:s:NEW:i0:mouse", "swap": "keeps"})).is_err(), "unknown device");
    }

    /// t149u (1): `evdevRequested`/`evdevDevice` are read-only: `configure` ignores them and
    /// says so, an old sidecar still loads them, and the save writes them back unchanged.
    #[test]
    fn t149u_the_old_single_device_fields_are_read_only() {
        let mut s = s_new();
        let old = json!({"format": "cfa4-gesture-ui", "version": 1, "evdevRequested": true, "evdevDevice": "event5"});
        with_ui(|ui| apply_sidecar_to(ui, &old)).unwrap();
        let view = s.execute("surface.gesture.configure", json!({"evdevRequested": false, "evdevDevice": "event9"})).unwrap();
        assert_eq!(view["evdevRequested"], true);
        assert_eq!(view["evdevDevice"], "event5");
        assert_eq!(view["readOnly"], json!(["evdevRequested", "evdevDevice"]));
        assert!(view["warning"].as_str().unwrap().contains("not opened"));
        let plain = s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        assert!(plain.get("readOnly").is_none());
        let saved = with_ui(|ui| sidecar_of(ui));
        assert_eq!(saved["evdevRequested"], true);
        assert_eq!(saved["evdevDevice"], "event5");
        assert_eq!(saved["evdevDevices"], json!([]));
    }

    /// 3.8 / 9.3: `evdevDevices` is stored at Learn end and read back by a new process; what the
    /// scan knows is not stored; a sidecar without the field changes nothing.
    #[test]
    fn evdev_devices_are_stored_and_read_back() {
        let dir = crate::media_test_util::tmp_dir("gesture-mg7-e6-sidecar");
        let prefs_path = dir.join("preferences.json");
        crate::surface_runtime::reset();
        reset();
        let mut s = Session { prefs_path: Some(prefs_path.clone()), ..Session::default() };
        s.execute("surface.gesture.evdevDevice", json!({"device": DEV, "enabled": true, "swap": "keeps"})).unwrap();
        evdev_present(&[(DEV.to_string(), false)]);
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        q(&mut s, json!({"op": "press", "code": 8, "tNs": 1_000_000_000u64}));
        ev(&s, SIDE, true, 1_003_000_000);
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "end"})).unwrap();
        let sidecar = crate::surface_profile::dir_for(&dir).join(SIDECAR);
        let saved: Value = serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
        let row = &saved["evdevDevices"][0];
        assert_eq!(row["device"], DEV);
        assert_eq!(row["enabled"], true);
        assert_eq!(row["learned"], json!([SIDE]));
        assert_eq!(row["pairs"], json!([{"evdevCode": SIDE, "qt": 8}]));
        assert_eq!(row["pairSamples"], json!([-3.0]));
        assert_eq!(row["pairWindowMs"], json!(50.0));
        assert_eq!(row["manualSwap"], false);
        assert_eq!(row["driver"], "evdev-pointer");
        assert!(row.get("connected").is_none() && row.get("keyboardLike").is_none(), "the scan's values are not stored");

        crate::surface_runtime::reset();
        reset();
        let mut again = Session { prefs_path: Some(prefs_path), ..Session::default() };
        assert!(evdev_wanted().is_empty());
        evdev_load(&again);
        assert_eq!(evdev_wanted(), vec![DEV.to_string()], "the lane's first scan already wants it");
        let view = again.execute("surface.gesture.inspect", json!({})).unwrap();
        let dev = &view["evdevPath"]["devices"][0];
        assert_eq!(dev["device"], DEV);
        assert_eq!(dev["enabled"], true);
        assert_eq!(dev["connected"], false, "until the next scan");
        assert_eq!(dev["pairs"], json!([{"evdevCode": SIDE, "qt": 8}]));
        assert_eq!(dev["hand"]["manual"], false);
        assert_eq!(evdev_wanted(), vec![DEV.to_string()]);

        // a file without the field (an older build) leaves the known devices alone
        let mut old = saved.clone();
        old.as_object_mut().unwrap().remove("evdevDevices");
        with_ui(|ui| apply_sidecar_to(ui, &old)).unwrap();
        assert_eq!(evdev_wanted(), vec![DEV.to_string()]);
    }

    /// Hostile `evdevDevices` rows: bad ids, codes and pairs are skipped, lists stay bounded,
    /// a profile keeps only allowed gesture bindings; the scan's values survive a reload.
    #[test]
    fn hostile_evdev_devices_rows_are_bounded() {
        let _s = s_new();
        evdev_set_device(DEV, true);
        evdev_present(&[(DEV.to_string(), true)]);
        let many: Vec<u64> = (0x100..0x100 + 100).collect();
        let binding = |id: &str, command: &str| Binding {
            control: ControlId::Gesture { id: id.into() },
            command: command.into(),
            params: Value::Null,
            context: "global".into(),
        };
        let profile = serde_json::to_value(DeviceSetting {
            device: "pointer:seat".into(),
            enabled: false,
            bindings: vec![binding("direction.right", "playback.toggle"), binding("direction.left", "edit.delete")],
            ..DeviceSetting::default()
        })
        .unwrap();
        let mut rows = vec![
            json!({"device": "event5", "enabled": true}),
            json!({"device": "evdev:", "enabled": true}),
            json!({"device": format!("evdev:{}", "a".repeat(300)), "enabled": true}),
            json!({"device": "evdev:bad\nid", "enabled": true}),
            json!({"device": DEV, "enabled": true, "learned": many, "pairs": [{"evdevCode": 0x113, "qt": 0}, {"evdevCode": 0x400, "qt": 8}, {"evdevCode": 0x114, "qt": 16}],
                   "pairSamples": [1.0, "x", 1e9], "manualSwap": "yes",
                   "profile": profile}),
            json!({"device": DEV, "enabled": false}),
        ];
        for i in 0..40 {
            rows.push(json!({"device": format!("evdev:3:0000:{i:04x}:s:N:i0:mouse"), "enabled": false}));
        }
        with_ui(|ui| apply_sidecar_to(ui, &json!({"evdevDevices": rows}))).unwrap();
        with_ui(|ui| {
            assert_eq!(ui.evdev.len(), gesture_evdev::MAX_DEVICES);
            let d = &ui.evdev[DEV];
            assert!(d.enabled, "the first row of an id wins");
            assert!(d.connected && d.keyboard_like, "the scan's values stay");
            assert_eq!(d.learned.len(), gesture_evdev::MAX_CODES);
            assert_eq!(d.pairs, [(0x114, 16)].into());
            assert_eq!(d.window.len(), 1);
            assert_eq!(d.hand.manual, None);
            let own = d.profile.as_ref().expect("the allowed binding stays");
            assert_eq!(own.device, DEV);
            assert_eq!(own.bindings.len(), 1);
            assert_eq!(own.bindings[0].command, "playback.toggle");
        });
    }

    /// E7, plan 9.2 R3: the take-over moves the settings to the new id; never while the old
    /// device is plugged in.
    #[test]
    fn r3_take_over_moves_the_settings_to_the_new_port() {
        let mut s = two_mice();
        let new = "evdev:3:046d:c08b:p:0000%3A00%3A14.0-3:i0:mouse";
        let err = s.execute("surface.gesture.evdevDevice", json!({"device": new, "takeOver": DEV}));
        assert!(err.is_err(), "the old one is still plugged in");
        evdev_present(&[(DEV2.to_string(), false), (new.to_string(), false)]);
        s.execute("surface.gesture.evdevDevice", json!({"device": new, "takeOver": DEV})).unwrap();
        let known = evdev_known();
        assert!(known.iter().all(|(id, _, _)| id != DEV), "{known:?}");
        with_ui(|ui| {
            let d = &ui.evdev[new];
            assert!(d.enabled);
            assert_eq!(d.pairs, [(SIDE, 8)].into());
            assert!(d.profile.is_some(), "the own profile moves too");
        });
        assert!(s.execute("surface.gesture.evdevDevice", json!({"device": new, "takeOver": new})).is_err());
        assert!(s.execute("surface.gesture.evdevDevice", json!({"device": new, "takeOver": DEV})).is_err(), "nothing left to take");
    }
}

/// MG10 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md`, F1): the Project panel item target.
#[cfg(test)]
#[path = "gesture_ui_mg10_tests.rs"]
mod mg10_tests;
/// MG11 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`): the area trigger over the Project
/// panel (F1) and the Text context with its caption and graphics clip targets (F3), in their own
/// file.
#[cfg(test)]
#[path = "gesture_ui_mg11_tests.rs"]
mod mg11_tests;
/// MG9 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`, F1): transition, caption and catalog
/// effect targets, in their own file (plan 5.2/6: no existing code is moved).
#[cfg(test)]
#[path = "gesture_ui_mg9_tests.rs"]
mod mg9_tests;

/// MG8 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md`, F1): keyframe targets.
#[cfg(test)]
mod mg8_tests {
    use super::*;

    const DEV: &str = "evdev:3:046d:c08b:s:ABC:i0:mouse";
    const SIDE: u16 = 0x113;

    fn session() -> Session {
        crate::surface_runtime::reset();
        reset();
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "tNs": 1_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "press", "code": 16, "tNs": 2_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "tNs": 3_000, "from": "editor"})).unwrap();
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 16, "tNs": 4_000, "from": "editor"})).unwrap();
        let _ = taken();
        s
    }

    fn taken() -> Vec<Value> {
        crate::surface_runtime::with(|rt| rt.take_events())
    }

    fn actions(events: &[Value]) -> Vec<(String, Value)> {
        events
            .iter()
            .filter(|event| event["event"] == "surfaceAction")
            .map(|event| (event["command"].as_str().unwrap_or("").to_string(), event["params"].clone()))
            .collect()
    }

    fn map(s: &mut Session, context: &str, command: &str, params: Value) {
        let mut body = json!({"op": "set", "id": "direction.right", "command": command, "context": context});
        if !params.is_null() {
            body["params"] = params;
        }
        s.execute("surface.gesture.map", body).unwrap();
    }

    /// A rightward stroke of the first side button that starts over `target`; the release reply.
    fn drag(s: &mut Session, t: u64, widget: &str, target: &Value) -> Value {
        let mut press = json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "widget": widget, "from": "editor"});
        if !target.is_null() {
            press["target"] = target.clone();
        }
        s.execute("surface.gesture.sample", press).unwrap();
        for step in 1..=3u64 {
            s.execute(
                "surface.gesture.sample",
                json!({"op": "move", "x": 40 * step, "y": 0, "tNs": t + 40_000_000 * step, "widget": widget, "from": "editor"}),
            )
            .unwrap();
        }
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 200_000_000, "widget": widget, "from": "editor"}))
            .unwrap()
    }

    /// The first audio clip with two Volume keys, at timeline `start + dur/4` and `start + dur/2`:
    /// `(clip, [(media time, timeline time)])`.
    fn volume_keys(s: &mut Session) -> (u64, Vec<(i64, i64)>) {
        let (clip, start, dur) = {
            let it = &s.active_sequence().unwrap().audio_tracks[0].items[0];
            (it.id.0, it.start.0, it.duration.0)
        };
        let mut keys = Vec::new();
        for at in [start + dur / 4, start + dur / 2] {
            let reply = s.execute("effects.addKeyframe", json!({"clip": clip, "effect": "volume", "param": "level", "time": at})).unwrap();
            assert_eq!(reply["added"], true);
            keys.push((reply["mediaTime"].as_i64().unwrap(), at));
        }
        (clip, keys)
    }

    /// The first video clip with a Motion Scale key at timeline `start + dur/3`, after `prepare`.
    fn scale_key(s: &mut Session) -> (u64, i64, i64) {
        let (clip, start, dur) = {
            let it = &s.active_sequence().unwrap().video_tracks[0].items[0];
            (it.id.0, it.start.0, it.duration.0)
        };
        let at = start + dur / 3;
        let reply = s.execute("effects.addKeyframe", json!({"clip": clip, "effect": 0, "param": "scale", "time": at})).unwrap();
        assert_eq!(reply["added"], true);
        (clip, reply["mediaTime"].as_i64().unwrap(), at)
    }

    fn key(clip: u64, effect: Value, param: &str, media: i64) -> Value {
        json!({"kind": "keyframe", "clip": clip, "effect": effect, "param": param, "mediaTime": media})
    }

    #[test]
    fn keyframe_target_fills_the_playhead_time_from_the_project() {
        let mut s = session();
        let (clip, keys) = volume_keys(&mut s);
        map(&mut s, "Timeline", "playhead.set", Value::Null);
        map(&mut s, "Effects", "playhead.set", Value::Null);
        // a Volume key on the Timeline (the effect by its id, as the Timeline knows it)
        let reply = drag(&mut s, 10_000_000_000, "timeline.canvas", &key(clip, json!("volume"), "level", keys[1].0));
        assert_eq!(reply["injected"]["feedback"]["status"], "dispatched");
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": keys[1].1}))]);
        // the same key in the Effect Controls lane, the effect by its index
        let index = s.active_sequence().unwrap().audio_tracks[0].items[0].effects.iter().position(|e| e.effect == "volume").unwrap();
        drag(&mut s, 11_000_000_000, "effectControls.lane", &key(clip, json!(index), "level", keys[0].0));
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": keys[0].1}))]);
        // the surfaceAction runs as any other: the playhead lands on the frame of the key
        s.execute("playhead.set", json!({"time": keys[0].1})).unwrap();
        assert_eq!(s.playhead(), s.sequence_rate().snap(cfa4_time::Tick(keys[0].1)));
        // a binding with its own position runs unchanged
        map(&mut s, "Timeline", "playhead.set", json!({"frame": 3}));
        drag(&mut s, 12_000_000_000, "timeline.canvas", &key(clip, json!("volume"), "level", keys[1].0));
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"frame": 3}))]);
    }

    #[test]
    fn keyframe_target_follows_speed_and_reverse_and_refuses_a_frame_hold() {
        let mut s = session();
        map(&mut s, "Effects", "playhead.set", Value::Null);
        let video = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
        // sped up: the key drawn at `at` is reached at `at`, not at its media time
        s.execute("clip.speedDuration", json!({"clips": [video], "speed": 200})).unwrap();
        let (clip, media, at) = scale_key(&mut s);
        assert_ne!(media, at, "a 200 % clip shows the key elsewhere than its media time");
        drag(&mut s, 20_000_000_000, "effectControls.lane", &key(clip, json!(0), "scale", media));
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": at}))]);
        // reversed
        s.execute("clip.speedDuration", json!({"clips": [video], "speed": 100, "reverse": true})).unwrap();
        let (clip, media, at) = scale_key(&mut s);
        drag(&mut s, 21_000_000_000, "effectControls.lane", &key(clip, json!(0), "scale", media));
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": at}))]);
        // a frame hold has no timeline time for a key: nothing is sent, the HUD says why
        s.execute("timeline.select", json!({"clips": [clip]})).unwrap();
        s.execute("clip.frameHoldOptions", json!({"holdOn": "in"})).unwrap();
        assert!(s.active_sequence().unwrap().video_tracks[0].items[0].frame_hold.is_some());
        let reply = drag(&mut s, 22_000_000_000, "effectControls.lane", &key(clip, json!(0), "scale", media));
        assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET);
        assert_eq!(reply["hudFrame"]["error"], NO_KEYFRAME);
        assert!(actions(&taken()).is_empty());
    }

    #[test]
    fn track_keyframe_target_is_checked_against_the_lane() {
        let mut s = session();
        s.execute("mixer.setKeyframe", json!({"strip": "A1", "lane": "volume", "time": 1000, "value": -6.0})).unwrap();
        map(&mut s, "Timeline", "playhead.set", Value::Null);
        let lane_key = |time: i64, lane: &str| json!({"kind": "trackKeyframe", "strip": "A1", "lane": lane, "time": time});
        drag(&mut s, 30_000_000_000, "timeline.canvas", &lane_key(1000, "volume"));
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": 1000}))]);
        for (i, target) in [lane_key(1001, "volume"), lane_key(1000, "pan"), json!({"kind": "trackKeyframe", "strip": "A9", "lane": "volume", "time": 1000})]
            .into_iter()
            .enumerate()
        {
            let reply = drag(&mut s, 31_000_000_000 + i as u64 * 1_000_000_000, "timeline.canvas", &target);
            assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET, "{target}");
            assert!(actions(&taken()).is_empty(), "{target}");
        }
        // a track key has no clip: clip commands keep their own parameters
        assert_eq!(target_params("effects.remove", json!({"index": 0}), &json!({"kind": "trackKeyframe", "at": 1000})), Ok(json!({"index": 0})));
    }

    #[test]
    fn keyframe_target_gives_its_clip_to_clip_commands() {
        let mut s = session();
        let (clip, keys) = volume_keys(&mut s);
        s.execute(
            "surface.gesture.combo",
            json!({"op": "set", "roles": [3, 4], "command": "effects.apply", "context": "Timeline", "params": {"effect": "Gaussian Blur"}}),
        )
        .unwrap();
        let _ = taken();
        let target = key(clip, json!("volume"), "level", keys[0].0);
        let t = 40_000_000_000u64;
        sample(&mut s, json!({"op": "press", "code": 8, "tNs": t, "widget": "timeline.canvas", "target": target, "from": "editor"}));
        sample(&mut s, json!({"op": "press", "code": 16, "tNs": t + 10_000_000, "widget": "timeline.canvas", "from": "editor"}));
        sample(&mut s, json!({"op": "release", "code": 16, "tNs": t + 20_000_000, "widget": "timeline.canvas", "from": "editor"}));
        sample(&mut s, json!({"op": "release", "code": 8, "tNs": t + 30_000_000, "widget": "timeline.canvas", "from": "editor"}));
        assert_eq!(actions(&taken()), [("effects.apply".to_string(), json!({"effect": "Gaussian Blur", "clips": [clip]}))]);
        map(&mut s, "Effects", "effects.remove", json!({"index": 0}));
        drag(&mut s, t + 1_000_000_000, "effectControls.lane", &target);
        assert_eq!(actions(&taken()), [("effects.remove".to_string(), json!({"index": 0, "clip": clip}))]);
        // a key that is not there still names its clip (the clip exists; the command checks it)
        assert_eq!(target_params("effects.apply", Value::Null, &json!({"kind": "keyframe", "clip": 9, "at": null})), Ok(json!({"clips": [9]})));
    }

    #[test]
    fn hostile_keyframe_targets_are_refused() {
        let mut s = session();
        let good = json!({"kind": "keyframe", "clip": 1, "effect": 0, "param": "scale", "mediaTime": 0});
        let with = |key: &str, value: Value| {
            let mut target = good.clone();
            target[key] = value;
            target
        };
        let track = json!({"kind": "trackKeyframe", "strip": "A1", "lane": "volume", "time": 0});
        let track_with = |key: &str, value: Value| {
            let mut target = track.clone();
            target[key] = value;
            target
        };
        let hostile = [
            with("at", json!(0)),
            with("extra", json!(true)),
            with("clip", json!(-1)),
            with("clip", json!("1")),
            with("effect", json!(4097)),
            with("effect", json!(1.5)),
            with("effect", json!("a b")),
            with("param", json!("")),
            with("param", json!("x".repeat(65))),
            with("param", json!("scale\n")),
            with("param", json!("ünnep")),
            with("mask", json!(4097)),
            with("mask", json!(-1)),
            with("mediaTime", json!(1i64 << 62)),
            with("mediaTime", json!(-(1i64 << 62))),
            with("mediaTime", json!(0.5)),
            json!({"kind": "keyframe", "clip": 1, "effect": 0, "param": "scale"}),
            track_with("at", json!(0)),
            track_with("strip", json!("A1/../")),
            track_with("strip", json!(1)),
            track_with("lane", json!("")),
            track_with("lane", json!("v".repeat(65))),
            track_with("time", json!(u64::MAX)),
            json!({"kind": "trackKeyframe", "strip": "A1", "lane": "volume"}),
            json!({"kind": "vfxObject", "id": 1}),
        ];
        for target in hostile {
            assert!(s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": target, "from": "editor"})).is_err(), "{target}");
        }
        // the limits themselves are accepted
        for target in
            [with("effect", json!(4096)), with("mask", json!(4096)), with("param", json!("a.b-c_9".repeat(9))), with("mediaTime", json!((1i64 << 62) - 1))]
        {
            let reply = s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": target, "from": "editor"}));
            assert!(reply.is_ok(), "{target}");
            s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "from": "editor"})).unwrap();
        }
        // Qt cannot hand in a time: `at` comes only from the project
        assert_eq!(read_target(Some(&good)).unwrap().get("at"), None);
    }

    #[test]
    fn a_missing_keyframe_dispatches_nothing() {
        let mut s = session();
        let (clip, keys) = volume_keys(&mut s);
        map(&mut s, "Timeline", "playhead.set", Value::Null);
        // nothing under the pointer, a key that is not there, a key on a clip that is not there.
        // MG9 [DÖNTÉS 11, t159u]: with nothing under the pointer the HUD says there is nothing to
        // jump to; a missing key keeps "No keyframe under the pointer".
        let targets = [
            (Value::Null, NOTHING_TO_JUMP),
            (key(clip, json!("volume"), "level", keys[0].0 + 1), NO_KEYFRAME),
            (key(clip, json!("volume"), "nolevel", keys[0].0), NO_KEYFRAME),
            (key(clip, json!(4096), "level", keys[0].0), NO_KEYFRAME),
            (key(987_654, json!("volume"), "level", keys[0].0), NO_KEYFRAME),
        ];
        for (i, (target, reason)) in targets.iter().enumerate() {
            let reply = drag(&mut s, 50_000_000_000 + i as u64 * 1_000_000_000, "timeline.canvas", target);
            assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET, "{target}");
            assert_eq!(reply["injected"]["feedback"]["reason"], *reason, "{target}");
            assert_eq!(reply["hudFrame"]["error"], *reason, "{target}");
            assert!(actions(&taken()).is_empty(), "{target}");
        }
        // MG9 [DÖNTÉS 5, t159u]: a clip is no longer a miss: `playhead.set` takes the clip's start
        let start = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.start.0;
        let reply = drag(&mut s, 56_000_000_000, "timeline.canvas", &json!({"kind": "timelineClip", "clip": clip}));
        assert_eq!(reply["injected"]["feedback"]["status"], "dispatched");
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": start}))]);
        // the key vanished before the stroke started
        s.execute("effects.deleteKeyframe", json!({"clip": clip, "effect": "volume", "param": "level", "mediaTime": keys[1].0})).unwrap();
        let reply = drag(&mut s, 60_000_000_000, "timeline.canvas", &key(clip, json!("volume"), "level", keys[1].0));
        assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET);
        assert!(actions(&taken()).is_empty());
        // the next stroke clears the error; the same path through a combination
        s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": "playhead.set", "context": "Timeline"})).unwrap();
        let t = 61_000_000_000u64;
        let first = sample(&mut s, json!({"op": "press", "code": 8, "tNs": t, "widget": "timeline.canvas", "from": "editor"}));
        assert_eq!(first["hudFrame"]["error"], "");
        sample(&mut s, json!({"op": "press", "code": 16, "tNs": t + 10_000_000, "widget": "timeline.canvas", "from": "editor"}));
        let up = sample(&mut s, json!({"op": "release", "code": 16, "tNs": t + 20_000_000, "widget": "timeline.canvas", "from": "editor"}));
        sample(&mut s, json!({"op": "release", "code": 8, "tNs": t + 30_000_000, "widget": "timeline.canvas", "from": "editor"}));
        assert_eq!(up["hudFrame"]["error"], NOTHING_TO_JUMP);
        assert!(actions(&taken()).is_empty(), "no surfaceAction from a combination either");
        // the HUD error switch hides it
        s.execute("surface.gesture.configure", json!({"hud": {"error": false}})).unwrap();
        let reply = drag(&mut s, 62_000_000_000, "timeline.canvas", &Value::Null);
        assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET);
        assert_eq!(reply["hudFrame"]["error"], "");
    }

    #[test]
    fn project_changing_keyframe_commands_are_not_bindable() {
        let mut s = session();
        for command in [
            "effects.deleteKeyframe",
            "effects.addKeyframe",
            "effects.setInterpolation",
            "effects.moveKeyframe",
            "effects.setKeyframe",
            "mixer.deleteKeyframe",
            "mixer.setKeyframe",
        ] {
            assert!(!gesture_command_allowed(command), "{command}");
            assert!(
                s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": command, "context": "Effects"})).is_err(),
                "{command}"
            );
            assert!(s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": command, "context": "Effects"})).is_err(), "{command}");
        }
        assert!(gesture_command_allowed("playhead.set"));
        // MG10 [DÖNTÉS 3, t163u] added `source.open` to the targeted list (8 → 9), MG11 [DÖNTÉS 5]
        // `effects.toggleEnabled` (9 → 10); the free list is the same
        assert_eq!((crate::control_surfaces::GESTURE_TARGETED_COMMANDS.len(), crate::control_surfaces::GESTURE_FREE_COMMANDS.len()), (10, 5));
        // the editor offers `playhead.set` where a key can be under the pointer
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
        let offered = |context: &str, command: &str| {
            view["profiles"].as_array().unwrap().iter().find(|p| p["context"] == context).unwrap()["commands"].as_array().unwrap().iter().any(|c| c == command)
        };
        for command in ["playhead.set", "playhead.nextKeyframe", "playhead.prevKeyframe"] {
            assert!(["Timeline", "Effects", "VFX", "Audio"].iter().all(|context| offered(context, command)), "{command}");
        }
    }

    /// MG8 F2 [DÖNTÉS 7, t155u]: the keyframe navigation runs on the clip under the pointer.
    #[test]
    fn keyframe_navigation_takes_the_clip_under_the_pointer() {
        let mut s = session();
        let (clip, keys) = volume_keys(&mut s);
        map(&mut s, "Timeline", "playhead.nextKeyframe", Value::Null);
        map(&mut s, "Effects", "playhead.prevKeyframe", Value::Null);
        drag(&mut s, 80_000_000_000, "timeline.canvas", &json!({"kind": "timelineClip", "clip": clip}));
        assert_eq!(actions(&taken()), [("playhead.nextKeyframe".to_string(), json!({"clip": clip}))]);
        drag(&mut s, 81_000_000_000, "effectControls.lane", &key(clip, json!("volume"), "level", keys[0].0));
        assert_eq!(actions(&taken()), [("playhead.prevKeyframe".to_string(), json!({"clip": clip}))]);
        // nothing under the pointer: the command uses the selection, as from the menu
        drag(&mut s, 82_000_000_000, "timeline.canvas", &Value::Null);
        assert_eq!(actions(&taken()), [("playhead.nextKeyframe".to_string(), json!({}))]);
        // the action runs: the playhead goes to the key
        let start = s.active_sequence().unwrap().audio_tracks[0].items[0].start;
        s.set_playhead(start);
        let reply = s.execute("playhead.nextKeyframe", json!({"clip": clip})).unwrap();
        assert_eq!(reply["time"].as_i64(), Some(s.sequence_rate().snap(cfa4_time::Tick(keys[0].1)).0));
    }

    fn sample(s: &mut Session, body: Value) -> Value {
        s.execute("surface.gesture.sample", body).unwrap()
    }

    fn ev(s: &Session, code: u16, down: bool, at: u64) -> Value {
        evdev_button(s, DEV, code, down, at, Some(2_000_000)).unwrap()
    }

    /// Learn pairs BTN_SIDE with Qt 8 and arms, as `mg7_tests::paired`, with the demo project.
    fn paired() -> Session {
        let mut s = session();
        assert!(evdev_set_device(DEV, true));
        evdev_present(&[(DEV.to_string(), false)]);
        s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
        sample(&mut s, json!({"op": "press", "code": 8, "tNs": 1_000_000_000u64}));
        ev(&s, SIDE, true, 1_003_000_000);
        sample(&mut s, json!({"op": "release", "code": 8, "tNs": 1_100_000_000u64}));
        ev(&s, SIDE, false, 1_100_000_000);
        s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
        s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
        map(&mut s, "Timeline", "playhead.set", Value::Null);
        let _ = taken();
        sample(&mut s, json!({"op": "activate", "from": "window"}));
        s
    }

    fn moves(s: &mut Session, t: u64) {
        for step in 1..=8u64 {
            sample(s, json!({"op": "move", "x": 15 * step, "y": 0, "tNs": t + 20_000_000 * step, "from": "window", "widget": "timeline.canvas"}));
        }
    }

    /// MG7 path: the evdev press opens the sequence, but only its Qt copy knows the key under
    /// the pointer. Both orders give the target (evdev first: absorbed copy; Qt first: held copy).
    #[test]
    fn an_evdev_press_takes_the_target_of_its_qt_copy() {
        let mut s = paired();
        s.execute("mixer.setKeyframe", json!({"strip": "A1", "lane": "volume", "time": 1000, "value": -6.0})).unwrap();
        let target = json!({"kind": "trackKeyframe", "strip": "A1", "lane": "volume", "time": 1000});
        let t = 70_000_000_000u64;
        // evdev first
        sample(&mut s, json!({"op": "move", "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "timeline.canvas"}));
        ev(&s, SIDE, true, t + 1_000_000);
        let copy = sample(
            &mut s,
            json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 4_000_000, "from": "window", "widget": "timeline.canvas", "target": target}),
        );
        assert_eq!(copy["duplicate"], "absorbed");
        moves(&mut s, t + 4_000_000);
        sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 199_000_000, "from": "window", "widget": "timeline.canvas"}));
        ev(&s, SIDE, false, t + 200_000_000);
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": 1000}))]);
        // Qt first: the held copy's target goes with the evdev press
        let t = t + 1_000_000_000;
        let held = sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "timeline.canvas", "target": target}));
        assert_eq!(held["held"], true);
        ev(&s, SIDE, true, t + 5_000_000);
        moves(&mut s, t + 5_000_000);
        sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 199_000_000, "from": "window", "widget": "timeline.canvas"}));
        ev(&s, SIDE, false, t + 200_000_000);
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": 1000}))]);
        // an evdev press whose copy has no target stays without one
        let t = t + 1_000_000_000;
        ev(&s, SIDE, true, t);
        sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 3_000_000, "from": "window", "widget": "timeline.canvas"}));
        moves(&mut s, t + 3_000_000);
        sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 199_000_000, "from": "window", "widget": "timeline.canvas"}));
        let up = ev(&s, SIDE, false, t + 200_000_000);
        assert_eq!(up["injected"]["feedback"]["status"], NO_TARGET);
        assert!(actions(&taken()).is_empty());
    }
}
