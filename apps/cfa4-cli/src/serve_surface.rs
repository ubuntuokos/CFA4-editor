//! Control surfaces on `cfa4-cli serve` (CFA4-CONTROL-SURFACE-001, ADR 0012).
//!
//! L5 (`cfa4-surface`) reads MIDI and hidraw (evdev when hidraw cannot be read). This module empties those lanes on the session
//! thread and asks the engine (`surface_runtime`) to map them. `surface.inject` uses that same
//! mapping. The MIDI Monitor is display only: clock, active sensing and MTC are left out unless
//! the filter asks (F0 spec §5).
//!
//! MG7 E4 (CFA4-CONTROL-SURFACE-GESTURE-001, plan 3.6/3.7, decisions 6/7, D13): evdev pointer
//! nodes are read only for devices the gesture engine has switched on. Their button changes go to
//! `gesture_ui::evdev_button`, an additive path beside the MIDI/HID one: never `rt.handle`, never
//! MIDI Learn.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use cfa4_engine::Session;
use cfa4_engine::control_surfaces::{ControlSurfacePrefs, PROFILES};
use cfa4_engine::{gesture_evdev, gesture_ui, surface_runtime};
use cfa4_surface::hid_in::HidReader;
use cfa4_surface::hid_watch::DevWatch;
use cfa4_surface::lane::Queued;
use cfa4_surface::midi_in::{MidiMessage, MidiReader};
use cfa4_surface::osc_in::{OscConfig, OscReader};
use cfa4_surface::pointer_desktop::{DesktopReader, NodeDesktop};
use cfa4_surface::pointer_reader::{self, AccessState, CodeFilter, PointerButton, PointerReader, StartError};
use cfa4_surface::pointer_scan::{PointerKind, PointerScan, SavedDevice};
use cfa4_surface::supervisor::{AdapterSupervisor, Bridge};
use cfa4_surface_model::midi::{self, Chatter};
use cfa4_surface_model::{DeviceId, DeviceKey, KeyAnchor};
use serde_json::{Value, json};

/// `surface.catalog`: the shipped device catalogue (plan §2). A catalogue that fails to parse is a
/// build error caught by its own tests; here it is reported, never a panic.
pub fn catalog() -> Value {
    use cfa4_surface_catalog::status::{Adapters, evaluate};
    match cfa4_surface_catalog::catalog::Catalog::shipped() {
        Ok(c) => {
            // The families this build can start, with their adapter major version (§4.3).
            let adapters: Adapters = ADAPTER_FAMILIES.iter().map(|f| ((*f).to_string(), 1)).collect();
            let models: Vec<Value> = c
                .models
                .iter()
                .map(|m| {
                    // No cfa4-hil / cfa4-ci reports are shipped yet: every feature is its declaration.
                    let state = evaluate(m, &[], &adapters);
                    let to = |x: &dyn erased::Ser| x.to_json();
                    json!({
                        "id": m.id, "vendor": m.vendor, "name": m.name, "kind": m.kind,
                        "adapter": m.adapter, "family": c.families.get(&m.id),
                        "goal": to(&m.goal), "phase": to(&m.phase), "status": to(&state.status),
                        "connection": m.connection, "unavailable": m.unavailable,
                        "usb": to(&m.usb), "controls": to(&m.controls), "features": to(&state.features),
                        "blocked": state.blocked, "notes": m.notes,
                    })
                })
                .collect();
            json!({ "models": models })
        }
        Err(e) => json!({ "models": [], "error": e.to_string() }),
    }
}

mod erased {
    /// Serialises any serde value to JSON without a panic (an unserialisable value is `null`).
    pub trait Ser {
        fn to_json(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn to_json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

/// `surface.adapters`: the adapter families this build can start as child processes, and the wire
/// protocol they speak. No child is running until the supervisor is wired to the device lists.
pub fn adapters() -> Value {
    json!({
        "protocol": cfa4_surface_adapters::wire::PROTOCOL,
        "protocolVersion": cfa4_surface_adapters::wire::PROTOCOL_VERSION,
        "families": [{ "family": "mirabox-family", "command": ["surfaces", "--adapter", "mirabox-family"], "running": false }],
    })
}

/// Most messages in one `surfaceMonitor` event.
pub const BATCH: usize = 200;

/// Shortest time between two `surfaceMonitor` events (20 Hz).
const EVERY: Duration = Duration::from_millis(50);

/// How often jog/shuttle devices are reconciled when inotify is quiet (D5: the scan is the net).
const HID_SCAN: Duration = Duration::from_secs(2);

/// A failure the Qt client can show. `code` is the protocol contract's code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceError {
    pub message: String,
    pub code: &'static str,
}

impl SurfaceError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { message: message.into(), code }
    }
}

fn engine_err(e: cfa4_engine::EngineError) -> SurfaceError {
    let message = e.to_string();
    let code = if message.starts_with("learn_busy") {
        "learn_busy"
    } else if message.starts_with("learn_idle") {
        "learn_idle"
    } else if message.starts_with("invalid_params") {
        "invalid_params"
    } else if message.contains("ALSA") {
        "alsa_unavailable"
    } else {
        "internal"
    };
    SurfaceError { message, code }
}

/// What the monitor shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only this device (empty = all).
    pub device: String,
    pub clock: bool,
    pub sense: bool,
    /// MIDI timecode (quarter-frame and full-frame). Off in the default view.
    pub mtc: bool,
}

impl Filter {
    fn keeps(&self, m: &MidiMessage) -> bool {
        if !self.device.is_empty() && m.device.0 != self.device {
            return false;
        }
        if midi::is_timing(&m.raw) {
            return match midi::is_chatter(&m.raw) {
                Some(Chatter::Clock) => self.clock,
                Some(Chatter::Sense) => self.sense,
                None => self.mtc,
            };
        }
        true
    }
}

/// Collects messages into rate-limited `surfaceMonitor` events.
#[derive(Debug, Default)]
pub struct Batcher {
    pub filter: Filter,
    pending: Vec<MidiMessage>,
    dropped: u64,
    last: Option<Instant>,
}

impl Batcher {
    /// Takes the messages read since the last call; `lost` is what the reader could not queue.
    pub fn push(&mut self, messages: Vec<MidiMessage>, lost: u64) {
        self.dropped += lost;
        for m in messages.into_iter().filter(|m| self.filter.keeps(m)) {
            if self.pending.len() < BATCH {
                self.pending.push(m);
            } else {
                self.dropped += 1;
            }
        }
    }

    /// The event to send now, if there is something to say and the last one is old enough.
    pub fn flush(&mut self, now: Instant) -> Option<Value> {
        if self.pending.is_empty() && self.dropped == 0 {
            return None;
        }
        if self.last.is_some_and(|t| now.duration_since(t) < EVERY) {
            return None;
        }
        self.last = Some(now);
        let messages: Vec<Value> = self
            .pending
            .drain(..)
            .map(|m| {
                let decoded = if m.len > m.raw.len() { format!("{} (first {} shown)", midi::describe(&m.raw), m.raw.len()) } else { midi::describe(&m.raw) };
                json!({"device": m.device.0, "at": m.at.0, "raw": midi::hex(&m.raw), "decoded": decoded, "seq": m.seq})
            })
            .collect();
        Some(json!({"event": "surfaceMonitor", "messages": messages, "dropped": std::mem::take(&mut self.dropped)}))
    }
}

/// Where the messages read go.
#[derive(Debug, Default)]
pub struct Router {
    /// The MIDI Monitor, while it is on.
    pub monitor: Option<Batcher>,
}

impl Router {
    pub fn wants_reader(&self, prefs: &ControlSurfacePrefs) -> bool {
        self.monitor.is_some() || surface_runtime::learning() || prefs.maps_anything()
    }

    /// Map one pass of lane inputs, coalescing continuous values, and keep the monitor's copy.
    pub fn route(&mut self, prefs: &ControlSurfacePrefs, messages: Vec<MidiMessage>, inputs: Vec<Queued>, lost: u64, now: Instant) -> Vec<Value> {
        let mut out = Vec::new();
        surface_runtime::with(|rt| {
            for q in &inputs {
                out.extend(rt.handle(prefs, &q.device.0, &q.input, q.seq, now));
            }
            out.extend(rt.tick(prefs, now));
            out.extend(rt.take_events());
        });
        if let Some(b) = self.monitor.as_mut() {
            b.push(messages, lost);
        }
        coalesce_values(out)
    }
}

/// One value action per control per pass (the last position wins).
fn coalesce_values(events: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for ev in events {
        let key = value_key(&ev);
        if let Some(key) = key {
            if let Some(i) = at.get(&key).copied() {
                out[i] = ev;
                continue;
            }
            at.insert(key, out.len());
        }
        out.push(ev);
    }
    out
}

fn value_key(ev: &Value) -> Option<String> {
    if ev.get("event").and_then(Value::as_str) != Some("surfaceAction") {
        return None;
    }
    ev.pointer("/params/value")?;
    Some(format!("{}|{}", ev.get("device").unwrap_or(&Value::Null), ev.get("control").unwrap_or(&Value::Null)))
}

fn grid_param(p: &Value, key: &str) -> Result<u32, SurfaceError> {
    let n = p.get(key).and_then(Value::as_u64).ok_or_else(|| SurfaceError::new("bad_request", format!("surface.virtual.create needs a number `{key}`")))?;
    u32::try_from(n).ok().filter(|n| (1..=MAX_GRID).contains(n)).ok_or_else(|| SurfaceError::new("bad_request", format!("`{key}` must be 1 to {MAX_GRID}")))
}

/// `surface.virtual.create {rows, columns}`: a new virtual deck, `virtual:<n>`.
pub fn virtual_create(p: &Value) -> Result<Value, SurfaceError> {
    let (rows, columns) = (grid_param(p, "rows")?, grid_param(p, "columns")?);
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        if st.virtuals.len() >= MAX_VIRTUAL {
            return Err(SurfaceError::new("limit", format!("at most {MAX_VIRTUAL} virtual decks")));
        }
        st.virtual_next = st.virtual_next.saturating_add(1);
        let id = format!("virtual:{}", st.virtual_next);
        st.virtuals.insert(id.clone(), Virtual { rows, columns, seq: 0 });
        Ok(json!({"device": id, "rows": rows, "columns": columns}))
    })
}

/// `surface.virtual.press {device, index, pressed?}`: a key of a virtual deck. Without `pressed`
/// it is a press and a release. The input goes through the same mapping as a real device's.
pub fn virtual_press(p: &Value) -> Result<Value, SurfaceError> {
    let device = p.get("device").and_then(Value::as_str).ok_or_else(|| SurfaceError::new("bad_request", "surface.virtual.press needs a string `device`"))?;
    let index = p.get("index").and_then(Value::as_u64).ok_or_else(|| SurfaceError::new("bad_request", "surface.virtual.press needs a number `index`"))?;
    let states: Vec<bool> = match p.get("pressed").and_then(Value::as_bool) {
        Some(b) => vec![b],
        None => vec![true, false],
    };
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        let st = &mut *st;
        let v = st.virtuals.get_mut(device).ok_or_else(|| SurfaceError::new("device_not_found", format!("no virtual deck {device}")))?;
        let keys = u64::from(v.rows).saturating_mul(u64::from(v.columns));
        if index >= keys {
            return Err(SurfaceError::new("bad_request", format!("index must be below {keys}")));
        }
        let name = cfa4_surface::supervisor::control_name("keys", u32::try_from(index).unwrap_or(0));
        for pressed in states {
            v.seq = v.seq.saturating_add(1);
            st.virtual_inbox.push(Queued {
                device: cfa4_surface_model::DeviceId(device.to_string()),
                seq: v.seq,
                at: cfa4_surface_model::MonoNs(0),
                input: cfa4_surface_model::SurfaceInput::Button { control: cfa4_surface_model::ControlId::hid_named(&name), pressed },
                raw: Vec::new(),
            });
        }
        Ok(json!({"device": device, "control": name}))
    })
}

