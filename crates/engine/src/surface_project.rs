//! The project layer of control surface assignments (CFA4-CONTROL-SURFACE-001 F1b-D, plan D-6).
//!
//! Three layers decide what a control does: the built-in profile, the user's assignments and, while
//! a project is open, the project's own (`project > user > built-in`). The project layer overrides
//! **per control**: a project binding replaces the user's binding of the same control (and
//! context); every other user binding stays. When the project closes or another opens, the user's
//! assignments are all there is again, because [`apply`] returns a changed copy and never edits
//! the user's preferences.
//!
//! The project document is `{"devices": [{"device": "<id>", "bindings": [<Binding>…]}]}`. A damaged
//! document, device entry or binding is reported as a [`Warning`] and skipped: the user's layer
//! always stays usable.

use std::borrow::Cow;

use serde_json::Value;

use crate::control_surfaces::{Binding, ControlSurfacePrefs, DeviceSetting};

/// Most device entries and most bindings per device a project layer may carry.
pub const MAX_DEVICES: usize = 64;
pub const MAX_BINDINGS: usize = 1024;

/// Something wrong in the project layer; shown by `surface.audit`, never an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub device: String,
    pub problem: &'static str,
    pub detail: String,
}

/// The preferences with the project layer applied, and what was wrong with it.
#[derive(Clone, Debug)]
pub struct Layered {
    pub prefs: ControlSurfacePrefs,
    pub warnings: Vec<Warning>,
}

fn warn(device: &str, problem: &'static str, detail: impl Into<String>) -> Warning {
    Warning { device: device.to_string(), problem, detail: detail.into() }
}

/// `user` with the project's assignments laid over it. `layer` is `Project::surface_profile`;
/// `command_known` says whether a command id exists (unknown ones are reported, still kept).
pub fn apply(user: &ControlSurfacePrefs, layer: Option<&Value>, command_known: impl Fn(&str) -> bool) -> Layered {
    let mut out = Layered { prefs: user.clone(), warnings: Vec::new() };
    let Some(layer) = layer else { return out };
    let Some(devices) = layer.get("devices").and_then(Value::as_array) else {
        out.warnings.push(warn("", "project_profile_damaged", "`devices` is missing or not a list"));
        return out;
    };
    if devices.len() > MAX_DEVICES {
        out.warnings.push(warn("", "project_profile_too_large", format!("more than {MAX_DEVICES} devices; the rest is ignored")));
    }
    for entry in devices.iter().take(MAX_DEVICES) {
        let Some(id) = entry.get("device").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            out.warnings.push(warn("", "project_profile_damaged", "a device entry has no `device`"));
            continue;
        };
        let Some(list) = entry.get("bindings").and_then(Value::as_array) else {
            out.warnings.push(warn(id, "project_profile_damaged", "`bindings` is missing or not a list"));
            continue;
        };
        if !user.devices.iter().any(|d| d.device == id) {
            out.warnings.push(warn(id, "project_profile_unknown_device", "the user has no settings for this device"));
        }
        if list.len() > MAX_BINDINGS {
            out.warnings.push(warn(id, "project_profile_too_large", format!("more than {MAX_BINDINGS} bindings; the rest is ignored")));
        }
        let idx = match out.prefs.devices.iter().position(|d| d.device == id) {
            Some(i) => i,
            None => {
                out.prefs.devices.push(DeviceSetting { device: id.to_string(), ..Default::default() });
                out.prefs.devices.len() - 1
            }
        };
        for raw in list.iter().take(MAX_BINDINGS) {
            let Ok(b) = serde_json::from_value::<Binding>(raw.clone()) else {
                out.warnings.push(warn(id, "project_profile_damaged", "a binding cannot be read"));
                continue;
            };
            if !command_known(&b.command) {
                out.warnings.push(warn(id, "project_profile_unknown_command", b.command.clone()));
            }
            let dev = &mut out.prefs.devices[idx];
            match dev.bindings.iter_mut().find(|u| u.control == b.control && u.context == b.context) {
                Some(slot) => *slot = b,
                None => dev.bindings.push(b),
            }
        }
    }
    out
}

