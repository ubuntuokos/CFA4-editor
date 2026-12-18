// SPDX-License-Identifier: GPL-3.0-or-later
//! MG10 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md`, F1): the Project panel item
//! (`projectItem`) as a target; a bound `source.open` without an item takes the item under the
//! pointer. A child of `gesture_ui` so it reaches the private target functions; the helpers mirror
//! `mg9_tests`. F2: the Project panel's widgets are the Project context, so the bindings here are
//! made in that context (a `global` binding does not run over a module's widgets, as on the
//! Timeline and in the Effects tree).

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
        s.execute("surface.gesture.sample", json!({"op": "move", "x": 40 * step, "y": 0, "tNs": t + 40_000_000 * step, "widget": widget, "from": "editor"}))
            .unwrap();
    }
    s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 200_000_000, "widget": widget, "from": "editor"}))
        .unwrap()
}

fn assert_missing(reply: &Value, reason: &str, what: &str) {
    assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET, "{what}");
    assert_eq!(reply["injected"]["feedback"]["reason"], reason, "{what}");
    assert_eq!(reply["hudFrame"]["error"], reason, "{what}");
    assert!(actions(&taken()).is_empty(), "{what}");
}

/// A media item and a sequence item of the demo project.
fn items(s: &Session) -> (u64, u64) {
    let media = s.project.items.iter().find(|(_, it)| matches!(it.kind, cfa4_project::ItemKind::Media(_))).map(|(id, _)| id.0).unwrap();
    let sequence = s.project.items.iter().find(|(_, it)| it.as_sequence().is_some()).map(|(id, _)| id.0).unwrap();
    (media, sequence)
}

fn item(id: u64) -> Value {
    json!({"kind": "projectItem", "item": id})
}

#[test]
fn project_item_target_fills_source_open_and_the_binding_wins() {
    let mut s = session();
    let (media, sequence) = items(&s);
    map(&mut s, "Project", "source.open", Value::Null);
    for (i, id) in [media, sequence].into_iter().enumerate() {
        let reply = drag(&mut s, 10_000_000_000 + i as u64 * 1_000_000_000, "project.tree", &item(id));
        assert_eq!(reply["injected"]["feedback"]["status"], "dispatched", "{id}");
        assert_eq!(actions(&taken()), [("source.open".to_string(), json!({"item": id}))]);
        // the action runs as any other: the item opens in the Source Monitor, a sequence too
        s.execute("source.open", json!({"item": id})).unwrap();
        assert_eq!(s.state.source_item, Some(cfa4_project::ItemId(id)));
    }
    // the bin tabs and the other views name items the same way
    for (i, widget) in ["projectBin.2.icons", "projectBin.2.list", "project.freeform"].into_iter().enumerate() {
        drag(&mut s, 20_000_000_000 + i as u64 * 1_000_000_000, widget, &item(media));
        assert_eq!(actions(&taken()), [("source.open".to_string(), json!({"item": media}))], "{widget}");
    }
    // a binding with its own item (or clip) runs unchanged
    map(&mut s, "Project", "source.open", json!({"item": sequence}));
    drag(&mut s, 30_000_000_000, "project.tree", &item(media));
    assert_eq!(actions(&taken()), [("source.open".to_string(), json!({"item": sequence}))]);
}

#[test]
fn playhead_set_over_a_project_item_has_nothing_to_jump_to() {
    let mut s = session();
    let (media, _) = items(&s);
    map(&mut s, "Project", "playhead.set", Value::Null);
    let reply = drag(&mut s, 10_000_000_000, "project.tree", &item(media));
    assert_missing(&reply, NOTHING_TO_JUMP, "playhead.set over a project item");
}