/// `surface.feedback <SurfaceFeedback>`: sends one feedback to the adapter that owns the device.
/// Key images wait for the shared image ring (annex E4) and are refused with `image_ring_missing`.
pub fn feedback(p: &Value) -> Result<Value, SurfaceError> {
    use cfa4_surface::supervisor::FeedbackRefused;
    let fb: cfa4_surface_model::SurfaceFeedback =
        serde_json::from_value(p.clone()).map_err(|e| SurfaceError::new("bad_request", format!("not a feedback: {e}")))?;
    // A key image names its pixels in the key image ring (annex E4, D2): read them first.
    let image = match (&fb.target, &fb.value) {
        (cfa4_surface_model::FeedbackTarget::KeyImage { .. }, cfa4_surface_model::FeedbackValue::Image(r)) => {
            Some(crate::serve_keyimg::read_image(r).map_err(|e| SurfaceError::new(e.code, e.message))?)
        }
        _ => None,
    };
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        let mut refused = FeedbackRefused::UnknownDevice;
        for run in st.adapters.values_mut() {
            let command = match &image {
                Some((w, h, px)) => run.bridge.image_command(&fb, 0, *w, *h, px),
                None => run.bridge.command_for(&fb, 0),
            };
            match command {
                Ok(cmd) => {
                    return run.sup.send(&cmd).map(|()| json!({"sent": true})).map_err(|e| SurfaceError::new("device_offline", e.to_string()));
                }
                Err(FeedbackRefused::UnknownDevice) => {}
                Err(r) => refused = r,
            }
        }
        Err(match refused {
            FeedbackRefused::UnknownDevice => SurfaceError::new("device_not_found", format!("no adapter device {}", fb.device)),
            FeedbackRefused::Unsupported => SurfaceError::new("unsupported", "the device has no such output"),
            FeedbackRefused::ImageRingMissing => SurfaceError::new("image_ring_missing", "a key image needs a reference into the key image ring"),
            FeedbackRefused::NoDisplay => SurfaceError::new("unsupported", "that control has no display"),
        })
    })
}

/// `surface.virtual.remove {device}`.
pub fn virtual_remove(p: &Value) -> Result<Value, SurfaceError> {
    let device = p.get("device").and_then(Value::as_str).ok_or_else(|| SurfaceError::new("bad_request", "surface.virtual.remove needs a string `device`"))?;
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        st.virtuals.remove(device).map(|_| json!({"device": device})).ok_or_else(|| SurfaceError::new("device_not_found", format!("no virtual deck {device}")))
    })
}

/// How soon a family that ended is started again.
const ADAPTER_RETRY: Duration = Duration::from_secs(10);

/// Adapter families the session can start, with the argument of `cfa4-cli surfaces --adapter`.
const ADAPTER_FAMILIES: &[&str] = &["mirabox-family"];

/// One adapter child and what it reported.
struct Running {
    sup: AdapterSupervisor,
    bridge: Bridge,
}

/// A software button panel (plan §2: virtual deck; several at once, each with its own profile).
struct Virtual {
    rows: u32,
    columns: u32,
    seq: u64,
}

/// Most virtual decks at one time, and the largest grid of one.
const MAX_VIRTUAL: usize = 8;
const MAX_GRID: u32 = 16;

#[derive(Default)]
struct State {
    virtuals: std::collections::BTreeMap<String, Virtual>,
    virtual_next: u32,
    virtual_inbox: Vec<Queued>,
    adapters: HashMap<String, Running>,
    adapter_retry: HashMap<String, Instant>,
    reader: Option<MidiReader>,
    /// F-OSC: the OSC source with the port it was started for, and when a failed start may be tried again.
    osc: Option<(OscReader, OscConfig)>,
    osc_retry: Option<Instant>,
    /// F-OSC-4: the stored network permission, read at most once a second.
    osc_lan: Option<(Instant, Option<Vec<std::net::IpAddr>>)>,
    /// F1b-E: feedback toward the controllers (planning, rate limit, writer).
    feedback: crate::serve_feedback::Host,
    seen_lost: u64,
    router: Router,
    hid: HashMap<String, HidReader>,
    hid_scanned: Option<Instant>,
    watch: Option<DevWatch>,
    /// Present at the last scan, so a dead reader is an unplug rather than a fault.
    hid_present: Vec<String>,
    /// G4: devices that went away in this pass; their held state is dropped after their last
    /// inputs were mapped.
    gone: Vec<String>,
    last_error: Option<(String, Instant)>,
    disabled_reported: bool,
    /// Button to action time of the adapter devices (AC-05), by device id.
    latency: HashMap<String, Latency>,
    /// MG7: evdev pointer readers of switched-on devices, with the node's kind.
    pointers: HashMap<String, (PointerReader, PointerKind)>,
    pointer_scanned: Option<Instant>,
    input_watch: Option<DevWatch>,
    /// MG7 (9.1, 6/17): the global access state, and per device the last start failure.
    pointer_access: Option<AccessState>,
    pointer_errors: HashMap<String, AccessState>,
    /// MG7 E5 (plan 4 (c), 9.6): the desktop's left-handed and middle-emulation settings,
    /// read at every pointer scan (made on the first one).
    pointer_desktop: Option<DesktopReader>,
}

/// Most samples kept per device; older ones fall out.
const LATENCY_SAMPLES: usize = 1024;

/// The time from an input's own stamp to the moment its action was issued, per device.
#[derive(Default)]
struct Latency {
    ring: std::collections::VecDeque<u64>,
    total: u64,
    max_ns: u64,
    since_ns: u64,
}

impl Latency {
    fn record(&mut self, started_ns: u64, now_ns: u64) {
        let d = now_ns.saturating_sub(started_ns);
        if self.total == 0 {
            self.since_ns = now_ns;
        }
        self.total = self.total.saturating_add(1);
        self.max_ns = self.max_ns.max(d);
        if self.ring.len() >= LATENCY_SAMPLES {
            self.ring.pop_front();
        }
        self.ring.push_back(d);
    }

    /// The `latency` block of `surface.state`: milliseconds, nearest-rank percentiles.
    fn json(&self) -> Value {
        let mut v: Vec<u64> = self.ring.iter().copied().collect();
        v.sort_unstable();
        let pick = |p: usize| -> f64 {
            let rank = (v.len().saturating_mul(p)).div_ceil(100).max(1);
            v.get(rank.saturating_sub(1)).copied().map_or(0.0, ns_to_ms)
        };
        json!({"samples": self.total, "window": v.len(), "p50Ms": pick(50), "p95Ms": pick(95), "maxMs": ns_to_ms(self.max_ns), "since": self.since_ns})
    }
}

fn ns_to_ms(ns: u64) -> f64 {
    (ns as f64 / 1_000.0).round() / 1_000.0
}

impl State {
    fn keep_hid(&mut self, prefs: &ControlSurfacePrefs, now: Instant) -> Vec<Queued> {
        let mut leftover = Vec::new();
        let present = self.hid_present.clone();
        let dead: Vec<String> = self.hid.iter().filter(|(_, r)| !r.running()).map(|(id, _)| id.clone()).collect();
        for id in dead {
            if let Some(reader) = self.hid.remove(&id) {
                leftover.extend(reader.drain(cfa4_surface::lane::TRIGGER_CAPACITY));
                self.gone.push(id.clone());
            }
            if present.iter().any(|p| p == &id) {
                surface_runtime::with(|rt| {
                    let _ = rt.note_fault(&id, now);
                });
            }
        }
        let gone = &mut self.gone;
        self.hid.retain(|id, r| {
            let keep = r.running() && prefs.enabled && prefs.device(id).enabled && !surface_runtime::with(|rt| rt.disabled(id));
            if !keep {
                gone.push(id.clone());
            }
            keep
        });
        if self.watch.is_none() {
            self.watch = DevWatch::open(Path::new("/dev")).ok();
        }
        let woke = self.watch.as_ref().is_some_and(|w| w.changed());
        let due = self.hid_scanned.is_none_or(|t| now.saturating_duration_since(t) >= HID_SCAN);
        if !prefs.enabled || (!woke && !due) {
            return leftover;
        }
        self.hid_scanned = Some(now);
        let Ok(found) = cfa4_surface::hid::scan(Path::new("/sys/class/hidraw"), Path::new("/dev")) else { return leftover };
        self.hid_present = found.iter().map(|d| d.device.0.clone()).collect();
        for d in found {
            if d.error.is_some() || self.hid.contains_key(&d.device.0) || !prefs.device(&d.device.0).enabled {
                continue;
            }
            if surface_runtime::with(|rt| rt.disabled(&d.device.0)) {
                continue;
            }
            let buttons = d.vid.zip(d.pid).and_then(|(v, p)| cfa4_surface::hid::known(v, p)).map_or(15, |k| k.3);
            if let Ok(r) = HidReader::start(d.device.clone(), Path::new(&d.port), buttons) {
                self.hid.insert(d.device.0.clone(), r);
                surface_runtime::with(|rt| rt.note_ok(&d.device.0));
            }
        }
        leftover
    }

    /// MG7 E4: keeps a reader for every switched-on, present evdev pointer device and returns
    /// their button changes. Nothing is scanned or opened while no device is switched on (V-10).
    fn keep_pointers(&mut self, now: Instant) -> Vec<PointerButton> {
        let wanted = gesture_ui::evdev_wanted();
        let mut out: Vec<PointerButton> = Vec::new();
        let gone: Vec<String> = self.pointers.iter().filter(|(id, (r, _))| !r.running() || !wanted.contains(id)).map(|(id, _)| id.clone()).collect();
        for id in gone {
            if let Some((reader, _)) = self.pointers.remove(&id) {
                drop_reader(reader, &mut out);
                self.gone.push(id);
            }
        }
        if wanted.is_empty() {
            self.input_watch = None;
            self.pointer_scanned = None;
            return out;
        }
        if self.input_watch.is_none() {
            self.input_watch = pointer_reader::watch_dev_input(Path::new("/dev/input")).ok();
        }
        let woke = self.input_watch.as_ref().is_some_and(|w| w.changed());
        let due = self.pointer_scanned.is_none_or(|t| now.saturating_duration_since(t) >= HID_SCAN);
        if woke || due {
            self.pointer_scanned = Some(now);
            self.scan_pointers(&wanted);
        }
        for (id, (reader, kind)) in &self.pointers {
            if let Some((learning, learned)) = gesture_ui::evdev_gate(id) {
                reader.set_filter(if learning { CodeFilter::All } else { CodeFilter::for_kind(*kind, &learned) });
            }
            out.extend(reader.drain());
        }
        out
    }

