//! `soundDesign.*` (M5, AC-22): generator list, preview, create as one undo step, refused input.

use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn scene() -> Value {
    json!({"durationMs": 500, "layers": [
        {"kind": "footstep", "hardness": 0.8},
        {"kind": "engine_rpm", "startMs": 100, "cylinders": 6, "gain": 0.5, "pan": -0.5, "fadeInMs": 20},
    ]})
}

fn audio_clips(s: &Session) -> usize {
    s.active_sequence().unwrap().audio_tracks.iter().map(|t| t.items.len()).sum()
}

#[test]
fn every_listed_generator_previews_with_its_defaults() {
    let mut s = demo();
    let list = s.execute("soundDesign.generators", json!({})).unwrap();
    let list = list["generators"].as_array().unwrap();
    assert_eq!(list.len(), 8);
    for g in list {
        let r = s.execute("soundDesign.preview", json!({"scene": {"durationMs": 50, "layers": [{"kind": g["kind"]}]}})).unwrap();
        assert!(std::path::Path::new(r["path"].as_str().unwrap()).is_file(), "{g}");
        assert!(r["peak"].as_f64().unwrap() > 0.0, "{g}");
    }
}

#[test]
fn create_places_a_new_file_in_one_undo_step() {
    let d = tmp_dir("sound-design");
    let mut s = demo();
    let (items, clips, undo) = (s.project.items.len(), audio_clips(&s), s.history.undo.len());
    let r = s.execute("soundDesign.create", json!({"scene": scene(), "seconds": 60.0, "dir": d.to_string_lossy()})).unwrap();
    let path = r["path"].as_str().unwrap();
    assert!(std::path::Path::new(path).is_file());
    assert_eq!(audio_clips(&s), clips + 1);
    assert_eq!(s.history.undo.len(), undo + 1);
    let item = s.project.items.values().find(|i| i.metadata.contains_key("soundDesign.scene")).unwrap();
    assert_eq!(item.metadata.get("soundDesign.sha256").map(String::as_str), r["sha256"].as_str());
    // the same scene gives the same sound, in a second file
    let again = s.execute("soundDesign.create", json!({"scene": scene(), "seconds": 70.0, "dir": d.to_string_lossy()})).unwrap();
    assert_eq!(again["sha256"], r["sha256"]);
    assert_ne!(again["path"], r["path"]);
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!((s.project.items.len(), audio_clips(&s)), (items, clips));
}

#[test]
fn bad_scenes_are_refused_and_change_nothing() {
    let d = tmp_dir("sound-design-bad");
    let mut s = demo();
    let undo = s.history.undo.len();
    let layer = |l: Value| json!({"durationMs": 100, "layers": [l]});
    for bad in [
        json!({"durationMs": 100, "layers": []}),
        json!({"durationMs": 0, "layers": [{"kind": "wind"}]}),
        json!({"durationMs": 60_001, "layers": [{"kind": "wind"}]}),
        layer(json!({"kind": "thunder"})),
        layer(json!({"kind": "wind", "intensity": 2})),
        layer(json!({"kind": "wind", "density": 0.5})),
        layer(json!({"kind": "wind", "startMs": 100})),
        layer(json!({"kind": "wind", "gain": -1})),
        layer(json!({"kind": "engine_rpm", "cylinders": 2.5})),
        json!({"durationMs": 100, "layers": vec![json!({"kind": "wind"}); 65]}),
    ] {
        assert!(s.execute("soundDesign.create", json!({"scene": bad, "dir": d.to_string_lossy()})).is_err(), "{bad}");
    }
    assert_eq!(s.history.undo.len(), undo);
    assert_eq!(std::fs::read_dir(&d).map(|r| r.count()).unwrap_or(0), 0);
}
