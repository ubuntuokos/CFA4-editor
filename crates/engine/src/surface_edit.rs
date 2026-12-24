//! Profile editing for control surfaces (CFA4-CONTROL-SURFACE-001 F2-A, ADR 0012).
//!
//! Two things live here, neither with any I/O of its own beyond plain files:
//!
//! - the **library** of named user profiles, one file per profile under
//!   `Control Surfaces/profiles/` ([`save`], [`delete`], [`list`], [`export`], [`import`]). A file is
//!   written with `cfa4_format::atomic_write`; a profile from a newer CFA4 is read-only and never
//!   overwritten; an import is checked with the same schema check the active profile goes through,
//!   and an id that already exists gets a numbered name instead of replacing the old one;
//! - the **editor** ([`Editor`]): a session per device (`begin` … `end` or `cancelEditing`), an undo
//!   and redo stack of binding lists that is separate from the project's undo (the pattern of
//!   `shortcuts.rs`), and the bank number of each device.
//!
//! A built-in profile is never edited: the first change is a copy (`basedOn` keeps the origin).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::control_surfaces::{Binding, DeviceSetting};
use crate::surface_profile::{ProfileFault, document, validate};

/// Largest profile file read for an import.
const MAX_FILE: u64 = 1 << 20;
/// Most profiles in the library, and most undo steps kept per device.
pub const MAX_PROFILES: usize = 256;
pub const MAX_UNDO: usize = 100;
/// Most banks a profile can name.
pub const MAX_BANKS: usize = 64;

/// What went wrong; `code` is the protocol error code (protocol contract §2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    InvalidParams(String),
    NotFound(String),
    Invalid(String),
    Readonly(String),
    Io(String),
    NotEditing,
}

impl Fault {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidParams(_) => "invalid_params",
            Self::NotFound(_) => "profile_not_found",
            Self::Invalid(_) => "profile_invalid",
            Self::Readonly(_) => "profile_readonly",
            Self::Io(_) => "internal",
            Self::NotEditing => "not_editing",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::InvalidParams(m) | Self::NotFound(m) | Self::Invalid(m) | Self::Readonly(m) | Self::Io(m) => format!("{}: {m}", self.code()),
            Self::NotEditing => "not_editing: no editing session for this device".into(),
        }
    }
}

type Res<T> = Result<T, Fault>;

fn fault(f: ProfileFault) -> Fault {
    match f {
        ProfileFault::Readonly(v) => Fault::Readonly(format!("version {v} is newer than this build")),
        ProfileFault::Invalid(m) => Fault::Invalid(m),
    }
}

/// A profile name: 1–64 letters, digits, space, `-`, `_` or `.`, not starting with a dot or space.
pub fn name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else { return false };
    name.len() <= 64 && first.is_ascii_alphanumeric() && chars.all(|c| c.is_ascii_alphanumeric() || " -_.".contains(c)) && !name.ends_with(' ')
}

fn library(dir: &Path) -> PathBuf {
    dir.join("profiles")
}

fn file_of(dir: &Path, name: &str) -> PathBuf {
    library(dir).join(format!("{}.json", name.replace(' ', "_")))
}

fn checked(name: &str) -> Res<()> {
    if name_ok(name) { Ok(()) } else { Err(Fault::InvalidParams("`name` is 1-64 letters, digits, space, - _ .".into())) }
}

/// The ids of the profiles in the library, sorted.
pub fn list(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(library(dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".json")?.replace('_', " ");
            name_ok(&stem).then_some(stem)
        })
        .collect();
    out.sort();
    out.truncate(MAX_PROFILES);
    out
}

fn read_checked(path: &Path) -> Res<Value> {
    let meta = fs::metadata(path).map_err(|e| Fault::NotFound(format!("{}: {e}", path.display())))?;
    if meta.len() > MAX_FILE {
        return Err(Fault::Invalid("the file is larger than 1 MiB".into()));
    }
    let bytes = fs::read(path).map_err(|e| Fault::Io(format!("{}: {e}", path.display())))?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|e| Fault::Invalid(e.to_string()))?;
    validate(&value).map_err(fault)?;
    Ok(value)
}

fn write(path: &Path, doc: &Value) -> Res<()> {
    let body = serde_json::to_vec_pretty(doc).map_err(|e| Fault::Io(e.to_string()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| Fault::Io(format!("{}: {e}", parent.display())))?;
    }
    cfa4_format::atomic_write(path, &body).map_err(|e| Fault::Io(format!("{}: {e}", path.display())))
}

