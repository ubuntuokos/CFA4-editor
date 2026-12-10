// SPDX-License-Identifier: GPL-3.0-or-later
//! MG11 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`). F1 ([DÖNTÉS 7], István,
//! 2026-12-10): the area trigger is general on the engine side, so an area combination made in the
//! Project context is handed to the panel over the Project panel's List and Icon views (on the
//! panel and on a bin tab), and runs no command; the Qt side applies it to the view's selection. A
//! child of `gesture_ui`; the helpers mirror `mg10_tests`. F3 ([DÖNTÉS 10, 11, 12]): the Text panel
//! is the Text context, and its caption and graphics rows are `caption` / `timelineClip` targets.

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
    // the V-19 lists are unchanged by F3
    assert_eq!(view["commandRules"]["targeted"].as_array().unwrap().len(), 9);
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
