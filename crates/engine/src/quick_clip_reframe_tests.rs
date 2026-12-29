//! Tests of [`crate::quick_clip_reframe`] (Quick Clip F2, CFA4-CFA3-CREATIVE-001 0.4 §3 and §5a):
//! the face model's record and licence gate, switching the quick clip's Auto Reframe to faces in
//! one undo step, and the split-screen layout (a two-shot or two clips, stacked or side by side),
//! which must fill both halves without a gap, undo in one step and refuse hostile input without
//! changing anything.

use cfa4_project::{ClipId, ItemId, ParamValue, TrackItem};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;
use crate::quick_clip_reframe::{SIDECAR, half_fit, halves, sidecar_text};

/// A 1920 × 1080 sequence with two colour mattes back to back on V1 (2 s each), made the quick
/// clip at 9:16 (a reframed 1080 × 1920 copy whose clips carry Auto Reframe).
fn quick() -> (Session, ItemId) {
    let mut s = Session::default();
    s.execute("file.newSequence", json!({"name": "Talk", "width": 1920, "height": 1080, "fps": 24, "video": 1, "audio": 1})).unwrap();
    let mut at = 0.0;
    for color in ["#3366aa", "#aa6633"] {
        let r = s.execute("file.newColorMatte", json!({"color": color, "seconds": 2.0})).unwrap();
        s.execute("timeline.place", json!({"item": r["item"], "track": "V1", "seconds": at})).unwrap();
        at += 2.0;
    }
    let r = s.execute("quickClip.open", json!({"aspect": "9:16"})).unwrap();
    let seq = ItemId(r["sequence"].as_u64().unwrap());
    let q = s.project.sequence(seq).unwrap();
    assert_eq!((q.settings.width, q.settings.height), (1080, 1920));
    (s, seq)
}

fn seq_json(s: &Session, seq: ItemId) -> Value {
    serde_json::to_value(s.project.sequence(seq).unwrap()).unwrap()
}

fn clip(s: &Session, seq: ItemId, id: ClipId) -> TrackItem {
    let q = s.project.sequence(seq).unwrap();
    let (_, it) = q.find_item(id).unwrap();
    it.clone()
}

fn choice(it: &TrackItem, fx: &str, p: &str) -> Option<u32> {
    match it.effects.iter().find(|e| e.effect == fx)?.param(p)?.value {
        ParamValue::Choice(c) => Some(c),
        _ => None,
    }
}

fn float(it: &TrackItem, fx: &str, p: &str) -> Option<f64> {
    it.effects.iter().find(|e| e.effect == fx)?.param(p)?.value.as_f64()
}

fn position(it: &TrackItem) -> (f64, f64) {
    match it.effects.iter().find(|e| e.effect == "motion").and_then(|m| m.param("position")).map(|p| p.value.clone()) {
        Some(ParamValue::Vec2(v)) => (v.x, v.y),
        other => panic!("no Motion position: {other:?}"),
    }
}

#[test]
fn the_commands_are_registered_and_the_licence_gates_the_download() {
    for (id, journal) in [("face.model", false), ("face.downloadModel", false), ("quickClip.reframeSubject", true), ("quickClip.splitScreen", true)] {
        let spec = crate::commands::find(id).unwrap_or_else(|| panic!("{id} is not registered"));
        assert_eq!(spec.journal, journal, "{id}");
        assert_eq!(crate::commands::is_human_only(id), id == "face.downloadModel", "{id}");
    }
    let mut s = Session::default();
    let m = s.execute("face.model", json!({})).unwrap();
    assert_eq!(m["id"], "yunet");
    assert!(m["license"].as_str().unwrap().starts_with("BSD-3-Clause"), "{m}");
    assert!(m["source"].as_str().unwrap().contains("libfacedetection.train"));
    assert_eq!(m["size"], cfa4_face::MODEL.size());
    assert_eq!(m["detectorAvailable"], cfg!(feature = "yunet"));
    // accepting the licence is a person's decision: the shared entry point refuses even an accepted one
    let refused = s.execute("face.downloadModel", json!({"licenseAccepted": true})).unwrap_err().to_string();
    assert!(refused.starts_with("HUMAN_ONLY_REFUSED"), "{refused}");
    // the GUI's path downloads nothing without the user's acceptance
    for p in [json!({}), json!({"licenseAccepted": false}), json!({"licenseAccepted": "yes"})] {
        if crate::commands::find("face.downloadModel").is_some_and(|c| (c.enabled)(&s).is_ok()) {
            let e = s.execute_human("face.downloadModel", p.clone()).unwrap_err().to_string();
            assert!(e.contains("licenseAccepted"), "{p}: {e}");
        }
    }
    // the licence sidecar names the licence, the source and the pinned file
    let t = sidecar_text();
    assert!(SIDECAR.ends_with(".attribution"));
    assert!(t.contains("license: BSD-3-Clause") && t.contains(cfa4_face::MODEL.files[0].sha256) && t.contains("dca340aa"), "{t}");
}

