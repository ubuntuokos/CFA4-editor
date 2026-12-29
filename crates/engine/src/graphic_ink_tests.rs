use serde_json::{Value, json};

use crate::Session;

fn session() -> Session {
    let mut s = Session::default();
    s.execute("file.newSequence", json!({"width": 320, "height": 180})).unwrap();
    s
}

fn strokes(s: &Session, clip: u64) -> Vec<cfa4_project::ink::InkStroke> {
    let seq = s.active_sequence().unwrap();
    let (_, it) = seq.find_item(cfa4_project::ClipId(clip)).unwrap();
    it.effects.iter().filter_map(|e| e.layer.as_ref()?.ink.as_ref()).flat_map(|i| i.strokes.clone()).collect()
}

#[test]
fn the_first_stroke_makes_the_clip_and_each_stroke_is_one_undo_step() {
    let mut s = session();
    let r = s.execute("graphics.ink.addStroke", json!({"points": [[10, 20, 0.5], [100, 90]], "color": "#00ff00", "width": 6})).unwrap();
    let clip = r["clip"].as_u64().unwrap();
    let st = strokes(&s, clip);
    assert_eq!(st.len(), 1);
    assert_eq!((st[0].points[0].x, st[0].points[0].y, st[0].points[0].p), (-150.0, -70.0, Some(0.5)));
    assert_eq!((st[0].points[1].p, st[0].color), (None, [0.0, 1.0, 0.0, 1.0]));
    let r2 = s.execute("graphics.ink.addStroke", json!({"points": [[0, 0]]})).unwrap();
    assert_eq!((r2["clip"].as_u64(), r2["id"].as_u64()), (Some(clip), Some(2)));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(strokes(&s, clip).len(), 1);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(strokes(&s, clip).len(), 2);
    s.execute("graphics.ink.removeStroke", json!({"id": 1})).unwrap();
    assert_eq!(strokes(&s, clip)[0].id, 2);
}

#[test]
fn points_are_stored_relative_to_a_moved_and_scaled_layer() {
    let mut s = session();
    let clip = s.execute("graphics.ink.addStroke", json!({"points": [[160, 90]]})).unwrap()["clip"].as_u64().unwrap();
    s.execute("graphics.set", json!({"clip": clip, "layer": 0, "props": {"position": [100, 50], "scale": 200}})).unwrap();
    s.execute("graphics.ink.addStroke", json!({"points": [[120, 70]], "width": 10})).unwrap();
    let st = strokes(&s, clip);
    assert_eq!((st[1].points[0].x, st[1].points[0].y, st[1].width), (10.0, 10.0, 5.0));
}

#[test]
fn a_drawing_goes_over_other_layers_and_survives_the_project_file() {
    let mut s = session();
    let clip = s.execute("graphics.newRectangle", json!({})).unwrap()["clip"].as_u64().unwrap();
    let r = s.execute("graphics.ink.addStroke", json!({"points": [[1, 2], [3, 4]]})).unwrap();
    assert_eq!((r["clip"].as_u64(), r["layer"].as_u64()), (Some(clip), Some(1)));
    let json = serde_json::to_string(&s.project).unwrap();
    let back: cfa4_project::Project = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, &*s.project);
    assert!(json.contains("graphic_ink"));
}

#[test]
fn hostile_strokes_are_refused_and_change_nothing() {
    let mut s = session();
    let many: Vec<Value> = (0..=20_000).map(|i| json!([i, 0])).collect();
    for bad in [
        json!({}),
        json!({"points": []}),
        json!({"points": many}),
        json!({"points": [[1e12, 0]]}),
        json!({"points": [[0, 0, 1.5]]}),
        json!({"points": [[0, 0]], "width": -1}),
        json!({"points": [[0, 0]], "color": "red"}),
        json!({"points": [[0, 0]], "color": "#zzzzzz"}),
        json!({"points": [[0, 0]], "clip": 999}),
    ] {
        assert!(s.execute("graphics.ink.addStroke", bad).is_err());
    }
    assert!(s.active_sequence().unwrap().video_tracks.iter().all(|t| t.items.is_empty()));
}
