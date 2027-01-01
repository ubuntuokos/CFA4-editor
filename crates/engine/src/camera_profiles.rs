//! Writing camera controls and camera profiles (CFA4-PRO-CAMERA-SYSTEM-001 P2).
//!
//! Every write is checked against the camera's own control list first and read back after; a
//! value the camera cannot take is reported, never replaced by another one. Profiles live in one
//! JSON file ([`crate::Session::camera_profiles_path`]).

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::camera_hw::{CameraHost, device, host};
use crate::commands::{CommandSpec, always, bad};
use crate::{Result, Session};

/// Most profiles in the file.
const MAX_PROFILES: usize = 100;
/// Largest profile file read.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 100;
const FILE_VERSION: u32 = 1;

/// A control as [`CameraHost::controls`] lists it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Control {
    id: u32,
    name: String,
    kind: String,
    min: i64,
    max: i64,
    step: u64,
    default: i64,
    disabled: bool,
    grabbed: bool,
    read_only: bool,
    inactive: bool,
    write_only: bool,
    volatile: bool,
    value: Option<Value>,
    menu: Vec<MenuItem>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct MenuItem {
    index: i64,
}

/// A camera as [`CameraHost::list`] lists it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Camera {
    id: String,
    usb: Option<Usb>,
    info: Option<Info>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Usb {
    vendor_id: String,
    product_id: String,
    serial: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Info {
    driver: String,
    card: String,
}

/// Which camera a profile was made on.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileDevice {
    pub id: String,
    pub vendor_id: String,
    pub product_id: String,
    pub serial: String,
    pub driver: String,
    pub card: String,
}

impl ProfileDevice {
    fn of(c: &Camera) -> Self {
        let usb = c.usb.clone().unwrap_or_default();
        let info = c.info.clone().unwrap_or_default();
        Self { id: c.id.clone(), vendor_id: usb.vendor_id, product_id: usb.product_id, serial: usb.serial, driver: info.driver, card: info.card }
    }

    fn same_model(&self, other: &Self) -> bool {
        if self.vendor_id.is_empty() {
            other.vendor_id.is_empty() && self.card == other.card && self.driver == other.driver
        } else {
            self.vendor_id == other.vendor_id && self.product_id == other.product_id
        }
    }

