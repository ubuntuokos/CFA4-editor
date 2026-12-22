//! Tests of [`crate::quick_clip_template`] (Quick Clip F3 template from a reference video,
//! CFA4-CFA3-CREATIVE-001 0.4 §5a): the reference's shots become the quick clip's clips in one undo
//! step, a shot takes the user's own picture and keeps its place and length, and hostile input
//! changes nothing.

use cfa4_media::DemoScene;
use cfa4_time::FrameRate;
use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::{make_movie, tmp_dir};
use crate::quick_clip_template::TEMPLATE_KEY;
use crate::scene_detect::tests::make_cut_movie;

fn project_json(s: &Session) -> Value {
    serde_json::to_value(&s.project).unwrap()
}

/// A reference with cuts at frames 20 and 36 (24 fps, 50 frames), and a clip of the user's.
fn files(tag: &str) -> (String, String) {
    let dir = tmp_dir(tag);
    let reference = dir.join("reference.mov");
    make_cut_movie(&reference, &[(DemoScene::OceanSunset, 20), (DemoScene::CityNight, 16), (DemoScene::Forest, 14)], 160, 90);
    let mine = dir.join("mine.mov");
    make_movie(&mine, DemoScene::Plasma, 160, 90, 40);
    (reference.to_string_lossy().into_owned(), mine.to_string_lossy().into_owned())
}

fn starts(s: &Session) -> Vec<i64> {
    s.active_sequence().unwrap().video_tracks[0].items.iter().map(|i| i.start.0).collect()
}

#[test]
fn the_commands_are_registered() {
    for id in ["quickClip.templateFromReference", "quickClip.replaceShot"] {
        let spec = crate::commands::find(id).expect("registered");
        assert!(spec.journal, "{id} is an edit");
        assert!(!crate::commands::is_human_only(id));
    }
    let s = Session::default();
    assert!((crate::commands::find("quickClip.replaceShot").unwrap().enabled)(&s).is_err(), "no quick clip: disabled");
}

#[test]
fn a_reference_becomes_a_skeleton_of_its_shots_in_one_undo_step() {
    let (reference, _) = files("qc-template");
    let mut s = Session::default();
    let r = s.execute("quickClip.templateFromReference", json!({"path": reference, "aspect": "16:9"})).unwrap();
    let rate = FrameRate::FPS_24;
    assert_eq!(starts(&s), vec![0, rate.tick_of(20).0, rate.tick_of(36).0], "one clip per shot: {r}");
    assert_eq!(r["template"]["shots"], 3, "{r}");
    assert_eq!(r["mode"], "quickClip");
    let seq = crate::quick_clip::marked(&s).unwrap();
    assert_eq!(s.project.item(seq).unwrap().metadata.get(TEMPLATE_KEY).map(String::as_str), Some("1"));
    let st = s.execute("quickClip.state", json!({})).unwrap();
    assert_eq!(st["template"]["count"], 3);
    assert_eq!(st["template"]["shots"].as_array().unwrap().len(), 3);
    s.active_sequence().unwrap().check().unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.project.items.len(), 0, "import, sequence, cuts, beats and mark are one undo step");
}

#[test]
fn a_shot_takes_your_picture_and_keeps_its_place_and_length() {
    let (reference, mine) = files("qc-template-shot");
    let mut s = Session::default();
    s.execute("quickClip.templateFromReference", json!({"path": reference, "aspect": "16:9"})).unwrap();
    let before = starts(&s);
    let q = s.active_sequence().unwrap();
    let shot = q.video_tracks[0].items[1].clone();
    let audio: Vec<(i64, u64)> = q.audio_tracks.iter().flat_map(|t| t.items.iter()).map(|i| (i.start.0, i.item.0)).collect();
    let undo = s.history.undo.len();
    let r = s.execute("quickClip.replaceShot", json!({"clip": shot.id.0, "path": mine})).unwrap();
    assert_eq!(r["replaced"]["clip"], shot.id.0);
    let q = s.active_sequence().unwrap();
    q.check().unwrap();
    assert_eq!(starts(&s), before, "every shot keeps its place");
    let now = q.video_tracks[0].items.iter().find(|i| i.id == shot.id).unwrap();
    assert_eq!(now.duration, shot.duration, "and its length");
    assert_ne!(now.item, shot.item, "with the new picture");
    assert_eq!(s.project.item(now.item).unwrap().name, "mine.mov");
    let audio_now: Vec<(i64, u64)> = q.audio_tracks.iter().flat_map(|t| t.items.iter()).map(|i| (i.start.0, i.item.0)).collect();
    assert_eq!(audio_now, audio, "the reference's sound stays");
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    s.execute("edit.undo", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    assert_eq!(q.video_tracks[0].items[1].item, shot.item);
}

#[test]
fn hostile_input_changes_nothing() {
    let (reference, mine) = files("qc-template-bad");
    let dir = tmp_dir("qc-template-bad2");
    let garbage = dir.join("garbage.mov");
    std::fs::write(&garbage, b"not a movie").unwrap();
    let mut s = Session::default();
    let before = project_json(&s);
    for p in [
        json!({}),
        json!({"path": ""}),
        json!({"path": 5}),
        json!({"path": garbage.to_string_lossy()}),
        json!({"path": "/no/such/file.mov"}),
        json!({"path": reference, "aspect": "3:2"}),
        json!({"path": reference, "sensitivity": 101}),
        json!({"path": reference, "sensitivity": "high"}),
    ] {
        assert!(s.execute("quickClip.templateFromReference", p.clone()).is_err(), "{p}");
        assert_eq!(project_json(&s), before, "{p} changed nothing");
    }
    // no quick clip yet
    assert!(s.execute("quickClip.replaceShot", json!({"clip": 1, "path": mine})).is_err());

    s.execute("quickClip.templateFromReference", json!({"path": reference})).unwrap();
    let shot = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
    let audio = s.active_sequence().unwrap().audio_tracks[0].items.first().map(|i| i.id.0);
    let before = project_json(&s);
    let mut bad = vec![
        json!({"path": mine}),
        json!({"clip": shot}),
        json!({"clip": 987_654_321u64, "path": mine}),
        json!({"clip": shot, "path": garbage.to_string_lossy()}),
        json!({"clip": shot, "path": "/no/such/file.mov"}),
        json!({"clip": "1", "path": mine}),
    ];
    if let Some(a) = audio {
        bad.push(json!({"clip": a, "path": mine}));
    }
    for p in bad {
        assert!(s.execute("quickClip.replaceShot", p.clone()).is_err(), "{p}");
        assert_eq!(project_json(&s), before, "{p} changed nothing");
    }
}