    fn scan_pointers(&mut self, wanted: &[String]) {
        let access = pointer_reader::global_access(Path::new("/"));
        self.pointer_access = Some(access);
        if access != AccessState::Ok {
            gesture_ui::evdev_present(&[]);
            return;
        }
        let Ok(found) = cfa4_surface::pointer_scan::scan() else { return };
        let present: Vec<(String, bool)> = found.nodes.iter().map(|n| (n.device.0.clone(), n.kind == PointerKind::KeyboardInterface)).collect();
        gesture_ui::evdev_present(&present);
        gesture_ui::evdev_set_wayland(wayland_session());
        // E5: the desktop's values; the swap applies in the engine once nothing is held (V-34)
        let desktop = self.pointer_desktop.get_or_insert_with(|| DesktopReader::from_env(Path::new("/"))).read_all(&found.nodes, Instant::now());
        gesture_ui::evdev_desktop(&desktop_infos(&desktop));
        for node in found.nodes {
            let id = node.device.0.clone();
            if !wanted.contains(&id) || self.pointers.contains_key(&id) {
                continue;
            }
            let filter = match gesture_ui::evdev_gate(&id) {
                Some((true, _)) => CodeFilter::All,
                Some((false, learned)) => CodeFilter::for_kind(node.kind, &learned),
                None => continue,
            };
            match PointerReader::start(node.device.clone(), &node.node, filter) {
                Ok(reader) => {
                    self.pointer_errors.remove(&id);
                    self.pointers.insert(id, (reader, node.kind));
                }
                Err(StartError::NoPermission(_)) => {
                    // AC-16: a state with guidance (E7 shows it), not an error loop
                    self.pointer_errors.insert(id, AccessState::NoPermission);
                }
                Err(_) => {
                    self.pointer_errors.remove(&id);
                }
            }
        }
    }

    /// Stops the MIDI reader; the devices it read count as gone.
    fn drop_midi(&mut self) {
        if let Some(reader) = self.reader.take() {
            self.gone.extend(reader.take_gone().into_iter().chain(reader.devices()).map(|d| d.0));
        }
    }

    fn ensure_reader(&mut self) -> Result<(), SurfaceError> {
        if self.reader.is_none() {
            self.reader = Some(MidiReader::start().map_err(|e| SurfaceError::new("alsa_unavailable", e))?);
            self.seen_lost = 0;
        }
        Ok(())
    }

    fn note_error(&mut self, code: &str, message: &str, now: Instant, out: &mut Vec<Value>) {
        if self.last_error.as_ref().is_some_and(|(c, t)| c == code && now.saturating_duration_since(*t) < Duration::from_secs(1)) {
            return;
        }
        self.last_error = Some((code.to_string(), now));
        out.push(json!({"event": "surfaceError", "code": code, "error": message}));
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// `surface.monitor`: turns the MIDI Monitor on or off.
pub fn monitor(p: &Value) -> Result<Value, SurfaceError> {
    let Some(enabled) = p.get("enabled").and_then(Value::as_bool) else {
        return Err(SurfaceError::new("invalid_params", "`enabled` (true or false) is required"));
    };
    let filter = Filter {
        device: p.get("device").and_then(Value::as_str).unwrap_or_default().to_string(),
        clock: p.pointer("/filter/clock").and_then(Value::as_bool).unwrap_or(false),
        sense: p.pointer("/filter/sense").and_then(Value::as_bool).unwrap_or(false),
        mtc: p.pointer("/filter/mtc").and_then(Value::as_bool).unwrap_or(false),
    };
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        if !enabled {
            st.router.monitor = None;
            return Ok(json!({"enabled": false}));
        }
        st.ensure_reader()?;
        match st.router.monitor.as_mut() {
            Some(b) => b.filter = filter,
            None => st.router.monitor = Some(Batcher { filter, ..Batcher::default() }),
        }
        Ok(json!({"enabled": true}))
    })
}

/// `surface.learn`. The full F0 machine (D2): the result is `learning` until silence, then
/// `pending` or `conflict`, and only [`learn_confirm`] keeps the assignment.
pub fn learn(s: &Session, p: &Value) -> Result<Value, SurfaceError> {
    let device = p.get("device").and_then(Value::as_str).unwrap_or_default();
    if !device.starts_with("hid:") {
        STATE.with(|st| st.borrow_mut().ensure_reader())?;
    }
    let prefs = s.prefs.control_surfaces.clone();
    surface_runtime::with(|rt| surface_runtime::learn(rt, &prefs, p, Instant::now())).map_err(engine_err)
}

/// `surface.learnCancel`.
pub fn learn_cancel() -> Value {
    surface_runtime::with(|rt| surface_runtime::learn_cancel(rt, Instant::now()))
}

/// `surface.learnConfirm {accept}`.
pub fn learn_confirm(s: &Session, p: &Value) -> Result<Value, SurfaceError> {
    let accept = p.get("accept").and_then(Value::as_bool).ok_or_else(|| SurfaceError::new("invalid_params", "`accept` is required"))?;
    let prefs = s.prefs.control_surfaces.clone();
    surface_runtime::with(|rt| surface_runtime::learn_confirm(rt, &prefs, accept, Instant::now())).map_err(engine_err)
}

/// `surface.inject`: the same mapping as a device event.
pub fn inject(s: &Session, p: &Value) -> Result<Value, SurfaceError> {
    let prefs = s.prefs.control_surfaces.clone();
    surface_runtime::with(|rt| surface_runtime::inject(rt, &prefs, p, Instant::now())).map_err(engine_err)
}

/// `surface.clock`.
pub fn clock(p: &Value) -> Result<Value, SurfaceError> {
    surface_runtime::with(|rt| surface_runtime::clock(rt, p, Instant::now())).map_err(engine_err)
}

/// `surface.enable`: clears a fault-disabled reader and stores the preference.
pub fn enable(s: &mut Session, p: &Value) -> Result<Value, SurfaceError> {
    let result = surface_runtime::with(|rt| surface_runtime::enable(rt, &mut s.prefs.control_surfaces, p)).map_err(engine_err)?;
    let prefs = s.prefs.clone();
    s.set_prefs(prefs).map_err(|e| SurfaceError::new("internal", format!("saving preferences: {e}")))?;
    Ok(result)
}

/// `surface.state`.
pub fn state(s: &Session) -> Value {
    publish_counters();
    let mut v = surface_runtime::with(|rt| surface_runtime::state(rt, &s.prefs.control_surfaces));
    let latency: serde_json::Map<String, Value> = STATE.with(|st| st.borrow().latency.iter().map(|(d, l)| (d.clone(), l.json())).collect());
    if let Some(o) = v.as_object_mut() {
        o.insert("latency".into(), Value::Object(latency));
        let osc = STATE.with(|st| {
            st.borrow().osc.as_ref().map(|(r, cfg)| {
                let n = |c: &std::sync::atomic::AtomicU64| c.load(std::sync::atomic::Ordering::Relaxed);
                let s = r.stats();
                json!({"port": cfg.port, "lan": cfg.lan.is_some(), "address": r.local_addr().to_string(), "running": r.running(), "packets": n(&s.packets), "messages": n(&s.messages),
                       "rejected": n(&s.rejected), "malformed": n(&s.malformed), "ignored": n(&s.ignored)})
            })
        });
        if let Some(osc) = osc {
            o.insert("osc".into(), osc);
        }
        if let Some(w) = STATE.with(|st| st.borrow().feedback.stats()) {
            o.insert("midiOut".into(), json!({"sent": w.sent, "dropped": w.dropped, "offline": w.offline, "errors": w.errors, "timecode": STATE.with(|st| st.borrow().feedback.timecode_sent())}));
        }
    }
    v
}

/// `surface.audit`.
pub fn audit(s: &Session) -> Value {
    surface_runtime::audit(s)
}

fn publish_counters() {
    STATE.with(|st| {
        let st = st.borrow();
        let mut counters = HashMap::new();
        let mut kernel = 0;
        if let Some(reader) = &st.reader {
            counters.extend(reader.counters());
            kernel = reader.dropped();
        }
        for reader in st.hid.values() {
            // HID counters are inside the lane; dropped() is the stall total, not per device.
            let _ = reader.dropped();
        }
        drop(st);
        surface_runtime::with(|rt| rt.set_counters(counters, kernel));
    });
}

/// The events to send now.
pub fn upkeep(s: &Session) -> Vec<Value> {
    // MG7 E6: the stored per-device switches (`evdevDevices`) count from the first scan
    gesture_ui::evdev_load(s);
    // the assignments of an embedded profile (X-Touch Mini, nanoKONTROL2) lie under the user's own, the open
    // project's (F1b-D) over them
    let (effective, _) = cfa4_engine::surface_project::effective(&s.prefs.control_surfaces, s.project.surface_profile.as_ref());
    let prefs = &*effective;
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        let now = Instant::now();
        st.feedback.set_timecode_base(
            s.active_sequence().map(|q| crate::serve_feedback::TimecodeBase { rate: q.settings.frame_rate, drop_frame: q.settings.drop_frame }),
        );
        let mut out = midi_upkeep(&mut st, prefs, now);
        let leftover = st.keep_hid(prefs, now);
        let mut inputs: Vec<Queued> = st.hid.values().flat_map(|r| r.drain(cfa4_surface::lane::TRIGGER_CAPACITY)).chain(leftover).collect();
        let lan = osc_lan(&mut st, s, prefs, now);
        let osc_inputs = osc_upkeep(&mut st, prefs, lan, now, &mut out);
        inputs.extend(osc_inputs);
        let adapter_inputs = adapter_upkeep(&mut st, prefs, now, &mut out);
        let stamps: Vec<(String, u64)> = adapter_inputs.iter().map(|q| (q.device.0.clone(), q.at.0)).collect();
        inputs.extend(adapter_inputs);
        inputs.extend(std::mem::take(&mut st.virtual_inbox));
        out.extend(map_inputs(&mut st.router, prefs, inputs, now));
        forget_gone(&mut st);
        let issued = cfa4_surface_adapters::wire::monotonic_ns();
        for (device, started) in stamps {
            st.latency.entry(device).or_default().record(started, issued);
        }
        let pointers = st.keep_pointers(now);
        drop(st);
        route_pointers(s, pointers);
        out.extend(surface_runtime::take_pending());
        out
    })
}

/// How long to wait before the OSC socket is bound again after a failure (a port in use).
const OSC_RETRY: Duration = Duration::from_secs(5);

/// F-OSC: runs the OSC source while it is switched on (and surfaces are), on `127.0.0.1` only, and
/// reads what it received. A failed bind is reported once per retry, never repeated every tick.
fn osc_upkeep(st: &mut State, prefs: &ControlSurfacePrefs, lan: Option<Vec<std::net::IpAddr>>, now: Instant, out: &mut Vec<Value>) -> Vec<Queued> {
    osc_upkeep_with(st, prefs, lan, now, out, &OscReader::start)
}

/// F-OSC-4: the senders allowed from the network, from the human-set permission in the data folder (`None`:
/// closed). Read while the OSC source is switched on, at most once a second.
fn osc_lan(st: &mut State, s: &Session, prefs: &ControlSurfacePrefs, now: Instant) -> Option<Vec<std::net::IpAddr>> {
    if !(prefs.enabled && prefs.osc) {
        st.osc_lan = None;
        return None;
    }
    if let Some((at, list)) = &st.osc_lan
        && now.saturating_duration_since(*at) < Duration::from_secs(1)
    {
        return list.clone();
    }
    let list = s.prefs_path.as_ref().and_then(|p| p.parent()).and_then(|d| cfa4_engine::surface_osc_lan::load_for(d).senders());
    st.osc_lan = Some((now, list.clone()));
    list
}