#[test]
fn half_fit_covers_the_half_and_crops_to_it() {
    let [top, bottom] = halves(1080.0, 1920.0, true);
    assert_eq!(top, (540.0, 480.0, 1080.0, 960.0));
    assert_eq!(bottom, (540.0, 1440.0, 1080.0, 960.0));
    let [left, right] = halves(1920.0, 1080.0, false);
    assert_eq!((left.0, right.0, left.2), (480.0, 1440.0, 960.0));
    // a 1920 × 1080 picture in a 1080 × 960 half: the height decides (960 / 1080), the sides are cut
    let (scale, aspect, cx, cy) = half_fit(1920.0, 1080.0, 1.0, 1080.0, 960.0).unwrap();
    assert!((scale - 960.0 / 1080.0 * 100.0).abs() < 1e-9);
    assert!((aspect - 1080.0 / 960.0).abs() < 1e-9, "the window has the half's aspect");
    assert!(cy.abs() < 1e-9);
    // what stays after the crop, scaled, is exactly the half's width
    let visible = 1920.0 * (1.0 - 2.0 * cx / 100.0) * scale / 100.0;
    assert!((visible - 1080.0).abs() < 1e-6, "{visible}");
    // hostile sizes: no layout, no NaN
    for (w, h, par) in [(0.0, 1080.0, 1.0), (1920.0, f64::NAN, 1.0), (1920.0, 1080.0, 0.0), (f64::INFINITY, 1.0, 1.0)] {
        assert!(half_fit(w, h, par, 1080.0, 960.0).is_none());
    }
}

#[test]
fn reframe_subject_switches_every_auto_reframe_in_one_undo_step() {
    let (mut s, seq) = quick();
    let before = seq_json(&s, seq);
    let r = s.execute("quickClip.reframeSubject", json!({"subject": "face"})).unwrap();
    assert_eq!(r["clips"], 2, "{r}");
    assert_eq!(r["subject"], "face");
    assert!(r["faceModelInstalled"].is_boolean());
    let q = s.project.sequence(seq).unwrap();
    for it in &q.video_tracks[0].items {
        assert_eq!(choice(it, "auto_reframe", "subject"), Some(1));
    }
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(seq_json(&s, seq), before);
    // hostile input changes nothing
    for p in [json!({}), json!({"subject": "nose"}), json!({"subject": 3})] {
        assert!(s.execute("quickClip.reframeSubject", p).is_err());
    }
    assert_eq!(seq_json(&s, seq), before);
}