#[test]
fn a_missing_project_item_dispatches_nothing() {
    let mut s = session();
    let (media, _) = items(&s);
    let bin = s.execute("file.newBin", json!({"name": "MG10"})).unwrap()["bin"].as_u64().unwrap();
    let doomed = s.execute("file.newBin", json!({"name": "Gone"})).unwrap()["bin"].as_u64().unwrap();
    let _ = doomed;
    map(&mut s, "Project", "source.open", Value::Null);
    // an item that is deleted before the stroke starts
    let gone =
        s.project.items.iter().filter(|(_, it)| matches!(it.kind, cfa4_project::ItemKind::Media(_))).map(|(id, _)| id.0).find(|id| *id != media).unwrap();
    s.execute("project.delete", json!({"items": [gone]})).unwrap();
    assert!(s.project.item(cfa4_project::ItemId(gone)).is_none());
    let mut t = 40_000_000_000u64;
    for target in [
        item(gone),
        // a bin id is not an item (the bin is no target, [DÖNTÉS 1, 9, t163u])
        item(bin),
        item(987_654_321),
        // nothing under the pointer (empty space, the Preview Area, a header)
        Value::Null,
        // other targets give no project item
        json!({"kind": "mediaAsset", "path": "/media/a.mov"}),
        json!({"kind": "timelineClip", "clip": 1}),
        json!({"kind": "effect", "effect": "gaussian_blur"}),
    ] {
        let reply = drag(&mut s, t, "project.tree", &target);
        assert_missing(&reply, NO_PROJECT_ITEM, &target.to_string());
        t += 1_000_000_000;
    }
    // the same through a combination
    s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": "source.open", "context": "Project"})).unwrap();
    sample(&mut s, json!({"op": "press", "code": 8, "tNs": t, "widget": "project.tree", "from": "editor", "target": item(gone)}));
    sample(&mut s, json!({"op": "press", "code": 16, "tNs": t + 10_000_000, "widget": "project.tree", "from": "editor"}));
    let up = sample(&mut s, json!({"op": "release", "code": 16, "tNs": t + 20_000_000, "widget": "project.tree", "from": "editor"}));
    sample(&mut s, json!({"op": "release", "code": 8, "tNs": t + 30_000_000, "widget": "project.tree", "from": "editor"}));
    assert_eq!(up["hudFrame"]["error"], NO_PROJECT_ITEM);
    assert!(actions(&taken()).is_empty(), "no surfaceAction from a combination either");
}

#[test]
fn hostile_project_item_targets_are_refused() {
    let mut s = session();
    for target in [
        json!({"kind": "projectItem"}),
        json!({"kind": "projectItem", "item": -1}),
        json!({"kind": "projectItem", "item": "1"}),
        json!({"kind": "projectItem", "item": 1.5}),
        json!({"kind": "projectItem", "item": null}),
        json!({"kind": "projectItem", "item": 1, "known": true}),
        json!({"kind": "projectItem", "item": 1, "bin": 2}),
        json!({"kind": "projectItem", "item": 1, "type": "sequence"}),
        json!({"kind": "projectItem", "item": 1, "path": "/media/a.mov"}),
        json!({"kind": "projectItem", "item": 1, "at": 0}),
        serde_json::from_str::<Value>(r#"{"kind": "projectItem", "item": 18446744073709551616}"#).unwrap(),
        json!({"kind": "projectObject", "item": 1}),
        json!({"kind": "bin", "bin": 1}),
        json!("projectItem"),
    ] {
        assert!(s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": target, "from": "editor"})).is_err(), "{target}");
    }
    for target in [item(0), item(u64::MAX)] {
        assert!(s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": target, "from": "editor"})).is_ok(), "{target}");
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "from": "editor"})).unwrap();
    }
    // Qt cannot hand in the project's answer: `known` comes only from the engine
    assert_eq!(read_target(Some(&item(1))).unwrap(), item(1));
    assert_eq!(resolve_target(&s, item(u64::MAX))["known"], false);
    let (media, _) = items(&s);
    assert_eq!(resolve_target(&s, item(media))["known"], true);
}

#[test]
fn source_open_is_the_one_new_v19_command() {
    let mut s = session();
    assert!(gesture_command_allowed("source.open"));
    // MG11 [DÖNTÉS 5] added `effects.toggleEnabled` (9 → 10)
    assert_eq!((crate::control_surfaces::GESTURE_TARGETED_COMMANDS.len(), crate::control_surfaces::GESTURE_FREE_COMMANDS.len()), (10, 5));
    assert!(crate::control_surfaces::GESTURE_TARGETED_COMMANDS.contains(&"source.open"));
    assert!(!crate::control_surfaces::GESTURE_FREE_COMMANDS.contains(&"source.open"));
    let rules = s.execute("surface.gesture.inspect", json!({})).unwrap()["commandRules"].clone();
    assert!(rules["targeted"].as_array().unwrap().iter().any(|c| c == "source.open"));
    // MG10 [DÖNTÉS 4, 6, t163u]: the project-changing Project panel commands, `sequence.open`,
    // `file.reveal` and `project.select` stay unbindable
    for command in [
        "project.delete",
        "project.moveToBin",
        "file.newSequence",
        "clip.rename",
        "project.renameBin",
        "project.matteColor",
        "project.setMarks",
        "sequence.open",
        "file.reveal",
        "project.select",
    ] {
        assert!(!gesture_command_allowed(command), "{command}");
        assert!(s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": command, "context": "global"})).is_err(), "{command}");
        assert!(s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": command, "context": "global"})).is_err(), "{command}");
    }
    assert!(s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "source.open", "context": "global"})).is_ok());
}

