use serde_json::json;

use crate::Session;
use crate::masks_tests::tracking_session;
use cfa4_geom::Rect;
use cfa4_project::object::{ObjectId, ObjectSample, ObjectSource, ObjectTrack};
use cfa4_project::{ParamValue, TrackItem};
use cfa4_time::{FrameRate, Tick};

const RATE: FrameRate = FrameRate::FPS_24;

/// An object whose box starts 40×40 at (100, 80) and moves right by 5 px and grows by 2 px a
/// frame, frames 0..=9. Returns its id.
fn moving_object(s: &mut Session) -> u64 {
    let item = s.active_sequence().unwrap().video_tracks[0].items[0].item;
    s.edit("Create Object", move |pr, _| {
        let id = ObjectId(pr.alloc_id());
        let mut t = ObjectTrack::new(id, "Box", ObjectSource::Manual);
        for f in 0..10i64 {
            let w = 40.0 + 2.0 * f as f64;
            t.insert_sample(ObjectSample { time: RATE.tick_of(f), bbox: Rect::new(100.0 + 5.0 * f as f64, 80.0, w, w), score: 1.0, mask: None }).unwrap();
        }
        pr.objects.entry(item).or_default().push(t);
        Ok(id.0)
    })
    .unwrap()
}

fn clip(s: &Session) -> TrackItem {
    (*s.active_sequence().unwrap().video_tracks[0].items[0]).clone()
}

fn add_motion(s: &mut Session) {
    s.edit_sequence("Add Motion", |q, _, _| {
        let def = cfa4_project::find_effect("motion").unwrap();
        q.video_tracks[0].items[0].effects.push(def.instance());
        Ok(())
    })
    .unwrap();
}

fn keys(it: &TrackItem, effect: &str, param: &str) -> Vec<(Tick, ParamValue)> {
    it.effects
        .iter()
        .find(|e| e.effect == effect)
        .and_then(|e| e.params.get(param))
        .map(|p| p.keyframes.iter().map(|k| (k.time, k.value.clone())).collect())
        .unwrap_or_default()
}

#[test]
fn an_object_track_becomes_position_and_scale_keyframes_in_one_undo_step() {
    let (mut s, clip_id) = tracking_session();
    let id = moving_object(&mut s);
    add_motion(&mut s);
    let undo_before = s.history.undo.len();
    let r = s.execute("tracking.applyToEffect", json!({"clip": clip_id.0, "object": id})).unwrap();
    assert_eq!(r["keyframes"], 10);
    assert_eq!(s.history.undo.len(), undo_before + 1, "one undo step");

    let it = clip(&s);
    let pos = keys(&it, "motion", "position");
    assert_eq!(pos.len(), 10);
    let (w, h) = (f64::from(s.active_sequence().unwrap().settings.width), f64::from(s.active_sequence().unwrap().settings.height));
    // the clip is 320x240 in a 320x240 sequence: no offset, so the centre of the box is the position
    assert_eq!((w, h), (320.0, 240.0));
    for (f, (t, v)) in pos.iter().enumerate() {
        assert_eq!(*t, it.source_time_at(it.start + RATE.tick_of(f as i64)));
        let ParamValue::Vec2(p) = v else { panic!("position is a point") };
        let size = 40.0 + 2.0 * f as f64;
        assert!((p.x - (100.0 + 5.0 * f as f64 + size / 2.0)).abs() < 1e-6, "frame {f}: x {}", p.x);
        assert!((p.y - (80.0 + size / 2.0)).abs() < 1e-6, "frame {f}: y {}", p.y);
    }
    let scale = keys(&it, "motion", "scale");
    assert_eq!(scale.len(), 10);
    let ParamValue::Float(first) = scale[0].1 else { panic!() };
    let ParamValue::Float(last) = scale[9].1 else { panic!() };
    assert!((first - 100.0).abs() < 1e-6, "the first frame is the reference: {first}");
    assert!((last - 58.0 / 40.0 * 100.0).abs() < 1e-6, "{last}");

    s.undo().unwrap();
    assert!(keys(&clip(&s), "motion", "position").is_empty(), "undo removes every keyframe");
}

#[test]
fn the_corner_pin_gets_four_corners_per_frame() {
    let (mut s, clip_id) = tracking_session();
    let id = moving_object(&mut s);
    s.execute("tracking.applyToEffect", json!({"clip": clip_id.0, "object": id, "to": "cornerPin"})).unwrap();
    let it = clip(&s);
    for name in ["upper_left", "upper_right", "lower_right", "lower_left"] {
        assert_eq!(keys(&it, "corner_pin", name).len(), 10, "{name}");
    }
    let ul = keys(&it, "corner_pin", "upper_left");
    let ParamValue::Vec2(p) = ul[3].1 else { panic!() };
    assert!((p.x - 115.0).abs() < 1e-6 && (p.y - 80.0).abs() < 1e-6, "{p:?}");
    let lr = keys(&it, "corner_pin", "lower_right");
    let ParamValue::Vec2(p) = lr[3].1 else { panic!() };
    assert!((p.x - (115.0 + 46.0)).abs() < 1e-6 && (p.y - 126.0).abs() < 1e-6, "{p:?}");
}

#[test]
fn hostile_parameters_are_refused_and_change_nothing() {
    let (mut s, clip_id) = tracking_session();
    let id = moving_object(&mut s);
    add_motion(&mut s);
    let undo = s.history.undo.len();
    for p in [
        json!({}),
        json!({"clip": clip_id.0}),
        json!({"clip": clip_id.0, "object": 999_999}),
        json!({"clip": 999_999, "object": id}),
        json!({"clip": clip_id.0, "object": "x"}),
        json!({"clip": clip_id.0, "object": id, "to": "sideways"}),
        json!({"clip": clip_id.0, "object": id, "plane": 1}),
        json!({"clip": clip_id.0, "plane": 999_999}),
    ] {
        assert!(s.execute("tracking.applyToEffect", p.clone()).is_err(), "{p} must be an error");
    }
    assert_eq!(s.history.undo.len(), undo, "nothing was changed");
    assert!(keys(&clip(&s), "motion", "position").is_empty());
}

#[test]
fn a_plane_track_becomes_corner_pin_keyframes() {
    let (mut s, clip_id) = tracking_session();
    let corners = [[100.0, 80.0], [140.0, 80.0], [140.0, 120.0], [100.0, 120.0]];
    let r = s.execute("tracking.plane", json!({"corners": corners, "frame": 10, "frames": 4, "wait": true})).unwrap();
    let job = r["job"].as_u64().unwrap();
    let found = s.execute("tracking.planeResult", json!({"job": job})).unwrap()["frames"].as_array().unwrap().len();
    let undo = s.history.undo.len();
    let r = s.execute("tracking.applyToEffect", json!({"clip": clip_id.0, "plane": job})).unwrap();
    assert_eq!(r["keyframes"], found);
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    let it = clip(&s);
    for name in ["upper_left", "upper_right", "lower_right", "lower_left"] {
        assert_eq!(keys(&it, "corner_pin", name).len(), found, "{name}");
    }
    let ParamValue::Vec2(first) = keys(&it, "corner_pin", "upper_left")[0].1 else { panic!() };
    assert!((first.x - 100.0).abs() < 1e-6 && (first.y - 80.0).abs() < 1e-6, "the first frame is the corner we gave: {first:?}");
    assert!(s.execute("tracking.applyToEffect", json!({"clip": clip_id.0, "plane": job + 100})).is_err());
}