    /// This very camera: its serial number, or without one its port (the id).
    fn same_camera(&self, other: &Self) -> bool {
        self.same_model(other) && if self.serial.is_empty() { self.id == other.id } else { self.serial == other.serial }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileValue {
    pub id: u32,
    pub name: String,
    pub kind: String,
    pub value: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub name: String,
    pub device: ProfileDevice,
    pub controls: Vec<ProfileValue>,
    /// The wanted capture mode, kept for the program that opens the stream.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<Value>,
    pub restore_on_reconnect: bool,
    pub created: i64,
    pub modified: i64,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    profiles: Vec<Profile>,
}

/// The profiles of the file; none when there is no file yet. A damaged file is an error, so it
/// is never overwritten.
fn load(path: &Path) -> std::result::Result<Vec<Profile>, String> {
    let damaged = |why: String| format!("the camera profile file {} cannot be read: {why}", path.display());
    let size = match std::fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(damaged(e.to_string())),
    };
    if size > MAX_FILE_BYTES {
        return Err(damaged("it is too large".into()));
    }
    let data = std::fs::read(path).map_err(|e| damaged(e.to_string()))?;
    let file: File = serde_json::from_slice(&data).map_err(|e| damaged(e.to_string()))?;
    if file.version != FILE_VERSION {
        return Err(damaged(format!("unknown version {}", file.version)));
    }
    Ok(file.profiles)
}

fn store(path: &Path, profiles: Vec<Profile>) -> std::result::Result<(), String> {
    let data = serde_json::to_vec_pretty(&File { version: FILE_VERSION, profiles }).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    cfa4_format::atomic::atomic_write(path, &data).map_err(|e| format!("the camera profiles were not saved: {e}"))
}

fn cameras(h: &dyn CameraHost) -> std::result::Result<Vec<Camera>, String> {
    serde_json::from_value(h.list()?).map_err(|e| format!("the camera list cannot be read: {e}"))
}

fn controls(h: &dyn CameraHost, device: &str) -> std::result::Result<Vec<Control>, String> {
    serde_json::from_value(h.controls(device)?).map_err(|e| format!("the control list cannot be read: {e}"))
}

/// Why a value was not written.
#[derive(Debug, PartialEq, Eq)]
struct Refusal {
    status: &'static str,
    message: String,
}

fn refuse(status: &'static str, message: impl Into<String>) -> Refusal {
    Refusal { status, message: message.into() }
}

/// `value` in the form the host writes, or why this control cannot take it.
fn check(c: &Control, value: &Value) -> std::result::Result<Value, Refusal> {
    let unavailable =
        [(c.disabled, "disabled"), (c.read_only, "read-only"), (c.grabbed, "locked while the camera is in use"), (c.inactive, "set automatically")];
    if let Some((_, why)) = unavailable.iter().find(|(is, _)| *is) {
        return Err(refuse("unavailable", format!("the control is {why}")));
    }
    let out_of_range = || refuse("outOfRange", format!("{value} is not a value this control takes"));
    // the step is measured from the minimum, in i128 so that no driver range overflows
    let stepped = |n: i64| n >= c.min && n <= c.max && (i128::from(n) - i128::from(c.min)) % i128::from(c.step.max(1)) == 0;
    let number = value.as_i64().or_else(|| value.as_bool().map(i64::from));
    match c.kind.as_str() {
        "integer" | "integer64" => number.filter(|n| stepped(*n)).map(|n| json!(n)).ok_or_else(out_of_range),
        "boolean" => number.filter(|n| (0..=1).contains(n)).map(|n| json!(n)).ok_or_else(out_of_range),
        "menu" | "integerMenu" => number.filter(|n| c.menu.iter().any(|m| m.index == *n)).map(|n| json!(n)).ok_or_else(out_of_range),
        "bitmask" => number.filter(|n| *n >= 0 && n & !c.max == 0).map(|n| json!(n)).ok_or_else(out_of_range),
        "string" => {
            let s = value.as_str().filter(|s| !s.contains('\0')).ok_or_else(out_of_range)?;
            let length = i64::try_from(s.len()).map_err(|_| out_of_range())?;
            if stepped(length) { Ok(json!(s)) } else { Err(out_of_range()) }
        }
        "button" => Ok(json!(0)),
        _ => Err(refuse("unsupported", "this type of control cannot be written")),
    }
}

/// Check, write and read back one control.
fn write(h: &dyn CameraHost, device: &str, c: &Control, value: &Value) -> std::result::Result<Option<Value>, Refusal> {
    let value = check(c, value)?;
    h.set(device, c.id, &value).map_err(|e| refuse("failed", e))?;
    if c.kind == "button" || c.write_only || c.volatile {
        return Ok(None);
    }
    let now = controls(h, device).map_err(|e| refuse("failed", e))?.into_iter().find(|n| n.id == c.id).and_then(|n| n.value);
    match now {
        Some(now) if now == value => Ok(Some(now)),
        Some(now) => Err(refuse("failed", format!("the camera kept {now} instead of {value}"))),
        None => Err(refuse("failed", "the value could not be read back")),
    }
}

fn result(c_id: u32, name: &str, outcome: std::result::Result<Option<Value>, Refusal>) -> Value {
    match outcome {
        Ok(value) => json!({ "id": c_id, "name": name, "status": "applied", "value": value }),
        Err(r) => json!({ "id": c_id, "name": name, "status": r.status, "message": r.message }),
    }
}

fn complete(results: &[Value]) -> bool {
    results.iter().all(|r| r["status"] == "applied")
}

/// The control `p.control` names, by number or by name.
fn pick<'a>(cmd: &str, list: &'a [Control], p: &Value) -> Result<&'a Control> {
    let found = match p.get("control") {
        Some(Value::String(name)) => list.iter().find(|c| c.name.eq_ignore_ascii_case(name)),
        Some(v) => v.as_u64().and_then(|id| list.iter().find(|c| u64::from(c.id) == id)),
        None => None,
    };
    found.ok_or_else(|| bad(cmd, "`control` must be a control id or name (see devices.camera.controls)"))
}