fn osc_upkeep_with(
    st: &mut State,
    prefs: &ControlSurfacePrefs,
    lan: Option<Vec<std::net::IpAddr>>,
    now: Instant,
    out: &mut Vec<Value>,
    start: &dyn Fn(OscConfig) -> Result<OscReader, String>,
) -> Vec<Queued> {
    let want = match lan {
        Some(list) => OscConfig::lan(prefs.osc_port, list),
        None => OscConfig::localhost(prefs.osc_port),
    };
    if !(prefs.enabled && prefs.osc) {
        st.osc = None;
        st.osc_retry = None;
        return Vec::new();
    }
    if st.osc.as_ref().is_some_and(|(r, cfg)| *cfg != want || !r.running()) {
        st.osc_retry = None; // a change takes effect at once; only a failed bind waits
        st.osc = None; // the port or the network permission changed, or the thread ended: start again below
    }
    if st.osc.is_none() && st.osc_retry.is_none_or(|t| now.saturating_duration_since(t) >= OSC_RETRY) {
        st.osc_retry = Some(now);
        match start(want.clone()) {
            Ok(reader) => st.osc = Some((reader, want)),
            Err(e) => st.note_error("osc_start", &e, now, out),
        }
    }
    st.osc.as_ref().map(|(r, _)| r.drain()).unwrap_or_default()
}

/// G4: releases what the devices that went away in this pass still held.
fn forget_gone(st: &mut State) {
    let gone = std::mem::take(&mut st.gone);
    if !gone.is_empty() {
        surface_runtime::with(|rt| gone.iter().for_each(|id| rt.disconnect_device(id)));
    }
}

/// Starts the adapter families when allowed, stops them when not, and reads what they report.
/// A family that ends is started again after [`ADAPTER_RETRY`]; one family failing never touches
/// another (AC-06).
fn adapter_upkeep(st: &mut State, prefs: &ControlSurfacePrefs, now: Instant, out: &mut Vec<Value>) -> Vec<Queued> {
    adapter_upkeep_with(st, prefs, now, out, &|family| {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        AdapterSupervisor::spawn(&exe.to_string_lossy(), &["surfaces", "--adapter", family]).map_err(|e| e.to_string())
    })
}

fn adapter_upkeep_with(
    st: &mut State,
    prefs: &ControlSurfacePrefs,
    now: Instant,
    out: &mut Vec<Value>,
    spawn: &dyn Fn(&str) -> Result<AdapterSupervisor, String>,
) -> Vec<Queued> {
    let mut inputs = Vec::new();
    if !(prefs.enabled && prefs.adapters) {
        let dropped = st.adapters.values().flat_map(|r| r.bridge.devices().map(|d| d.id.0.clone()));
        st.gone.extend(dropped);
        st.adapters.clear();
        return inputs;
    }
    for family in ADAPTER_FAMILIES {
        let key = (*family).to_string();
        if !st.adapters.contains_key(&key) && st.adapter_retry.get(&key).is_none_or(|t| now.saturating_duration_since(*t) >= ADAPTER_RETRY) {
            st.adapter_retry.insert(key.clone(), now);
            match spawn(family) {
                Ok(sup) => {
                    st.adapters.insert(key.clone(), Running { sup, bridge: Bridge::default() });
                }
                Err(e) => st.note_error("adapter_start", &format!("{family}: {e}"), now, out),
            }
        }
        let Some(run) = st.adapters.get_mut(&key) else { continue };
        let mut events = Vec::new();
        while let Some(ev) = run.sup.recv_timeout(Duration::ZERO) {
            events.push(ev);
            if events.len() >= 512 {
                break;
            }
        }
        // The system monotonic clock, the one an adapter stamps its inputs with (AC-05).
        let at = cfa4_surface_model::MonoNs(cfa4_surface_adapters::wire::monotonic_ns());
        let mut problems = Vec::new();
        for ev in events {
            let o = run.bridge.apply(ev, at);
            inputs.extend(o.inputs);
            problems.extend(o.problems);
        }
        for p in problems {
            out.push(json!({"event": "surfaceError", "code": "adapter", "error": format!("{family}: {p}")}));
        }
        st.gone.extend(run.bridge.take_gone().into_iter().map(|d| d.0));
        if run.bridge.ended() {
            st.adapters.remove(&key);
        }
    }
    inputs
}

/// A reader that stopped (unplugged) or was switched off: its last changes (the releases of
/// held buttons, AC-14) still go out.
fn drop_reader(reader: PointerReader, out: &mut Vec<PointerButton>) {
    out.extend(reader.drain());
    drop(reader);
}

/// The Qt Wayland fallback table applies on a Wayland session (plan 3.6/3).
/// MG7 E5: the L5 reader's values as the engine's plain data.
fn desktop_infos(nodes: &[NodeDesktop]) -> Vec<gesture_evdev::DesktopInfo> {
    nodes
        .iter()
        .map(|n| gesture_evdev::DesktopInfo {
            device: n.device.0.clone(),
            left_handed: n.settings.left_handed.value,
            hand_origin: n.settings.left_handed.origin.as_str().to_string(),
            middle_emulation: n.settings.middle_emulation.value,
            middle_origin: n.settings.middle_emulation.origin.as_str().to_string(),
            middle_forced: n.middle_forced,
        })
        .collect()
}

fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
}

/// MG7 E4 (6/7): evdev button changes to the gesture engine's own function, then the windows of
/// held Qt presses. Nothing here touches the MIDI/HID mapping.
fn route_pointers(s: &Session, pointers: Vec<PointerButton>) {
    if pointers.is_empty() && gesture_ui::evdev_wanted().is_empty() {
        return;
    }
    for b in pointers {
        let _ = gesture_ui::evdev_button(s, &b.device.0, b.code, b.down, b.at.0, b.read_lag_ns);
    }
    let _ = gesture_ui::evdev_tick(s, cfa4_surface::pointer_in::ReadClocks::now().monotonic_ns);
}

fn map_inputs(router: &mut Router, prefs: &ControlSurfacePrefs, inputs: Vec<Queued>, now: Instant) -> Vec<Value> {
    let _ = router;
    let mut out = Vec::new();
    surface_runtime::with(|rt| {
        for q in &inputs {
            out.extend(rt.handle(prefs, &q.device.0, &q.input, q.seq, now));
        }
        out.extend(rt.tick(prefs, now));
    });
    coalesce_values(out)
}

fn midi_upkeep(st: &mut State, prefs: &ControlSurfacePrefs, now: Instant) -> Vec<Value> {
    let mut out = Vec::new();
    let wanted = st.router.wants_reader(prefs);
    if surface_runtime::with(|rt| rt.disabled("alsa")) {
        st.drop_midi();
        if wanted && !st.disabled_reported {
            st.disabled_reported = true;
            st.note_error("overload", "MIDI: stopped after repeated sequencer failures; turn the device back on to try again", now, &mut out);
        }
        out.extend(surface_runtime::tick_with(prefs, now));
        return out;
    }
    st.disabled_reported = false;
    if !wanted {
        st.drop_midi();
        out.extend(surface_runtime::tick_with(prefs, now));
        return out;
    }
    if st.reader.is_none() {
        let wait = surface_runtime::with(|rt| rt.wait_until("alsa"));
        if wait.is_some_and(|t| now < t) {
            out.extend(surface_runtime::tick_with(prefs, now));
            return out;
        }
        if let Err(e) = st.ensure_reader() {
            let disabled = surface_runtime::with(|rt| {
                let _ = rt.note_fault("alsa", now);
                rt.disabled("alsa")
            });
            st.note_error(e.code, &e.message, now, &mut out);
            if disabled {
                st.note_error("overload", "MIDI: stopped after repeated sequencer failures; turn the device back on to try again", now, &mut out);
            }
            out.extend(surface_runtime::tick_with(prefs, now));
            return out;
        }
        surface_runtime::with(|rt| rt.note_ok("alsa"));
    }
    let snapshot = st.reader.as_ref().map(|reader| {
        reader.set_relative(prefs.relative_controls());
        let lost = reader.dropped();
        let inputs = reader.inputs();
        let messages = reader.drain(4_096);
        let running = reader.running();
        let counters = reader.counters();
        let dropped = reader.dropped();
        (lost, inputs, messages, running, counters, dropped)
    });
    if let Some(reader) = &st.reader {
        st.gone.extend(reader.take_gone().into_iter().map(|d| d.0));
    }
    let Some((lost, inputs, messages, running, counters, dropped)) = snapshot else {
        out.extend(surface_runtime::tick_with(prefs, now));
        return out;
    };
    let new_lost = lost.saturating_sub(st.seen_lost);
    st.seen_lost = lost;
    surface_runtime::with(|rt| rt.set_counters(counters, dropped));
    // a controller repeating what we just sent it (a motor fader) is not a hand
    let at = cfa4_surface_model::MonoNs(cfa4_surface_adapters::wire::monotonic_ns());
    let messages: Vec<MidiMessage> = messages.into_iter().filter(|m| !st.feedback.is_echo(&m.device.0, &m.raw, at)).collect();
    out.extend(st.router.route(prefs, messages, inputs, new_lost, now));
    if let Some(e) = st.feedback.pump(prefs, now, at) {
        st.note_error("alsa_unavailable", &format!("MIDI out: {e}"), now, &mut out);
    }
    if let Some(e) = st.router.monitor.as_mut().and_then(|b| b.flush(now)) {
        out.push(e);
    }
    if !running {
        st.drop_midi();
        let disabled = surface_runtime::with(|rt| {
            let _ = rt.note_fault("alsa", now);
            rt.disabled("alsa")
        });
        if st.router.monitor.take().is_some() || surface_runtime::learning() {
            st.note_error("alsa_unavailable", "MIDI: the sequencer stopped; the MIDI Monitor and MIDI Learn are off", now, &mut out);
        }
        if disabled {
            surface_runtime::with(|rt| surface_runtime::learn_cancel(rt, now));
            st.note_error("overload", "MIDI: stopped after repeated sequencer failures; turn the device back on to try again", now, &mut out);
        }
    }
    out
}

/// Stops reading (the session ends).
pub fn shutdown() {
    STATE.with(|st| *st.borrow_mut() = State::default());
    surface_runtime::reset();
}

/// The reply of `surface.devices`.
pub fn devices(s: &Session) -> Value {
    let mut found = cfa4_surface::discover();
    STATE.with(|st| {
        for (id, v) in &st.borrow().virtuals {
            found.devices.push(cfa4_surface::DeviceInfo {
                device: cfa4_surface_model::DeviceId(id.clone()),
                name: format!("Virtual deck {}×{}", v.rows, v.columns),
                protocol: cfa4_surface_model::SurfaceProtocol::Hid,
                driver: "virtual".into(),
                state: cfa4_surface_model::DeviceState::Online,
                port: id.clone(),
                vid: None,
                pid: None,
                error: None,
            });
        }
        for run in st.borrow().adapters.values() {
            for d in run.bridge.devices() {
                found.devices.push(cfa4_surface::DeviceInfo {
                    device: d.id.clone(),
                    name: d.model.clone(),
                    protocol: cfa4_surface_model::SurfaceProtocol::Hid,
                    driver: "adapter".into(),
                    state: cfa4_surface_model::DeviceState::Online,
                    port: d.wire_id.clone(),
                    vid: Some(d.vid),
                    pid: Some(d.pid),
                    error: None,
                });
            }
        }
    });
    let mut reply = with_settings(s, found);
    // What each adapter device has (key grid, key image size), so a client renders at the right size.
    let controls: std::collections::HashMap<String, Value> = STATE.with(|st| {
        st.borrow()
            .adapters
            .values()
            .flat_map(|r| r.bridge.devices().map(|d| (d.id.0.clone(), serde_json::to_value(&d.controls).unwrap_or(Value::Null))))
            .collect()
    });
    if let Some(list) = reply.get_mut("devices").and_then(Value::as_array_mut) {
        for d in list {
            let id = d.get("device").and_then(Value::as_str).unwrap_or_default().to_string();
            if let (Some(c), Some(o)) = (controls.get(&id), d.as_object_mut()) {
                o.insert("controls".into(), c.clone());
            }
        }
    }
    let mut out = reply;
    // MG7 E7 (t146u (4)): the evdev pointer nodes for the Preferences list, additive; only
    // sysfs is read, no node is opened (3.5, AC-16)
    gesture_ui::evdev_load(s);
    let access = pointer_reader::global_access(Path::new("/"));
    let found = if access == AccessState::NoSysfs { PointerScan::default() } else { cfa4_surface::pointer_scan::scan().unwrap_or_default() };
    let errors = STATE.with(|st| st.borrow().pointer_errors.clone());
    if let Some(obj) = out.as_object_mut() {
        obj.insert("pointers".into(), json!(pointer_rows(&found, access, &errors, &gesture_ui::evdev_known())));
        obj.insert("pointerAccess".into(), json!(access.as_str()));
    }
    out
}

