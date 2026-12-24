//! Built-in control surface profiles that live in files (CFA4-CONTROL-SURFACE-001 F2-B1, plan D-7, D-8).
//!
//! Every file in `crates/engine/profiles/` is embedded with `include_str!` (one source, no path
//! lookup, the same in every package format) and goes through the same check as a user's profile
//! ([`crate::surface_profile::validate`]). A file that does not pass is a failing test, never a
//! run-time error. The three older built-in profiles stay in code (`control_surfaces::PROFILES`).
//!
//! A device whose profile is one of these gets the file's assignments as its **defaults**: a
//! control the user assigned (same control and context) keeps the user's assignment, every other
//! control does what the file says. [`effective`] lays them under the preferences; with no such
//! device it borrows them unchanged.
//!
//! The MIDI numbers come from the public MIDI documentation of the two devices and from published
//! controller maps; no code of another project is used. They are checked in software here and on
//! the real device later (see `docs/development/deferred-physical-tests.md`).

use std::borrow::Cow;

use serde_json::Value;

use crate::control_surfaces::{Binding, ControlSurfacePrefs};
use crate::surface_profile::validate;

/// The embedded profile files: id, text.
pub const FILES: &[(&str, &str)] =
    &[("cfa4.x-touch-mini", include_str!("../profiles/cfa4.x-touch-mini.json")), ("cfa4.nanokontrol2", include_str!("../profiles/cfa4.nanokontrol2.json"))];

/// One embedded profile, read.
#[derive(Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub bindings: Vec<Binding>,
}

fn parse(text: &str) -> Option<Profile> {
    let doc: Value = serde_json::from_str(text).ok()?;
    validate(&doc).ok()?;
    let controls = doc.get("controls")?.as_array()?;
    let bindings = controls
        .iter()
        .filter_map(|c| {
            Some(Binding {
                control: serde_json::from_value(c.get("control")?.clone()).ok()?,
                command: c.get("command")?.as_str()?.to_string(),
                params: c.get("params").cloned().unwrap_or(Value::Null),
                context: c.get("context").and_then(Value::as_str).unwrap_or("").to_string(),
            })
        })
        .collect::<Vec<_>>();
    Some(Profile {
        id: doc.get("id")?.as_str()?.to_string(),
        name: doc.get("name")?.as_str()?.to_string(),
        driver: doc.get("driver")?.as_str()?.to_string(),
        bindings,
    })
}

/// Every embedded profile that reads.
pub fn all() -> Vec<Profile> {
    FILES.iter().filter_map(|(_, text)| parse(text)).collect()
}

/// The embedded profile `id`.
pub fn find(id: &str) -> Option<Profile> {
    FILES.iter().find(|(file_id, _)| *file_id == id).and_then(|(_, text)| parse(text))
}