/// What every consumer reads: the user's preferences with the embedded profiles laid under them and
/// the project's layer over them (`project > user > built-in`), and the project layer's warnings.
/// Borrowed unchanged when neither lies under or over anything.
pub fn effective<'a>(prefs: &'a ControlSurfacePrefs, layer: Option<&Value>) -> (Cow<'a, ControlSurfacePrefs>, Vec<Warning>) {
    let base = crate::surface_builtin::effective(prefs);
    if layer.is_none() {
        return (base, Vec::new());
    }
    let layered = apply(&base, layer, crate::surface_runtime::command_known);
    (Cow::Owned(layered.prefs), layered.warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_surface_model::{ControlId, MidiKind};
    use serde_json::json;

    fn ctl(n: u16) -> ControlId {
        ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: n }
    }

    fn binding(n: u16, command: &str) -> Binding {
        Binding { control: ctl(n), command: command.into(), params: Value::Null, context: String::new() }
    }

    fn user() -> ControlSurfacePrefs {
        ControlSurfacePrefs {
            enabled: true,
            devices: vec![DeviceSetting {
                device: "midi:k:p".into(),
                bindings: vec![binding(1, "playback.toggle"), binding(2, "playback.stop")],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn known(c: &str) -> bool {
        c.starts_with("playback.") || c.starts_with("mixer.")
    }

    fn layer_for(b: &Binding) -> Value {
        json!({"devices": [{"device": "midi:k:p", "bindings": [b]}]})
    }

    #[test]
    fn no_layer_changes_nothing() {
        let l = apply(&user(), None, known);
        assert_eq!(l.prefs.devices, user().devices);
        assert!(l.warnings.is_empty());
    }

    #[test]
    fn a_project_binding_overrides_one_control_and_leaves_the_rest() {
        let doc = layer_for(&binding(1, "playback.loop"));
        let l = apply(&user(), Some(&doc), known);
        let d = &l.prefs.devices[0];
        assert_eq!(d.bindings.len(), 2);
        assert_eq!(d.bindings.iter().find(|b| b.control == ctl(1)).map(|b| b.command.as_str()), Some("playback.loop"));
        assert_eq!(d.bindings.iter().find(|b| b.control == ctl(2)).map(|b| b.command.as_str()), Some("playback.stop"));
        assert!(l.warnings.is_empty());
        // the user's own layer is untouched, so it is all there is after the project closes
        assert_eq!(user().devices[0].bindings[0].command, "playback.toggle");
    }

    #[test]
    fn a_new_control_is_added_and_an_unknown_device_or_command_is_reported_not_dropped() {
        let doc = json!({"devices": [
            {"device": "midi:k:p", "bindings": [binding(9, "nope.nothing")]},
            {"device": "midi:other:1", "bindings": [binding(3, "playback.toggle")]},
        ]});
        let l = apply(&user(), Some(&doc), known);
        assert_eq!(l.prefs.devices[0].bindings.len(), 3);
        assert_eq!(l.prefs.devices.len(), 2);
        let problems: Vec<_> = l.warnings.iter().map(|w| w.problem).collect();
        assert_eq!(problems, ["project_profile_unknown_command", "project_profile_unknown_device"]);
    }

    #[test]
    fn damaged_documents_warn_and_keep_the_user_layer() {
        for doc in [json!(5), json!({"devices": 3}), json!({"devices": [{"bindings": []}]}), json!({"devices": [{"device": "midi:k:p"}]})] {
            let l = apply(&user(), Some(&doc), known);
            assert_eq!(l.prefs.devices, user().devices, "{doc}");
            assert_eq!(l.warnings.len(), 1, "{doc}");
        }
        let bad_binding = json!({"devices": [{"device": "midi:k:p", "bindings": [{"control": 5}]}]});
        let l = apply(&user(), Some(&bad_binding), known);
        assert_eq!(l.prefs.devices[0].bindings.len(), 2);
        assert_eq!(l.warnings[0].problem, "project_profile_damaged");
    }

    #[test]
    fn effective_lays_the_project_over_the_user_and_only_while_the_layer_is_given() {
        let doc = layer_for(&binding(1, "playback.stop"));
        let u = user();
        let (with, warnings) = effective(&u, Some(&doc));
        assert!(warnings.is_empty());
        assert_eq!(with.devices[0].bindings.iter().find(|b| b.control == ctl(1)).map(|b| b.command.as_str()), Some("playback.stop"));
        let (without, none) = effective(&u, None);
        assert!(none.is_empty());
        assert!(matches!(without, Cow::Borrowed(_)));
        assert_eq!(without.devices[0].bindings[0].command, "playback.toggle");
    }

    #[test]
    fn oversized_layers_are_cut_with_a_warning() {
        let many: Vec<Value> = (0..=MAX_DEVICES).map(|i| json!({"device": format!("midi:{i}:0"), "bindings": []})).collect();
        let l = apply(&user(), Some(&json!({"devices": many})), known);
        assert!(l.warnings.iter().any(|w| w.problem == "project_profile_too_large"));
        assert!(l.prefs.devices.len() <= 1 + MAX_DEVICES);
    }
}