/// MG7 E7 (3.5, 9.1, 9.2 R3, 6/2): one row per listed evdev pointer node: the id, name, kind,
/// the vendor and product (for the 6/2 rule), the access state (the node's last start failure,
/// else the global one), whether the user switched it on, and the R3 offer (an unplugged saved
/// device of the same model in another port; never taken over here).
fn pointer_rows(found: &PointerScan, access: AccessState, errors: &HashMap<String, AccessState>, known: &[(String, bool, bool)]) -> Vec<Value> {
    let saved: Vec<SavedDevice> = known
        .iter()
        .filter_map(|(id, _, connected)| saved_key(id).map(|key| SavedDevice { device: DeviceId(id.clone()), key, connected: *connected }))
        .collect();
    found
        .nodes
        .iter()
        .map(|node| {
            let id = &node.device.0;
            let state = errors.get(id).copied().unwrap_or(access);
            let enabled = known.iter().any(|(k, on, _)| k == id && *on);
            let offer = cfa4_surface::pointer_scan::rematch_offer(node, &saved).map(|d| d.0);
            json!({
                "device": id,
                "name": node.name,
                "event": node.event,
                "kind": if node.kind == PointerKind::KeyboardInterface { "keyboardInterface" } else { "mouse" },
                "duplicate": node.duplicate,
                "buttons": node.buttons.len(),
                "vendor": format!("{:04x}", node.key.vendor),
                "product": format!("{:04x}", node.key.product),
                "access": state.as_str(),
                "enabled": enabled,
                "offer": offer,
            })
        })
        .collect()
}

/// MG7 E7 (9.2 R3): the key fields of a stored id (`evdev:<bus>:<vid>:<pid>:<s|p|x>:<anchor>:i<n>:<role>`,
/// `DeviceId::evdev`); the anchor stays encoded (R3 compares only the model and the anchor kind).
fn saved_key(id: &str) -> Option<DeviceKey> {
    let id = id.split('#').next()?;
    let rest = id.strip_prefix("evdev:")?;
    let mut head = rest.splitn(5, ':');
    let bus = u16::from_str_radix(head.next()?, 16).ok()?;
    let vendor = u16::from_str_radix(head.next()?, 16).ok()?;
    let product = u16::from_str_radix(head.next()?, 16).ok()?;
    let kind = head.next()?;
    let tail = head.next()?;
    let (tail, role) = tail.rsplit_once(':')?;
    let (anchor, interface) = tail.rsplit_once(':')?;
    let interface = interface.strip_prefix('i')?.parse().ok()?;
    let anchor = match kind {
        "s" => KeyAnchor::Serial(anchor.to_string()),
        "p" => KeyAnchor::Port(anchor.to_string()),
        "x" => KeyAnchor::Phys(anchor.to_string()),
        _ => return None,
    };
    Some(DeviceKey { bus, vendor, product, anchor, interface, role: role.to_string() })
}

fn with_settings(s: &Session, found: cfa4_surface::Discovery) -> Value {
    let prefs = &s.prefs.control_surfaces;
    let devices: Vec<Value> = found
        .devices
        .iter()
        .map(|d| {
            let set = prefs.device(&d.device.0);
            let profile = if set.profile.is_empty() {
                PROFILES.iter().find(|p| p.driver == d.driver && p.default).map(|p| p.id).unwrap_or_default().to_string()
            } else {
                set.profile.clone()
            };
            let disabled = surface_runtime::with(|rt| rt.disabled(&d.device.0) || (d.device.0.starts_with("midi:") && rt.disabled("alsa")));
            let mut v = serde_json::to_value(d).unwrap_or_else(|_| json!({}));
            if let Some(o) = v.as_object_mut() {
                o.insert("enabled".into(), json!(set.enabled && !disabled));
                o.insert("profile".into(), json!(profile));
                if disabled {
                    o.insert("state".into(), json!("disabled"));
                }
            }
            v
        })
        .collect();
    json!({"enabled": prefs.enabled, "devices": devices, "problems": found.problems})
}

#[cfg(test)]
mod tests {
    #[test]
    fn latency_percentiles_count_the_samples_in_milliseconds() {
        let mut l = Latency::default();
        // 100 presses taking 1..=100 ms (AC-05 CI part: the p95 is computed, not guessed)
        for i in 1..=100u64 {
            l.record(1_000_000_000, 1_000_000_000 + i * 1_000_000);
        }
        let v = l.json();
        assert_eq!(v["samples"], 100);
        assert_eq!(v["p50Ms"], 50.0);
        assert_eq!(v["p95Ms"], 95.0);
        assert_eq!(v["maxMs"], 100.0);
        // a stamp after the issue time (clock skew) counts as zero, never wraps
        l.record(5, 1);
        assert_eq!(Latency::default().json()["p95Ms"], 0.0);
    }

    #[test]
    fn latency_keeps_only_the_newest_window() {
        let mut l = Latency::default();
        for i in 0..(LATENCY_SAMPLES as u64 + 10) {
            l.record(0, i);
        }
        assert_eq!(l.json()["window"], LATENCY_SAMPLES);
        assert_eq!(l.json()["samples"], LATENCY_SAMPLES as u64 + 10);
    }

    use super::*;
    use cfa4_engine::control_surfaces::{Binding, DeviceSetting};
    use cfa4_surface::{DeviceInfo, Discovery};
    use cfa4_surface_model::{ControlId, DeviceId, DeviceState, MidiKind, SurfaceInput, SurfaceProtocol};

    fn osc_prefs(on: bool, port: u16) -> ControlSurfacePrefs {
        ControlSurfacePrefs { osc: on, osc_port: port, ..ControlSurfacePrefs::default() }
    }

    #[test]
    fn the_osc_source_runs_only_while_switched_on_and_hands_over_what_it_got() {
        let start = |c: OscConfig| OscReader::start(c);
        let mut st = State::default();
        let mut out = Vec::new();
        let now = Instant::now();
        assert!(osc_upkeep_with(&mut st, &osc_prefs(false, 0), None, now, &mut out, &start).is_empty());
        assert!(st.osc.is_none(), "off by default: nothing listens");
        osc_upkeep_with(&mut st, &osc_prefs(true, 0), None, now, &mut out, &start);
        let addr = st.osc.as_ref().map(|(r, _)| r.local_addr()).expect("started");
        let m = cfa4_surface_model::osc::OscMessage { address: "/cfa4/x".into(), args: vec![] };
        std::net::UdpSocket::bind("127.0.0.1:0").unwrap().send_to(&cfa4_surface_model::osc::encode(&m).unwrap(), addr).unwrap();
        let mut got = Vec::new();
        for _ in 0..100 {
            got = osc_upkeep_with(&mut st, &osc_prefs(true, 0), None, now, &mut out, &start);
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(got.len(), 2, "a click: press and release");
        assert_eq!(got[0].device.0, "net:osc:127.0.0.1");
        osc_upkeep_with(&mut st, &osc_prefs(false, 0), None, now, &mut out, &start);
        assert!(st.osc.is_none(), "switching it off closes the socket");
    }

    #[test]
    fn the_network_permission_reopens_the_socket_only_with_a_sender_list() {
        let seen = std::cell::RefCell::new(Vec::new());
        let start = |c: OscConfig| {
            seen.borrow_mut().push(c.lan.clone());
            OscReader::start(OscConfig { port: 0, ..c })
        };
        let mut st = State::default();
        let mut out = Vec::new();
        let now = Instant::now();
        let ip: std::net::IpAddr = "192.168.1.20".parse().unwrap();
        osc_upkeep_with(&mut st, &osc_prefs(true, 0), None, now, &mut out, &start);
        assert_eq!(st.osc.as_ref().map(|(_, c)| c.lan.clone()), Some(None), "closed: localhost only");
        osc_upkeep_with(&mut st, &osc_prefs(true, 0), Some(vec![ip]), now, &mut out, &start);
        assert_eq!(st.osc.as_ref().map(|(_, c)| c.lan.clone()), Some(Some(vec![ip])), "permission given: it listens for that sender");
        osc_upkeep_with(&mut st, &osc_prefs(true, 0), None, now, &mut out, &start);
        assert_eq!(st.osc.as_ref().map(|(_, c)| c.lan.clone()), Some(None), "permission withdrawn: back to localhost");
        assert_eq!(seen.borrow().len(), 3);
    }

    #[test]
    fn a_failed_osc_start_is_reported_and_tried_again_only_after_the_wait() {
        let failing = |_c: OscConfig| -> Result<OscReader, String> { Err("OSC: cannot bind: in use".into()) };
        let mut st = State::default();
        let mut out = Vec::new();
        let t0 = Instant::now();
        osc_upkeep_with(&mut st, &osc_prefs(true, 9000), None, t0, &mut out, &failing);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["code"], "osc_start");
        osc_upkeep_with(&mut st, &osc_prefs(true, 9000), None, t0 + Duration::from_secs(1), &mut out, &failing);
        assert_eq!(out.len(), 1, "no second attempt inside the wait");
        osc_upkeep_with(&mut st, &osc_prefs(true, 9000), None, t0 + OSC_RETRY + Duration::from_secs(1), &mut out, &failing);
        assert_eq!(out.len(), 2, "tried again after the wait");
    }

    fn dev(id: &str, driver: &str) -> DeviceInfo {
        DeviceInfo {
            device: DeviceId(id.into()),
            name: id.into(),
            protocol: if driver == "hid-shuttle" { SurfaceProtocol::Hid } else { SurfaceProtocol::Midi },
            driver: driver.into(),
            state: DeviceState::Online,
            port: "24:0".into(),
            vid: None,
            pid: None,
            error: None,
        }
    }

    fn fresh() {
        surface_runtime::reset();
    }

    const HELLO: &str = r#"{"type":"hello","protocol":"cfa4-surface-adapter","protocolVersion":2,"adapter":"mirabox-family","adapterVersion":"1","models":[]}"#;
    const CONNECTED: &str =
        r#"{"type":"connected","device":"hid:0300:1010:/dev/hidraw9","model":"ajazz.akp153e","vid":768,"pid":4112,"serialUnique":false,"controls":[]}"#;

    fn fake_adapter(script: String) -> impl Fn(&str) -> Result<AdapterSupervisor, String> {
        move |_| AdapterSupervisor::spawn("sh", &["-c", &script]).map_err(|e| e.to_string())
    }