/// `prefs` with the assignments of embedded profiles laid under the user's (borrowed when no
/// device uses one).
pub fn effective(prefs: &ControlSurfacePrefs) -> Cow<'_, ControlSurfacePrefs> {
    if !prefs.devices.iter().any(|d| FILES.iter().any(|(id, _)| *id == d.profile)) {
        return Cow::Borrowed(prefs);
    }
    let mut out = prefs.clone();
    for dev in &mut out.devices {
        let Some(profile) = find(&dev.profile) else { continue };
        let mut merged = profile.bindings;
        for user in std::mem::take(&mut dev.bindings) {
            match merged.iter_mut().find(|b| b.control == user.control && b.context == user.context) {
                Some(slot) => *slot = user,
                None => merged.push(user),
            }
        }
        dev.bindings = merged;
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_surfaces::{DeviceSetting, PROFILES};
    use cfa4_surface_model::{ControlId, MidiKind};
    use std::collections::HashSet;

    #[test]
    fn every_embedded_file_passes_the_products_own_check_and_matches_its_name() {
        assert_eq!(all().len(), FILES.len(), "a file that does not read is a build error");
        for (id, text) in FILES {
            let p = parse(text).unwrap_or_else(|| panic!("{id} does not read"));
            assert_eq!(&p.id, id);
            assert_eq!(p.driver, "generic-midi");
            assert!(!p.name.is_empty());
        }
    }

    #[test]
    fn ids_are_unique_and_do_not_clash_with_the_profiles_in_code() {
        let mut seen: HashSet<String> = PROFILES.iter().map(|p| p.id.to_string()).collect();
        for p in all() {
            assert!(seen.insert(p.id.clone()), "{} is used twice", p.id);
        }
    }

    #[test]
    fn no_assignment_points_at_an_unknown_command_or_shares_a_control() {
        for p in all() {
            let mut controls = HashSet::new();
            for b in &p.bindings {
                assert!(crate::surface_runtime::command_known(&b.command), "{}: unknown command {}", p.id, b.command);
                assert!(controls.insert((b.control.clone(), b.context.clone())), "{}: control {:?} is assigned twice", p.id, b.control);
            }
        }
    }

    #[test]
    fn the_two_devices_have_the_documented_basics() {
        let xt = find("cfa4.x-touch-mini").unwrap();
        // Standard mode, factory channel 11 (zero-based 10): layer A encoder 1 is CC 1
        assert!(xt.bindings.iter().any(|b| b.control == ControlId::Midi { channel: 10, kind: MidiKind::Cc, number: 1 } && b.params["strip"] == "A1"));
        let nk = find("cfa4.nanokontrol2").unwrap();
        // CC mode: fader 1 is CC 0, Play is CC 41, Stop CC 42
        let play = ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 41 };
        assert!(nk.bindings.iter().any(|b| b.control == play && b.command == "playback.toggle"));
        assert!(nk.bindings.iter().any(|b| b.control == ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 0 } && b.params["strip"] == "A1"));
    }

    #[test]
    fn every_fader_and_knob_of_a_profile_moves_its_strip() {
        use cfa4_surface_model::SurfaceInput;
        for p in all() {
            let prefs = ControlSurfacePrefs {
                enabled: true,
                devices: vec![DeviceSetting { device: "midi:20:0".into(), profile: p.id.clone(), ..Default::default() }],
                ..Default::default()
            };
            let eff = effective(&prefs);
            let mut moved = 0;
            for b in p.bindings.iter().filter(|b| crate::control_surfaces::VALUE_COMMANDS.contains(&b.command.as_str())) {
                let input = SurfaceInput::Absolute { control: b.control.clone(), value: 127, bits: 7 };
                assert!(eff.value("midi:20:0", &b.control, &input).is_some(), "{}: {:?} does not move its strip", p.id, b.control);
                moved += 1;
            }
            assert!(moved >= 16, "{}: {moved} value controls", p.id);
        }
    }

    #[test]
    fn a_device_gets_the_defaults_and_keeps_its_own_assignments() {
        let play = ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 41 };
        let mine = Binding { control: play.clone(), command: "playback.loop".into(), params: Value::Null, context: String::new() };
        let prefs = ControlSurfacePrefs {
            enabled: true,
            devices: vec![
                DeviceSetting { device: "midi:20:0".into(), profile: "cfa4.nanokontrol2".into(), bindings: vec![mine], ..Default::default() },
                DeviceSetting { device: "midi:21:0".into(), ..Default::default() },
            ],
            ..Default::default()
        };
        let eff = effective(&prefs);
        let nk = &eff.devices[0];
        assert_eq!(nk.bindings.iter().find(|b| b.control == play).map(|b| b.command.as_str()), Some("playback.loop"), "the user's own assignment wins");
        assert!(nk.bindings.len() > 20, "the rest comes from the file");
        assert!(eff.devices[1].bindings.is_empty(), "a device on another profile is untouched");
        assert_eq!(prefs.devices[0].bindings.len(), 1, "the preferences themselves are not changed");
        // no device on an embedded profile: nothing is copied
        let plain = ControlSurfacePrefs { enabled: true, ..Default::default() };
        assert!(matches!(effective(&plain), Cow::Borrowed(_)));
    }
}