#[test]
fn split_screen_of_a_two_shot_follows_the_left_and_the_right_face() {
    let (mut s, seq) = quick();
    let before = seq_json(&s, seq);
    let v1_before = s.project.sequence(seq).unwrap().video_tracks.len();
    let first = s.project.sequence(seq).unwrap().video_tracks[0].items[0].clone();
    s.execute("playhead.set", json!({"seconds": 0.5})).unwrap();
    let r = s.execute("quickClip.splitScreen", json!({"clips": [first.id.0]})).unwrap();
    assert_eq!(r["twoShot"], true);
    assert_eq!(r["layout"], "stacked");
    let (top, bottom) = (ClipId(r["top"].as_u64().unwrap()), ClipId(r["bottom"].as_u64().unwrap()));
    assert_eq!(top, first.id);
    let (t, b) = (clip(&s, seq, top), clip(&s, seq, bottom));
    // the copy: same media, same time, picture only, on another track
    assert_eq!((b.item, b.start, b.duration, b.source_in), (t.item, t.start, t.duration, t.source_in));
    assert_eq!(b.link, None);
    let q = s.project.sequence(seq).unwrap();
    assert_eq!(q.video_tracks.len(), v1_before + 1, "a free track was added above");
    assert!(q.video_tracks[0].items.iter().any(|i| i.id == top) && q.video_tracks[1].items.iter().any(|i| i.id == bottom));
    // top half follows the leftmost face, bottom half the rightmost; Auto Reframe before Crop
    assert_eq!(position(&t), (540.0, 480.0));
    assert_eq!(position(&b), (540.0, 1440.0));
    assert_eq!(choice(&t, "auto_reframe", "subject"), Some(1));
    assert_eq!(choice(&t, "auto_reframe", "face"), Some(1));
    assert_eq!(choice(&b, "auto_reframe", "face"), Some(2));
    assert_eq!(choice(&t, "auto_reframe", "aspect"), Some(5));
    assert!((float(&t, "auto_reframe", "custom_aspect").unwrap() - 1080.0 / 960.0).abs() < 1e-9);
    let order: Vec<&str> = t.effects.iter().map(|e| e.effect.as_str()).filter(|e| matches!(*e, "auto_reframe" | "crop" | "motion")).collect();
    assert_eq!(order, ["auto_reframe", "crop", "motion"]);
    assert!(!t.scale_to_frame && !b.scale_to_frame);
    // both halves are filled, edge to edge, with the clip's picture
    let img = s.render_program_at(0.25, Tick::from_seconds_f64(0.5)).expect("renders");
    let (w, h) = (img.w, img.h);
    for (x, y) in [(1, 1), (w - 2, 1), (w / 2, h / 4), (1, h / 2 - 2), (w - 2, h / 2 + 2), (w / 2, h * 3 / 4), (1, h - 2), (w - 2, h - 2)] {
        assert!(img.get(x, y)[3] > 0.99, "a gap at ({x}, {y}) of {w} × {h}: {:?}", img.get(x, y));
    }
    // one undo step back to before
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(seq_json(&s, seq), before);
}

#[test]
fn split_screen_of_two_clips_side_by_side() {
    let (mut s, seq) = quick();
    let ids: Vec<u64> = s.project.sequence(seq).unwrap().video_tracks[0].items.iter().map(|i| i.id.0).collect();
    let r = s.execute("quickClip.splitScreen", json!({"clips": ids, "layout": "sideBySide"})).unwrap();
    assert_eq!(r["twoShot"], false);
    let (a, b) = (clip(&s, seq, ClipId(ids[0])), clip(&s, seq, ClipId(ids[1])));
    assert_eq!(position(&a), (270.0, 960.0));
    assert_eq!(position(&b), (810.0, 960.0));
    assert_eq!(choice(&a, "auto_reframe", "face"), Some(0), "two clips: each its largest face");
    assert_eq!(choice(&b, "auto_reframe", "face"), Some(0));
    // a second layout replaces the first one's Auto Reframe and Crop instead of stacking them
    s.execute("quickClip.splitScreen", json!({"clips": ids})).unwrap();
    let a = clip(&s, seq, ClipId(ids[0]));
    assert_eq!(a.effects.iter().filter(|e| e.effect == "auto_reframe").count(), 1);
    assert_eq!(a.effects.iter().filter(|e| e.effect == "crop").count(), 1);
    assert_eq!(position(&a), (540.0, 480.0));
}

#[test]
fn split_screen_refuses_hostile_input_without_changing_anything() {
    let (mut s, seq) = quick();
    let before = seq_json(&s, seq);
    let ids: Vec<u64> = s.project.sequence(seq).unwrap().video_tracks[0].items.iter().map(|i| i.id.0).collect();
    let audio = s.project.sequence(seq).unwrap().audio_tracks.iter().flat_map(|t| t.items.iter()).map(|i| i.id.0).next();
    let mut bad = vec![
        json!({"layout": "diagonal"}),
        json!({"clips": []}),
        json!({"clips": [ids[0], ids[1], ids[0]]}),
        json!({"clips": [ids[0], ids[0]]}),
        json!({"clips": [999_999_999u64]}),
        json!({"clips": "all"}),
        json!({"clips": [-1]}),
    ];
    if let Some(a) = audio {
        bad.push(json!({"clips": [a]}));
    }
    for p in bad {
        assert!(s.execute("quickClip.splitScreen", p.clone()).is_err(), "{p}");
        assert_eq!(seq_json(&s, seq), before, "{p} changed the sequence");
    }
    // nothing under the playhead on V1
    s.execute("playhead.set", json!({"seconds": 30.0})).unwrap();
    assert!(s.execute("quickClip.splitScreen", json!({})).is_err());
    assert_eq!(seq_json(&s, seq), before);
    // the session keeps working
    assert!(s.execute("quickClip.state", json!({})).is_ok());
}
