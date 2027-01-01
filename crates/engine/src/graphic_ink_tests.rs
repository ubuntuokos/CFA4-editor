//! CFA4-DIGITAL-DRAWING-001 D4: `graphics.addInkStroke` (one stroke = one command = one undo step),
//! the Ink layer's data and its save and reopen.

use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;
use cfa4_project::ClipId;
use cfa4_project::graphic::{self, LayerContent, layer_indices};

fn demo(dir: &str) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.prefs_path = Some(tmp_dir(dir).join("prefs.json"));
    s.execute("playhead.set", json!({"seconds": 600})).unwrap();
    s
}

fn stroke(n: usize) -> Value {
    let pts: Vec<Value> = (0..n).map(|i| json!({"x": i as f64, "y": 2.0 * i as f64, "pressure": 0.5})).collect();
    json!({"color": "#FF8800", "width": 6.0, "opacity": 0.9, "start": 0, "points": pts})
}

fn clip_with_shape(s: &mut Session) -> ClipId {
    let r = s.execute("graphics.newShape", json!({"shape": "rectangle", "position": [400, 500], "size": [200, 100]})).unwrap();
    ClipId(r["clip"].as_u64().unwrap())
}

fn ink_layers(s: &Session, clip: ClipId) -> Vec<Vec<cfa4_project::graphic_ink::InkStroke>> {
    let it = s.active_sequence().unwrap().find_item(clip).unwrap().1;
    it.effects.iter().filter(|e| e.effect == graphic::INK_LAYER).map(|e| e.layer.as_ref().map(|l| l.ink.clone()).unwrap_or_default()).collect()
}

#[test]
fn the_first_stroke_makes_the_layer_and_every_stroke_is_one_undo_step() {
    let mut s = demo("ink-undo");
    let clip = clip_with_shape(&mut s);
    let a = s.execute("graphics.addInkStroke", json!({"clip": clip.0, "stroke": stroke(5)})).unwrap();
    assert_eq!(a["stroke"], 1);
    assert_eq!(ink_layers(&s, clip).len(), 1, "the first stroke created the layer");
    let b = s.execute("graphics.addInkStroke", json!({"clip": clip.0, "stroke": stroke(3)})).unwrap();
    assert_eq!((b["stroke"].clone(), b["uid"].clone()), (json!(2), a["uid"].clone()), "the same layer, the next id");
    assert_eq!(ink_layers(&s, clip)[0].len(), 2);
    // undo takes back exactly the last stroke
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!((ink_layers(&s, clip).len(), ink_layers(&s, clip)[0].len()), (1, 1));
    // and the next undo takes back the first stroke together with the layer it made
    s.execute("edit.undo", json!({})).unwrap();
    assert!(ink_layers(&s, clip).is_empty());
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(ink_layers(&s, clip)[0].len(), 1);
}

#[test]
fn the_layer_evaluates_as_ink_and_is_not_a_second_drawn_kind() {
    let mut s = demo("ink-eval");
    let clip = clip_with_shape(&mut s);
    s.execute("graphics.addInkStroke", json!({"clip": clip.0, "stroke": stroke(4)})).unwrap();
    let it = s.active_sequence().unwrap().find_item(clip).unwrap().1.clone();
    let (w, h) = {
        let q = s.active_sequence().unwrap();
        (q.settings.width, q.settings.height)
    };
    let specs = cfa4_render::graphic_clip::item_layer_specs(&it, it.source_in, (w, h));
    let ink: Vec<_> = specs.iter().filter_map(|(_, sp)| if let LayerContent::Ink(i) = &sp.content { Some(i) } else { None }).collect();
    assert_eq!(ink.len(), 1);
    assert_eq!(ink[0].strokes[0].points.len(), 4);
    assert_eq!(layer_indices(&it.effects).len(), 2, "the shape and the ink layer");
}

#[test]
fn a_bad_stroke_changes_nothing() {
    let mut s = demo("ink-bad");
    let clip = clip_with_shape(&mut s);
    let before = ink_layers(&s, clip).len();
    for bad in [
        json!({"color": "red", "width": 1.0, "opacity": 1.0, "points": [{"x": 0.0, "y": 0.0}]}),
        json!({"color": "#ffffff", "width": 1.0, "opacity": 1.0, "points": []}),
        json!({"color": "#ffffff", "width": 1.0, "opacity": 1.0, "points": [{"x": 1e30, "y": 0.0}]}),
        json!({"color": "#ffffff", "width": 1.0, "opacity": 1.0, "points": [{"x": 0.0, "y": 0.0}], "schema": 99}),
        json!("junk"),
    ] {
        assert!(s.execute("graphics.addInkStroke", json!({"clip": clip.0, "stroke": bad})).is_err());
    }
    assert!(s.execute("graphics.addInkStroke", json!({"clip": clip.0})).is_err());
    assert_eq!(ink_layers(&s, clip).len(), before, "no layer was left behind");
    // a point count above the bound is cut, not refused
    s.execute("graphics.addInkStroke", json!({"clip": clip.0, "stroke": stroke(cfa4_project::graphic_ink::MAX_POINTS_PER_STROKE + 10)})).unwrap();
    assert_eq!(ink_layers(&s, clip)[0][0].points.len(), cfa4_project::graphic_ink::MAX_POINTS_PER_STROKE);
}

#[test]
fn a_named_layer_must_be_an_ink_layer() {
    let mut s = demo("ink-named");
    let clip = clip_with_shape(&mut s);
    let r = s.execute("graphics.addInkStroke", json!({"clip": clip.0, "stroke": stroke(2)})).unwrap();
    // layer 0 is the shape
    assert!(s.execute("graphics.addInkStroke", json!({"clip": clip.0, "layer": 0, "stroke": stroke(2)})).is_err());
    s.execute("graphics.addInkStroke", json!({"clip": clip.0, "uid": r["uid"].clone(), "stroke": stroke(2)})).unwrap();
    assert_eq!(ink_layers(&s, clip)[0].len(), 2);
}

#[test]
fn the_strokes_are_saved_and_come_back() {
    let mut s = demo("ink-save");
    let clip = clip_with_shape(&mut s);
    s.execute("graphics.addInkStroke", json!({"clip": clip.0, "stroke": stroke(6)})).unwrap();
    let want = ink_layers(&s, clip);
    let proj = tmp_dir("ink-save").join("ink.fcproj");
    s.execute("file.saveAs", json!({"path": proj.to_string_lossy()})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": proj.to_string_lossy()})).unwrap();
    assert_eq!(ink_layers(&t, clip), want);
    assert_eq!(want[0][0].points[3].pressure, Some(0.5));
}