/// The value a control surface means: `position` (0..=1 of the control's range, or of its menu)
/// or `delta` (a signed part of the range from where the control is now, at least one step).
fn surface_value(c: &Control, position: Option<f64>, delta: Option<f64>) -> std::result::Result<Value, Refusal> {
    let unsupported = || refuse("unsupported", "a fader or knob cannot move this type of control");
    let now = c.value.as_ref().and_then(|v| v.as_i64().or_else(|| v.as_bool().map(i64::from))).unwrap_or(c.default);
    match c.kind.as_str() {
        "integer" | "integer64" => {
            let step = i128::from(c.step.max(1));
            let steps = (i128::from(c.max) - i128::from(c.min)).max(0) / step;
            // f64 only places the control within its steps; the value itself is computed exactly
            let steps_of = |part: f64| (part * steps as f64).round() as i128;
            let at = match (position, delta) {
                (Some(p), _) => steps_of(p.clamp(0.0, 1.0)),
                (None, Some(d)) if d != 0.0 => {
                    let moved = steps_of(d.clamp(-1.0, 1.0));
                    let least = if d > 0.0 { 1 } else { -1 };
                    (i128::from(now) - i128::from(c.min)) / step + if moved == 0 { least } else { moved }
                }
                _ => return Err(unsupported()),
            };
            let value = i128::from(c.min) + at.clamp(0, steps) * step;
            Ok(json!(i64::try_from(value).map_err(|_| unsupported())?))
        }
        "boolean" => Ok(json!(i64::from(position.map_or_else(|| delta.is_some_and(|d| d > 0.0), |p| p >= 0.5)))),
        "menu" | "integerMenu" => {
            let last = c.menu.len().checked_sub(1).ok_or_else(unsupported)?;
            let here = c.menu.iter().position(|m| m.index == now).unwrap_or(0);
            let at = match (position, delta) {
                (Some(p), _) => (p.clamp(0.0, 1.0) * last as f64).round() as usize,
                (None, Some(d)) if d > 0.0 => here.saturating_add(1),
                (None, Some(d)) if d < 0.0 => here.saturating_sub(1),
                _ => here,
            };
            c.menu.get(at.min(last)).map(|m| json!(m.index)).ok_or_else(unsupported)
        }
        _ => Err(unsupported()),
    }
}

fn control_set(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.control.set";
    let (position, delta) = (p.get("position").and_then(Value::as_f64), p.get("delta").and_then(Value::as_f64));
    let relative = position.is_some() || delta.is_some();
    let h = host(s, CMD)?;
    // a control surface may leave the camera out: the first one that has the control
    let (id, list) = if relative && p.get("device").is_none_or(Value::is_null) {
        cameras(h)
            .map_err(|e| bad(CMD, e))?
            .into_iter()
            .find_map(|camera| controls(h, &camera.id).ok().filter(|list| pick(CMD, list, p).is_ok()).map(|list| (camera.id, list)))
            .ok_or_else(|| bad(CMD, "no connected camera has this control"))?
    } else {
        let id = device(CMD, p)?;
        (id.to_string(), controls(h, id).map_err(|e| bad(CMD, e))?)
    };
    let c = pick(CMD, &list, p)?;
    let named = |r: Refusal| bad(CMD, format!("{}: {}", c.name, r.message));
    let value = if relative { surface_value(c, position, delta).map_err(named)? } else { p.get("value").cloned().unwrap_or(Value::Null) };
    let now = write(h, &id, c, &value).map_err(named)?;
    Ok(json!({ "device": id, "control": c.id, "name": c.name, "value": now }))
}

/// The automatic switches (flags and menus) come first, so that the values they unlock can be
/// written; a value that is already there is not written again.
fn apply_values(h: &dyn CameraHost, device: &str, wanted: &[ProfileValue]) -> std::result::Result<Vec<Value>, String> {
    let is_switch = |v: &&ProfileValue| matches!(v.kind.as_str(), "boolean" | "menu");
    let (switches, rest): (Vec<_>, Vec<_>) = wanted.iter().partition(is_switch);
    let mut results = Vec::new();
    for group in [switches, rest] {
        // read again for the second group: the switches change which controls are active
        let list = controls(h, device)?;
        for v in group {
            let outcome = match list.iter().find(|c| c.id == v.id && c.kind == v.kind) {
                None => Err(refuse("unsupported", "the camera has no such control")),
                Some(c) if c.value.as_ref() == Some(&v.value) => Ok(c.value.clone()),
                Some(c) => write(h, device, c, &v.value),
            };
            results.push(result(v.id, &v.name, outcome));
        }
    }
    Ok(results)
}