fn named(mut doc: Value, name: &str) -> Value {
    let id: String = name.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' }).collect();
    if let Some(o) = doc.as_object_mut() {
        o.insert("name".into(), json!(name));
        o.insert("id".into(), json!(format!("u.{id}")));
    }
    doc
}

/// Saves `device`'s assignments as the library profile `name`. An existing profile of that name
/// is replaced, unless it comes from a newer CFA4 (read-only).
pub fn save(dir: &Path, device: &DeviceSetting, name: &str) -> Res<String> {
    checked(name)?;
    let path = file_of(dir, name);
    if path.exists() {
        read_checked(&path).map(|_| ())?; // a newer or damaged file is not overwritten
    } else if list(dir).len() >= MAX_PROFILES {
        return Err(Fault::InvalidParams(format!("the library holds {MAX_PROFILES} profiles already")));
    }
    let doc = named(document(device), name);
    validate(&doc).map_err(fault)?;
    write(&path, &doc)?;
    Ok(name.to_string())
}

/// Removes a library profile. `false` when there was none.
pub fn delete(dir: &Path, name: &str) -> Res<bool> {
    checked(name)?;
    match fs::remove_file(file_of(dir, name)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Fault::Io(e.to_string())),
    }
}

/// The library profile `name`, as the document in its file.
pub fn read(dir: &Path, name: &str) -> Res<Value> {
    checked(name)?;
    read_checked(&file_of(dir, name))
}

/// Copies a library profile to `path`.
pub fn export(dir: &Path, name: &str, path: &Path) -> Res<()> {
    let doc = read(dir, name)?;
    write(path, &doc)
}

/// Reads the profile file `path` into the library as `name` (default: the file's own name). A name
/// that is taken becomes `name 2`, `name 3`…; the profile already there is not touched.
pub fn import(dir: &Path, path: &Path, name: Option<&str>) -> Res<String> {
    let doc = read_checked(path)?;
    let wanted = match name {
        Some(n) => n.to_string(),
        None => doc.get("name").and_then(Value::as_str).unwrap_or("Imported").to_string(),
    };
    let base: String = wanted.chars().map(|c| if c.is_ascii_alphanumeric() || " -_.".contains(c) { c } else { ' ' }).collect();
    let base = base.trim().trim_start_matches(['.', ' ']).chars().take(56).collect::<String>();
    let base = base.trim_end().to_string();
    checked(&base)?;
    if list(dir).len() >= MAX_PROFILES {
        return Err(Fault::InvalidParams(format!("the library holds {MAX_PROFILES} profiles already")));
    }
    let mut chosen = base.clone();
    let mut n = 2;
    while file_of(dir, &chosen).exists() {
        chosen = format!("{base} {n}");
        n += 1;
        if n > 1000 {
            return Err(Fault::InvalidParams("no free name".into()));
        }
    }
    write(&file_of(dir, &chosen), &named(doc, &chosen))?;
    Ok(chosen)
}

/// The number of banks a profile document names (1 when it names none).
pub fn banks_of(doc: &Value) -> usize {
    doc.get("banks").and_then(Value::as_u64).map_or(1, |n| usize::try_from(n).unwrap_or(1).clamp(1, MAX_BANKS))
}

/// Editing sessions, undo stacks and banks of the devices.
#[derive(Debug, Default)]
pub struct Editor {
    open: HashMap<String, Vec<Binding>>,
    undo: HashMap<String, Vec<Vec<Binding>>>,
    redo: HashMap<String, Vec<Vec<Binding>>>,
    bank: HashMap<String, usize>,
}

impl Editor {
    /// Starts a session: remembers the assignments as they are now. A second `begin` keeps the
    /// first starting point.
    pub fn begin(&mut self, device: &str, current: &[Binding]) {
        self.open.entry(device.to_string()).or_insert_with(|| current.to_vec());
    }

    pub fn editing(&self, device: &str) -> bool {
        self.open.contains_key(device)
    }

    /// Ends the session, keeping the changes. When something changed, the starting point becomes one
    /// undo step and the redo steps are gone. `true` when a step was recorded.
    pub fn end(&mut self, device: &str, current: &[Binding]) -> Res<bool> {
        let before = self.open.remove(device).ok_or(Fault::NotEditing)?;
        if before == current {
            return Ok(false);
        }
        let stack = self.undo.entry(device.to_string()).or_default();
        stack.push(before);
        if stack.len() > MAX_UNDO {
            stack.remove(0);
        }
        self.redo.remove(device);
        Ok(true)
    }

