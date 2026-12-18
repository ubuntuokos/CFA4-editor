//! Tests of [`crate::quick_clip`] (Quick Clip F1, CFA4-CFA3-CREATIVE-001 0.4 §2): entering quick
//! mode, a quick clip from media, the aspect switch, the round trip to the full editor and back
//! (acceptance A1), and hostile input that must give an error and leave the session working (A5).

use cfa4_media::DemoScene;
use cfa4_project::ItemId;
use serde_json::{Value, json};

use crate::Session;
use crate::quick_clip::{NEW_HEIGHT, NEW_WIDTH, QUICK_ASPECTS, QUICK_CLIP_KEY, STEPS, marked};

/// A 1920 × 1080 / 24 fps sequence "Promo" with two colour mattes back to back on V1, one of them
/// with an effect, and a cut in the second (so the round trip has clips, edit points and effects).
fn promo() -> (Session, ItemId) {
    let mut s = Session::default();
    let r = s.execute("file.newSequence", json!({"name": "Promo", "width": 1920, "height": 1080, "fps": 24, "video": 2, "audio": 1})).unwrap();
    let seq = ItemId(r["sequence"].as_u64().unwrap());
    let mut at = 0.0;
    for (color, secs) in [("#3366aa", 2.0), ("#aa6633", 3.0)] {
        let r = s.execute("file.newColorMatte", json!({"color": color, "seconds": secs})).unwrap();
        s.execute("timeline.place", json!({"item": r["item"], "track": "V1", "seconds": at})).unwrap();
        at += secs;
    }
    let first = s.project.sequence(seq).unwrap().video_tracks[0].items[0].id;
    s.execute("effects.apply", json!({"effect": "gaussian_blur", "clips": [first.0]})).unwrap();
    s.execute("timeline.razor", json!({"time": cfa4_time::Tick::from_seconds_f64(3.5).0, "track": "V1"})).unwrap();
    (s, seq)
}

fn sequence_json(s: &Session, seq: ItemId) -> Value {
    serde_json::to_value(s.project.sequence(seq).unwrap()).unwrap()
}

fn marked_count(s: &Session) -> usize {
    s.project.sequences().filter(|i| i.metadata.contains_key(QUICK_CLIP_KEY)).count()
}

#[test]
fn the_commands_are_registered_and_agent_drivable() {
    for id in ["quickClip.open", "quickClip.newFromMedia", "quickClip.openInEditor", "quickClip.state"] {
        let spec = crate::commands::find(id).unwrap_or_else(|| panic!("{id} is not registered"));
        assert!(!crate::commands::is_human_only(id));
        assert_eq!(spec.journal, id != "quickClip.state", "{id}: only the state is a pure query");
    }
    for a in QUICK_ASPECTS {
        assert!(crate::social::ASPECTS.iter().any(|(n, _, _)| *n == a), "{a} is an Auto Reframe aspect");
    }
    assert_eq!(QUICK_ASPECTS[0], "9:16", "vertical is the default");
    assert_eq!(STEPS.map(|(id, _)| id), ["trim", "captions", "audio", "export"]);
    // F1 enabled Trim and Export, F4's Fit-to-Clip the Audio step, F2 the Captions step
    assert_eq!(STEPS.iter().filter(|(_, on)| *on).map(|(id, _)| *id).collect::<Vec<_>>(), ["trim", "captions", "audio", "export"]);
}

#[test]
fn open_without_a_project_makes_an_empty_vertical_quick_clip() {
    let mut s = Session::default();
    let st = s.execute("quickClip.state", json!({})).unwrap();
    assert_eq!(st["sequence"], Value::Null);
    assert_eq!(st["mode"], "editor");
    let r = s.execute("quickClip.open", json!({})).unwrap();
    let seq = ItemId(r["sequence"].as_u64().unwrap());
    assert_eq!((r["width"].as_u64(), r["height"].as_u64()), (Some(NEW_WIDTH as u64), Some(NEW_HEIGHT as u64)));
    assert_eq!(r["aspect"], "9:16");
    assert_eq!(r["mode"], "quickClip");
    assert_eq!(r["clips"].as_array().unwrap().len(), 0);
    assert_eq!(marked(&s), Some(seq));
    assert_eq!(s.state.active_sequence, Some(seq));
    // creating and marking is one undo step
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.project.sequences().count(), 0);
}

