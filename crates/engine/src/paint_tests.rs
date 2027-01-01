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
        json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "tool": "brush"}),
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
fn a_healing_stroke_needs_a_source_and_a_limited_extent() {
    let (mut s, clip) = demo();
    assert!(s.execute("paint.addStroke", json!({"clip": clip, "tool": "heal", "points": [[1, 1]]})).is_err());
    assert!(s.execute("paint.addStroke", json!({"clip": clip, "tool": "heal", "points": [[0, 0], [5000, 0]], "source": [9, 9]})).is_err());
    let r = s.execute("paint.addStroke", json!({"clip": clip, "tool": "heal", "points": [[100, 100]], "source": [9, 9]})).unwrap();
    assert_eq!(strokes(&mut s, clip)[0]["tool"], "heal");
    assert_eq!(strokes(&mut s, clip)[0]["bounds"], json!([100.0, 100.0, 100.0, 100.0]));
    assert!(s.execute("paint.setStroke", json!({"clip": clip, "id": r["id"], "size": 2000})).is_ok());
}

#[test]
fn a_stroke_follows_a_tracked_plane_within_a_pixel() {
    use crate::masks_tests::{tracking_session, truth};
    use cfa4_geom::Vec2;
    let (mut s, clip) = tracking_session();
    let clip = clip.0;
    let seq = s.active_sequence().unwrap();
    let start = seq.find_item(cfa4_project::ClipId(clip)).unwrap().1.start;
    let frame = seq.settings.frame_rate.frame_duration();
    let time = start.0 + frame.0 * 10;
    s.execute("playhead.set", json!({"time": time})).unwrap();
    let at = |k: f64, x: f64, y: f64| truth(k).apply(Vec2::new(x, y));
    let spot = at(10.0, 5.0, -5.0);
    let r = s.execute("paint.addStroke", json!({"clip": clip, "tool": "heal", "points": [[spot.x, spot.y]], "source": [spot.x + 20.0, spot.y]})).unwrap();
    let id = r["id"].as_u64().unwrap();
    let corners: Vec<[f64; 2]> =
        [(-40.0, -40.0), (40.0, -40.0), (40.0, 40.0), (-40.0, 40.0)].iter().map(|&(x, y)| at(10.0, x, y)).map(|p| [p.x, p.y]).collect();
    let job = s.execute("tracking.plane", json!({"clip": clip, "corners": corners, "frames": 8, "wait": true})).unwrap()["job"].clone();
    let followed = s.execute("paint.follow", json!({"clip": clip, "ids": [id], "plane": [job]})).unwrap();
    assert_eq!(followed["keys"], 9);

    let it = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.clone();
    let paint = it.effects.iter().find_map(|e| e.paint.as_deref()).unwrap();
    let track = &paint.tracks[0];
    let map = |k: i64, p: Vec2| {
        let q = track.quad_at(it.effect_time_at(cfa4_time::Tick(start.0 + frame.0 * k))).unwrap();
        let narrow = |q: [[f32; 2]; 4]| q.map(|c| Vec2::new(f64::from(c[0]), f64::from(c[1])));
        cfa4_render::homography::Homography::from_points(&narrow(track.reference), &narrow(q)).unwrap().apply(p).unwrap()
    };
    let mut worst = 0.0f64;
    for k in 10..=18 {
        let (got, want) = (map(k, spot), at(k as f64, 5.0, -5.0));
        worst = worst.max(((got.x - want.x).powi(2) + (got.y - want.y).powi(2)).sqrt());
    }
    eprintln!("followed retouch: worst slip {worst:.2} px");
    assert!(worst <= 1.0, "the patch slips {worst} px");

    // the frames the track does not cover are named
    let list = s.execute("paint.list", json!({"clip": clip})).unwrap();
    assert_eq!(list["strokes"][0]["follow"], 1);
    let first = start.0 / frame.0;
    assert_eq!(list["tracks"][0]["missing"][0], json!([first, first + 9]));
    assert_eq!(list["tracks"][0]["missing"][1][0], first + 19);

    // a hand correction fills a missing frame, and is one undo step
    let lost = it.effect_time_at(cfa4_time::Tick(start.0 + frame.0 * 19)).0;
    s.execute("paint.setTrackKey", json!({"clip": clip, "track": 1, "time": lost, "offset": [1.0, 0.0]})).unwrap();
    let list = s.execute("paint.list", json!({"clip": clip})).unwrap();
    assert_eq!(list["tracks"][0]["keys"], 10);
    assert_eq!(list["tracks"][0]["missing"][1][0], first + 20);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.execute("paint.list", json!({"clip": clip})).unwrap()["tracks"][0]["keys"], 9);

    for bad in [
        json!({"clip": clip, "track": 9, "offset": [0, 0]}),
        json!({"clip": clip, "track": 1}),
        json!({"clip": clip, "track": 1, "offset": [0, 0], "corners": [[0, 0], [1, 0], [1, 1], [0, 1]]}),
        json!({"clip": clip, "track": 1, "offset": [1.0e9, 0]}),
        json!({"clip": clip, "track": 1, "corners": [[0, 0]]}),
    ] {
        assert!(s.execute("paint.setTrackKey", bad.clone()).is_err(), "{bad}");
    }
    for bad in [
        json!({"clip": clip, "ids": [id]}),
        json!({"clip": clip, "ids": [], "plane": job}),
        json!({"clip": clip, "ids": [99], "plane": job}),
        json!({"clip": clip, "ids": [id], "plane": 12345}),
        json!({"clip": clip, "ids": [id], "object": 12345}),
        json!({"clip": clip, "ids": [id], "plane": job, "time": start.0}),
    ] {
        assert!(s.execute("paint.follow", bad.clone()).is_err(), "{bad}");
    }

    // without a follower the track goes
    s.execute("paint.unfollow", json!({"clip": clip, "ids": [id]})).unwrap();
    assert_eq!(s.execute("paint.list", json!({"clip": clip})).unwrap()["tracks"], json!([]));
}
