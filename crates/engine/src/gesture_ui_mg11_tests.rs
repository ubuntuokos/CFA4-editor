// SPDX-License-Identifier: GPL-3.0-or-later
//! MG11 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`). F1 ([DÖNTÉS 7], István,
//! 2026-12-10): the area trigger is general on the engine side, so an area combination made in the
//! Project context is handed to the panel over the Project panel's List and Icon views (on the
//! panel and on a bin tab), and runs no command; the Qt side applies it to the view's selection. A
//! child of `gesture_ui`; the helpers mirror `mg10_tests`. F3 ([DÖNTÉS 10, 11, 12]): the Text panel
//! is the Text context, and its caption and graphics rows are `caption` / `timelineClip` targets. F4
//! ([DÖNTÉS 4, 5]): an Effect Controls header is an `appliedEffect` target for `effects.toggleEnabled`.

use super::*;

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

fn actions(events: &[Value]) -> Vec<String> {
    events.iter().filter(|event| event["event"] == "surfaceAction").map(|event| event["command"].as_str().unwrap_or("").to_string()).collect()
}

/// A diagonal stroke of the first side button over `widget`; the release reply.
fn drag(s: &mut Session, t: u64, widget: &str) -> Value {
    s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "x": 10, "y": 20, "tNs": t, "widget": widget, "from": "editor"})).unwrap();
    for step in 1..=3u64 {
        s.execute(
            "surface.gesture.sample",
            json!({"op": "move", "x": 10 + 40 * step, "y": 20 + 30 * step, "tNs": t + 40_000_000 * step, "widget": widget, "from": "editor"}),
        )
        .unwrap();
    }
    s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "x": 130, "y": 110, "tNs": t + 200_000_000, "widget": widget, "from": "editor"}))
        .unwrap()
}

#[test]
fn an_area_drag_over_the_project_list_is_handed_to_the_panel() {
    let mut s = session();
    // a gesture mapped in the same context loses to the area, as in the Media Browser (MG5)
    s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "source.open", "context": "Project"})).unwrap();
    s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [3], "area": "select", "context": "Project"})).unwrap();
    let _ = taken();
    let mut t = 80_000_000_000u64;
    for widget in ["project.tree", "project.icons", "projectBin.2.list", "projectBin.2.icons"] {
        let done = drag(&mut s, t, widget);
        assert_eq!(done["area"], json!({"op": "select", "context": "Project", "from": [10, 20], "to": [130, 110]}), "{widget}");
        assert!(done.get("injected").is_none(), "{widget}");
        assert!(actions(&taken()).is_empty(), "{widget}: an area runs no command");
        t += 1_000_000_000;
    }
}

#[test]
fn a_media_browser_area_is_not_a_project_area() {
    let mut s = session();
    s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [3], "area": "add", "context": "MediaBrowser"})).unwrap();
    let _ = taken();
    let t = 90_000_000_000u64;
    let over_project = drag(&mut s, t, "project.tree");
    assert!(over_project.get("area").is_none(), "the area is bound in the Media Browser only");
    let over_browser = drag(&mut s, t + 1_000_000_000, "mediaBrowser.thumbnails");
    assert_eq!(over_browser["area"]["op"], "add");
    assert_eq!(over_browser["area"]["context"], "MediaBrowser");
    // the same combination in both contexts is two rows, each handed over in its own context
    s.execute("surface.gesture.combo", json!({"op": "set", "trigger": "area", "roles": [3], "area": "deselect", "context": "Project"})).unwrap();
    let both = drag(&mut s, t + 2_000_000_000, "project.icons");
    assert_eq!(both["area"]["op"], "deselect");
    assert_eq!(both["area"]["context"], "Project");
    assert!(actions(&taken()).is_empty());
}

// ---- F3 ([DÖNTÉS 10, 11, 12], István, 2026-12-10): the Text context ----

