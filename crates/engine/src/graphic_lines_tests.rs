//! CFA4-EXPLAINER-VIDEO-001 EX-1: lines, arrows and connectors (AC-1, AC-2).

use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;
use cfa4_project::graphic::LayerContent;
use cfa4_project::{ClipId, TrackItem};
use cfa4_render::graphic_clip::{item_layer_specs, layer_matrix};
use cfa4_time::Tick;

fn demo(dir: &str) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.prefs_path = Some(tmp_dir(dir).join("prefs.json"));
    s.execute("playhead.set", json!({"seconds": 600})).unwrap();
    s
}

fn item(s: &Session, clip: ClipId) -> TrackItem {
    s.active_sequence().unwrap().find_item(clip).unwrap().1.clone()
}

fn canvas(s: &Session) -> (u32, u32) {
    let q = s.active_sequence().unwrap();
    (q.settings.width, q.settings.height)
}

/// The ends of the line with `uid` as drawn `after` the clip starts, on the canvas.
fn ends(s: &Session, clip: ClipId, uid: u64, after: Tick) -> [[f64; 2]; 2] {
    let it = item(s, clip);
    let specs = item_layer_specs(&it, it.source_in + after, canvas(s));
    let spec = specs.iter().map(|(_, sp)| sp).find(|sp| sp.uid == uid).unwrap();
    let LayerContent::Shape(sh) = &spec.content else { panic!("not a shape") };
    let m = layer_matrix(spec);
    let at = |p: [f32; 2]| {
        let q = m.apply(cfa4_geom::Vec2::new(f64::from(p[0]), f64::from(p[1])));
        [q.x, q.y]
    };
    let pts = cfa4_render::line::line_points(sh);
    [at(pts[0]), at(pts[pts.len() - 1])]
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01
}

/// Two 200×100 boxes side by side and an arrow tied to both: `(session, clip, a, b, line)` uids.
fn diagram(dir: &str) -> (Session, ClipId, u64, u64, u64) {
    let mut s = demo(dir);
    let r = s.execute("graphics.newShape", json!({"shape": "rectangle", "position": [400, 500], "size": [200, 100]})).unwrap();
    let clip = ClipId(r["clip"].as_u64().unwrap());
    let a = r["uid"].as_u64().unwrap();
    let b = s.execute("graphics.newShape", json!({"clip": clip.0, "shape": "rectangle", "position": [1200, 500], "size": [200, 100]})).unwrap()["uid"]
        .as_u64()
        .unwrap();
    let line = s.execute("graphics.newLine", json!({"clip": clip.0, "from": a, "to": b, "endCap": "arrow"})).unwrap()["uid"].as_u64().unwrap();
    (s, clip, a, b, line)
}

#[test]
fn a_connector_stays_on_the_edges_while_its_target_moves_scales_and_animates() {
    let (mut s, clip, _, b, line) = diagram("lines-follow");
    assert_eq!(ends(&s, clip, line, Tick(0)), [[500.0, 500.0], [1100.0, 500.0]]);
    // moved below: the nearest edges change
    s.execute("graphics.set", json!({"clip": clip.0, "uid": b, "props": {"position": [400, 900]}})).unwrap();
    assert_eq!(ends(&s, clip, line, Tick(0)), [[400.0, 550.0], [400.0, 850.0]]);
    s.execute("graphics.set", json!({"clip": clip.0, "uid": b, "props": {"position": [1200, 500], "scale": 200}})).unwrap();
    assert!(close(ends(&s, clip, line, Tick(0))[1], [1000.0, 500.0]));
    // animation: the end follows the keyframed position
    let it = item(&s, clip);
    let index = it.effects.iter().position(|e| e.layer.as_ref().is_some_and(|x| x.uid == b)).unwrap();
    let start = it.source_in;
    s.edit_sequence("key", move |q, _, _| {
        let (_, it) = q.find_item_mut(clip).unwrap();
        let p = it.effects[index].params.get_mut("position").unwrap();
        p.add_keyframe(start);
        p.add_keyframe(start + Tick::from_seconds_f64(2.0));
        p.set_at(start + Tick::from_seconds_f64(2.0), cfa4_project::ParamValue::Vec2(cfa4_geom::Vec2::new(1600.0, 500.0)));
        Ok(())
    })
    .unwrap();
    assert!(close(ends(&s, clip, line, Tick::from_seconds_f64(2.0))[1], [1400.0, 500.0]));
    assert!(close(ends(&s, clip, line, Tick::from_seconds_f64(1.0))[1], [1200.0, 500.0]));
}

