//! CFA4-BUI-ADAPTATION-001 N1: a drag is one undo step, and `history.cancelGesture` takes it back.

use super::*;
use serde_json::{Value, json};

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn volume(s: &Session) -> f64 {
    s.active_sequence().unwrap().audio_tracks[0].volume_db
}

fn drag(s: &mut Session, value: f64, begin: bool) {
    s.execute("mixer.setValue", json!({"strip": "A1", "lane": "volume", "value": value, "merge": "g1", "begin": begin})).unwrap();
}

fn cancel(s: &mut Session, key: &str) -> Value {
    s.execute("history.cancelGesture", json!({"key": key})).unwrap()
}

#[test]
fn a_mixer_drag_is_one_undo_step() {
    let mut s = demo();
    let steps = s.history.undo.len();
    drag(&mut s, -1.0, true);
    drag(&mut s, -2.0, false);
    drag(&mut s, -3.0, false);
    assert_eq!(s.history.undo.len(), steps + 1);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(volume(&s), 0.0);
}

#[test]
fn a_new_drag_starts_a_new_step() {
    let mut s = demo();
    let steps = s.history.undo.len();
    drag(&mut s, -1.0, true);
    drag(&mut s, -2.0, true);
    assert_eq!(s.history.undo.len(), steps + 2);
}

#[test]
fn cancelling_a_drag_leaves_no_history() {
    let mut s = demo();
    let steps = s.history.undo.len();
    drag(&mut s, -1.0, true);
    drag(&mut s, -2.0, false);
    assert_eq!(cancel(&mut s, "g1"), json!({"cancelled": 1}));
    assert_eq!(volume(&s), 0.0);
    assert_eq!(s.history.undo.len(), steps);
    assert!(s.history.redo.is_empty());
    assert_eq!(cancel(&mut s, "g1"), json!({"cancelled": 0}), "a gesture is cancelled once");
}

#[test]
fn cancel_never_takes_back_another_edit() {
    let mut s = demo();
    s.execute("mixer.setValue", json!({"strip": "A1", "lane": "volume", "value": -6.0})).unwrap();
    assert_eq!(cancel(&mut s, "g1"), json!({"cancelled": 0}), "a drag that changed nothing");
    drag(&mut s, -1.0, true);
    s.execute("mixer.setValue", json!({"strip": "A1", "lane": "volume", "value": -9.0})).unwrap();
    assert_eq!(cancel(&mut s, "g1"), json!({"cancelled": 0}), "another edit came in between");
    assert_eq!(volume(&s), -9.0);
    drag(&mut s, -2.0, true);
    assert_eq!(cancel(&mut s, "other"), json!({"cancelled": 0}), "another gesture's key");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(cancel(&mut s, "g1"), json!({"cancelled": 0}), "undone already");
    assert_eq!(volume(&s), -9.0);
}

#[test]
fn graphic_timing_drags_are_one_step_and_can_be_cancelled() {
    for (id, field) in [("graphics.setRoll", "prerollFrames"), ("graphics.setResponsiveTime", "introFrames")] {
        let mut s = demo();
        let clip = s.execute("graphics.newText", json!({"text": "x"})).unwrap()["clip"].as_u64().unwrap();
        let steps = s.history.undo.len();
        for (i, begin) in [(1, true), (2, false), (3, false)] {
            let mut p = json!({"clip": clip, "merge": "t1", "begin": begin});
            p[field] = json!(i);
            s.execute(id, p).unwrap();
        }
        assert_eq!(s.history.undo.len(), steps + 1, "{id}");
        assert_eq!(cancel(&mut s, "t1"), json!({"cancelled": 1}), "{id}");
        assert_eq!(s.history.undo.len(), steps, "{id}");
    }
}

