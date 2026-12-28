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
        json!({"clip": id, "layout": "helix"}),
        json!({"clip": id, "layout": "spiral", "turns": 1e9}),
        json!({"clip": id, "layout": "spiral", "radius": 1e300}),
        json!({"clip": id, "layout": "scatter", "extent": [-5, 5]}),
        json!({"clip": id, "layout": "scatter", "seed": -1}),
        json!({"clip": id, "layout": "scatter", "seed": "x"}),
        json!({"clip": id, "order": "sideways"}),
        json!({"clip": id, "effector": {"keys": []}}),
        json!({"clip": id, "effector": {"keys": "x"}}),
        json!({"clip": id, "effector": {"keys": [{"strength": 1}]}}),
        json!({"clip": id, "effector": {"keys": [{"time": -1}]}}),
        json!({"clip": id, "effector": {"keys": [{"time": 1}, {"time": 1}]}}),
        json!({"clip": id, "effector": {"keys": [{"time": 2}, {"time": 1}]}}),
        json!({"clip": id, "effector": {"keys": [{"time": 1, "falloffMix": 2}]}}),
        json!({"clip": id, "effector": {"keys": [{"time": 1, "strength": "x"}]}}),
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

fn positions(s: &Session, clips: &[u64]) -> Vec<(f64, f64)> {
    clips
        .iter()
        .map(|c| {
            let v = param(s, *c, "motion", "position").as_vec2().unwrap();
            (v.x, v.y)
        })
        .collect()
}

fn clip_ids(r: &Value) -> Vec<u64> {
    r["clips"].as_array().unwrap().iter().map(|v| v["clip"].as_u64().unwrap()).collect()
}

#[test]
fn a_spiral_winds_outwards_round_the_frame_centre() {
    let (mut s, id) = demo();
    let r = s.execute("motion.cloner", json!({"clip": id, "count": 5, "layout": "spiral", "innerRadius": 10, "radius": 50, "turns": 1})).unwrap();
    let c = clip_ids(&r);
    let (w, h) = {
        let q = s.active_sequence().unwrap();
        (q.settings.width as f64, q.settings.height as f64)
    };
    let p = positions(&s, &c);
    assert!((p[0].0 - (w / 2.0 + 10.0)).abs() < 1e-9 && (p[0].1 - h / 2.0).abs() < 1e-9);
    assert!((p[4].0 - (w / 2.0 + 50.0)).abs() < 1e-9 && (p[4].1 - h / 2.0).abs() < 1e-6);
    let rad = |i: usize| ((p[i].0 - w / 2.0).powi(2) + (p[i].1 - h / 2.0).powi(2)).sqrt();
    assert!(rad(1) > rad(0) && rad(2) > rad(1) && rad(3) > rad(2));
}

#[test]
fn a_scatter_repeats_with_its_seed_and_differs_with_another() {
    let run = |seed: u64| {
        let (mut s, id) = demo();
        let r = s.execute("motion.cloner", json!({"clip": id, "count": 6, "layout": "scatter", "extent": [200, 100], "seed": seed})).unwrap();
        let c = clip_ids(&r);
        let (w, h) = {
            let q = s.active_sequence().unwrap();
            (q.settings.width as f64, q.settings.height as f64)
        };
        let p = positions(&s, &c);
        for (x, y) in &p {
            assert!((x - w / 2.0).abs() <= 200.0 + 1e-9 && (y - h / 2.0).abs() <= 100.0 + 1e-9);
        }
        p
    };
    assert_eq!(run(5), run(5));
    assert_ne!(run(5), run(6));
}

#[test]
fn the_stagger_order_decides_which_copy_starts_late() {
    let start_of = |order: &str| -> Vec<i64> {
        let (mut s, id) = demo();
        let t0 = s.active_sequence().unwrap().find_item(ClipId(id)).unwrap().1.start;
        let r = s.execute("motion.cloner", json!({"clip": id, "count": 4, "delay": 1.0, "order": order})).unwrap();
        clip_ids(&r).iter().map(|c| s.active_sequence().unwrap().find_item(ClipId(*c)).unwrap().1.start.0 - t0.0).collect()
    };
    let sec = cfa4_time::TICKS_PER_SECOND;
    assert_eq!(start_of("forward"), vec![0, sec, 2 * sec, 3 * sec]);
    // reversed: the original has the last rank, so no copy starts before it (and they all start with it)
    assert_eq!(start_of("reverse"), vec![0, 0, 0, 0]);
    // from the centre: ranks 1, 0, 0, 1; the copies in the middle are not earlier than the original
    assert_eq!(start_of("fromCenter"), vec![0, 0, 0, 0]);
    // to the centre: ranks 0, 1, 1, 0
    assert_eq!(start_of("toCenter"), vec![0, sec, sec, 0]);
}

#[test]
fn a_keyed_effector_writes_native_keyframes_on_the_copies() {
    let (mut s, id) = demo();
    let r = s
        .execute(
            "motion.cloner",
            json!({"clip": id, "count": 3, "step": [0, 0], "effector": {"field": "index", "falloff": "linear", "rotation": 40,
                   "keys": [{"time": 0, "strength": 0}, {"time": 2, "strength": 1}]}}),
        )
        .unwrap();
    let c = clip_ids(&r);
    let (_, it) = s.active_sequence().unwrap().find_item(ClipId(c[2])).unwrap();
    let rot = &it.effects.iter().find(|e| e.effect == "motion").unwrap().params["rotation"];
    assert_eq!(rot.keyframes.len(), 2);
    assert_eq!(rot.keyframes[0].time.0, 0);
    assert_eq!(rot.keyframes[1].time.0, 2 * cfa4_time::TICKS_PER_SECOND);
    assert_eq!(rot.keyframes[0].value.as_f64().unwrap(), 0.0);
    assert_eq!(rot.keyframes[1].value.as_f64().unwrap(), 40.0);
    // the copy with weight 0 (the original) is untouched; no position keys where nothing moved
    let (_, orig) = s.active_sequence().unwrap().find_item(ClipId(c[0])).unwrap();
    assert!(orig.effects.iter().find(|e| e.effect == "motion").is_none_or(|e| e.params["rotation"].keyframes.iter().all(|k| k.value.as_f64() == Some(0.0))));
    s.undo();
    assert!(s.active_sequence().unwrap().find_item(ClipId(c[2])).is_none());
}

#[test]
fn a_keyed_effector_refuses_an_already_animated_clip_and_changes_nothing() {
    let (mut s, id) = demo();
    s.execute("motion.cloner", json!({"clip": id, "count": 2, "effector": {"invert": true, "rotation": 10, "keys": [{"time": 0}, {"time": 1}]}})).unwrap();
    let tracks = s.active_sequence().unwrap().video_tracks.len();
    // the original now has rotation keyframes: a second keyed run on it must be refused whole
    let r = s.execute("motion.cloner", json!({"clip": id, "count": 3, "effector": {"invert": true, "rotation": 10, "keys": [{"time": 0}, {"time": 1}]}}));
    assert!(r.is_err());
    assert_eq!(s.active_sequence().unwrap().video_tracks.len(), tracks);
}