#[test]
fn open_marks_the_active_sequence_once() {
    let (mut s, seq) = promo();
    let before = sequence_json(&s, seq);
    let r = s.execute("quickClip.open", json!({})).unwrap();
    assert_eq!(r["sequence"].as_u64(), Some(seq.0));
    assert_eq!(r["clips"].as_array().unwrap().len(), 3, "two mattes, one of them cut");
    assert_eq!(r["aspect"], "16:9");
    assert_eq!(sequence_json(&s, seq), before, "marking changes no clip");
    let undo = s.history.undo.len();
    s.execute("quickClip.open", json!({})).unwrap();
    assert_eq!(s.history.undo.len(), undo, "an already marked sequence is not marked again");
}

/// Acceptance A1: quick mode → full editor → quick mode leaves the timeline (clips, cut points,
/// effects) as it was, also through a save and a reopen of the project file.
#[test]
fn round_trip_to_the_full_editor_keeps_the_timeline() {
    let (mut s, seq) = promo();
    s.execute("quickClip.open", json!({})).unwrap();
    let before = sequence_json(&s, seq);
    let r = s.execute("quickClip.openInEditor", json!({})).unwrap();
    assert_eq!(r["sequence"].as_u64(), Some(seq.0));
    assert!(!s.state.quick_clip);
    assert_eq!(s.state.active_sequence, Some(seq), "the same sequence is open in the Timeline");
    assert_eq!(marked(&s), Some(seq), "the mark stays, so the way back finds it");
    // work in the full editor on another sequence, then come back
    s.execute("file.newSequence", json!({"name": "Other"})).unwrap();
    let r = s.execute("quickClip.open", json!({})).unwrap();
    assert_eq!(r["sequence"].as_u64(), Some(seq.0));
    assert!(s.state.quick_clip);
    assert_eq!(sequence_json(&s, seq), before);

    // the mark is ordinary project data: it survives saving and opening the .fcproj
    let dir = crate::media_test_util::tmp_dir("quick-clip");
    let path = dir.join("quick.fcproj");
    s.execute("file.saveAs", json!({"path": path.to_string_lossy()})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": path.to_string_lossy()})).unwrap();
    assert_eq!(marked(&t), Some(seq));
    let r = t.execute("quickClip.open", json!({})).unwrap();
    assert_eq!(r["sequence"].as_u64(), Some(seq.0));
    assert_eq!(sequence_json(&t, seq), before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_aspect_switch_reframes_from_the_original_and_reuses_copies() {
    let (mut s, seq) = promo();
    let r = s.execute("quickClip.open", json!({"aspect": "9:16"})).unwrap();
    let vertical = ItemId(r["sequence"].as_u64().unwrap());
    assert_ne!(vertical, seq);
    assert_eq!((r["width"].as_u64(), r["height"].as_u64(), r["aspect"].as_str()), (Some(1080), Some(1920), Some("9:16")));
    let r = s.execute("quickClip.open", json!({"aspect": "1:1"})).unwrap();
    let square = ItemId(r["sequence"].as_u64().unwrap());
    assert_eq!(r["aspect"], "1:1");
    assert_ne!(square, vertical);
    // the square copy is made from the 16:9 original, not from the vertical copy
    assert_eq!(s.project.item(square).unwrap().metadata.get(crate::social::REFRAMED_FROM), Some(&seq.0.to_string()));
    let r = s.execute("quickClip.open", json!({"aspect": "9:16"})).unwrap();
    assert_eq!(r["sequence"].as_u64(), Some(vertical.0), "an earlier copy is reused");
    let r = s.execute("quickClip.open", json!({"aspect": "16:9"})).unwrap();
    assert_eq!(r["sequence"].as_u64(), Some(seq.0), "back to the original");
    assert_eq!(s.project.sequences().count(), 3);
    assert_eq!(marked_count(&s), 1, "only one sequence is the quick clip");
}

#[test]
fn a_quick_clip_from_media_is_vertical_and_one_undo_step() {
    let dir = crate::media_test_util::tmp_dir("quick-clip-media");
    let movie = dir.join("talk.mov");
    crate::media_test_util::make_movie(&movie, DemoScene::Plasma, 1920, 1080, 12);
    let mut s = Session::default();
    let r = s.execute("quickClip.newFromMedia", json!({"paths": [movie.to_string_lossy()]})).unwrap();
    assert_eq!((r["width"].as_u64(), r["height"].as_u64(), r["aspect"].as_str()), (Some(1080), Some(1920), Some("9:16")), "{r}");
    assert_eq!(r["clips"].as_array().unwrap().len(), 1);
    assert_eq!(r["mode"], "quickClip");
    assert_eq!(r["importErrors"], json!([]));
    let seq = ItemId(r["sequence"].as_u64().unwrap());
    assert_eq!(marked(&s), Some(seq));
    assert!(
        s.project.sequence(seq).unwrap().video_tracks[0].items[0].effects.iter().any(|e| e.effect == "auto_reframe"),
        "the picture follows its subject in the vertical frame"
    );
    let st = s.execute("quickClip.state", json!({})).unwrap();
    assert_eq!(st["sequence"].as_u64(), Some(seq.0));
    assert_eq!(st["duration"].as_i64(), Some(cfa4_time::FrameRate::FPS_24.tick_of(12).0));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.project.items.len(), 0, "import, sequence and mark are one undo step");
    let _ = std::fs::remove_dir_all(dir);
}

/// Acceptance A5: hostile or broken input gives an error, changes nothing, and the session goes on.
#[test]
fn hostile_input_is_refused_and_the_session_goes_on() {
    let mut s = Session::default();
    let dir = crate::media_test_util::tmp_dir("quick-clip-bad");
    let empty = dir.join("empty.mp4");
    std::fs::write(&empty, b"").unwrap();
    let garbage = dir.join("garbage.mov");
    std::fs::write(&garbage, [0x42u8; 4096]).unwrap();
    let too_many: Vec<String> = (0..300).map(|i| format!("/nonexistent/{i}.mov")).collect();
    for p in [
        json!({}),
        json!({"paths": []}),
        json!({"paths": "x.mov"}),
        json!({"paths": [1, 2]}),
        json!({"paths": too_many}),
        json!({"paths": ["/nonexistent/quick-clip.mov"]}),
        json!({"paths": [empty.to_string_lossy()]}),
        json!({"paths": [garbage.to_string_lossy()]}),
        json!({"paths": [garbage.to_string_lossy()], "aspect": "3:2"}),
        json!({"paths": [garbage.to_string_lossy()], "aspect": 916}),
    ] {
        assert!(s.execute("quickClip.newFromMedia", p.clone()).is_err(), "{p}");
        assert_eq!(s.project.items.len(), 0, "{p}: nothing was left behind");
        assert!(!s.state.quick_clip);
    }
    for p in [json!({"sequence": 999_999}), json!({"sequence": "x"}), json!({"aspect": "2:1"}), json!({"create": false})] {
        assert!(s.execute("quickClip.open", p.clone()).is_err(), "{p}");
    }
    assert!(s.execute("quickClip.openInEditor", json!({})).is_err(), "nothing to open");
    // a project item that is not a sequence is refused as `sequence`
    let r = s.execute("file.newColorMatte", json!({"color": "#ffffff", "seconds": 1.0})).unwrap();
    assert!(s.execute("quickClip.open", json!({"sequence": r["item"]})).is_err());
    // and the quick mode still works afterwards
    let r = s.execute("quickClip.open", json!({})).unwrap();
    assert_eq!(r["aspect"], "9:16");
    let _ = std::fs::remove_dir_all(dir);
}
