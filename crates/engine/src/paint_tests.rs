use cfa4_project::paint::{CloneTime, PaintTool};
use serde_json::{Value, json};

use crate::Session;

fn demo() -> (Session, u64) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let clip = s.active_sequence().unwrap().video_tracks[0].items[1].id.0;
    s.execute("playhead.set", json!({"time": s.active_sequence().unwrap().video_tracks[0].items[1].start.0})).unwrap();
    (s, clip)
}

fn strokes(s: &mut Session, clip: u64) -> Vec<Value> {
    s.execute("paint.list", json!({"clip": clip})).unwrap()["strokes"].as_array().unwrap().clone()
}

fn effects(s: &Session, clip: u64) -> Vec<String> {
    let (_, it) = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap();
    it.effects.iter().map(|e| e.effect.clone()).collect()
}

#[test]
fn a_stroke_adds_the_effect_and_is_one_undo_step() {
    let (mut s, clip) = demo();
    let before = effects(&s, clip);
    let r = s.execute("paint.addStroke", json!({"clip": clip, "points": [[10, 10], [20, 10, 0.5, 100]], "source": [50, 60], "size": 30})).unwrap();
    assert_eq!(r["id"], 1);
    assert_eq!(effects(&s, clip).len(), before.len() + 1);
    let l = strokes(&mut s, clip);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0]["points"], 2);
    assert_eq!(l[0]["clone"]["anchor"], json!([10.0, 10.0]));
    assert_eq!(l[0]["range"], Value::Null);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(effects(&s, clip), before);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(strokes(&mut s, clip).len(), 1);
}

#[test]
fn strokes_can_be_changed_removed_and_cleared() {
    let (mut s, clip) = demo();
    for _ in 0..3 {
        s.execute("paint.addStroke", json!({"clip": clip, "tool": "erase", "points": [[1, 1]]})).unwrap();
    }
    s.execute("paint.setStroke", json!({"clip": clip, "id": 2, "enabled": false, "opacity": 0.25, "range": "frame"})).unwrap();
    let l = strokes(&mut s, clip);
    assert_eq!((l[1]["enabled"].clone(), l[1]["brush"]["opacity"].clone()), (json!(false), json!(0.25)));
    let range = &l[1]["range"];
    assert!(range["end"].as_i64() > range["start"].as_i64());
    s.execute("paint.removeStroke", json!({"clip": clip, "id": 2})).unwrap();
    assert!(s.execute("paint.removeStroke", json!({"clip": clip, "id": 2})).is_err());
    // ids are not used again
    let r = s.execute("paint.addStroke", json!({"clip": clip, "tool": "erase", "points": [[1, 1]]})).unwrap();
    assert_eq!(r["id"], 4);
    assert_eq!(s.execute("paint.clear", json!({"clip": clip})).unwrap()["removed"], 3);
    assert!(strokes(&mut s, clip).is_empty());
}