    fn pump(st: &mut State, prefs: &ControlSurfacePrefs, spawn: &dyn Fn(&str) -> Result<AdapterSupervisor, String>) -> (Vec<Queued>, Vec<Value>) {
        let (mut inputs, mut out) = (Vec::new(), Vec::new());
        for _ in 0..200 {
            inputs.extend(adapter_upkeep_with(st, prefs, Instant::now(), &mut out, spawn));
            if !inputs.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        (inputs, out)
    }

    #[test]
    fn an_adapter_child_feeds_inputs_only_when_the_switch_is_on() {
        let script = format!(
            "echo '{HELLO}'; echo '{CONNECTED}'; echo '{{\"type\":\"input\",\"device\":\"hid:0300:1010:/dev/hidraw9\",\"control\":\"keys\",\"index\":4,\"action\":\"press\"}}'; sleep 5"
        );
        let spawn = fake_adapter(script);
        let mut off = State::default();
        let mut prefs = ControlSurfacePrefs::default();
        assert!(adapter_upkeep_with(&mut off, &prefs, Instant::now(), &mut Vec::new(), &spawn).is_empty() && off.adapters.is_empty());
        prefs.adapters = true;
        let mut st = State::default();
        let (inputs, _) = pump(&mut st, &prefs, &spawn);
        assert_eq!(inputs.len(), 1);
        assert!(matches!(&inputs[0].input, SurfaceInput::Button { control, pressed: true } if *control == ControlId::hid_named("key5")));
        prefs.adapters = false;
        adapter_upkeep_with(&mut st, &prefs, Instant::now(), &mut Vec::new(), &spawn);
        assert!(st.adapters.is_empty());
    }

    #[test]
    fn adapter_devices_list_their_controls_and_key_image_size() {
        shutdown();
        let connected = r#"{"type":"connected","device":"hid:0300:1010:/dev/hidraw9","model":"ajazz.akp153e","vid":768,"pid":4112,"serialUnique":false,"controls":[{"id":"keys","type":"lcd_key","count":15,"rows":3,"columns":5,"image":[85,85]}]}"#;
        let spawn = fake_adapter(format!("echo '{HELLO}'; echo '{connected}'; sleep 5"));
        let prefs = ControlSurfacePrefs { adapters: true, ..ControlSurfacePrefs::default() };
        let mut ok = false;
        for _ in 0..200 {
            STATE.with(|st| {
                adapter_upkeep_with(&mut st.borrow_mut(), &prefs, Instant::now(), &mut Vec::new(), &spawn);
            });
            let listed = devices(&Session::default());
            if let Some(d) = listed["devices"].as_array().and_then(|a| a.iter().find(|d| d["driver"] == "adapter")) {
                assert_eq!(d["controls"][0]["image"], json!([85, 85]));
                assert_eq!(d["controls"][0]["id"], "keys");
                ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        shutdown();
        assert!(ok, "the adapter device never appeared");
    }

    #[test]
    fn a_key_image_from_the_ring_reaches_the_adapter_as_set_image() {
        shutdown();
        let sink = std::env::temp_dir().join(format!("cfa4-keyimg-test-{}", std::process::id()));
        let connected = r#"{"type":"connected","device":"hid:0300:1010:/dev/hidraw9","model":"ajazz.akp153e","vid":768,"pid":4112,"serialUnique":false,"controls":[{"id":"keys","type":"lcd_key","count":15,"rows":3,"columns":5,"image":[85,85]}]}"#;
        let spawn = fake_adapter(format!("echo '{HELLO}'; echo '{connected}'; read line; echo \"$line\" > {}; sleep 5", sink.display()));
        let prefs = ControlSurfacePrefs { adapters: true, ..ControlSurfacePrefs::default() };
        let ring = crate::serve_keyimg::image_ring(&json!({"name": "e2e", "maxSide": 4})).expect("ring");
        let px: Vec<u8> = (0..2 * 2 * 4).map(|i| i as u8).collect();
        {
            use std::os::unix::fs::FileExt;
            let f = std::fs::OpenOptions::new().write(true).open(ring["path"].as_str().unwrap_or_default()).expect("ring file");
            f.write_all_at(&px, ring["slotSize"].as_u64().unwrap_or(0)).expect("write slot 1");
        }
        let fb = serde_json::to_value(cfa4_surface_model::SurfaceFeedback {
            device: DeviceId("hid:0300:1010:/dev/hidraw9".into()),
            target: cfa4_surface_model::FeedbackTarget::KeyImage { control: ControlId::hid_named("key3") },
            value: cfa4_surface_model::FeedbackValue::Image("e2e:1:2x2".into()),
            priority: cfa4_surface_model::FeedbackPriority::Immediate,
            at: cfa4_surface_model::MonoNs(0),
        })
        .expect("feedback json");
        let mut sent = None;
        for _ in 0..200 {
            STATE.with(|st| {
                adapter_upkeep_with(&mut st.borrow_mut(), &prefs, Instant::now(), &mut Vec::new(), &spawn);
            });
            match feedback(&fb) {
                Ok(v) => {
                    sent = Some(v);
                    break;
                }
                Err(e) if e.code == "device_not_found" => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => panic!("{}: {}", e.code, e.message),
            }
        }
        assert_eq!(sent, Some(json!({"sent": true})));
        let mut line = String::new();
        for _ in 0..200 {
            line = std::fs::read_to_string(&sink).unwrap_or_default();
            if line.ends_with('\n') {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let v: Value = serde_json::from_str(line.trim()).expect("a command line");
        assert_eq!((v["type"].as_str(), v["control"].as_str(), v["index"].as_u64(), v["width"].as_u64()), (Some("setImage"), Some("keys"), Some(2), Some(2)));
        let rgba = cfa4_surface_adapters::wire::decode_rgba(2, 2, v["rgba"].as_str().unwrap_or_default()).expect("pixels");
        assert_eq!(rgba.into_raw(), px);
        // a reference to nothing is refused with its own code, and nothing is sent
        let mut missing = fb.clone();
        missing["value"]["value"] = json!("nope:0:2x2");
        assert_eq!(feedback(&missing).err().map(|e| e.code), Some("image_ring_missing"));
        let _ = std::fs::remove_file(&sink);
        crate::serve_keyimg::cleanup();
        shutdown();
    }

    #[test]
    fn a_family_that_fails_to_start_is_reported_and_retried_later() {
        let mut st = State::default();
        let prefs = ControlSurfacePrefs { adapters: true, ..ControlSurfacePrefs::default() };
        let bad = |_: &str| Err::<AdapterSupervisor, String>("no such program".into());
        let mut out = Vec::new();
        let now = Instant::now();
        adapter_upkeep_with(&mut st, &prefs, now, &mut out, &bad);
        assert!(out.iter().any(|v| v["code"] == "adapter_start"));
        let mut again = Vec::new();
        adapter_upkeep_with(&mut st, &prefs, now + Duration::from_secs(1), &mut again, &bad);
        assert!(again.is_empty(), "no retry before the back-off");
    }

    #[test]
    fn the_catalogue_reply_carries_goal_phase_status_and_features() {
        let c = catalog();
        let m = c["models"].as_array().and_then(|a| a.iter().find(|m| m["id"] == "ajazz.akp153e")).expect("akp153e").clone();
        assert_eq!(m["adapter"], "mirabox-family");
        assert_eq!(m["status"], "EXPERIMENTAL", "an adapter is built, no report verifies anything");
        assert!(m["goal"].is_string() && m["phase"].is_string() && m["connection"].is_array());
        assert_eq!(m["features"]["keys.image"]["status"], "UNTESTED");
        let planned = c["models"].as_array().and_then(|a| a.iter().find(|m| m["adapter"].is_null() || m["status"] == "PLANNED")).expect("a planned model");
        assert!(planned["status"] == "PLANNED" || planned["status"] == "UNAVAILABLE");
    }

    #[test]
    fn virtual_decks_are_separate_devices_with_their_own_inputs() {
        shutdown();
        let a = virtual_create(&json!({"rows": 3, "columns": 5})).expect("a");
        let b = virtual_create(&json!({"rows": 2, "columns": 2})).expect("b");
        assert_ne!(a["device"], b["device"]);
        assert!(virtual_create(&json!({"rows": 0, "columns": 5})).is_err());
        assert!(virtual_create(&json!({"rows": 3, "columns": 99})).is_err());
        assert!(virtual_press(&json!({"device": a["device"], "index": 15})).is_err());
        assert!(virtual_press(&json!({"device": "virtual:99", "index": 0})).is_err());
        virtual_press(&json!({"device": a["device"], "index": 14})).expect("press");
        virtual_press(&json!({"device": b["device"], "index": 0, "pressed": true})).expect("press");
        let inbox = STATE.with(|st| st.borrow().virtual_inbox.clone());
        assert_eq!(inbox.len(), 3);
        assert_eq!((inbox[0].seq, inbox[1].seq, inbox[2].seq), (1, 2, 1));
        assert_ne!(inbox[0].device, inbox[2].device);
        assert!(virtual_remove(&json!({"device": b["device"]})).is_ok() && virtual_remove(&json!({"device": b["device"]})).is_err());
        for _ in 0..MAX_VIRTUAL {
            let _ = virtual_create(&json!({"rows": 1, "columns": 1}));
        }
        assert!(virtual_create(&json!({"rows": 1, "columns": 1})).is_err());
        shutdown();
    }

    #[test]
    fn ac07_a_midi_controller_and_a_deck_run_their_commands_in_the_same_pass() {
        fresh();
        let cc41 = ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 41 };
        let mut prefs = ControlSurfacePrefs::default();
        prefs.devices.push(DeviceSetting {
            device: "midi:k:p".into(),
            bindings: vec![Binding { control: cc41.clone(), command: "playback.toggle".into(), params: Value::Null, context: String::new() }],
            ..Default::default()
        });
        prefs.devices.push(DeviceSetting {
            device: "virtual:1".into(),
            bindings: vec![Binding { control: ControlId::hid_named("key1"), command: "edit.undo".into(), params: Value::Null, context: String::new() }],
            ..Default::default()
        });
        let mut r = Router::default();
        let midi = SurfaceInput::Absolute { control: cc41, value: 127, bits: 7 };
        let deck = SurfaceInput::Button { control: ControlId::hid_named("key1"), pressed: true };
        let out = r.route(&prefs, vec![], vec![queued("midi:k:p", 1, midi), queued("virtual:1", 1, deck)], 0, Instant::now());
        let mut commands: Vec<&str> = out.iter().filter(|e| e["event"] == "surfaceAction").filter_map(|e| e["command"].as_str()).collect();
        commands.sort_unstable();
        assert_eq!(commands, ["edit.undo", "playback.toggle"], "every event arrives, none shadows the other: {out:?}");
    }

    /// AC-15: one feature of a device refused (here a key image without a ring), the
    /// other controls of the same device still run their commands.
    #[test]
    fn ac15_a_refused_feature_leaves_the_other_controls_running() {
        shutdown();
        fresh();
        let id = "hid:0300:1010:/dev/hidraw9";
        let connected = format!(
            r#"{{"type":"connected","device":"{id}","model":"ajazz.akp153e","vid":768,"pid":4112,"serialUnique":false,"controls":[{{"id":"keys","type":"lcd_key","count":15,"image":[85,85]}},{{"id":"buttons","type":"key","count":3}}]}}"#
        );
        let input = |control: &str, index: u32| format!(r#"{{"type":"input","device":"{id}","control":"{control}","index":{index},"action":"press"}}"#);
        let spawn = fake_adapter(format!("echo '{HELLO}'; echo '{connected}'; echo '{}'; echo '{}'; sleep 5", input("keys", 4), input("buttons", 1)));
        let prefs = ControlSurfacePrefs {
            adapters: true,
            devices: vec![DeviceSetting {
                device: id.into(),
                bindings: vec![
                    Binding { control: ControlId::hid_named("key5"), command: "playback.toggle".into(), params: Value::Null, context: String::new() },
                    Binding { control: ControlId::hid_named("button2"), command: "edit.undo".into(), params: Value::Null, context: String::new() },
                ],
                ..Default::default()
            }],
            ..ControlSurfacePrefs::default()
        };
        let mut inputs = Vec::new();
        for _ in 0..200 {
            STATE.with(|st| inputs.extend(adapter_upkeep_with(&mut st.borrow_mut(), &prefs, Instant::now(), &mut Vec::new(), &spawn)));
            if inputs.len() >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // the refused feature: a key image that names no ring is refused with its own code
        let refused = serde_json::to_value(cfa4_surface_model::SurfaceFeedback {
            device: DeviceId(id.into()),
            target: cfa4_surface_model::FeedbackTarget::KeyImage { control: ControlId::hid_named("button2") },
            value: cfa4_surface_model::FeedbackValue::Image("none:0:1x1".into()),
            priority: cfa4_surface_model::FeedbackPriority::Immediate,
            at: cfa4_surface_model::MonoNs(0),
        })
        .expect("feedback json");
        assert!(feedback(&refused).is_err());
        let mut r = Router::default();
        let out = r.route(&prefs, vec![], inputs, 0, Instant::now());
        let mut commands: Vec<&str> = out.iter().filter(|e| e["event"] == "surfaceAction").filter_map(|e| e["command"].as_str()).collect();
        commands.sort_unstable();
        assert_eq!(commands, ["edit.undo", "playback.toggle"], "{out:?}");
        shutdown();
    }

    #[test]
    fn devices_carry_the_users_choices() {
        let mut s = Session::default();
        s.prefs.control_surfaces.devices.push(DeviceSetting { device: "midi:a:b".into(), enabled: false, ..Default::default() });
        let found = Discovery { devices: vec![dev("midi:a:b", "generic-midi"), dev("hid:0b33:0030:usb-1", "hid-shuttle")], problems: vec!["MIDI: x".into()] };
        let v = with_settings(&s, found);
        assert_eq!(v["enabled"], true);
        assert_eq!(v["devices"][0]["enabled"], false);
        assert_eq!(v["devices"][0]["profile"], "cfa4.generic-midi");
        assert_eq!(v["devices"][0]["protocol"], "midi");
        assert_eq!(v["devices"][1]["enabled"], true);
        assert_eq!(v["devices"][1]["profile"], "cfa4.shuttlepro");
        assert_eq!(v["devices"][1]["state"], "online");
        assert_eq!(v["problems"][0], "MIDI: x");
    }

    fn msg(device: &str, at: u64, raw: &[u8]) -> MidiMessage {
        MidiMessage { device: DeviceId(device.into()), at: cfa4_surface_model::MonoNs(at), raw: raw.to_vec(), len: raw.len(), seq: at }
    }

    #[test]
    fn monitor_batches_filters_and_limits_its_rate() {
        let mut b = Batcher::default();
        let t0 = Instant::now();
        assert_eq!(b.flush(t0), None, "nothing to say");
        b.push(vec![msg("midi:a:b", 5, &[0xb0, 16, 64]), msg("midi:a:b", 6, &[0xf8]), msg("midi:a:b", 7, &[0xfe]), msg("midi:a:b", 8, &[0xf1, 0x20])], 0);
        let e = b.flush(t0).unwrap_or_default();
        assert_eq!(e["event"], "surfaceMonitor");
        assert_eq!(e["messages"].as_array().map(Vec::len), Some(1), "clock, active sensing and MTC are left out");
        assert_eq!(e["messages"][0]["decoded"], "Ch 1 CC 16 = 64");
        assert_eq!(e["dropped"], 0);
        b.filter.mtc = true;
        b.push(vec![msg("midi:a:b", 9, &[0xf1, 0x00]), msg("midi:a:b", 10, &[0xf0, 0x7f, 0x00, 0x01, 0x01, 0xf7])], 0);
        let e = b.flush(t0 + Duration::from_millis(60)).unwrap_or_default();
        assert_eq!(e["messages"].as_array().map(Vec::len), Some(2), "MTC is shown when the filter asks");
        b.filter = Filter::default();
        b.push(vec![msg("midi:a:b", 8, &[0x90, 60, 1])], 0);
        assert_eq!(b.flush(t0 + Duration::from_millis(70)), None, "at most 20 events a second");
        let e = b.flush(t0 + Duration::from_millis(130)).unwrap_or_default();
        assert_eq!(e["messages"][0]["decoded"], "Ch 1 Note On 60 vel 1");
        b.push((0..BATCH as u64 + 5).map(|i| msg("midi:a:b", i, &[0xb0, 1, 2])).collect(), 3);
        let e = b.flush(t0 + Duration::from_millis(200)).unwrap_or_default();
        assert_eq!(e["messages"].as_array().map(Vec::len), Some(BATCH));
        assert_eq!(e["dropped"], 8);
        b.filter = Filter { device: "midi:x:y".into(), clock: true, sense: false, mtc: false };
        b.push(vec![msg("midi:a:b", 1, &[0xb0, 1, 2]), msg("midi:x:y", 2, &[0xf8]), msg("midi:x:y", 3, &[0xfe])], 0);
        let e = b.flush(t0 + Duration::from_millis(300)).unwrap_or_default();
        assert_eq!(e["messages"].as_array().map(Vec::len), Some(1));
        assert_eq!(e["messages"][0]["decoded"], "Clock");
        b.filter = Filter::default();
        b.push(vec![MidiMessage { device: DeviceId("midi:a:b".into()), at: cfa4_surface_model::MonoNs(9), raw: vec![0xf0, 1, 2], len: 300, seq: 1 }], 0);
        let e = b.flush(t0 + Duration::from_millis(400)).unwrap_or_default();
        assert_eq!(e["messages"][0]["decoded"], "SysEx (3 bytes) (first 3 shown)");
    }

    fn queued(device: &str, seq: u64, input: SurfaceInput) -> Queued {
        Queued { device: DeviceId(device.into()), seq, at: cfa4_surface_model::MonoNs(seq), input, raw: vec![] }
    }

    #[test]
    fn presses_run_assignments_and_learn_waits_for_confirm() {
        fresh();
        let cc41 = ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 41 };
        let mut prefs = ControlSurfacePrefs::default();
        let mut r = Router::default();
        assert!(!r.wants_reader(&prefs));
        prefs.devices.push(DeviceSetting {
            device: "midi:k:p".into(),
            bindings: vec![Binding { control: cc41.clone(), command: "playback.toggle".into(), params: Value::Null, context: String::new() }],
            ..Default::default()
        });
        assert!(r.wants_reader(&prefs), "an assignment keeps the controllers read");
        let t0 = Instant::now();
        let press = SurfaceInput::Absolute { control: cc41.clone(), value: 127, bits: 7 };
        let out = r.route(&prefs, vec![], vec![queued("midi:k:p", 1, press.clone()), queued("midi:k:p", 2, press.clone())], 0, t0);
        assert_eq!(out.len(), 1, "held is not a second press");
        assert_eq!(out[0]["command"], "playback.toggle");
        assert_eq!(out[0]["seq"], 1);
        // Learn does not finish on the first message
        surface_runtime::with(|rt| {
            surface_runtime::learn(rt, &prefs, &json!({"device": "midi:k:p", "target": {"command": "edit.undo"}, "silenceMs": 1500, "firstMs": 7000}), t0)
        })
        .ok();
        let note = SurfaceInput::Button { control: ControlId::Midi { channel: 9, kind: MidiKind::Note, number: 36 }, pressed: true };
        let out = r.route(&prefs, vec![], vec![queued("midi:k:p", 3, note)], 0, t0 + Duration::from_millis(10));
        assert_eq!(out[0]["state"], "capturing");
        assert!(out.iter().all(|e| e["event"] != "surfaceAction"), "Learn does not run the old assignment");
        let out = r.route(&prefs, vec![], vec![], 0, t0 + Duration::from_millis(10 + 1500));
        assert_eq!(out[0]["state"], "pending");
        assert_eq!(out[0]["captured"]["mode"], "note");
        let confirmed = surface_runtime::with(|rt| surface_runtime::learn_confirm(rt, &prefs, true, t0)).unwrap_or_default();
        assert_eq!(confirmed["command"], "edit.undo");
        let release = SurfaceInput::Absolute { control: cc41, value: 0, bits: 7 };
        let _ = r.route(&prefs, vec![], vec![queued("midi:k:p", 4, release)], 0, t0);
        let out = r.route(&prefs, vec![], vec![queued("midi:k:p", 5, press)], 0, t0);
        assert_eq!(out.first().and_then(|e| e.get("event")).and_then(Value::as_str), Some("surfaceAction"));
    }

    #[test]
    fn jog_shuttle_and_their_buttons() {
        fresh();
        let dev = "hid:0b33:0030:usb-1";
        let hid = |seq, input| queued(dev, seq, input);
        let button = |pressed| SurfaceInput::Button { control: ControlId::hid_named("button3"), pressed };
        let prefs = ControlSurfacePrefs::default();
        let mut r = Router::default();
        let t0 = Instant::now();
        let out = r.route(
            &prefs,
            vec![],
            vec![
                hid(1, SurfaceInput::Shuttle { control: ControlId::hid_named("shuttle"), position: 4, range: 7 }),
                hid(2, SurfaceInput::Jog { control: ControlId::hid_named("jog"), delta: 2 }),
                hid(3, button(true)),
            ],
            0,
            t0,
        );
        assert_eq!(out[0]["command"], "playback.shuttleSpeed");
        assert_eq!(out[0]["params"]["speed"], 1.5);
        assert_eq!(out[1]["command"], "playhead.stepForward");
        assert_eq!(out[2]["command"], "playhead.stepForward");
        assert_eq!(out.len(), 3, "a button without an assignment runs nothing");
        surface_runtime::with(|rt| {
            surface_runtime::learn(rt, &prefs, &json!({"device": dev, "target": {"command": "markers.markIn"}, "silenceMs": 1500, "firstMs": 7000}), t0)
        })
        .ok();
        let out = r.route(
            &prefs,
            vec![],
            vec![hid(4, SurfaceInput::Jog { control: ControlId::hid_named("jog"), delta: -1 }), hid(5, button(false)), hid(6, button(true))],
            0,
            t0,
        );
        assert_eq!(out[0]["command"], "playhead.stepBack");
        assert!(out.iter().any(|e| e["state"] == "capturing"));
    }

    #[test]
    fn fader_values_are_coalesced_and_pickup_blocks_a_jump() {
        fresh();
        let fader = ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 0 };
        let mut prefs = ControlSurfacePrefs::default();
        prefs.devices.push(DeviceSetting {
            device: "midi:k:p".into(),
            bindings: vec![Binding { control: fader.clone(), command: "mixer.stripPan".into(), params: json!({"strip": "Mix"}), context: String::new() }],
            ..Default::default()
        });
        let mut r = Router::default();
        let t0 = Instant::now();
        let moves = [10u16, 40, 90, 127]
            .iter()
            .enumerate()
            .map(|(i, v)| queued("midi:k:p", i as u64 + 1, SurfaceInput::Absolute { control: fader.clone(), value: *v, bits: 7 }))
            .collect();
        let out = r.route(&prefs, vec![], moves, 0, t0);
        assert_eq!(out.len(), 1, "one event per control per pass");
        assert_eq!(out[0]["params"]["value"], 1.0);
        let later = t0 + Duration::from_millis(600);
        let jumped = r.route(&prefs, vec![], vec![queued("midi:k:p", 9, SurfaceInput::Absolute { control: fader.clone(), value: 0, bits: 7 })], 0, later);
        assert!(jumped.iter().all(|e| e["event"] != "surfaceAction"), "pickup: a jump after a rest does not write, {jumped:?}");
        let near = r.route(
            &prefs,
            vec![],
            vec![queued("midi:k:p", 10, SurfaceInput::Absolute { control: fader, value: 120, bits: 7 })],
            0,
            later + Duration::from_millis(10),
        );
        assert_eq!(near[0]["event"], "surfaceAction", "within threshold 10 of 127");
    }

    #[test]
    fn inject_runs_the_same_path_and_mtc_is_not_learned() {
        fresh();
        let mut s = Session::default();
        s.prefs.control_surfaces.devices.push(DeviceSetting {
            device: "midi:k:p".into(),
            bindings: vec![Binding {
                control: ControlId::Midi { channel: 0, kind: MidiKind::Note, number: 60 },
                command: "edit.undo".into(),
                params: Value::Null,
                context: String::new(),
            }],
            ..Default::default()
        });
        let seq = inject(
            &s,
            &json!({"device": "midi:k:p", "input": {"type": "button", "control": {"midi": {"channel": 0, "kind": "note", "number": 60}}, "pressed": true}}),
        )
        .unwrap_or_default();
        assert_eq!(seq["seq"], 1);
        let ev = surface_runtime::take_pending();
        assert_eq!(ev[0]["command"], "edit.undo");
        let t0 = Instant::now();
        surface_runtime::with(|rt| {
            surface_runtime::learn(rt, &s.prefs.control_surfaces, &json!({"target": {"command": "edit.redo"}, "silenceMs": 1500, "firstMs": 7000}), t0)
        })
        .ok();
        let mtc = inject(&s, &json!({"device": "midi:k:p", "input": {"type": "raw"}, "raw": [241, 0]})).unwrap_or_default();
        assert!(mtc["seq"].as_u64().is_some());
        let out = surface_runtime::tick_with(&s.prefs.control_surfaces, t0 + Duration::from_millis(7000));
        assert_eq!(out[0]["state"], "timeout", "MTC did not start a capture");
    }

    /// Without a sequencer (CI) Learn is an error that says why; cancelling always works.
    #[test]
    fn learn_without_a_sequencer() {
        fresh();
        let s = Session::default();
        match learn(&s, &json!({})) {
            Ok(v) => assert_eq!(v["state"], "learning"),
            Err(e) => assert_eq!(e.code, "alsa_unavailable"),
        }
        assert_eq!(learn_cancel()["state"], "cancelled");
        assert_eq!(learn(&s, &json!({"device": "hid:0b33:0030:usb-1"})).unwrap_or_default()["state"], "learning", "HID needs no sequencer");
        assert_eq!(learn_cancel()["state"], "cancelled");
        assert!(upkeep(&Session::default()).iter().all(|e| e["event"] != "surfaceAction"));
    }

    /// Without a sequencer (CI) turning the monitor on is an error that says why; off always works.
    #[test]
    fn monitor_on_and_off() {
        assert!(monitor(&json!({})).is_err());
        match monitor(&json!({"enabled": true})) {
            Ok(v) => assert_eq!(v["enabled"], true),
            Err(e) => {
                assert_eq!(e.code, "alsa_unavailable");
                assert!(e.message.contains("ALSA sequencer"), "{}", e.message);
            }
        }
        let _ = upkeep(&Session::default());
        assert_eq!(monitor(&json!({"enabled": false})).unwrap_or_default()["enabled"], false);
    }

    /// In CI there is neither a sequencer nor hidraw: the reply is still a list.
    #[test]
    fn real_discovery_is_a_list() {
        let s = Session::default();
        let v = devices(&s);
        assert!(v["devices"].is_array());
        assert!(v["problems"].is_array());
    }

    #[test]
    fn five_reader_faults_disable_until_enable() {
        fresh();
        let now = Instant::now();
        surface_runtime::with(|rt| {
            for _ in 0..4 {
                let _ = rt.note_fault("alsa", now);
            }
            assert!(!rt.disabled("alsa"));
            let _ = rt.note_fault("alsa", now);
            assert!(rt.disabled("alsa"));
        });
        let mut s = Session::default();
        let v = enable(&mut s, &json!({"device": "midi:k:p", "enabled": true})).unwrap_or_default();
        assert_eq!(v["enabled"], true);
        assert!(!surface_runtime::with(|rt| rt.disabled("alsa")));
    }

    /// MG7 E4 (6/7, V-10): with no evdev device switched on nothing is watched or opened; a
    /// switched-on device's button goes to the gesture engine (dropped here: the window is not
    /// active), never to the parent mapping or MIDI Learn.
    #[test]
    fn mg7_pointer_buttons_take_their_own_path() {
        let s = Session::default();
        surface_runtime::reset();
        gesture_ui::reset();
        let mut st = State::default();
        assert!(st.keep_pointers(Instant::now()).is_empty());
        assert!(st.input_watch.is_none() && st.pointer_scanned.is_none(), "nothing switched on: no scan");
        let dev = "evdev:3:046d:c08b:s:ABC:i0:mouse";
        assert!(gesture_ui::evdev_set_device(dev, true));
        gesture_ui::evdev_present(&[(dev.to_string(), false)]);
        let b = |down| PointerButton {
            device: cfa4_surface_model::DeviceId(dev.into()),
            code: 0x113,
            down,
            at: cfa4_surface_model::MonoNs(1_000),
            read_lag_ns: None,
        };
        route_pointers(&s, vec![b(true), b(false)]);
        assert!(surface_runtime::with(|rt| rt.take_events()).is_empty());
        assert!(!surface_runtime::learning());
        let view = gesture_ui::evdev_gate(dev);
        assert_eq!(view, Some((false, Default::default())));
        gesture_ui::reset();
    }

    /// MG7 E5: the desktop values reach the engine as they were read, origin included.
    #[test]
    fn mg7_desktop_values_reach_the_engine() {
        use cfa4_surface::pointer_desktop::{DesktopPointer, DesktopSetting, Origin};
        gesture_ui::reset();
        let dev = "evdev:3:046d:c08b:s:ABC:i0:mouse";
        let nodes = [NodeDesktop {
            device: cfa4_surface_model::DeviceId(dev.into()),
            settings: DesktopPointer {
                left_handed: DesktopSetting { value: Some(true), origin: Origin::KdeDevice },
                middle_emulation: DesktopSetting { value: Some(false), origin: Origin::KdeDefaults },
            },
            middle_forced: false,
        }];
        let infos = desktop_infos(&nodes);
        assert_eq!(infos.len(), 1);
        assert_eq!(
            infos.first().map(|i| (i.left_handed, i.hand_origin.as_str(), i.middle_emulation, i.middle_origin.as_str())),
            Some((Some(true), "kde-device", Some(false), "kde-defaults"))
        );
        assert!(gesture_ui::evdev_set_device(dev, true));
        gesture_ui::evdev_desktop(&infos);
        let mut s = Session::default();
        let view = s.execute("surface.gesture.inspect", json!({})).unwrap_or_default();
        let hand = &view["evdevPath"]["devices"][0]["hand"];
        assert_eq!((hand["swap"].clone(), hand["source"].clone(), hand["desktopOrigin"].clone()), (json!(true), json!("desktop"), json!("kde-device")));
        assert_eq!(view["evdevPath"]["devices"][0]["middleEmulation"]["active"], json!(false));
        gesture_ui::reset();
    }

    /// MG7 E7 (t146u (4), 9.1, 9.2 R3, 6/2): the Preferences rows of the evdev nodes; the stored
    /// id reads back; an unplugged same-model device without a serial number is offered.
    #[test]
    fn mg7_pointer_rows_list_access_switch_and_the_r3_offer() {
        use cfa4_surface::pointer_scan::{PointerNode, device_key};
        let port_key = device_key(3, 0x046d, 0xc077, "Logitech USB Optical Mouse", "usb-0000:00:14.0-3/input0", "");
        let node = |key: DeviceKey, kind: PointerKind| PointerNode {
            device: DeviceId::evdev(&key),
            key,
            node: std::path::PathBuf::from("/dev/input/event7"),
            event: "event7".into(),
            kind,
            mouse_candidate: true,
            buttons: vec![0x110, 0x111, 0x112, 0x113],
            duplicate: false,
            name: "Logitech USB Optical Mouse".into(),
            phys: "usb-0000:00:14.0-3/input0".into(),
            uniq: String::new(),
            version: 0x111,
        };
        let new = node(port_key.clone(), PointerKind::Mouse);
        let old_key = device_key(3, 0x046d, 0xc077, "Logitech USB Optical Mouse", "usb-0000:00:14.0-1/input0", "");
        let old_id = DeviceId::evdev(&old_key).0;
        assert_eq!(saved_key(&old_id), Some(old_key.clone()), "the id reads back: {old_id}");
        assert_eq!(saved_key(&format!("{old_id}#2")), Some(old_key));
        assert_eq!(saved_key("evdev:zz:1:2:s:a:i0:mouse"), None);
        assert_eq!(saved_key("midi:a:b"), None);
        let kb = node(device_key(3, 0x1532, 0x008f, "Razer Naga Pro Keyboard", "usb-0000:00:14.0-4/input2", "SN1"), PointerKind::KeyboardInterface);
        let found = PointerScan { nodes: vec![new.clone(), kb.clone()], ..PointerScan::default() };
        let mut errors = HashMap::new();
        errors.insert(kb.device.0.clone(), AccessState::NoPermission);
        let known = vec![(old_id.clone(), true, false), (kb.device.0.clone(), true, true)];
        let rows = pointer_rows(&found, AccessState::Ok, &errors, &known);
        assert_eq!(rows[0]["device"], new.device.0);
        assert_eq!(rows[0]["kind"], "mouse");
        assert_eq!(rows[0]["enabled"], false);
        assert_eq!(rows[0]["access"], "ok");
        assert_eq!(rows[0]["buttons"], 4);
        assert_eq!(rows[0]["offer"], old_id, "R3: the same model, unplugged, in another port");
        assert_eq!(rows[1]["kind"], "keyboardInterface");
        assert_eq!(rows[1]["vendor"], "1532");
        assert_eq!(rows[1]["product"], "008f");
        assert_eq!(rows[1]["access"], "noPermission");
        assert_eq!(rows[1]["enabled"], true);
        assert_eq!(rows[1]["offer"], Value::Null, "a serial number never gets an offer");
        let flat = pointer_rows(&found, AccessState::FlatpakNoInput, &HashMap::new(), &[]);
        assert_eq!(flat[0]["access"], "flatpakNoInput");
        let plugged = vec![(old_id, true, true)];
        assert_eq!(pointer_rows(&found, AccessState::Ok, &errors, &plugged)[0]["offer"], Value::Null, "the old one is plugged in");
    }
}
