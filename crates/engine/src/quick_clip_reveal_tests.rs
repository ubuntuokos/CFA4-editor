//! Tests of [`crate::quick_clip_reveal`] (Quick Clip F2, CFA4-CFA3-CREATIVE-001 1.0 §4): reveals
//! start on the next beat inside each text clip, a sticker is an editable text layer on a rounded
//! badge, both one undo step, and hostile options change nothing.

use cfa4_project::graphic::TEXT_LAYER;
use cfa4_project::{ClipId, ParamValue};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::Session;
use crate::beat_markers::BEAT_COMMENT;
use crate::quick_clip_dub_tests::project_json;
use crate::quick_clip_reveal::{MAX_STICKER_TEXT, REVEALS, STICKER_STYLES, beat_delay, sticker_props};

fn quick() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.execute("quickClip.open", json!({})).unwrap();
    s
}

fn layer_param(s: &Session, clip: u64, key: &str) -> Option<ParamValue> {
    let (_, it) = s.active_sequence()?.find_item(ClipId(clip))?;
    let e = it.effects.iter().find(|e| e.effect == TEXT_LAYER)?;
    e.params.get(key).map(|p| p.value.clone())
}

fn secs(t: f64) -> i64 {
    (t * TICKS_PER_SECOND as f64).round() as i64
}

#[test]
fn the_commands_are_registered_and_need_a_quick_clip() {
    for id in ["quickClip.reveal", "quickClip.sticker"] {
        let spec = crate::commands::find(id).unwrap();
        assert!(spec.journal, "{id}");
        assert!((spec.enabled)(&Session::default()).is_err(), "{id} without a quick clip");
        assert!((spec.enabled)(&quick()).is_ok(), "{id}");
    }
    let st = crate::quick_clip::state_json(&quick());
    assert_eq!(st["reveals"][0], "wordByWord");
    assert_eq!(st["stickerStyles"].as_array().unwrap().len(), STICKER_STYLES.len());
    for style in STICKER_STYLES {
        assert!(sticker_props(style, 60.0).is_some());
    }
}

#[test]
fn the_delay_is_the_first_beat_inside_the_clip() {
    let b = [Tick(secs(1.0)), Tick(secs(2.5)), Tick(secs(4.0))];
    assert_eq!(beat_delay(&b, Tick(secs(2.0)), Tick(secs(3.0))), (0.5, Some(b[1])));
    assert_eq!(beat_delay(&b, Tick(secs(2.5)), Tick(secs(3.0))), (0.0, Some(b[1])), "on the beat");
    assert_eq!(beat_delay(&b, Tick(secs(5.0)), Tick(secs(6.0))), (0.0, None), "no beat in the clip");
    assert_eq!(beat_delay(&[], Tick(0), Tick(secs(1.0))), (0.0, None));
}

#[test]
fn a_sticker_is_a_badge_that_pops_and_one_undo_removes_it() {
    let mut s = quick();
    let before = project_json(&s);
    let n0 = s.history.undo.len();
    let r = s.execute("quickClip.sticker", json!({"text": "NEW!", "time": secs(1.0), "position": "top"})).unwrap();
    let clip = r["sticker"]["clip"].as_u64().unwrap();
    assert_eq!(r["sticker"]["style"], "badge");
    assert_eq!(layer_param(&s, clip, "text"), Some(ParamValue::Text("NEW!".into())));
    assert_eq!(layer_param(&s, clip, "background"), Some(ParamValue::Bool(true)), "on a badge");
    assert!(matches!(layer_param(&s, clip, "background_radius"), Some(ParamValue::Float(r)) if r > 0.0), "rounded");
    let (_, it) = s.active_sequence().unwrap().find_item(ClipId(clip)).unwrap();
    assert!((it.start.seconds() - 1.0).abs() < 0.05, "at the playhead's frame");
    assert!((it.duration.seconds() - 3.0).abs() < 0.05, "three seconds");
    let anim = layer_param(&s, clip, "anim");
    assert!(anim.is_some(), "revealed with a pop: {anim:?}");
    assert_eq!(s.history.undo.len(), n0 + 1, "one undo step");
    assert_eq!(s.history.undo.last().unwrap().0, "Quick Clip Sticker");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(project_json(&s), before);
}