#[test]
fn bad_input_is_refused_and_changes_nothing() {
    let (mut s, clip) = demo();
    let before = effects(&s, clip);
    for bad in [
        json!({"clip": clip, "points": [[1, 1]]}),
        json!({"clip": clip, "points": [], "source": [0, 0]}),
        json!({"clip": clip, "points": [[1]], "source": [0, 0]}),
        json!({"clip": clip, "points": [[1, 1, 2.0]], "source": [0, 0]}),
        json!({"clip": clip, "points": [[1.0e9, 1]], "source": [0, 0]}),
        json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "size": 5000}),
        json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "scale": 0}),
        json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "frameOffset": 1, "sourceTime": 5}),
        json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "range": {"start": 5, "end": 5}}),
        json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "tool": "smudge"}),
        json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "effect": 0}),
        json!({"clip": 987_654_321, "points": [[1, 1]], "source": [0, 0]}),
    ] {
        assert!(s.execute("paint.addStroke", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(effects(&s, clip), before);
}

#[test]
fn a_painted_project_survives_save_and_reopen() {
    let (mut s, clip) = demo();
    s.execute("paint.addStroke", json!({"clip": clip, "points": [[10, 10]], "source": [50, 60], "frameOffset": -3, "mirror": true})).unwrap();
    let text = s.project.to_json();
    let back = cfa4_project::Project::from_json(&text).unwrap();
    let stroke = back
        .items
        .values()
        .filter_map(|i| match &i.kind {
            cfa4_project::ItemKind::Sequence(q) => Some(q),
            _ => None,
        })
        .flat_map(|q| q.video_tracks.iter().flat_map(|t| &t.items))
        .filter(|c| c.id.0 == clip)
        .find_map(|c| c.effect("paint").and_then(|e| e.paint.clone()))
        .unwrap();
    assert_eq!(stroke.strokes[0].tool, PaintTool::Clone);
    let c = stroke.strokes[0].clone.unwrap();
    assert_eq!((c.time, c.mirror), (CloneTime::Offset(-3), true));
}

#[test]
fn smoothing_taper_and_symmetry_are_stored_changed_and_refused_when_wrong() {
    let (mut s, clip) = demo();
    s.execute(
        "paint.addStroke",
        json!({"clip": clip, "tool": "erase", "points": [[1, 1], [9, 9]], "smoothing": 0.5, "taperIn": 8, "taperOut": 4, "pressureCurve": 2,
               "symmetry": "radial", "center": [100, 50], "copies": 5}),
    )
    .unwrap();
    let l = strokes(&mut s, clip);
    assert_eq!(l[0]["brush"]["smoothing"], json!(0.5));
    assert_eq!(l[0]["brush"]["taper_in"], json!(8.0));
    assert_eq!(l[0]["symmetry"], json!({"center": [100.0, 50.0], "mode": {"radial": 5}}));
    // a new centre keeps the mode; another mode keeps the centre; "none" removes it
    s.execute("paint.setStroke", json!({"clip": clip, "id": 1, "center": [10, 20]})).unwrap();
    assert_eq!(strokes(&mut s, clip)[0]["symmetry"], json!({"center": [10.0, 20.0], "mode": {"radial": 5}}));
    s.execute("paint.setStroke", json!({"clip": clip, "id": 1, "symmetry": "vertical"})).unwrap();
    assert_eq!(strokes(&mut s, clip)[0]["symmetry"], json!({"center": [10.0, 20.0], "mode": "vertical"}));
    s.execute("paint.setStroke", json!({"clip": clip, "id": 1, "symmetry": "none"})).unwrap();
    assert_eq!(strokes(&mut s, clip)[0]["symmetry"], Value::Null);
    for bad in [
        json!({"symmetry": "diagonal", "center": [0, 0]}),
        json!({"symmetry": "horizontal"}),
        json!({"symmetry": "radial", "center": [0, 0], "copies": 1}),
        json!({"symmetry": "radial", "center": [0, 0], "copies": 33}),
        json!({"symmetry": "horizontal", "center": [0, 0], "copies": 3}),
        json!({"center": [0, 0]}),
        json!({"smoothing": 2}),
        json!({"taperIn": -1}),
        json!({"pressureCurve": 0}),
    ] {
        let mut p = json!({"clip": clip, "tool": "erase", "points": [[1, 1]]});
        p.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(s.execute("paint.addStroke", p.clone()).is_err(), "{p}");
    }
    assert_eq!(strokes(&mut s, clip).len(), 1);
}

#[test]
fn brush_strokes_keep_their_preset_and_colour_in_the_project() {
    let (mut s, clip) = demo();
    s.execute("paint.addStroke", json!({"clip": clip, "tool": "brush", "points": [[10, 10], [40, 10]], "color": [1, 0, 0]})).unwrap();
    s.execute("paint.addStroke", json!({"clip": clip, "tool": "brush", "brush": "pen", "points": [[1, 1]]})).unwrap();
    let myb =
        r#"{"version":3,"settings":{"radius_logarithmic":{"base_value":2.0},"hardness":{"base_value":0.25},"dabs_per_actual_radius":{"base_value":2.0}}}"#;
    s.execute("paint.addStroke", json!({"clip": clip, "tool": "brush", "myb": myb, "points": [[1, 1]]})).unwrap();
    let l = strokes(&mut s, clip);
    assert_eq!((l[0]["tool"].clone(), l[0]["color"].clone(), l[1]["color"].clone()), (json!("brush"), json!([1.0, 0.0, 0.0]), json!([0.0, 0.0, 0.0])));
    // an imported brush starts from its own settings
    assert_eq!((l[2]["brush"]["hardness"].clone(), l[2]["brush"]["spacing"].clone()), (json!(0.25), json!(0.25)));
    s.execute("paint.setStroke", json!({"clip": clip, "id": 1, "color": [0, 1, 0]})).unwrap();

    let back = cfa4_project::Project::from_json(&s.project.to_json()).unwrap();
    let data = back
        .items
        .values()
        .filter_map(|i| i.as_sequence())
        .flat_map(|q| &q.video_tracks)
        .flat_map(|t| &t.items)
        .flat_map(|it| &it.effects)
        .find_map(|e| e.paint.as_deref())
        .unwrap();
    // the two pen strokes share one preset
    assert_eq!(data.presets.len(), 2);
    assert_eq!(data.strokes[0].raster.map(|r| (r.preset, r.color)), Some((0, [0.0, 1.0, 0.0])));
    assert_eq!(data.strokes[2].raster.map(|r| r.preset), Some(1));

    for bad in [
        json!({"clip": clip, "tool": "brush", "brush": "crayon", "points": [[1, 1]]}),
        json!({"clip": clip, "tool": "brush", "myb": "[", "points": [[1, 1]]}),
        json!({"clip": clip, "tool": "brush", "myb": myb, "brush": "pen", "points": [[1, 1]]}),
        json!({"clip": clip, "tool": "brush", "color": [2, 0, 0], "points": [[1, 1]]}),
        json!({"clip": clip, "tool": "brush", "color": "red", "points": [[1, 1]]}),
    ] {
        assert!(s.execute("paint.addStroke", bad).is_err());
    }
    assert_eq!(strokes(&mut s, clip).len(), 3);
    s.execute("paint.addStroke", json!({"clip": clip, "tool": "erase", "points": [[1, 1]]})).unwrap();
    assert!(s.execute("paint.setStroke", json!({"clip": clip, "id": 4, "color": [0, 0, 0]})).is_err());
}