    /// Ends the session, dropping the changes: the assignments to put back.
    pub fn cancel(&mut self, device: &str) -> Res<Vec<Binding>> {
        self.open.remove(device).ok_or(Fault::NotEditing)
    }

    /// One step back: the assignments to put back, `None` when there is nothing to undo.
    pub fn undo(&mut self, device: &str, current: &[Binding]) -> Option<Vec<Binding>> {
        let previous = self.undo.get_mut(device)?.pop()?;
        self.redo.entry(device.to_string()).or_default().push(current.to_vec());
        Some(previous)
    }

    /// One step forward again.
    pub fn redo(&mut self, device: &str, current: &[Binding]) -> Option<Vec<Binding>> {
        let next = self.redo.get_mut(device)?.pop()?;
        self.undo.entry(device.to_string()).or_default().push(current.to_vec());
        Some(next)
    }

    pub fn can_undo(&self, device: &str) -> bool {
        self.undo.get(device).is_some_and(|s| !s.is_empty())
    }

    pub fn can_redo(&self, device: &str) -> bool {
        self.redo.get(device).is_some_and(|s| !s.is_empty())
    }

    /// The current bank of a device.
    pub fn bank(&self, device: &str) -> usize {
        self.bank.get(device).copied().unwrap_or(0)
    }

    /// Sets the bank (`bank`) or moves it (`step`), staying inside `0..banks`. Returns the new bank.
    pub fn set_bank(&mut self, device: &str, banks: usize, to: Result<usize, i64>) -> usize {
        let banks = banks.max(1);
        let now = self.bank(device);
        let next = match to {
            Ok(b) => b.min(banks - 1),
            Err(step) => {
                let moved = i64::try_from(now).unwrap_or(0).saturating_add(step);
                usize::try_from(moved.max(0)).unwrap_or(0).min(banks - 1)
            }
        };
        self.bank.insert(device.to_string(), next);
        next
    }
}

// ----- commands (`surface.saveProfile` … `surface.bank`) -----

use crate::{EngineError, Session};

type EResult<T> = crate::Result<T>;

fn err(f: Fault) -> EngineError {
    EngineError::Other(f.message())
}

fn text<'a>(p: &'a Value, key: &str) -> EResult<&'a str> {
    p.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or_else(|| err(Fault::InvalidParams(format!("`{key}` is required"))))
}

fn data_dir(s: &Session) -> EResult<PathBuf> {
    let data = s.prefs_path.as_ref().and_then(|p| p.parent()).ok_or_else(|| err(Fault::Io("no data directory (preferences are not persisted)".into())))?;
    Ok(crate::surface_profile::dir_for(data))
}

fn device_of(s: &Session, id: &str) -> DeviceSetting {
    s.prefs.control_surfaces.device(id)
}

fn put_back(s: &mut Session, device: &str, bindings: Vec<Binding>) {
    match s.prefs.control_surfaces.devices.iter_mut().find(|d| d.device == device) {
        Some(d) => d.bindings = bindings,
        None => s.prefs.control_surfaces.devices.push(DeviceSetting { device: device.into(), bindings, ..Default::default() }),
    }
    s.prefs.control_surfaces.clamp();
    if let Ok(dir) = data_dir(s) {
        let _ = crate::surface_profile::save_all(&s.prefs.control_surfaces, &dir);
    }
}

fn editor<T>(f: impl FnOnce(&mut Editor) -> T) -> T {
    crate::surface_runtime::with(|rt| f(rt.editor()))
}

pub fn cmd_save(s: &mut Session, p: &Value) -> EResult<Value> {
    let (device, name) = (text(p, "device")?, text(p, "name")?);
    let saved = save(&data_dir(s)?, &device_of(s, device), name).map_err(err)?;
    Ok(json!({"name": saved}))
}

pub fn cmd_delete(s: &mut Session, p: &Value) -> EResult<Value> {
    Ok(json!({"deleted": delete(&data_dir(s)?, text(p, "name")?).map_err(err)?}))
}

pub fn cmd_export(s: &mut Session, p: &Value) -> EResult<Value> {
    let path = text(p, "path")?;
    export(&data_dir(s)?, text(p, "name")?, Path::new(path)).map_err(err)?;
    Ok(json!({"path": path}))
}

