// SPDX-License-Identifier: GPL-3.0-or-later
//! MG11 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`). F1 ([DÖNTÉS 7], István,
//! 2026-12-10): the area trigger is general on the engine side, so an area combination made in the
//! Project context is handed to the panel over the Project panel's List and Icon views (on the
//! panel and on a bin tab), and runs no command; the Qt side applies it to the view's selection. A
//! child of `gesture_ui`; the helpers mirror `mg10_tests`.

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