#[test]
fn reveals_start_on_the_beat_of_each_text_clip() {
    let mut s = quick();
    let a = s.execute("quickClip.sticker", json!({"text": "One", "time": secs(1.0), "reveal": "none"})).unwrap()["sticker"]["clip"].as_u64().unwrap();
    let b = s.execute("quickClip.sticker", json!({"text": "Two", "time": secs(5.0), "reveal": "none"})).unwrap()["sticker"]["clip"].as_u64().unwrap();
    // beats at 1.5 s (inside the first sticker) and 9 s (after both)
    for t in [1.5, 9.0] {
        s.execute("markers.add", json!({"time": secs(t), "comment": format!("{BEAT_COMMENT} 1")})).unwrap();
    }
    let n0 = s.history.undo.len();
    let r = s.execute("quickClip.reveal", json!({"preset": "typewriter", "duration": 0.8})).unwrap();
    assert_eq!(s.history.undo.len(), n0 + 1, "one undo step: {:?}", s.history.undo.iter().skip(n0).map(|h| h.0.clone()).collect::<Vec<_>>());
    let clips = r["revealed"]["clips"].as_array().unwrap();
    let of = |c: u64| clips.iter().find(|x| x["clip"] == c).unwrap().clone();
    assert!((of(a)["delay"].as_f64().unwrap() - 0.5).abs() < 0.05, "{r}");
    assert_eq!(of(b)["delay"], 0.0, "no beat inside: starts with the clip");
    assert_eq!(of(b)["beat"], Value::Null);
    assert_eq!(layer_param(&s, a, "anim_duration"), Some(ParamValue::Float(0.8)));
    let all = layer_param(&s, a, "anim");
    s.execute("quickClip.reveal", json!({"preset": "none", "clips": [a]})).unwrap();
    assert_ne!(layer_param(&s, a, "anim"), all, "none takes the reveal off");
    // without beats nor music: a note, and the reveal starts with the clip
    let mut t = quick();
    t.execute("quickClip.sticker", json!({"text": "Hi", "time": secs(1.0)})).unwrap();
    let r = t.execute("quickClip.reveal", json!({})).unwrap();
    assert_eq!(r["revealed"]["clips"][0]["delay"], 0.0);
    assert!(r["revealed"]["beatsNote"].is_string(), "{r}");
}

#[test]
fn hostile_options_change_nothing() {
    let mut s = quick();
    let before = project_json(&s);
    assert!(s.execute("quickClip.reveal", json!({})).is_err(), "no text yet");
    let long = "x".repeat(MAX_STICKER_TEXT + 1);
    for bad in [
        json!({}),
        json!({"text": ""}),
        json!({"text": 5}),
        json!({"text": long}),
        json!({"text": "a\nb"}),
        json!({"text": "ok", "style": "neon"}),
        json!({"text": "ok", "position": "left"}),
        json!({"text": "ok", "seconds": 0}),
        json!({"text": "ok", "seconds": 1e9}),
        json!({"text": "ok", "seconds": "3"}),
        json!({"text": "ok", "time": -1}),
        json!({"text": "ok", "time": i64::MAX}),
        json!({"text": "ok", "reveal": "spin"}),
    ] {
        assert!(s.execute("quickClip.sticker", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(project_json(&s), before);
    let c = s.execute("quickClip.sticker", json!({"text": "ok", "time": 0})).unwrap()["sticker"]["clip"].as_u64().unwrap();
    let after = project_json(&s);
    for bad in [
        json!({"preset": "spin"}),
        json!({"onBeat": "yes"}),
        json!({"duration": 0}),
        json!({"duration": 61}),
        json!({"duration": "1"}),
        json!({"clips": "all"}),
        json!({"clips": [-1]}),
        json!({"clips": [c + 999_999]}),
        json!({"clips": vec![c; 501]}),
    ] {
        assert!(s.execute("quickClip.reveal", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(project_json(&s), after);
    assert_eq!(REVEALS.len(), 5);
}