pub fn cmd_import(s: &mut Session, p: &Value) -> EResult<Value> {
    let name = p.get("name").and_then(Value::as_str);
    Ok(json!({"name": import(&data_dir(s)?, Path::new(text(p, "path")?), name).map_err(err)?}))
}

pub fn cmd_begin(s: &mut Session, p: &Value) -> EResult<Value> {
    let device = text(p, "device")?;
    let current = device_of(s, device).bindings;
    editor(|e| e.begin(device, &current));
    Ok(json!({"editing": true}))
}

pub fn cmd_end(s: &mut Session, p: &Value) -> EResult<Value> {
    let device = text(p, "device")?;
    let current = device_of(s, device).bindings;
    let recorded = editor(|e| e.end(device, &current)).map_err(err)?;
    Ok(json!({"editing": false, "changed": recorded, "canUndo": editor(|e| e.can_undo(device)), "canRedo": editor(|e| e.can_redo(device))}))
}

pub fn cmd_cancel(s: &mut Session, p: &Value) -> EResult<Value> {
    let device = text(p, "device")?;
    let before = editor(|e| e.cancel(device)).map_err(err)?;
    put_back(s, device, before);
    Ok(json!({"editing": false}))
}

fn step(s: &mut Session, p: &Value, undo: bool) -> EResult<Value> {
    let device = text(p, "device")?;
    let current = device_of(s, device).bindings;
    let to = editor(|e| if undo { e.undo(device, &current) } else { e.redo(device, &current) });
    let moved = to.is_some();
    if let Some(bindings) = to {
        put_back(s, device, bindings);
    }
    let n = device_of(s, device).bindings.len();
    Ok(json!({"changed": moved, "bindings": n, "canUndo": editor(|e| e.can_undo(device)), "canRedo": editor(|e| e.can_redo(device))}))
}

pub fn cmd_undo(s: &mut Session, p: &Value) -> EResult<Value> {
    step(s, p, true)
}

pub fn cmd_redo(s: &mut Session, p: &Value) -> EResult<Value> {
    step(s, p, false)
}

