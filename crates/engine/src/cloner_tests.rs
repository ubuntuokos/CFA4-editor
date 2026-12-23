//! `motion.cloner`: copies on new tracks with their own Motion and Opacity, one undo step,
//! nothing changes when a request is refused.

use cfa4_project::{ClipId, ParamValue};
use serde_json::{Value, json};

use crate::Session;

fn demo() -> (Session, u64) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let id = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
    (s, id)
}

fn param(s: &Session, clip: u64, effect: &str, id: &str) -> ParamValue {
    let (_, it) = s.active_sequence().unwrap().find_item(ClipId(clip)).unwrap();
    it.effects.iter().find(|e| e.effect == effect).unwrap().params[id].value.clone()
}

#[test]
fn a_line_of_copies_each_on_a_new_track_with_its_own_position() {
    let (mut s, id) = demo();
    let tracks = s.active_sequence().unwrap().video_tracks.len();
    let r = s.execute("motion.cloner", json!({"clip": id, "count": 3, "step": [100, 50], "opacityStep": 0.5})).unwrap();
    let c: Vec<u64> = r["clips"].as_array().unwrap().iter().map(|v| v["clip"].as_u64().unwrap()).collect();
    assert_eq!(c.len(), 3);
    assert_eq!(c[0], id, "the original is copy 0");
    assert_eq!(s.active_sequence().unwrap().video_tracks.len(), tracks + 2);
    let (w, h) = {
        let q = s.active_sequence().unwrap();
        (q.settings.width as f64, q.settings.height as f64)
    };
    let pos = |k: usize| param(&s, c[k], "motion", "position").as_vec2().unwrap();
    assert_eq!(pos(2).x, w / 2.0 + 200.0);
    assert_eq!(pos(2).y, h / 2.0 + 100.0);
    assert_eq!(param(&s, c[2], "opacity", "opacity").as_f64().unwrap(), 25.0);
    assert!(s.active_sequence().unwrap().find_item(ClipId(c[1])).is_some());
}

#[test]
fn one_undo_step_takes_it_all_back() {
    let (mut s, id) = demo();
    let before = s.active_sequence().unwrap().video_tracks.len();
    s.execute("motion.cloner", json!({"clip": id, "count": 4, "layout": "circle", "radius": 200})).unwrap();
    s.undo();
    assert_eq!(s.active_sequence().unwrap().video_tracks.len(), before);
}

#[test]
fn the_effector_changes_only_the_copies_its_field_reaches() {
    let (mut s, id) = demo();
    let r =
        s.execute("motion.cloner", json!({"clip": id, "count": 3, "step": [0, 0], "effector": {"field": "index", "falloff": "step", "rotation": 30}})).unwrap();
    let c: Vec<u64> = r["clips"].as_array().unwrap().iter().map(|v| v["clip"].as_u64().unwrap()).collect();
    // index weights 0, 0.5, 1: the step falloff turns the last two
    assert_eq!(r["clips"][0]["rotation"].as_f64().unwrap(), 0.0);
    assert_eq!(param(&s, c[2], "motion", "rotation").as_f64().unwrap(), 30.0);
}

#[test]
fn a_delay_shifts_each_copy_in_time() {
    let (mut s, id) = demo();
    let t0 = s.active_sequence().unwrap().find_item(ClipId(id)).unwrap().1.start;
    let r = s.execute("motion.cloner", json!({"clip": id, "count": 3, "delay": 0.5})).unwrap();
    let c2 = r["clips"][2]["clip"].as_u64().unwrap();
    let t2 = s.active_sequence().unwrap().find_item(ClipId(c2)).unwrap().1.start;
    assert_eq!(t2.0 - t0.0, cfa4_time::TICKS_PER_SECOND);
}

#[test]
fn a_refused_request_changes_nothing() {
    let (mut s, id) = demo();
    let before = s.active_sequence().unwrap().video_tracks.len();
    let bad: Vec<Value> = vec![
        json!({"clip": id, "count": 0}),
        json!({"clip": id, "count": 65}),
        json!({"clip": id, "layout": "spiral"}),
        json!({"clip": id, "step": [1e300, 0], "count": 2}),
        json!({"clip": id, "step": "x"}),
        json!({"clip": id, "opacityStep": -1, "count": 2}),
        json!({"clip": id, "opacityStep": "x"}),
        json!({"clip": id, "delay": -1}),
        json!({"clip": id, "effector": {"field": "radial", "inner": 10, "outer": 1}}),
        json!({"clip": id, "effector": {"falloff": "wavy"}}),
        json!({"clip": 999_999_999}),
        json!({"clips": [id, id]}),
    ];
    for p in bad {
        assert!(s.execute("motion.cloner", p.clone()).is_err(), "{p}");
    }
    assert_eq!(s.active_sequence().unwrap().video_tracks.len(), before);
}