/// A rightward stroke of the first side button that starts over `target`; the release reply.
fn stroke(s: &mut Session, t: u64, widget: &str, target: &Value) -> Value {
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

fn surface_actions(events: &[Value]) -> Vec<(String, Value)> {
    events
        .iter()
        .filter(|event| event["event"] == "surfaceAction")
        .map(|event| (event["command"].as_str().unwrap_or("").to_string(), event["params"].clone()))
        .collect()
}

/// The Text panel and its tabs, lists and fields are the Text context; it is the seventh built-in
/// profile row and offers `playhead.set` and `window.panel.Text` (no new V-19 command).
#[test]
fn the_text_panel_is_the_text_context() {
    for widget in ["panel.Text", "text.tabs", "text.captions.list", "text.graphics.list", "text.transcript.words", "text.graphics.search"] {
        assert_eq!(module_of(widget), Some("Text"), "{widget}");
    }
    for widget in ["panel.TextToSpeech", "textToSpeech.voice", "texts.list", "text", "timeline.canvas"] {
        assert_ne!(module_of(widget), Some("Text"), "{widget}");
    }
    assert_eq!(module_of("project.tree"), Some("Project"));
    assert_eq!(canonical_context("text"), "Text");
    assert_eq!(canonical_context("Text"), "Text");
    let mut s = session();
    let view = s.execute("surface.gesture.inspect", json!({})).unwrap();
    let rows = view["profiles"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[6], json!({"context": "Text", "panel": "Text", "builtin": true, "mappings": [], "commands": ["playhead.set", "window.panel.Text"]}));
    for command in TEXT_COMMANDS {
        assert!(gesture_command_allowed(command), "{command}");
    }
    // F3 adds no V-19 command; F4 [DÖNTÉS 5] adds `effects.toggleEnabled` (9 → 10)
    assert_eq!(view["commandRules"]["targeted"].as_array().unwrap().len(), 10);
    assert_eq!(view["commandRules"]["free"].as_array().unwrap().len(), 5);
    // a mapping made with the lower-case name lands in the Text context
    s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playhead.set", "context": "text"})).unwrap();
    let reply = stroke(&mut s, 10_000_000_000, "text.captions.list", &Value::Null);
    assert_eq!(reply["activeContext"], "Text");
}

#[test]
fn caption_and_graphics_rows_in_the_text_context_jump_the_playhead() {
    let mut s = session();
    let caption = s.execute("captions.add", json!({"text": "One", "seconds": 2.0})).unwrap()["caption"].as_u64().unwrap();
    let title = s.execute("graphics.newText", json!({"text": "HELLO", "position": [960, 540], "seconds": 4.0})).unwrap()["clip"].as_u64().unwrap();
    s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playhead.set", "context": "Text"})).unwrap();
    let _ = taken();
    let caption_start = s.active_sequence().unwrap().find_caption(cfa4_project::ClipId(caption)).unwrap().1.start.0;
    let reply = stroke(&mut s, 20_000_000_000, "text.captions.list", &json!({"kind": "caption", "caption": caption}));
    assert_eq!(reply["activeContext"], "Text");
    assert_eq!(surface_actions(&taken()), [("playhead.set".to_string(), json!({"time": caption_start}))]);
    let title_start = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(title)).unwrap().1.start.0;
    let reply = stroke(&mut s, 21_000_000_000, "text.graphics.list", &json!({"kind": "timelineClip", "clip": title}));
    assert_eq!(reply["activeContext"], "Text");
    assert_eq!(surface_actions(&taken()), [("playhead.set".to_string(), json!({"time": title_start}))]);
    // no row under the pointer (the Transcript, a header, empty space) and a deleted caption:
    // nothing to jump to, no command
    s.execute("captions.delete", json!({"captions": [caption]})).unwrap();
    let _ = taken();
    let mut t = 22_000_000_000u64;
    for (widget, target) in [
        ("text.transcript.words", Value::Null),
        ("text.captions.list", Value::Null),
        ("text.captions.list", json!({"kind": "caption", "caption": caption})),
        ("text.graphics.list", json!({"kind": "timelineClip", "clip": 987_654})),
    ] {
        let reply = stroke(&mut s, t, widget, &target);
        assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET, "{widget} {target}");
        assert_eq!(reply["hudFrame"]["error"], NOTHING_TO_JUMP, "{widget} {target}");
        assert!(surface_actions(&taken()).is_empty(), "{widget} {target}");
        t += 1_000_000_000;
    }
}

#[test]
fn a_global_binding_does_not_run_over_the_text_panel() {
    let mut s = session();
    s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "playback.toggle", "context": "global"})).unwrap();
    let _ = taken();
    let over = stroke(&mut s, 40_000_000_000, "text.captions.list", &Value::Null);
    assert_eq!(over["activeContext"], "Text");
    assert!(surface_actions(&taken()).is_empty());
    let elsewhere = stroke(&mut s, 41_000_000_000, "program.monitor", &Value::Null);
    assert_eq!(elsewhere["activeContext"], "global");
    assert_eq!(surface_actions(&taken()).len(), 1);
}

// ---- F4 ([DÖNTÉS 4, 5], István, 2026-12-10): the applied effect (Effect Controls header) ----

/// The first video clip of the demo project with Gaussian Blur applied: (clip, the blur's index,
/// the index of an intrinsic effect on it).
fn clip_with_blur(s: &mut Session) -> (u64, usize, Option<usize>) {
    let clip = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
    s.execute("effects.apply", json!({"clips": [clip], "effect": "gaussian_blur"})).unwrap();
    let (_, item) = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap();
    let blur = item.effects.iter().position(|e| e.effect == "gaussian_blur").unwrap();
    let intrinsic = item.effects.iter().position(|e| e.def().is_some_and(|d| d.intrinsic));
    (clip, blur, intrinsic)
}