#[test]
fn project_item_targets_do_not_change_the_project() {
    let mut s = session();
    let (media, sequence) = items(&s);
    map(&mut s, "Project", "source.open", Value::Null);
    let history = s.execute("history.list", json!({})).unwrap();
    let project = serde_json::to_value(&s.project).unwrap();
    let mut t = 60_000_000_000u64;
    for target in [item(media), item(sequence), item(424_242), Value::Null] {
        drag(&mut s, t, "project.tree", &target);
        t += 1_000_000_000;
    }
    let sent = actions(&taken());
    assert_eq!(sent.len(), 2);
    // running what the gesture sent opens the items in the Source Monitor and leaves no undo step
    for (command, params) in sent {
        s.execute(&command, params).unwrap();
    }
    assert_eq!(s.execute("history.list", json!({})).unwrap(), history);
    assert_eq!(serde_json::to_value(&s.project).unwrap(), project);
}

#[test]
fn target_params_for_project_items() {
    let known = json!({"kind": "projectItem", "item": 7, "known": true});
    let gone = json!({"kind": "projectItem", "item": 7, "known": false});
    assert_eq!(target_params("source.open", Value::Null, &known), Ok(json!({"item": 7})));
    assert_eq!(target_params("source.open", json!({}), &known), Ok(json!({"item": 7})));
    assert_eq!(target_params("source.open", json!({"item": 3}), &known), Ok(json!({"item": 3})));
    assert_eq!(target_params("source.open", json!({"clip": 3}), &gone), Ok(json!({"clip": 3})));
    assert_eq!(target_params("source.open", Value::Null, &gone), Err(NO_PROJECT_ITEM));
    assert_eq!(target_params("source.open", Value::Null, &json!({"kind": "projectItem", "item": 7})), Err(NO_PROJECT_ITEM));
    assert_eq!(target_params("source.open", Value::Null, &Value::Null), Err(NO_PROJECT_ITEM));
    assert_eq!(target_params("source.open", Value::Null, &json!({"kind": "timelineClip", "clip": 2, "at": 0})), Err(NO_PROJECT_ITEM));
    assert_eq!(target_params("playhead.set", Value::Null, &known), Err(NOTHING_TO_JUMP));
    // other commands ignore the new kind
    assert_eq!(target_params("effects.apply", json!({"effect": "tint"}), &known), Ok(json!({"effect": "tint"})));
    assert_eq!(target_params("effects.apply", Value::Null, &known), Err(NO_EFFECT));
    assert_eq!(target_params("playback.toggle", Value::Null, &known), Ok(Value::Null));
    assert_eq!(target_params("window.panel.Project", Value::Null, &known), Ok(Value::Null));
}

fn sample(s: &mut Session, body: Value) -> Value {
    s.execute("surface.gesture.sample", body).unwrap()
}

fn ev(s: &Session, code: u16, down: bool, at: u64) -> Value {
    evdev_button(s, DEV, code, down, at, Some(2_000_000)).unwrap()
}

fn moves(s: &mut Session, t: u64) {
    for step in 1..=8u64 {
        sample(s, json!({"op": "move", "x": 15 * step, "y": 0, "tNs": t + 20_000_000 * step, "from": "window", "widget": "project.tree"}));
    }
}