#[test]
fn a_named_side_and_an_elbow_route() {
    let (mut s, clip, a, b, line) = diagram("lines-elbow");
    s.execute("graphics.set", json!({"clip": clip.0, "uid": b, "props": {"position": [1200, 800]}})).unwrap();
    s.execute("graphics.connect", json!({"clip": clip.0, "uid": line, "from": a, "fromSide": "right", "to": b, "toSide": "left"})).unwrap();
    s.execute("graphics.set", json!({"clip": clip.0, "uid": line, "props": {"route": "elbow"}})).unwrap();
    let it = item(&s, clip);
    let spec = item_layer_specs(&it, it.source_in, canvas(&s)).into_iter().map(|(_, sp)| sp).find(|sp| sp.uid == line).unwrap();
    let LayerContent::Shape(sh) = &spec.content else { panic!() };
    assert_eq!(sh.points.len(), 4);
    assert_eq!(ends(&s, clip, line, Tick(0)), [[500.0, 500.0], [1100.0, 800.0]]);
}

#[test]
fn removing_a_target_leaves_the_end_where_it_was_and_undo_restores_the_tie() {
    for via_effects in [false, true] {
        let (mut s, clip, a, b, line) = diagram(if via_effects { "lines-remove-fx" } else { "lines-remove" });
        s.execute("graphics.set", json!({"clip": clip.0, "uid": b, "props": {"position": [1200, 700]}})).unwrap();
        let before = ends(&s, clip, line, Tick(0));
        if via_effects {
            let index = item(&s, clip).effects.iter().position(|e| e.layer.as_ref().is_some_and(|x| x.uid == b)).unwrap();
            s.execute("effects.remove", json!({"clip": clip.0, "index": index})).unwrap();
        } else {
            s.execute("graphics.deleteLayer", json!({"clip": clip.0, "uid": b})).unwrap();
        }
        let after = ends(&s, clip, line, Tick(0));
        assert!(close(after[0], before[0]) && close(after[1], before[1]), "{before:?} {after:?}");
        let tie = |s: &Session| item(s, clip).effects.iter().find_map(|e| e.layer.as_ref().and_then(|x| x.connect.clone())).unwrap();
        assert!(tie(&s).to.is_none());
        assert_eq!(tie(&s).from.map(|e| e.uid), Some(a));
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(tie(&s).to.map(|e| e.uid), Some(b));
    }
}

#[test]
fn disconnect_bakes_the_shown_place_or_moves_one_end() {
    let (mut s, clip, _, _, line) = diagram("lines-disconnect");
    let before = ends(&s, clip, line, Tick(0));
    s.execute("graphics.disconnect", json!({"clip": clip.0, "uid": line, "end": "start"})).unwrap();
    assert_eq!(ends(&s, clip, line, Tick(0)), before);
    s.execute("graphics.disconnect", json!({"clip": clip.0, "uid": line, "end": "end", "point": [900, 100]})).unwrap();
    assert!(close(ends(&s, clip, line, Tick(0))[1], [900.0, 100.0]));
    let it = item(&s, clip);
    assert!(it.effects.iter().all(|e| e.layer.as_ref().is_none_or(|x| x.connect.is_none())));
}

#[test]
fn a_saved_line_reopens_the_same_and_an_older_project_is_unchanged() {
    let (s, clip, _, _, line) = diagram("lines-save");
    let text = serde_json::to_string(s.project.as_ref()).unwrap();
    let back: cfa4_project::Project = serde_json::from_str(&text).unwrap();
    assert_eq!(serde_json::to_string(&back).unwrap(), text);
    let reopened = back.sequences().find_map(|q| match &q.kind {
        cfa4_project::ItemKind::Sequence(sq) => sq.find_item(clip).map(|(_, it)| it.clone()),
        _ => None,
    });
    assert_eq!(reopened.unwrap().effects, item(&s, clip).effects);
    assert_eq!(ends(&s, clip, line, Tick(0)), [[500.0, 500.0], [1100.0, 500.0]]);
    // a layer without a tie writes nothing new
    let plain = cfa4_project::graphic_design::LayerExtra { uid: 3, ..Default::default() };
    assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"uid":3}"#);
}