#[test]
fn string_keyed_layer_and_transition_drags_can_be_cancelled() {
    let mut s = demo();
    let clip = s.execute("graphics.newText", json!({"text": "xyz"})).unwrap()["clip"].as_u64().unwrap();
    let drags = [
        ("graphics.set", json!({"clip": clip, "layer": 0, "props": {"opacity": 50}}), json!({"clip": clip, "layer": 0, "props": {"opacity": 40}})),
        (
            "graphics.setCharStyle",
            json!({"clip": clip, "layer": 0, "start": 0, "end": 2, "style": {"size": 50}}),
            json!({"clip": clip, "layer": 0, "start": 0, "end": 2, "style": {"size": 60}}),
        ),
        (
            "effects.setParam",
            json!({"clip": clip, "effect": "motion", "param": "scale", "value": 90}),
            json!({"clip": clip, "effect": "motion", "param": "scale", "value": 80}),
        ),
        ("sequence.setTransition", json!({"transition": 900_003, "frames": 10}), json!({"transition": 900_003, "frames": 12})),
    ];
    for (id, first, second) in drags {
        let steps = s.history.undo.len();
        for (mut p, begin) in [(first, true), (second, false)] {
            p["merge"] = json!("k");
            p["begin"] = json!(begin);
            s.execute(id, p).unwrap();
        }
        assert_eq!(s.history.undo.len(), steps + 1, "{id}");
        assert_eq!(cancel(&mut s, "k"), json!({"cancelled": 1}), "{id}");
        assert_eq!(s.history.undo.len(), steps, "{id}");
    }
}

#[test]
fn gradient_stops_are_checked_sorted_saved_and_cancellable() {
    let mut s = demo();
    s.execute("graphics.newRectangle", json!({})).unwrap();
    let stops = |s: &mut Session| s.execute("graphics.describe", json!({})).unwrap().to_string();
    let steps = s.history.undo.len();
    let three = json!([[1.0, 0.0, 0.0, 1.0, 1.0], [0.0, 1.0, 0.0, 0.0, 1.0], [0.25, 0.0, 1.0, 0.0, 0.5]]);
    let set = |s: &mut Session, v: &Value, begin: bool| s.execute("graphics.set", json!({"props": {"gradient_stops": v}, "merge": "g-stops", "begin": begin}));
    set(&mut s, &three, true).unwrap();
    set(&mut s, &three, false).unwrap();
    assert_eq!(s.history.undo.len(), steps + 1);
    assert!(stops(&mut s).contains("[[0.0,1.0,0.0,0.0,1.0],[0.25,0.0,1.0,0.0,0.5],[1.0,0.0,0.0,1.0,1.0]]"), "sorted by position");

    let saved = cfa4_format::encode(&s.project, false);
    let loaded = cfa4_format::decode(&saved).unwrap();
    assert_eq!(serde_json::to_value(&loaded.project).unwrap(), serde_json::to_value(&s.project).unwrap());

    // a v33 file has no stops: it loads with the plain two-colour ramp
    let mut old: Value = serde_json::from_slice(&saved).unwrap();
    old["schema_version"] = json!(33);
    fn drop_stops(v: &mut Value) {
        match v {
            Value::Object(map) => {
                map.remove("gradient_stops");
                map.values_mut().for_each(drop_stops);
            }
            Value::Array(list) => list.iter_mut().for_each(drop_stops),
            _ => {}
        }
    }
    drop_stops(&mut old);
    let old = cfa4_format::decode(&serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(old.migrated());
    assert!(!serde_json::to_string(&old.project).unwrap().contains("gradient_stops"));

    let too_many: Vec<[f32; 5]> = (0..33).map(|_| [0.0; 5]).collect();
    for bad in [
        json!([[0.0, 0.0, 0.0, 0.0, 1.0]]),
        json!([[0.0, 0.0], [1.0, 1.0]]),
        json!([[0.0, 0.0, 0.0, 0.0, 2.0], [1.0, 0.0, 0.0, 0.0, 1.0]]),
        json!(too_many),
        json!("red"),
    ] {
        assert!(set(&mut s, &bad, true).is_err(), "{bad}");
    }
    assert_eq!(cancel(&mut s, "g-stops"), json!({"cancelled": 1}));
    assert_eq!(s.history.undo.len(), steps);
}
