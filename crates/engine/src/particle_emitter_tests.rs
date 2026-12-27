//! `motion.particles`: the effect appears with the given numbers, one undo step, hostile input is
//! refused without any change.

use cfa4_project::{ClipId, ParamValue};
use serde_json::{Value, json};

use crate::Session;

fn demo() -> (Session, u64) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let id = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
    (s, id)
}

fn param(s: &Session, clip: u64, id: &str) -> Option<ParamValue> {
    let (_, it) = s.active_sequence().unwrap().find_item(ClipId(clip)).unwrap();
    it.effects.iter().find(|e| e.effect == "particles").map(|e| e.params[id].value.clone())
}

#[test]
fn adds_the_effect_with_the_given_numbers() {
    let (mut s, id) = demo();
    assert!(param(&s, id, "rate").is_none());
    let r = s
        .execute(
            "motion.particles",
            json!({"clip": id, "rate": 120, "life": 3, "gravity": -50, "wind": 25, "sizeEnd": 0, "shape": "point", "endColor": [0, 0, 1, 1], "seed": 9}),
        )
        .unwrap();
    assert_eq!(r["effect"], "particles");
    assert_eq!(param(&s, id, "rate"), Some(ParamValue::Float(120.0)));
    assert_eq!(param(&s, id, "gravity"), Some(ParamValue::Float(-50.0)));
    assert_eq!(param(&s, id, "wind"), Some(ParamValue::Float(25.0)));
    assert_eq!(param(&s, id, "shape"), Some(ParamValue::Choice(1)));
    assert_eq!(param(&s, id, "color_end"), Some(ParamValue::Color([0.0, 0.0, 1.0, 1.0])));
    assert_eq!(param(&s, id, "use_end_color"), Some(ParamValue::Bool(true)));
    // numbers that were not given keep the effect's default
    assert_eq!(param(&s, id, "speed"), Some(ParamValue::Float(300.0)));
}

#[test]
fn a_second_run_changes_only_what_it_names() {
    let (mut s, id) = demo();
    s.execute("motion.particles", json!({"clip": id, "rate": 80, "life": 4})).unwrap();
    s.execute("motion.particles", json!({"clip": id, "rate": 10})).unwrap();
    assert_eq!(param(&s, id, "rate"), Some(ParamValue::Float(10.0)));
    assert_eq!(param(&s, id, "life"), Some(ParamValue::Float(4.0)));
    let n = s.active_sequence().unwrap().find_item(ClipId(id)).unwrap().1.effects.iter().filter(|e| e.effect == "particles").count();
    assert_eq!(n, 1, "one effect, not one per run");
}

#[test]
fn one_undo_step_takes_it_back() {
    let (mut s, id) = demo();
    s.execute("motion.particles", json!({"clip": id, "rate": 80})).unwrap();
    s.undo();
    assert!(param(&s, id, "rate").is_none());
    s.redo();
    assert_eq!(param(&s, id, "rate"), Some(ParamValue::Float(80.0)));
}

#[test]
fn a_refused_request_changes_nothing() {
    let (mut s, id) = demo();
    let bad: Vec<Value> = vec![
        json!({"clip": id, "rate": -1}),
        json!({"clip": id, "rate": 501}),
        json!({"clip": id, "rate": "fast"}),
        json!({"clip": id, "rate": 1e300}),
        json!({"clip": id, "life": 0}),
        json!({"clip": id, "spread": 361}),
        json!({"clip": id, "size": 1e9}),
        json!({"clip": id, "gravity": null, "wind": 1e9}),
        json!({"clip": id, "emitter": [1e12, 0]}),
        json!({"clip": id, "emitter": [1]}),
        json!({"clip": id, "emitter": "centre"}),
        json!({"clip": id, "shape": "cube"}),
        json!({"clip": id, "shape": 3}),
        json!({"clip": id, "color": [2, 0, 0, 1]}),
        json!({"clip": id, "color": [0, 0, 0]}),
        json!({"clip": id, "endColor": "red"}),
        json!({"clip": id, "fade": "yes"}),
        json!({"clip": 999_999_999}),
        json!({"clips": [id, id]}),
    ];
    for p in bad {
        assert!(s.execute("motion.particles", p.clone()).is_err(), "{p}");
    }
    assert!(param(&s, id, "rate").is_none(), "nothing was added");
}