#[test]
fn hostile_input_is_refused_or_drawn_as_nothing() {
    let (mut s, clip, a, _, line) = diagram("lines-hostile");
    let refused = |s: &mut Session, cmd: &str, p: Value| assert!(s.execute(cmd, p.clone()).is_err(), "{cmd} {p}");
    refused(&mut s, "graphics.newLine", json!({"points": [[0, 0]]}));
    refused(&mut s, "graphics.newLine", json!({"points": vec![[0, 0]; 65]}));
    refused(&mut s, "graphics.newLine", json!({"points": [[0, 0], [1e12, 0]]}));
    refused(&mut s, "graphics.newLine", json!({"points": [[0, 0], [null, 0]]}));
    refused(&mut s, "graphics.newLine", json!({"width": -1}));
    refused(&mut s, "graphics.newLine", json!({"endCap": "star"}));
    refused(&mut s, "graphics.newLine", json!({"from": a}));
    refused(&mut s, "graphics.connect", json!({"clip": clip.0, "uid": line, "from": 999}));
    // a line cannot be a target, so ties cannot go round in a circle
    refused(&mut s, "graphics.connect", json!({"clip": clip.0, "uid": line, "from": line}));
    refused(&mut s, "graphics.connect", json!({"clip": clip.0, "uid": a, "from": a}));
    refused(&mut s, "graphics.connect", json!({"clip": clip.0, "uid": line}));
    refused(&mut s, "graphics.disconnect", json!({"clip": clip.0, "uid": line, "point": [0, 0]}));
    let shape = cfa4_project::graphic::ShapeProps {
        shape: cfa4_project::graphic::SHAPE_LINE,
        size: (f32::NAN, 0.0),
        sides: 3,
        corner_radius: 0.0,
        points: vec![[f32::NAN, 0.0], [f32::INFINITY, 1.0]],
        trim: None,
        line: cfa4_project::graphic::LineProps { width: f32::NAN, start_cap: 1, end_cap: 2, ..Default::default() },
    };
    assert!(cfa4_render::line::line_path(&shape).is_empty());
}

#[test]
fn the_overlay_reports_line_ends_and_the_arrow_has_ink_at_its_tip() {
    let (mut s, clip, _, _, line) = diagram("lines-overlay");
    let v = s.execute("program.overlay", json!({})).unwrap();
    let layer = v["graphics"]["layers"].as_array().unwrap().iter().find(|l| l["uid"] == line).unwrap().clone();
    assert!(layer["shape"]["line"]["ends"].as_array().is_some_and(|e| e.len() == 2), "{layer}");
    let it = item(&s, clip);
    let spec = item_layer_specs(&it, it.source_in, canvas(&s)).into_iter().map(|(_, sp)| sp).find(|sp| sp.uid == line).unwrap();
    let m = cfa4_render::graphic_clip::xform(&layer_matrix(&spec));
    let (w, h) = canvas(&s);
    let raster = cfa4_render::graphic_clip::raster_layer(&spec, &m, w as usize, h as usize).unwrap();
    let alpha = |x: i32, y: i32| raster.img.px[((y - raster.y) as usize * raster.img.w + (x - raster.x) as usize) * 4 + 3];
    // the head is wider than the body just behind the tip, and nothing is past the tip
    assert!(alpha(1080, 508) > 0.9, "head");
    assert!(alpha(1103, 500) < 0.1, "nothing past the tip");
    assert!(alpha(800, 509) < 0.1, "body is thin");
    assert!(alpha(800, 500) > 0.9, "body");
}

#[test]
fn a_line_ends_at_the_card_of_a_text_with_a_background() {
    let mut s = demo("line-card");
    let r = s.execute("graphics.newShape", json!({"shape": "rectangle", "position": [400, 500], "size": [200, 100]})).unwrap();
    let clip = ClipId(r["clip"].as_u64().unwrap());
    let a = r["uid"].as_u64().unwrap();
    let text = s.execute("graphics.newText", json!({"clip": clip.0, "text": "Target", "position": [1200, 500]})).unwrap();
    let b = text["uid"].as_u64().unwrap();
    let line = s.execute("graphics.newLine", json!({"clip": clip.0, "from": a, "to": b, "toSide": "left"})).unwrap()["uid"].as_u64().unwrap();
    let bare = ends(&s, clip, line, Tick::ZERO)[1];
    s.execute("graphics.set", json!({"clip": clip.0, "uid": b, "props": {"background": true, "background_size": 30.0}})).unwrap();
    let carded = ends(&s, clip, line, Tick::ZERO)[1];
    assert!(close(carded, [bare[0] - 30.0, bare[1]]), "{bare:?} {carded:?}");
}