fn control_reset(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.control.reset";
    let id = device(CMD, p)?;
    let h = host(s, CMD)?;
    let list = controls(h, id).map_err(|e| bad(CMD, e))?;
    let one = if p.get("control").is_some_and(|c| !c.is_null()) { Some(pick(CMD, &list, p)?) } else { None };
    let defaults: Vec<ProfileValue> = list
        .iter()
        .filter(|c| one.map_or(!c.disabled && !c.read_only, |o| o.id == c.id))
        .filter(|c| matches!(c.kind.as_str(), "integer" | "integer64" | "boolean" | "menu" | "integerMenu" | "bitmask"))
        .map(|c| ProfileValue { id: c.id, name: c.name.clone(), kind: c.kind.clone(), value: json!(c.default) })
        .collect();
    let results = apply_values(h, id, &defaults).map_err(|e| bad(CMD, e))?;
    Ok(json!({ "device": id, "complete": complete(&results), "results": results }))
}

fn path<'a>(s: &'a Session, cmd: &str) -> Result<&'a Path> {
    s.camera_profiles_path.as_deref().ok_or_else(|| bad(cmd, "camera profiles are not available in this program"))
}

fn name_of<'a>(cmd: &str, p: &'a Value) -> Result<&'a str> {
    p.get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty() && n.chars().count() <= MAX_NAME_CHARS)
        .ok_or_else(|| bad(cmd, format!("`name` must be 1 to {MAX_NAME_CHARS} characters")))
}

fn position(cmd: &str, profiles: &[Profile], name: &str) -> Result<usize> {
    profiles.iter().position(|p| p.name == name).ok_or_else(|| bad(cmd, format!("there is no camera profile `{name}`")))
}

fn profile_list(s: &mut Session, _: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.profile.list";
    let profiles = load(path(s, CMD)?).map_err(|e| bad(CMD, e))?;
    Ok(json!({ "profiles": profiles }))
}

fn profile_save(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.profile.save";
    let (name, id) = (name_of(CMD, p)?, device(CMD, p)?);
    let file = path(s, CMD)?;
    let h = host(s, CMD)?;
    let camera = cameras(h).map_err(|e| bad(CMD, e))?.into_iter().find(|c| c.id == id).ok_or_else(|| bad(CMD, "no camera has this id"))?;
    // only what can be written back later
    let values = controls(h, id)
        .map_err(|e| bad(CMD, e))?
        .into_iter()
        .filter(|c| !(c.disabled || c.read_only || c.inactive || c.write_only || c.volatile || c.kind == "button"))
        .filter_map(|c| c.value.map(|value| ProfileValue { id: c.id, name: c.name, kind: c.kind, value }))
        .collect();
    let mut profiles = load(file).map_err(|e| bad(CMD, e))?;
    let now = crate::autosave::unix_now();
    let mode = p.get("mode").filter(|m| m.is_object()).cloned();
    let mut profile =
        Profile { name: name.into(), device: ProfileDevice::of(&camera), controls: values, mode, restore_on_reconnect: false, created: now, modified: now };
    let full = profiles.len() >= MAX_PROFILES;
    match profiles.iter_mut().find(|old| old.name == name) {
        Some(old) => {
            (profile.created, profile.restore_on_reconnect) = (old.created, old.restore_on_reconnect);
            *old = profile.clone();
        }
        None if full => return Err(bad(CMD, format!("there are already {MAX_PROFILES} camera profiles"))),
        None => profiles.push(profile.clone()),
    }
    store(file, profiles).map_err(|e| bad(CMD, e))?;
    Ok(json!({ "profile": profile }))
}

fn profile_set(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.profile.set";
    let name = name_of(CMD, p)?;
    let restore = p.get("restoreOnReconnect").and_then(Value::as_bool).ok_or_else(|| bad(CMD, "`restoreOnReconnect` must be true or false"))?;
    let file = path(s, CMD)?;
    let mut profiles = load(file).map_err(|e| bad(CMD, e))?;
    let at = position(CMD, &profiles, name)?;
    if let Some(profile) = profiles.get_mut(at) {
        profile.restore_on_reconnect = restore;
    }
    store(file, profiles).map_err(|e| bad(CMD, e))?;
    Ok(json!({ "name": name, "restoreOnReconnect": restore }))
}

fn profile_remove(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.profile.remove";
    let name = name_of(CMD, p)?;
    let file = path(s, CMD)?;
    let mut profiles = load(file).map_err(|e| bad(CMD, e))?;
    let at = position(CMD, &profiles, name)?;
    profiles.remove(at);
    store(file, profiles).map_err(|e| bad(CMD, e))?;
    Ok(json!({ "removed": name }))
}