fn effect_id(s: &Session, clip: u64, index: usize) -> String {
    s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.effects[index].effect.clone()
}

fn enabled(s: &Session, clip: u64, index: usize) -> bool {
    s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.effects[index].enabled
}

fn applied(clip: u64, index: usize, effect: &str) -> Value {
    json!({"kind": "appliedEffect", "clip": clip, "index": index, "effect": effect})
}

#[test]
fn hostile_applied_effect_targets_are_refused() {
    for target in [
        json!({"kind": "appliedEffect"}),
        json!({"kind": "appliedEffect", "index": 0, "effect": "gaussian_blur"}),
        json!({"kind": "appliedEffect", "clip": 1, "effect": "gaussian_blur"}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 0}),
        json!({"kind": "appliedEffect", "clip": -1, "index": 0, "effect": "gaussian_blur"}),
        json!({"kind": "appliedEffect", "clip": "1", "index": 0, "effect": "gaussian_blur"}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 4_097, "effect": "gaussian_blur"}),
        json!({"kind": "appliedEffect", "clip": 1, "index": -1, "effect": "gaussian_blur"}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 1.5, "effect": "gaussian_blur"}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 0, "effect": 7}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 0, "effect": ""}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 0, "effect": "a b"}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 0, "effect": "x".repeat(65)}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 0, "effect": "gaussian_blur", "at": 0}),
        json!({"kind": "appliedEffect", "clip": 1, "index": 0, "effect": "gaussian_blur", "enabled": true}),
    ] {
        assert!(read_target(Some(&target)).is_err(), "{target}");
    }
    assert_eq!(
        read_target(Some(&json!({"kind": "appliedEffect", "clip": 1, "index": 4_096, "effect": "gaussian_blur"}))).unwrap(),
        json!({"kind": "appliedEffect", "clip": 1, "index": 4_096, "effect": "gaussian_blur"})
    );
}

#[test]
fn an_applied_effect_fills_toggle_enabled_and_is_one_undo_step() {
    let mut s = session();
    let (clip, blur, intrinsic) = clip_with_blur(&mut s);
    s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "effects.toggleEnabled", "context": "Effects"})).unwrap();
    let _ = taken();
    assert!(enabled(&s, clip, blur));
    let reply = stroke(&mut s, 50_000_000_000, &format!("effectControls.{blur}"), &applied(clip, blur, "gaussian_blur"));
    assert_eq!(reply["activeContext"], "Effects");
    let sent = surface_actions(&taken());
    assert_eq!(sent, [("effects.toggleEnabled".to_string(), json!({"clip": clip, "index": blur}))]);
    // the gesture itself changes nothing; the command it hands over is one undo step
    assert!(enabled(&s, clip, blur));
    let before = s.history.undo.len();
    s.execute(&sent[0].0, sent[0].1.clone()).unwrap();
    assert!(!enabled(&s, clip, blur));
    let after = s.history.undo.len();
    assert_eq!(after, before + 1, "one undo step");
    s.execute("edit.undo", json!({})).unwrap();
    assert!(enabled(&s, clip, blur));
    // an intrinsic effect (Motion, Opacity …) has its "fx" switch too, and the engine toggles it
    let fixed = intrinsic.expect("the demo clip has its intrinsic effects");
    let id = effect_id(&s, clip, fixed);
    stroke(&mut s, 51_000_000_000, &format!("effectControls.{fixed}"), &applied(clip, fixed, &id));
    let sent = surface_actions(&taken());
    assert_eq!(sent, [("effects.toggleEnabled".to_string(), json!({"clip": clip, "index": fixed}))]);
    let was = enabled(&s, clip, fixed);
    s.execute(&sent[0].0, sent[0].1.clone()).unwrap();
    assert_eq!(enabled(&s, clip, fixed), !was, "the engine switches an intrinsic effect");
}