/// MG7 path with the MG10 target: the evdev press takes the project item its Qt copy names.
#[test]
fn an_evdev_press_takes_the_project_item_of_its_qt_copy() {
    let mut s = session();
    let (media, sequence) = items(&s);
    assert!(evdev_set_device(DEV, true));
    evdev_present(&[(DEV.to_string(), false)]);
    s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
    sample(&mut s, json!({"op": "press", "code": 8, "tNs": 1_000_000_000u64}));
    ev(&s, SIDE, true, 1_003_000_000);
    sample(&mut s, json!({"op": "release", "code": 8, "tNs": 1_100_000_000u64}));
    ev(&s, SIDE, false, 1_100_000_000);
    s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
    s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
    map(&mut s, "Project", "source.open", Value::Null);
    let _ = taken();
    sample(&mut s, json!({"op": "activate", "from": "window"}));
    // evdev first: the absorbed copy hands over the item
    let t = 70_000_000_000u64;
    sample(&mut s, json!({"op": "move", "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "project.tree"}));
    ev(&s, SIDE, true, t + 1_000_000);
    let copy = sample(
        &mut s,
        json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 4_000_000, "from": "window", "widget": "project.tree", "target": item(media)}),
    );
    assert_eq!(copy["duplicate"], "absorbed");
    moves(&mut s, t + 4_000_000);
    sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 199_000_000, "from": "window", "widget": "project.tree"}));
    ev(&s, SIDE, false, t + 200_000_000);
    assert_eq!(actions(&taken()), [("source.open".to_string(), json!({"item": media}))]);
    // Qt first: the held copy's item goes with the evdev press
    let t = t + 1_000_000_000;
    let held =
        sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "project.tree", "target": item(sequence)}));
    assert_eq!(held["held"], true);
    ev(&s, SIDE, true, t + 5_000_000);
    moves(&mut s, t + 5_000_000);
    sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 199_000_000, "from": "window", "widget": "project.tree"}));
    ev(&s, SIDE, false, t + 200_000_000);
    assert_eq!(actions(&taken()), [("source.open".to_string(), json!({"item": sequence}))]);
}

/// MG10 F2 [DÖNTÉS 7, t163u]: the Project panel, its views and its bin tabs and windows are the
/// Project context; it is the sixth built-in profile row and offers `source.open` and
/// `window.panel.Project`. The Effects tree stays Effects (MG9 F3).
#[test]
fn the_project_panel_is_the_project_context() {
    for widget in [
        "panel.Project",
        "project.tree",
        "project.icons",
        "project.freeform",
        "project.freeformScroll",
        "project.search",
        "projectBin.3.list",
        "projectBin.3.icons",
        "projectBin.3.freeform",
        "projectBin.3.window",
    ] {
        assert_eq!(module_of(widget), Some("Project"), "{widget}");
    }
    for widget in ["panel.ProjectNotes", "projects.tree", "projectBin", "effects.search"] {
        assert_ne!(module_of(widget), Some("Project"), "{widget}");
    }
    assert_eq!(module_of("effects.tree"), Some("Effects"));
    assert_eq!(canonical_context("project"), "Project");
    assert_eq!(canonical_context("Project"), "Project");
    let mut s = session();
    let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
    let project = view["profiles"].as_array().unwrap().iter().find(|row| row["context"] == "Project").unwrap().clone();
    assert_eq!(
        project,
        json!({"context": "Project", "panel": "Project", "builtin": true, "mappings": [], "commands": ["source.open", "window.panel.Project"]})
    );
    // a mapping made with the lower-case name lands in the Project context
    map(&mut s, "project", "source.open", Value::Null);
    let (media, _) = items(&s);
    let reply = drag(&mut s, 10_000_000_000, "projectBin.3.icons", &item(media));
    assert_eq!(reply["activeContext"], "Project");
    assert_eq!(actions(&taken()), [("source.open".to_string(), json!({"item": media}))]);
    // a global binding does not run over the Project panel; elsewhere it still does
    s.execute("surface.gesture.map", json!({"op": "remove", "id": "direction.right", "context": "Project"})).unwrap();
    map(&mut s, "global", "playback.toggle", Value::Null);
    let over = drag(&mut s, 20_000_000_000, "project.tree", &item(media));
    assert_eq!(over["activeContext"], "Project");
    assert!(actions(&taken()).is_empty());
    let elsewhere = drag(&mut s, 30_000_000_000, "program.monitor", &Value::Null);
    assert_eq!(elsewhere["activeContext"], "global");
    assert_eq!(actions(&taken()).len(), 1);
}