pub fn cmd_bank(s: &mut Session, p: &Value) -> EResult<Value> {
    let device = text(p, "device")?;
    let banks = data_dir(s)
        .ok()
        .and_then(|dir| fs::read(crate::surface_profile::active_path(&dir, device)).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map_or(1, |doc| banks_of(&doc));
    let to = match (p.get("bank").and_then(Value::as_u64), p.get("step").and_then(Value::as_i64)) {
        (Some(b), None) => Ok(usize::try_from(b).unwrap_or(usize::MAX)),
        (None, Some(n)) => Err(n),
        _ => return Err(err(Fault::InvalidParams("give either `bank` or `step`".into()))),
    };
    let bank = editor(|e| e.set_bank(device, banks, to));
    Ok(json!({"bank": bank, "banks": banks}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_surface_model::{ControlId, MidiKind};

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-surface-edit-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn b(n: u16, command: &str) -> Binding {
        Binding { control: ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: n }, command: command.into(), params: Value::Null, context: String::new() }
    }

    fn dev(bindings: Vec<Binding>) -> DeviceSetting {
        DeviceSetting { device: "midi:k:p".into(), bindings, ..Default::default() }
    }

    #[test]
    fn save_list_export_import_and_delete_round_trip() {
        let dir = tmp("lib");
        let d = dev(vec![b(1, "playback.toggle"), b(2, "playback.stop")]);
        assert_eq!(save(&dir, &d, "My Mix").unwrap(), "My Mix");
        assert_eq!(list(&dir), ["My Mix"]);
        let out = dir.join("export").join("mymix.json");
        export(&dir, "My Mix", &out).unwrap();
        // the same id again: a numbered name, the first one untouched
        let first = fs::read(file_of(&dir, "My Mix")).unwrap();
        assert_eq!(import(&dir, &out, Some("My Mix")).unwrap(), "My Mix 2");
        assert_eq!(import(&dir, &out, Some("My Mix")).unwrap(), "My Mix 3");
        assert_eq!(fs::read(file_of(&dir, "My Mix")).unwrap(), first);
        assert_eq!(list(&dir), ["My Mix", "My Mix 2", "My Mix 3"]);
        // what comes back has the same assignments
        let doc = read(&dir, "My Mix 2").unwrap();
        assert_eq!(doc["controls"].as_array().map(Vec::len), Some(2));
        assert!(delete(&dir, "My Mix 2").unwrap());
        assert!(!delete(&dir, "My Mix 2").unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_names_and_bad_files_are_refused_without_a_panic() {
        let dir = tmp("bad");
        let d = dev(vec![b(1, "playback.toggle")]);
        for name in ["", ".hidden", "a/b", "../x", " lead", "trail ", &"x".repeat(65)] {
            assert_eq!(save(&dir, &d, name).unwrap_err().code(), "invalid_params", "{name:?}");
        }
        fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.json");
        fs::write(&junk, b"{not json").unwrap();
        assert_eq!(import(&dir, &junk, None).unwrap_err().code(), "profile_invalid");
        fs::write(&junk, br#"{"format":"cfa4-surface-profile","version":99}"#).unwrap();
        assert_eq!(import(&dir, &junk, None).unwrap_err().code(), "profile_readonly");
        assert_eq!(import(&dir, &dir.join("missing.json"), None).unwrap_err().code(), "profile_not_found");
        assert_eq!(read(&dir, "Nothing").unwrap_err().code(), "profile_not_found");
        // a newer file in the library is not overwritten by a save
        fs::create_dir_all(library(&dir)).unwrap();
        fs::write(file_of(&dir, "Future"), br#"{"format":"cfa4-surface-profile","version":99}"#).unwrap();
        assert_eq!(save(&dir, &d, "Future").unwrap_err().code(), "profile_readonly");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_and_redo_walk_a_series_of_edits() {
        let mut e = Editor::default();
        let v0 = vec![b(1, "playback.toggle")];
        let v1 = vec![b(1, "playback.stop")];
        let v2 = vec![b(1, "playback.loop")];
        e.begin("d", &v0);
        assert!(e.editing("d"));
        assert!(e.end("d", &v1).unwrap());
        e.begin("d", &v1);
        assert!(e.end("d", &v2).unwrap());
        assert_eq!(e.undo("d", &v2), Some(v1.clone()));
        assert_eq!(e.undo("d", &v1), Some(v0.clone()));
        assert_eq!(e.undo("d", &v0), None);
        assert_eq!(e.redo("d", &v0), Some(v1.clone()));
        assert_eq!(e.redo("d", &v1), Some(v2.clone()));
        assert_eq!(e.redo("d", &v2), None);
        // a new edit after an undo ends the redo line
        assert_eq!(e.undo("d", &v2), Some(v1.clone()));
        e.begin("d", &v1);
        assert!(e.end("d", &v0).unwrap());
        assert!(!e.can_redo("d"));
    }

    #[test]
    fn sessions_cancel_and_do_not_leak_between_devices() {
        let mut e = Editor::default();
        let v0 = vec![b(1, "playback.toggle")];
        assert_eq!(e.end("d", &v0), Err(Fault::NotEditing));
        assert_eq!(e.cancel("d"), Err(Fault::NotEditing));
        e.begin("d", &v0);
        e.begin("d", &[b(9, "playback.loop")]); // the second begin keeps the first starting point
        assert_eq!(e.cancel("d").unwrap(), v0);
        assert!(!e.editing("d"));
        e.begin("d", &v0);
        assert!(!e.end("d", &v0).unwrap(), "nothing changed, no undo step");
        assert!(!e.can_undo("d") && !e.can_undo("other"));
        // the undo stack is bounded
        for i in 0..(MAX_UNDO as u16 + 20) {
            e.begin("d", &[b(i, "playback.stop")]);
            e.end("d", &[b(i + 1000, "playback.stop")]).unwrap();
        }
        let mut n = 0;
        while e.undo("d", &[]).is_some() {
            n += 1;
        }
        assert_eq!(n, MAX_UNDO);
    }

    #[test]
    fn banks_stay_inside_the_profile() {
        let mut e = Editor::default();
        assert_eq!(e.bank("d"), 0);
        assert_eq!(e.set_bank("d", 4, Ok(2)), 2);
        assert_eq!(e.set_bank("d", 4, Err(5)), 3);
        assert_eq!(e.set_bank("d", 4, Err(-9)), 0);
        assert_eq!(e.set_bank("d", 1, Ok(7)), 0);
        assert_eq!(banks_of(&json!({})), 1);
        assert_eq!(banks_of(&json!({"banks": 4})), 4);
        assert_eq!(banks_of(&json!({"banks": 100000})), MAX_BANKS);
        assert_eq!(banks_of(&json!({"banks": 0})), 1);
    }
}