#[test]
fn a_stale_or_missing_applied_effect_dispatches_nothing() {
    let mut s = session();
    let (clip, blur, _) = clip_with_blur(&mut s);
    s.execute("effects.apply", json!({"clips": [clip], "effect": "gaussian_blur"})).unwrap();
    s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": "effects.toggleEnabled", "context": "Effects"})).unwrap();
    let _ = taken();
    let len = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.effects.len();
    let mut t = 60_000_000_000u64;
    for target in [
        // the effect id does not match the effect at the index
        applied(clip, blur, "no_such_effect"),
        // no such index, no such clip
        applied(clip, len, "gaussian_blur"),
        applied(clip, 4_096, "gaussian_blur"),
        applied(987_654, 0, "gaussian_blur"),
        // nothing under the pointer, another object
        Value::Null,
        json!({"kind": "timelineClip", "clip": clip}),
        json!({"kind": "effect", "effect": "gaussian_blur"}),
    ] {
        let reply = stroke(&mut s, t, "effectControls.0", &target);
        assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET, "{target}");
        assert_eq!(reply["injected"]["feedback"]["reason"], NO_APPLIED_EFFECT, "{target}");
        assert_eq!(reply["hudFrame"]["error"], NO_APPLIED_EFFECT, "{target}");
        assert!(surface_actions(&taken()).is_empty(), "{target}");
        t += 1_000_000_000;
    }
    // an effect removed before the stroke shifts the next one down: the old header is stale
    let second =
        s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.effects.iter().rposition(|e| e.effect == "gaussian_blur").unwrap();
    assert_ne!(second, blur);
    s.execute("effects.remove", json!({"clip": clip, "index": blur})).unwrap();
    let id_now = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.effects.get(second).map(|e| e.effect.clone());
    if id_now.as_deref() != Some("gaussian_blur") {
        let reply = stroke(&mut s, t, "effectControls.0", &applied(clip, second, "gaussian_blur"));
        assert_eq!(reply["hudFrame"]["error"], NO_APPLIED_EFFECT);
        assert!(surface_actions(&taken()).is_empty());
    }
}

#[test]
fn target_params_for_applied_effects() {
    let known = json!({"kind": "appliedEffect", "clip": 42, "index": 2, "effect": "gaussian_blur", "known": true});
    let stale = json!({"kind": "appliedEffect", "clip": 42, "index": 2, "effect": "gaussian_blur", "known": false});
    assert_eq!(target_params("effects.toggleEnabled", Value::Null, &known), Ok(json!({"clip": 42, "index": 2})));
    assert_eq!(target_params("effects.toggleEnabled", json!({"enabled": false}), &known), Ok(json!({"enabled": false, "clip": 42, "index": 2})));
    // a binding that names its effects keeps them; one that names its clip runs unchanged
    assert_eq!(target_params("effects.toggleEnabled", json!({"effect": "gaussian_blur"}), &known), Ok(json!({"effect": "gaussian_blur", "clip": 42})));
    assert_eq!(target_params("effects.toggleEnabled", json!({"clip": 7, "index": 0}), &known), Ok(json!({"clip": 7, "index": 0})));
    assert_eq!(target_params("effects.toggleEnabled", json!({"clip": 7}), &Value::Null), Ok(json!({"clip": 7})));
    assert_eq!(target_params("effects.toggleEnabled", Value::Null, &stale), Err(NO_APPLIED_EFFECT));
    assert_eq!(target_params("effects.toggleEnabled", Value::Null, &Value::Null), Err(NO_APPLIED_EFFECT));
    assert_eq!(target_params("effects.toggleEnabled", Value::Null, &json!({"kind": "timelineClip", "clip": 42})), Err(NO_APPLIED_EFFECT));
    // [DÖNTÉS 5]: effects.remove takes nothing from an applied effect (no index for the destructive path)
    assert_eq!(target_params("effects.remove", Value::Null, &known), Ok(Value::Null));
    assert_eq!(target_params("effects.remove", json!({"clip": 42}), &known), Ok(json!({"clip": 42})));
    assert_eq!(target_params("effects.apply", Value::Null, &known), Err(NO_EFFECT));
    assert_eq!(target_params("playhead.set", Value::Null, &known), Err(NOTHING_TO_JUMP));
}

#[test]
fn toggle_enabled_is_the_one_new_v19_command() {
    let mut s = session();
    assert!(gesture_command_allowed("effects.toggleEnabled"));
    assert_eq!((crate::control_surfaces::GESTURE_TARGETED_COMMANDS.len(), crate::control_surfaces::GESTURE_FREE_COMMANDS.len()), (10, 5));
    assert!(crate::control_surfaces::GESTURE_TARGETED_COMMANDS.contains(&"effects.toggleEnabled"));
    let rules = s.execute("surface.gesture.inspect", json!({})).unwrap()["commandRules"].clone();
    assert!(rules["targeted"].as_array().unwrap().iter().any(|c| c == "effects.toggleEnabled"));
    for command in ["effects.reset", "effects.setParam", "effects.select", "effects.resetParam", "project.delete"] {
        assert!(!gesture_command_allowed(command), "{command}");
        assert!(
            s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": command, "context": "Effects"})).is_err(),
            "{command}"
        );
    }
}