/// The connected camera a profile belongs to.
fn target(profile: &ProfileDevice, connected: &[Camera]) -> std::result::Result<String, String> {
    let all: Vec<ProfileDevice> = connected.iter().map(ProfileDevice::of).collect();
    let mut found: Vec<&ProfileDevice> = all.iter().filter(|c| profile.same_camera(c)).collect();
    // several cameras can report one serial number: then the port decides
    if found.len() > 1 && found.iter().any(|c| c.id == profile.id) {
        found.retain(|c| c.id == profile.id);
    }
    // a camera without a serial number in another port
    if found.is_empty() && profile.serial.is_empty() {
        found = all.iter().filter(|c| profile.same_model(c)).collect();
    }
    match found.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => Err("the camera of this profile is not connected".into()),
        several => {
            Err(format!("several cameras fit this profile; name one in `device`: {}", several.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join(", ")))
        }
    }
}

fn apply(h: &dyn CameraHost, profile: &Profile, id: &str) -> std::result::Result<Value, String> {
    let results = apply_values(h, id, &profile.controls)?;
    Ok(json!({ "profile": profile.name, "device": id, "complete": complete(&results), "results": results }))
}

fn profile_apply(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.profile.apply";
    let name = name_of(CMD, p)?;
    let profiles = load(path(s, CMD)?).map_err(|e| bad(CMD, e))?;
    let at = position(CMD, &profiles, name)?;
    let profile = profiles.get(at).ok_or_else(|| bad(CMD, "there is no such camera profile"))?;
    let h = host(s, CMD)?;
    let connected = cameras(h).map_err(|e| bad(CMD, e))?;
    let id = if p.get("device").is_some_and(|d| !d.is_null()) {
        let id = device(CMD, p)?;
        let camera = connected.iter().find(|c| c.id == id).ok_or_else(|| bad(CMD, "no camera has this id"))?;
        if !profile.device.same_model(&ProfileDevice::of(camera)) {
            return Err(bad(CMD, format!("the profile was made on another camera model ({})", profile.device.card)));
        }
        id.to_string()
    } else {
        target(&profile.device, &connected).map_err(|e| bad(CMD, e))?
    };
    apply(h, profile, &id).map_err(|e| bad(CMD, e))
}

/// Applies the profiles marked for it to cameras that were not there at the last call.
fn profile_restore(s: &mut Session, _: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.profile.restore";
    let profiles = load(path(s, CMD)?).map_err(|e| bad(CMD, e))?;
    let h = host(s, CMD)?;
    let connected = cameras(h).map_err(|e| bad(CMD, e))?;
    let mut restored = Vec::new();
    let mut done = std::collections::BTreeSet::new();
    for profile in profiles.iter().filter(|p| p.restore_on_reconnect) {
        // a profile whose camera is absent or ambiguous waits; one profile per camera
        let Ok(id) = target(&profile.device, &connected) else { continue };
        if s.camera_seen.contains(&id) || !done.insert(id.clone()) {
            continue;
        }
        restored.push(apply(h, profile, &id).unwrap_or_else(|e| json!({ "profile": profile.name, "device": id, "complete": false, "message": e })));
    }
    s.camera_seen = connected.into_iter().map(|c| c.id).collect();
    Ok(json!({ "restored": restored }))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        c(
            "devices.camera.control.set",
            "Set Camera Control",
            r#"{"device":"<camera id>","control":"<id or name>","value":0; a control surface: "position" 0..1 or "delta"}"#,
            control_set,
            true,
        ),
        c("devices.camera.control.reset", "Reset Camera Controls", r#"{"device":"<camera id>","control":"<id or name; omit for all>"}"#, control_reset, true),
        c("devices.camera.profile.list", "List Camera Profiles", "{}", profile_list, false),
        c("devices.camera.profile.save", "Save Camera Profile", r#"{"name":"<name>","device":"<camera id>","mode":{}}"#, profile_save, true),
        c("devices.camera.profile.apply", "Apply Camera Profile", r#"{"name":"<name>","device":"<camera id; omit to find it>"}"#, profile_apply, true),
        c("devices.camera.profile.set", "Camera Profile Options", r#"{"name":"<name>","restoreOnReconnect":false}"#, profile_set, true),
        c("devices.camera.profile.remove", "Remove Camera Profile", r#"{"name":"<name>"}"#, profile_remove, true),
        c("devices.camera.profile.restore", "Restore Camera Profiles", "{}", profile_restore, true),
    ]
}

#[cfg(test)]
#[path = "camera_profiles_tests.rs"]
mod tests;
