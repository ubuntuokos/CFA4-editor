//! Keyboard shortcuts: chords, presets, conflicts, panel scope, undo, files.

use super::*;
use crate::shortcuts::{Binding, Chord, CommandInfo, Shortcuts};
use serde_json::json;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("fc-shortcuts-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The frontend's commands, as the egui UI registers them (a few are enough here).
fn with_ui_commands(s: &mut Session) {
    s.shortcuts.register_external(vec![
        CommandInfo::new("playback.toggle", "Play/Stop", &[], Some("Space")),
        CommandInfo::new("playback.forward", "Shuttle Right", &[], Some("L")),
        CommandInfo::new("playback.slowForward", "Shuttle Slow Right", &[], None),
        CommandInfo::new("playback.playAround", "Play Around", &[], None),
        CommandInfo::new("tool.razor", "Razor Tool", &[], Some("C")),
        CommandInfo::new("app.keyboardShortcuts", "Keyboard Shortcuts…", &["Edit"], Some("Cmd+Alt+K")),
    ]);
}

#[test]
fn chords_parse_normalise_and_display() {
    let c = Chord::parse("⌥⇧⌘K").unwrap();
    assert_eq!(c.canonical(), "Cmd+Alt+Shift+K");
    assert_eq!(Chord::parse("shift+opt+command+k").unwrap(), c);
    assert_eq!(c.display(), "Ctrl+Alt+Shift+K");
    assert_eq!(Chord::parse("Return").unwrap().canonical(), "Enter");
    assert_eq!(Chord::parse("Forward Delete").unwrap().canonical(), "Delete");
    assert_eq!(Chord::parse("Shift+Left").unwrap().display(), "Shift+Left");
    assert_eq!(Chord::parse("Ctrl+Shift+Z").unwrap().canonical(), "Ctrl+Shift+Z");
    // `Ctrl` and `Cmd` are the same key
    assert_eq!(Chord::parse("Ctrl+T").unwrap().effective(), Chord::parse("Cmd+T").unwrap());
    assert_eq!(Chord::parse("Ctrl+T").unwrap().display(), "Ctrl+T");
    assert!(Chord::parse("Cmd+").is_err());
    assert!(Chord::parse("Hyper+K").is_err());
}

#[test]
fn defaults_follow_the_registry_and_the_premiere_audit() {
    let mut s = Session::default();
    with_ui_commands(&mut s);
    let sc = &s.shortcuts;
    assert_eq!(sc.preset, "CFA4 Default");
    assert_eq!(sc.primary("sequence.addEdit").as_deref(), Some("Cmd+K"));
    assert_eq!(sc.primary("playback.toggle").as_deref(), Some("Space"));
    // the audit adopts Premiere defaults for commands that had none
    let audit = sc.audit();
    let has = |c: &str, k: &str, p: Option<&str>| audit.iter().any(|b| b.command == c && b.keys == k && b.panel.as_deref() == p);
    assert!(has("trim.applyDefaultTransition", "Shift+D", None), "{audit:?}");
    assert!(has("playback.slowForward", "Shift+L", None));
    assert!(has("playback.playAround", "Shift+K", None));
    assert!(has("source.open", "Shift+O", Some("Project")));
    assert_eq!(sc.primary("trim.applyDefaultTransition").as_deref(), Some("Shift+D"));
    // no conflicts in any built-in preset
    for name in crate::shortcuts::BUILTIN_PRESETS {
        let mut t = Session::default();
        with_ui_commands(&mut t);
        t.shortcuts.load_preset(name).unwrap();
        assert!(t.shortcuts.conflicts().is_empty(), "{name}: {:?}", t.shortcuts.conflicts());
    }
    // command.list reports the live bindings
    let list = s.execute("command.list", json!({})).unwrap();
    let ae = list.as_array().unwrap().iter().find(|c| c["id"] == "sequence.addEdit").unwrap();
    assert_eq!(ae["shortcut"], json!("Cmd+K"));
}

#[test]
fn assign_reassigns_conflicts_and_undoes() {
    let mut s = Session::default();
    // `Ctrl` folds into `Cmd`, so compare changes against the original conflicts rather than
    // assuming the set starts empty.
    let baseline = s.execute("shortcuts.conflicts", json!({})).unwrap()["conflicts"].clone();
    let r = s.execute("shortcuts.set", json!({"command": "edit.undo", "keys": "Cmd+Shift+K"})).unwrap();
    assert_eq!(r["reassigned"][0]["command"], json!("sequence.addEditAllTracks"), "{r}");
    assert!(s.shortcuts.primary("sequence.addEditAllTracks").is_none());
    assert_eq!(s.shortcuts.primary("edit.undo").as_deref(), Some("Cmd+Shift+K"), "replaces Cmd+Z");
    let hit = s.execute("shortcuts.resolve", json!({"keys": "⇧⌘K"})).unwrap();
    assert_eq!(hit["command"], json!("edit.undo"));
    assert!(s.shortcuts.modified);
    // add a second shortcut, keep a conflict on purpose
    s.execute("shortcuts.set", json!({"command": "edit.undo", "keys": "Cmd+Z", "add": true})).unwrap();
    assert_eq!(s.shortcuts.for_command("edit.undo").iter().filter(|b| b.panel.is_none()).count(), 2);
    let r = s.execute("shortcuts.set", json!({"command": "edit.redo", "keys": "M", "keepConflicts": true})).unwrap();
    assert_eq!(r["conflicts"].as_array().unwrap().len(), baseline.as_array().unwrap().len() + 1, "{r}");
    let c = s.execute("shortcuts.conflicts", json!({})).unwrap();
    assert_eq!(c["conflicts"][0]["keys"], json!("M"));
    // undo / redo within the editor
    s.execute("shortcuts.undo", json!({})).unwrap();
    assert_eq!(s.execute("shortcuts.conflicts", json!({})).unwrap()["conflicts"], baseline);
    s.execute("shortcuts.undo", json!({})).unwrap();
    s.execute("shortcuts.undo", json!({})).unwrap();
    assert_eq!(s.shortcuts.primary("edit.undo").as_deref(), Some("Cmd+Z"));
    assert_eq!(s.shortcuts.primary("sequence.addEditAllTracks").as_deref(), Some("Cmd+Shift+K"));
    s.execute("shortcuts.redo", json!({})).unwrap();
    assert_eq!(s.shortcuts.primary("edit.undo").as_deref(), Some("Cmd+Shift+K"));
    // clear
    let r = s.execute("shortcuts.clear", json!({"command": "edit.undo"})).unwrap();
    assert_eq!(r["removed"], json!(2), "Cmd+Shift+K and History ▸ Left");
    assert!(s.shortcuts.for_command("edit.undo").is_empty());
    assert!(s.execute("shortcuts.set", json!({"command": "no.such", "keys": "K"})).is_err());
    assert!(s.execute("shortcuts.set", json!({"command": "edit.undo", "keys": "K", "panel": "Nowhere"})).is_err());
    // editor Cancel restores the set it opened with
    s.shortcuts.begin_editing();
    s.execute("shortcuts.set", json!({"command": "edit.undo", "keys": "U"})).unwrap();
    s.shortcuts.cancel_editing();
    assert!(s.shortcuts.for_command("edit.undo").is_empty());
}

#[test]
fn clear_close_sequence_also_clears_file_close() {
    // #773: File ▸ Close (`file.close`, Cmd+W) aliases Close Sequence (`sequence.close`).
    // The editor's Clear sends panel Application against `sequence.close`, which had only a
    // Timeline binding — Cmd+W stayed on `file.close`.
    let mut s = Session::default();
    assert_eq!(s.shortcuts.primary("file.close").as_deref(), Some("Cmd+W"));
    assert_eq!(s.shortcuts.primary("sequence.close").as_deref(), Some("Cmd+W"));
    assert!(s.shortcuts.for_command("sequence.close").iter().any(|b| b.keys == "Cmd+W"));
    let r = s.execute("shortcuts.clear", json!({"command": "sequence.close", "panel": "Application"})).unwrap();
    assert!(r["removed"].as_u64().unwrap() >= 1, "{r}");
    assert!(s.shortcuts.for_command("sequence.close").is_empty(), "{:?}", s.shortcuts.for_command("sequence.close"));
    assert!(s.shortcuts.primary("file.close").is_none());
    let w = Chord::parse("Cmd+W").unwrap();
    assert!(s.shortcuts.resolve(&w, None).is_none());
    assert!(s.shortcuts.resolve(&w, Some("Timeline")).is_none());
    s.execute("shortcuts.set", json!({"command": "sequence.addEdit", "keys": "Cmd+W", "add": true})).unwrap();
    assert_eq!(s.shortcuts.resolve(&w, None).unwrap().command, "sequence.addEdit");
}

#[test]
fn clear_new_bin_frees_cmd_b_in_the_project_panel_too() {
    // #1333: New Bin has Cmd+B application-wide and again in the Project panel. The editor's Clear
    // sends panel Application, so only the first went; the Project panel kept Cmd+B.
    let dir = temp_dir("new-bin");
    let mut s = Session::default();
    s.shortcuts.set_dir(&dir);
    let b = Chord::parse("Cmd+B").unwrap();
    assert_eq!(s.shortcuts.resolve(&b, Some("Project")).unwrap().command, "file.newBin");
    s.execute("shortcuts.clear", json!({"command": "file.newBin", "panel": "Application"})).unwrap();
    assert!(s.shortcuts.for_command("file.newBin").is_empty(), "{:?}", s.shortcuts.for_command("file.newBin"));
    s.execute("shortcuts.set", json!({"command": "sequence.addEdit", "keys": "Cmd+B"})).unwrap();
    let mut t = Shortcuts::new();
    t.set_dir(&dir);
    for sc in [&s.shortcuts, &t] {
        assert_eq!(sc.resolve(&b, None).unwrap().command, "sequence.addEdit");
        assert_eq!(sc.resolve(&b, Some("Project")).unwrap().command, "sequence.addEdit");
        assert!(sc.for_command("file.newBin").is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reassigning_new_bin_moves_its_project_panel_key_too() {
    // #1333: assigning New Bin another key replaced Cmd+B application-wide only.
    let mut s = Session::default();
    s.execute("shortcuts.set", json!({"command": "file.newBin", "keys": "Cmd+Alt+B"})).unwrap();
    let keys: Vec<(&str, Option<&str>)> = s.shortcuts.for_command("file.newBin").iter().map(|b| (b.keys.as_str(), b.panel.as_deref())).collect();
    assert_eq!(keys, [("Cmd+Alt+B", None)]);
    assert!(s.shortcuts.resolve(&Chord::parse("Cmd+B").unwrap(), Some("Project")).is_none());
    // a panel key of its own (History ▸ Left for Undo) is not a copy of the application one: it stays
    s.execute("shortcuts.set", json!({"command": "edit.undo", "keys": "Cmd+Alt+Z"})).unwrap();
    assert!(s.shortcuts.for_command("edit.undo").iter().any(|b| b.panel.as_deref() == Some("History") && b.keys == "Left"));
}

#[test]
fn panel_shortcuts_override_application_ones_with_focus() {
    let s = Session::default();
    let left = Chord::parse("Left").unwrap();
    assert_eq!(s.shortcuts.resolve(&left, None).unwrap().command, "playhead.stepBack");
    assert_eq!(s.shortcuts.resolve(&left, Some("Timeline")).unwrap().command, "playhead.stepBack");
    assert_eq!(s.shortcuts.resolve(&left, Some("History")).unwrap().command, "edit.undo");
    let bs = Chord::parse("Backspace").unwrap();
    assert_eq!(s.shortcuts.resolve(&bs, Some("Project")).unwrap().command, "project.delete");
    assert_eq!(s.shortcuts.resolve(&bs, None).unwrap().command, "edit.clear");
    let ov = s.shortcuts.overrides();
    assert!(ov.iter().any(|(panel, k, cmd, app)| panel == "History" && k == "Left" && cmd == "edit.undo" && app == "playhead.stepBack"), "{ov:?}");
    // `Ctrl` shortcuts fold into `Cmd`: the same command twice on one key is no conflict
    let mut t = Session::default();
    t.execute("shortcuts.set", json!({"command": "edit.copy", "keys": "Ctrl+C", "add": true, "keepConflicts": true})).unwrap();
    assert!(t.shortcuts.conflicts().is_empty(), "{:?}", t.shortcuts.conflicts());
    assert_eq!(t.shortcuts.for_command("edit.copy").len(), 2);
    let k = t.execute("shortcuts.forKey", json!({"key": "C"})).unwrap();
    assert!(k.as_array().unwrap().iter().any(|b| b["command"] == "edit.copy" && b["keys"] == "Ctrl+C"), "{k}");
}

#[test]
fn delete_clears_timeline_clips_and_project_items() {
    // #243: with the Timeline focused, Delete (the forward-delete key, labelled Delete on Linux
    // keyboards) resolved to Project ▸ Clear and left the selected clips in place.
    let s = Session::default();
    let del = Chord::parse("Delete").unwrap();
    assert_eq!(s.shortcuts.resolve(&del, Some("Timeline")).unwrap().command, "edit.clear");
    assert_eq!(s.shortcuts.resolve(&del, Some("Project")).unwrap().command, "project.delete");
    assert_eq!(s.shortcuts.resolve(&del, None).unwrap().command, "project.delete");
}

#[test]
fn compat_presets_map_other_editors() {
    let mut s = Session::default();
    with_ui_commands(&mut s);
    s.execute("shortcuts.loadPreset", json!({"name": "Premiere Pro Compatible"})).unwrap();
    assert_eq!(s.shortcuts.primary("markers.clearIn").as_deref(), Some("Alt+I"));
    assert_eq!(s.shortcuts.primary("edit.clear").as_deref(), Some("Delete"));
    assert!(s.shortcuts.for_command("edit.clear").iter().any(|b| b.panel.as_deref() == Some("Timeline") && b.keys == "Backspace"));
    s.execute("shortcuts.loadPreset", json!({"name": "Final Cut Pro Compatible"})).unwrap();
    assert_eq!(s.shortcuts.primary("source.insert").as_deref(), Some("W"));
    assert_eq!(s.shortcuts.primary("tool.razor").as_deref(), Some("B"));
    assert!(s.shortcuts.primary("trim.rippleNext").is_none(), "W was taken by Insert");
    s.execute("shortcuts.loadPreset", json!({"name": "Avid Media Composer Compatible"})).unwrap();
    assert_eq!(s.shortcuts.primary("sequence.lift").as_deref(), Some("Z"));
    assert_eq!(s.shortcuts.for_command("markers.markIn").len(), 2, "I and E");
    assert!(!s.shortcuts.modified);
    assert!(s.execute("shortcuts.loadPreset", json!({"name": "Nope"})).is_err());
    s.execute("shortcuts.loadPreset", json!({"name": "CFA4 Default"})).unwrap();
    assert_eq!(s.shortcuts.primary("source.insert").as_deref(), Some(","));
}

#[test]
fn custom_presets_persist_export_and_import() {
    let dir = temp_dir("presets");
    let mut s = Session::default();
    s.shortcuts.set_dir(&dir);
    s.execute("shortcuts.set", json!({"command": "sequence.addEdit", "keys": "Cmd+Shift+B"})).unwrap();
    let r = s.execute("shortcuts.savePreset", json!({"name": "My Keys"})).unwrap();
    assert!(std::path::Path::new(r["path"].as_str().unwrap()).exists());
    let p = s.execute("shortcuts.presets", json!({})).unwrap();
    assert_eq!(p["active"], json!("My Keys"));
    assert_eq!(p["custom"], json!(["My Keys"]));
    assert!(s.execute("shortcuts.savePreset", json!({"name": "CFA4 Default"})).is_err());
    // the active set survives a restart
    let mut t = Shortcuts::new();
    t.set_dir(&dir);
    assert_eq!(t.preset, "My Keys");
    assert_eq!(t.primary("sequence.addEdit").as_deref(), Some("Cmd+Shift+B"));
    // switch away and back
    s.execute("shortcuts.loadPreset", json!({"name": "CFA4 Default"})).unwrap();
    assert_eq!(s.shortcuts.primary("sequence.addEdit").as_deref(), Some("Cmd+K"));
    s.execute("shortcuts.loadPreset", json!({"name": "My Keys"})).unwrap();
    assert_eq!(s.shortcuts.primary("sequence.addEdit").as_deref(), Some("Cmd+Shift+B"));
    // export (no `platform` field), then import an older file with one: accepted and ignored
    // (CFA4-LINUX-ONLY-001 [DÖNTÉS 5]), its keys read in the canonical notation
    let out = dir.join("export.json");
    s.execute("shortcuts.export", json!({"path": out.to_string_lossy()})).unwrap();
    let exported = std::fs::read_to_string(&out).unwrap();
    assert!(!exported.contains("platform"), "{exported}");
    let f: crate::shortcuts::PresetFile = serde_json::from_slice(exported.as_bytes()).unwrap();
    assert!(f.bindings.contains(&Binding { command: "sequence.addEdit".into(), keys: "Cmd+Shift+B".into(), panel: None }));
    let old = dir.join("old.json");
    std::fs::write(
        &old,
        serde_json::to_vec(&json!({"format": "cfa4-keyboard-shortcuts", "version": 1, "name": "Older File", "platform": "linux",
            "bindings": [{"command": "edit.undo", "keys": "Ctrl+Z"}, {"command": "sequence.addEdit", "keys": "Cmd+Alt+K"}, {"command": "no.such", "keys": "K"}]}))
        .unwrap(),
    )
    .unwrap();
    let r = s.execute("shortcuts.import", json!({"path": old.to_string_lossy()})).unwrap();
    assert_eq!(r["name"], json!("Older File"));
    assert_eq!(s.shortcuts.primary("edit.undo").as_deref(), Some("Ctrl+Z"));
    assert_eq!(s.shortcuts.resolve(&Chord::parse("Cmd+Z").unwrap(), None).map(|b| b.command.as_str()), Some("edit.undo"), "the same Ctrl key");
    assert_eq!(s.shortcuts.primary("sequence.addEdit").as_deref(), Some("Cmd+Alt+K"));
    assert_eq!(s.shortcuts.bindings.len(), 2, "unknown commands dropped");
    s.execute("shortcuts.deletePreset", json!({"name": "My Keys"})).unwrap();
    assert!(s.execute("shortcuts.deletePreset", json!({"name": "CFA4 Default"})).is_err());
    assert_eq!(s.execute("shortcuts.presets", json!({})).unwrap()["custom"], json!(["Older File"]));
    // #2489: a built-in set exported and imported again is listed, under a name of its own
    s.execute("shortcuts.loadPreset", json!({"name": "CFA4 Default"})).unwrap();
    let again = dir.join("CFA4 Default.json");
    s.execute("shortcuts.export", json!({"path": again.to_string_lossy()})).unwrap();
    let r = s.execute("shortcuts.import", json!({"path": again.to_string_lossy()})).unwrap();
    assert_eq!(r["name"], json!("CFA4 Default (Imported)"));
    let presets = s.execute("shortcuts.presets", json!({})).unwrap();
    assert_eq!(presets["active"], json!("CFA4 Default (Imported)"));
    assert!(presets["custom"].as_array().unwrap().contains(&json!("CFA4 Default (Imported)")), "{presets}");
    // under another file name it keeps the set's name, not the file's (#2705 review)
    s.execute("shortcuts.loadPreset", json!({"name": "CFA4 Default"})).unwrap();
    let renamed = dir.join("export.json");
    s.execute("shortcuts.export", json!({"path": renamed.to_string_lossy()})).unwrap();
    assert_eq!(s.execute("shortcuts.import", json!({"path": renamed.to_string_lossy()})).unwrap()["name"], json!("CFA4 Default (Imported)"));
    // a file past the size limit is refused, not read whole
    let big = dir.join("big.json");
    std::fs::write(&big, vec![b' '; (8 << 20) + 16]).unwrap();
    assert!(s.execute("shortcuts.import", json!({"path": big.to_string_lossy()})).unwrap_err().to_string().contains("too large"));
    // Premiere's own files say why they can't be read
    let kys = dir.join("Mine.kys");
    std::fs::write(&kys, b"<?xml version=\"1.0\"?><shortcuts/>").unwrap();
    let e = s.execute("shortcuts.import", json!({"path": kys.to_string_lossy()})).unwrap_err().to_string();
    assert!(e.contains(".kys") && e.contains("Premiere Pro Compatible"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn list_searches_labels_and_keys() {
    let s = Session::default();
    let r = s.shortcuts.commands();
    assert!(r.iter().any(|c| c.id == "trim.forward"));
    assert!(!r.iter().any(|c| c.id == "timeline.move"), "commands with required params are not bindable");
    // a parameter doc holds parameters only (each optional or with a default): a result
    // description in it would take the command out of this list
    for id in ["clip.replaceFromBin", "clip.replaceFromSource", "clip.replaceFromSourceMatchFrame"] {
        assert!(r.iter().any(|c| c.id == id), "{id} has no required parameter, so it can be bound");
    }
    let mut s = s;
    let v = s.execute("shortcuts.list", json!({"query": "ripple delete"})).unwrap();
    assert!(v.as_array().unwrap().iter().any(|c| c["id"] == "edit.rippleDelete"), "{v}");
    let v = s.execute("shortcuts.list", json!({"query": "cmd+k", "platform": "linux"})).unwrap();
    assert!(v.as_array().unwrap().iter().any(|c| c["id"] == "sequence.addEdit"), "{v}");
    let v = s.execute("shortcuts.list", json!({"panel": "History", "assigned": true})).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 3, "{v}");
}

/// A command run without parameters whose parameters are all optional or defaulted opens its
/// dialog instead of running (ui-egui routes them through clip_dialogs / menu_dialogs /
/// media_dialogs), so it belongs in the shortcut editor. A parameter left marked required takes it
/// out of the list even though the engine defaults it (#2024).
#[test]
fn commands_that_open_dialogs_can_be_bound() {
    let r = Session::default().shortcuts.commands();
    for id in [
        // clip_dialogs::meta
        "edit.pasteAttributes",
        "edit.removeAttributes",
        "file.newOfflineFile",
        "clip.nest",
        "clip.makeSubclip",
        "clip.editSubclip",
        "clip.audioChannels",
        "clip.modifyTimecode",
        "clip.frameHoldOptions",
        "clip.fieldOptions",
        "clip.speedDuration",
        "file.closeProject",
        // menu_dialogs::meta, minus file.mediaProperties and clip.sourceSettings (views, not
        // undoable actions: they stay out of the editor on purpose even though a default key
        // names mediaProperties)
        "edit.find",
        "file.newSearchBin",
        "clip.editOffline",
        "clip.updateMetadata",
        "clip.automateToSequence",
        "clip.sceneEditDetection",
        "sequence.normalizeMixTrack",
        "sequence.simplify",
        "sequence.transcribe",
        "file.saveAsTemplate",
        "markers.addFlashCue",
        // media_dialogs::route, minus the ones that relink a file picked in a native dialog
        // (media.attachProxies, media.reconnectFullRes) and media.linkMedia (a dialog the app
        // opens but does not edit the project, so it is not a bindable action)
        "media.makeOffline",
        "media.createProxies",
    ] {
        assert!(r.iter().any(|c| c.id == id), "{id} opens its dialog when run without parameters, so it can be bound");
    }
    // and the assignment goes through, so the key can be recorded and shown in the editor
    let mut s = Session::default();
    s.execute("shortcuts.set", json!({"command": "clip.nest", "keys": "Cmd+Alt+N"})).unwrap();
    assert_eq!(s.shortcuts.primary("clip.nest").as_deref(), Some("Cmd+Alt+N"));
}

#[test]
fn default_keymap_has_no_conflicts() {
    // The Premiere audit used to check `Ctrl` and `Cmd` as two keys, so `Ctrl+9`/`Cmd+9`,
    // `Ctrl+Shift+M`/`Cmd+Shift+M` and `Ctrl+T`/`Cmd+T` ended up on the same Ctrl key.
    let s = Session::default();
    let mut sc = s.shortcuts.clone();
    sc.bindings = sc.builtin(crate::shortcuts::DEFAULT_PRESET).unwrap();
    assert!(sc.conflicts().is_empty(), "{:?}", sc.conflicts());
    // the `Cmd` binding keeps the key, the `Ctrl` one is left out
    assert!(sc.bindings.iter().any(|b| b.command == "graphics.newText" && b.keys == "Cmd+T"));
    for (cmd, keys) in [("multicam.cutToCamera9", "Ctrl+9"), ("markers.addRange", "Ctrl+Shift+M")] {
        assert!(!sc.bindings.iter().any(|b| b.command == cmd && b.keys == keys), "{cmd} {keys}");
    }
}

#[test]
fn command_list_marks_panel_only_shortcuts() {
    // The Qt GUI bound History ▸ Left (Undo) window-wide because command.list dropped the panel.
    let mut s = Session::default();
    let rows = s.execute("command.list", json!({})).unwrap();
    let undo = rows.as_array().unwrap().iter().find(|r| r["id"] == "edit.undo").unwrap();
    assert!(undo["panelShortcuts"].as_array().unwrap().iter().any(|b| b["keys"] == "Left" && b["panel"] == "History"), "{undo}");
    assert!(undo["panelShortcuts"].as_array().unwrap().iter().all(|b| b["keys"] != undo["shortcut"]));
    let step = rows.as_array().unwrap().iter().find(|r| r["id"] == "playhead.stepBack").unwrap();
    assert!(step["panelShortcuts"].as_array().unwrap().is_empty());
}

#[test]
fn a_frontend_in_another_process_edits_over_commands() {
    // The Qt GUI talks to the engine over `serve`: it registers its own commands, opens the
    // editor (Cancel restores), and draws the keyboard from `shortcuts.keyboard`.
    let mut s = Session::default();
    let r = s
        .execute(
            "shortcuts.registerExternal",
            json!({"commands": [
                {"id": "playback.toggle", "label": "Play/Stop", "shortcut": "Space"},
                {"id": "tool.razor", "label": "Razor Tool", "shortcut": "C"},
                {"id": "app.keyboardShortcuts", "label": "Keyboard Shortcuts…", "menu": ["Edit"], "shortcut": "Cmd+Alt+K"}
            ]}),
        )
        .unwrap();
    assert_eq!(r["registered"], json!(3));
    assert_eq!(s.shortcuts.primary("playback.toggle").as_deref(), Some("Space"));
    assert!(s.execute("shortcuts.registerExternal", json!({"commands": [{"id": "x.y", "shortcut": "Hyper+K"}]})).is_err());
    assert!(s.execute("shortcuts.registerExternal", json!({"commands": [{"label": "no id"}]})).is_err());
    assert!(s.execute("shortcuts.registerExternal", json!({})).is_err());
    assert_eq!(s.shortcuts.primary("tool.razor").as_deref(), Some("C"), "a refused registration keeps the old one");
    // the keyboard: application and panel commands per key with exactly the modifiers given
    let k = s.execute("shortcuts.keyboard", json!({})).unwrap();
    assert_eq!(k["keys"]["Space"]["application"], json!("playback.toggle"));
    assert_eq!(k["keys"]["C"]["application"], json!("tool.razor"));
    let hist = s.execute("shortcuts.keyboard", json!({"panel": "History"})).unwrap();
    assert_eq!(hist["keys"]["Left"]["panel"], json!("edit.undo"));
    let cmd = s.execute("shortcuts.keyboard", json!({"mods": "Cmd"})).unwrap();
    assert_eq!(cmd["keys"]["Z"]["application"], json!("edit.undo"));
    assert_eq!(cmd["mods"], json!("Cmd"));
    assert!(s.execute("shortcuts.keyboard", json!({"mods": "Hyper"})).is_err());
    assert!(s.execute("shortcuts.keyboard", json!({"panel": "Nope"})).is_err());
    // begin, edit, cancel: back to where the dialog opened
    let p = s.execute("shortcuts.beginEditing", json!({})).unwrap();
    assert_eq!(p["editing"], json!(true));
    s.execute("shortcuts.set", json!({"command": "tool.razor", "keys": "Cmd+Shift+9"})).unwrap();
    assert_eq!(s.shortcuts.primary("tool.razor").as_deref(), Some("Cmd+Shift+9"));
    let p = s.execute("shortcuts.cancelEditing", json!({})).unwrap();
    assert_eq!(p["editing"], json!(false));
    assert_eq!(s.shortcuts.primary("tool.razor").as_deref(), Some("C"));
    // begin, edit, OK: kept
    s.execute("shortcuts.beginEditing", json!({})).unwrap();
    s.execute("shortcuts.set", json!({"command": "tool.razor", "keys": "Cmd+Shift+9"})).unwrap();
    s.execute("shortcuts.endEditing", json!({})).unwrap();
    s.execute("shortcuts.cancelEditing", json!({})).unwrap();
    assert_eq!(s.shortcuts.primary("tool.razor").as_deref(), Some("Cmd+Shift+9"));
}

/// AC-17 (István Horváth, 2026-12-05): the keys the V-19 gesture commands got beside their menu
/// items. The Qt GUI registers its own commands (`main_window.py local_commands`), so they are
/// registered here the same way; the keys must resolve in the right scope with no conflict, the
/// Media Browser's only while it has focus.
#[test]
fn ac17_gesture_command_keys_are_free_and_scoped() {
    let mut s = Session::default();
    s.shortcuts.register_external(vec![
        CommandInfo::new("view.zoomIn", "Zoom In", &["View"], Some("=")),
        CommandInfo::new("view.zoomOut", "Zoom Out", &["View"], Some("-")),
        CommandInfo::new("view.zoomToSequence", "Zoom to Sequence", &["View"], Some("\\")),
        CommandInfo::new("effects.applySelected", "Apply Effect", &["Clip"], None),
        CommandInfo::new("effects.removeSelected", "Remove Effect", &["Clip"], None),
        CommandInfo::new("effects.toggleSelected", "Toggle Effect", &["Clip"], None),
        CommandInfo::new("mediaBrowser.goBack", "Go Back", &["File", "Media Browser"], None),
        CommandInfo::new("mediaBrowser.goForward", "Go Forward", &["File", "Media Browser"], None),
        CommandInfo::new("mediaBrowser.goUp", "Up One Level", &["File", "Media Browser"], None),
        CommandInfo::new("mediaBrowser.toggleFavorite", "Add to Favorites", &["File", "Media Browser"], None),
    ]);
    let keys = |sc: &Shortcuts, id: &str, panel: Option<&str>| -> Vec<String> {
        sc.bindings.iter().filter(|b| b.command == id && b.panel.as_deref() == panel).map(|b| b.keys.clone()).collect()
    };
    {
        let mut sc = s.shortcuts.clone();
        sc.bindings = sc.builtin(crate::shortcuts::DEFAULT_PRESET).unwrap();
        assert!(sc.conflicts().is_empty(), "{:?}", sc.conflicts());
        for (id, key) in [
            ("view.zoomIn", "="),
            ("view.zoomOut", "-"),
            ("view.zoomToSequence", "\\"),
            ("audio.toggleScrubbing", "Shift+S"),
            ("effects.applySelected", "Alt+Shift+E"),
            ("effects.removeSelected", "Cmd+Alt+Shift+E"),
            ("effects.toggleSelected", "Alt+Shift+B"),
            ("timeline.toggleMuteTargetedAudio", "Alt+Shift+U"),
            ("timeline.toggleSoloTargetedAudio", "Alt+Shift+S"),
        ] {
            assert_eq!(keys(&sc, id, None), [key], "{id} is bound application-wide");
        }
        // the Media Browser's keys act only with it focused: no application-wide binding on the key
        for (id, key) in [
            ("mediaBrowser.goBack", "Alt+Left"),
            ("mediaBrowser.goForward", "Alt+Right"),
            ("mediaBrowser.goUp", "Alt+Up"),
            ("mediaBrowser.toggleFavorite", "Alt+Shift+F"),
        ] {
            assert_eq!(keys(&sc, id, Some("Media Browser")), [key], "{id}");
            assert!(keys(&sc, id, None).is_empty(), "{id} must not be window-wide");
            let chord = Chord::parse(key).unwrap();
            assert_eq!(sc.resolve(&chord, Some("Media Browser")).map(|b| b.command.as_str()), Some(id), "{key} in the Media Browser");
            assert_ne!(sc.resolve(&chord, Some("Timeline")).map(|b| b.command.as_str()), Some(id), "{key} in the Timeline");
            assert_ne!(sc.resolve(&chord, None).map(|b| b.command.as_str()), Some(id), "{key} outside panels");
        }
        // the earlier Ctrl+Alt+M / Ctrl+Alt+S pair must not remain: on the same Ctrl key it collided
        // with markers.clearCurrent / file.saveCopy, which keep their keys
        assert!(keys(&sc, "timeline.toggleMuteTargetedAudio", None) != ["Ctrl+Alt+M"]);
        assert!(keys(&sc, "timeline.toggleSoloTargetedAudio", None) != ["Ctrl+Alt+S"]);
        assert_eq!(keys(&sc, "markers.clearCurrent", None), ["Cmd+Alt+M"]);
        assert_eq!(keys(&sc, "file.saveCopy", None), ["Cmd+Alt+S"]);
    }
}

/// MG11 [DÖNTÉS 6] (István Horváth, 2026-12-11): Clip ▸ Toggle Effect is `Alt+Shift+B` (Linux).
/// In every built-in preset the key reaches only that command, in every context (no preset table
/// takes it away, no panel shortcut shadows it), and it is in no conflict.
#[test]
fn mg11_toggle_effect_key_is_free_in_every_preset() {
    let mut s = Session::default();
    s.shortcuts.register_external(vec![
        CommandInfo::new("effects.applySelected", "Apply Effect", &["Clip"], None),
        CommandInfo::new("effects.removeSelected", "Remove Effect", &["Clip"], None),
        CommandInfo::new("effects.toggleSelected", "Toggle Effect", &["Clip"], None),
    ]);
    let want = Chord::parse("Alt+Shift+B").unwrap();
    for preset in crate::shortcuts::BUILTIN_PRESETS {
        let mut sc = s.shortcuts.clone();
        sc.bindings = sc.builtin(preset).unwrap();
        let on_key: Vec<(String, Option<String>)> = sc
            .bindings
            .iter()
            .filter(|b| Chord::parse(&b.keys).ok().is_some_and(|c| c.effective() == want.effective()))
            .map(|b| (b.command.clone(), b.panel.clone()))
            .collect();
        assert_eq!(on_key, [("effects.toggleSelected".to_string(), None)], "{preset}");
        for panel in [None, Some("Timeline"), Some("Effect Controls"), Some("Project"), Some("Text"), Some("Media Browser")] {
            assert_eq!(sc.resolve(&want, panel).map(|b| b.command.as_str()), Some("effects.toggleSelected"), "{preset} {panel:?}");
        }
        assert!(!sc.conflicts().iter().any(|(_, _, ids)| ids.iter().any(|i| i == "effects.toggleSelected")), "{preset}: {:?}", sc.conflicts());
    }
}

#[test]
fn a_preset_named_active_does_not_replace_the_active_set() {
    let dir = temp_dir("active-name");
    let mut s = Shortcuts::new();
    s.set_dir(&dir);
    let active = dir.join("Keyboard Shortcuts").join("active.json");
    let before = std::fs::read(&active).ok();
    // a preset file whose own name is "active", imported without activating it
    let file = dir.join("in.json");
    s.export(&file).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    v["name"] = json!("active");
    std::fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
    s.import(&file, false).unwrap();
    assert_eq!(std::fs::read(&active).ok(), before, "the active set file is untouched");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn presets_named_active_get_their_own_files() {
    let dir = temp_dir("active-paths");
    let mut s = Shortcuts::new();
    s.set_dir(&dir);
    let presets = dir.join("Keyboard Shortcuts");
    let path = |n: &str| s.preset_path(n).unwrap();
    assert_ne!(path("active"), presets.join("active.json"));
    assert_ne!(path("active"), path("active (preset)"), "a preset named like the old redirect must not collide");
    // a mixed-case preset saved by an earlier version stays reachable on a case-sensitive file system
    std::fs::create_dir_all(&presets).unwrap();
    std::fs::write(presets.join("Active.json"), b"{}").unwrap();
    if !presets.join("active.json").exists() {
        assert_eq!(path("Active"), presets.join("Active.json"));
        assert_ne!(path("active"), presets.join("Active.json"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
