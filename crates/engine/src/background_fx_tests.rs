use super::*;
use serde_json::json;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}
fn v1_clip(s: &Session) -> cfa4_project::TrackItem {
    (*s.active_sequence().unwrap().video_tracks[0].items[1]).clone()
}
fn value(s: &mut Session, clip: u64, effect: &str, param: &str) -> Value {
    let v = s.execute("effects.inspect", json!({"clip": clip})).unwrap();
    let e = v["effects"].as_array().unwrap().iter().find(|e| e["effect"] == effect).unwrap();
    e["params"].as_array().unwrap().iter().find(|p| p["id"] == param).unwrap()["value"].clone()
}

#[test]
fn blur_background_applies_the_effect_and_sets_its_parameters_in_one_undo_step() {
    let mut s = demo();
    let it = v1_clip(&s);
    let undo = s.history.undo.len();
    let r = s
        .execute("ai.matting.background.blur", json!({"clips": [it.id.0], "matteLayer": 2, "source": "luminance", "max": 40.0, "feather": 6.0, "invert": true}))
        .unwrap();
    assert_eq!(r["applied"].as_array().map(Vec::len), Some(1), "{r}");
    assert_eq!(value(&mut s, it.id.0, "background_blur", "max").as_f64(), Some(40.0));
    assert_eq!(value(&mut s, it.id.0, "background_blur", "feather").as_f64(), Some(6.0));
    assert_eq!(value(&mut s, it.id.0, "background_blur", "invert"), json!(true));
    assert!(s.history.undo.len() > undo);
}

#[test]
fn replace_background_needs_both_tracks_and_checks_every_number() {
    let mut s = demo();
    let it = v1_clip(&s);
    let ok = json!({"clips": [it.id.0], "matteLayer": 1, "replacement": 2});
    s.execute("ai.matting.background.replace", ok.clone()).unwrap();
    let repl = value(&mut s, it.id.0, "background_replace", "replacement");
    assert_eq!(repl.as_u64().or(repl.as_f64().map(|f| f as u64)), Some(2));
    for bad in [
        json!({"clips": [it.id.0], "matteLayer": 1}),
        json!({"clips": [it.id.0], "replacement": 2}),
        json!({"clips": [it.id.0], "matteLayer": 0, "replacement": 2}),
        json!({"clips": [it.id.0], "matteLayer": 9, "replacement": 2}),
        json!({"clips": [it.id.0], "matteLayer": 1.5, "replacement": 2}),
        json!({"clips": [it.id.0], "matteLayer": 1, "replacement": 2, "source": "red"}),
        json!({"clips": [it.id.0], "matteLayer": 1, "replacement": 2, "feather": -3.0}),
        json!({"clips": [it.id.0], "matteLayer": 1, "replacement": 2, "feather": "wide"}),
        json!({"clips": [999999999], "matteLayer": 1, "replacement": 2}),
    ] {
        assert!(s.execute("ai.matting.background.replace", bad.clone()).is_err(), "{bad}");
    }
}
