//! Motion, relations and joins of tracked objects, and `spatial.apply`.

use cfa4_geom::Rect;
use cfa4_project::mask::{Mask, MaskPath, MaskSource};
use cfa4_project::object::{ObjectId, ObjectSample, ObjectSource, ObjectTrack};
use cfa4_project::{ClipId, MarkerKind};
use cfa4_time::{FrameRate, Tick};
use serde_json::{Value, json};

use crate::Session;
use crate::masks_tests::tracking_session;

fn at(frame: i64) -> i64 {
    FrameRate::FPS_24.tick_of(frame).0
}

/// Adds a 20 × 20 object with its left edge at `x(frame)` on the media frames `frames`.
fn object(s: &mut Session, clip: ClipId, label: &str, frames: std::ops::Range<i64>, x: impl Fn(f64) -> f64) -> u64 {
    let item = s.active_sequence().unwrap().find_item(clip).unwrap().1.item;
    let id = s.edit("object", |p, _| {
        let id = ObjectId(p.alloc_id());
        let mut t = ObjectTrack::new(id, label, ObjectSource::Manual);
        for f in frames {
            t.insert_sample(ObjectSample { time: Tick(at(f)), bbox: Rect::new(x(f as f64), 100.0, 20.0, 20.0), score: 1.0, mask: None }).unwrap();
        }
        p.objects.entry(item).or_default().push(t);
        Ok(id)
    });
    id.unwrap().0
}

fn list(s: &mut Session, name: &str) -> Vec<Value> {
    s.execute("spatial.results", json!({"list": name})).unwrap()[name].as_array().unwrap().clone()
}

fn kinds(rows: &[Value]) -> Vec<&str> {
    rows.iter().map(|r| r["kind"].as_str().unwrap()).collect()
}

/// Moves for the first half of the clip, then stands.
#[test]
fn motion_is_found_without_a_zone() {
    let (mut s, clip) = tracking_session();
    let ball = object(&mut s, clip, "Ball", 0..48, |f| 5.0 * f.min(24.0));
    let r = s.execute("spatial.analyze", json!({})).unwrap();
    assert_eq!((&r["cameraCompensated"], &r["counts"]), (&json!(false), &json!([])));
    let motion = list(&mut s, "motion");
    assert_eq!((kinds(&motion).first(), kinds(&motion).last()), (Some(&"steady"), Some(&"still")));
    assert!(motion.iter().all(|m| m["object"] == ball && m["otherObject"].is_null()));
    let stop: Vec<Value> = list(&mut s, "events");
    assert_eq!(kinds(&stop), ["stop"], "it is there from the first to the last frame: it neither appears nor disappears");
    let when = stop[0]["start"].as_i64().unwrap();
    assert!((at(20)..=at(29)).contains(&when), "{when}");
}

#[test]
fn appearing_is_not_the_cut_to_the_clip() {
    let (mut s, clip) = tracking_session();
    object(&mut s, clip, "Ball", 10..30, |f| f);
    s.edit_sequence("move", |q, _, _| {
        q.find_item_mut(clip).unwrap().1.start = Tick(at(100));
        Ok(())
    })
    .unwrap();
    s.execute("spatial.analyze", json!({})).unwrap();
    let events = list(&mut s, "events");
    assert_eq!(kinds(&events), ["appear", "disappear"]);
    assert_eq!((events[0]["start"].as_i64(), events[1]["start"].as_i64()), (Some(at(110)), Some(at(129))));
    // the clip now shows only frames on which the object is there
    s.edit_sequence("trim", |q, _, _| {
        let it = q.find_item_mut(clip).unwrap().1;
        (it.source_in, it.duration) = (Tick(at(10)), Tick(at(20)));
        Ok(())
    })
    .unwrap();
    s.execute("spatial.analyze", json!({})).unwrap();
    assert_eq!(list(&mut s, "events"), Vec::<Value>::new());
}

#[test]
fn relations_name_both_objects_and_become_markers_once() {
    let (mut s, clip) = tracking_session();
    let ball = object(&mut s, clip, "Ball", 0..48, |f| 3.0 * f);
    let anna = object(&mut s, clip, "Anna", 0..48, |_| 250.0);
    let run = s.execute("spatial.analyze", json!({})).unwrap()["run"].clone();
    let relations = list(&mut s, "relations");
    let mut found = kinds(&relations);
    found.sort_unstable();
    assert_eq!(found, ["approaching", "leftOf"]);
    assert!(relations.iter().all(|r| r["object"] == ball && r["otherObject"] == anna));
    assert_eq!(kinds(&list(&mut s, "events")), ["approach"]);
    // the filter finds a row by either of its objects
    assert_eq!(s.execute("spatial.results", json!({"list": "relations", "objects": [anna]})).unwrap()["matching"], 2);

    let left = relations.iter().position(|r| r["kind"] == "leftOf").unwrap();
    let apply = json!({"run": run, "list": "relations", "ids": [left, left]});
    let r = s.execute("spatial.apply", apply.clone()).unwrap();
    assert_eq!((r["markers"].as_array().unwrap().len(), &r["skipped"]), (1, &json!(0)));
    let m = s.active_sequence().unwrap().markers.last().unwrap().clone();
    assert_eq!((m.name.as_str(), m.start.0, m.duration.0, m.kind), ("Ball is left of Anna", 0, at(48), MarkerKind::Comment));
    // the markers are not what was analyzed: the results still hold, and nothing is added twice
    let r = s.execute("spatial.apply", apply).unwrap();
    assert_eq!(r, json!({"markers": [], "skipped": 1}));
    s.undo();
    assert!(s.active_sequence().unwrap().markers.is_empty());
}

/// Hidden behind something on the frames 20 to 27, and tracked as a new object after it.
#[test]
fn a_hidden_object_is_joined_on_request_and_undone() {
    let (mut s, clip) = tracking_session();
    // the later part has the smaller id
    let after = object(&mut s, clip, "Object 2", 28..48, |f| 4.0 * f);
    let before = object(&mut s, clip, "Ball", 0..20, |f| 4.0 * f);
    s.edit_sequence("mask", |q, _, _| {
        let mut m = Mask::new("m", MaskPath::ellipse(cfa4_geom::Vec2::new(10.0, 10.0), cfa4_geom::Vec2::new(5.0, 5.0)));
        m.source = MaskSource::Object(ObjectId(after));
        q.find_item_mut(clip).unwrap().1.effects.first_mut().unwrap().masks.push(m);
        Ok(())
    })
    .unwrap();
    let untouched = s.project.clone();
    let run = s.execute("spatial.analyze", json!({})).unwrap()["run"].clone();
    let joins = list(&mut s, "joins");
    assert_eq!(joins.len(), 1);
    let j = &joins[0];
    assert_eq!((j["object"].as_u64(), j["otherObject"].as_u64()), (Some(before), Some(after)));
    assert_eq!((j["start"].as_i64(), j["duration"].as_i64()), (Some(at(20)), Some(at(28) - at(20))));
    assert_eq!(*s.project, *untouched, "a proposal changes nothing");

    let r = s.execute("spatial.apply", json!({"run": run, "list": "joins", "ids": [0]})).unwrap();
    assert_eq!(r, json!({"joined": [{"object": before, "removed": after}]}));
    let objects: Vec<&ObjectTrack> = s.project.objects.values().flatten().collect();
    assert_eq!((objects.len(), objects[0].label.as_str(), objects[0].samples().len()), (1, "Ball", 40));
    let masks = |s: &Session| s.active_sequence().unwrap().find_item(clip).unwrap().1.effects[0].masks.last().unwrap().source;
    assert_eq!(masks(&s), MaskSource::Object(ObjectId(before)));
    assert!(s.execute("spatial.apply", json!({"run": run, "list": "joins", "ids": [0]})).is_err(), "out of date");
    s.execute("spatial.analyze", json!({})).unwrap();
    assert_eq!((list(&mut s, "joins").len(), list(&mut s, "events").len()), (0, 0));
    s.undo();
    assert_eq!(*s.project, *untouched);
}

#[test]
fn a_chain_becomes_one_object() {
    let (mut s, clip) = tracking_session();
    let ids: Vec<u64> = [0..12, 16..30, 34..48].into_iter().map(|r| object(&mut s, clip, "Ball", r, |f| 4.0 * f)).collect();
    let run = s.execute("spatial.analyze", json!({})).unwrap()["run"].clone();
    assert_eq!(list(&mut s, "joins").len(), 2);
    s.execute("spatial.apply", json!({"run": run, "list": "joins", "ids": [0, 1]})).unwrap();
    let left: Vec<(u64, usize)> = s.project.objects.values().flatten().map(|t| (t.id.0, t.samples().len())).collect();
    assert_eq!(left, [(ids[0], 12 + 14 + 14)]);
}

/// Seen together once in the media, even where the clip does not show it, they are two objects.
#[test]
fn objects_that_were_seen_together_are_not_joined() {
    let (mut s, clip) = tracking_session();
    object(&mut s, clip, "A", 0..20, |f| 4.0 * f);
    object(&mut s, clip, "B", 28..48, |f| 4.0 * f);
    s.edit("early", |p, _| {
        let b = p.objects.values_mut().flatten().last().unwrap();
        b.insert_sample(ObjectSample { time: Tick(at(3)), bbox: Rect::new(200.0, 10.0, 20.0, 20.0), score: 1.0, mask: None }).unwrap();
        Ok(())
    })
    .unwrap();
    s.edit_sequence("trim", |q, _, _| {
        let it = q.find_item_mut(clip).unwrap().1;
        (it.source_in, it.duration) = (Tick(at(10)), Tick(at(38)));
        Ok(())
    })
    .unwrap();
    s.execute("spatial.analyze", json!({})).unwrap();
    assert_eq!(list(&mut s, "joins"), Vec::<Value>::new());
}

#[test]
fn hostile_apply_changes_nothing() {
    let (mut s, clip) = tracking_session();
    assert!(s.execute("spatial.apply", json!({"run": 1, "ids": [0]})).is_err(), "nothing analyzed");
    let ball = object(&mut s, clip, "Ball", 10..30, |f| f);
    let run = s.execute("spatial.analyze", json!({})).unwrap()["run"].as_u64().unwrap();
    let before = s.project.clone();
    for p in [
        json!({}),
        json!({"run": run}),
        json!({"run": run, "ids": []}),
        json!({"run": run, "ids": [99]}),
        json!({"run": run, "ids": [-1]}),
        json!({"run": run, "ids": "0"}),
        json!({"run": run, "ids": vec![0; 10_001]}),
        json!({"run": run + 1, "ids": [0]}),
        json!({"run": run, "ids": [0], "list": "all"}),
        json!({"run": run, "ids": [0], "list": "joins"}),
    ] {
        assert!(s.execute("spatial.apply", p.clone()).is_err(), "{p}");
    }
    assert_eq!(*s.project, *before);
    s.execute("objects.remove", json!({"id": ball})).unwrap();
    assert!(s.execute("spatial.apply", json!({"run": run, "ids": [0]})).is_err(), "out of date");
}

#[test]
fn trajectories_are_drawn_around_the_playhead_until_something_changes() {
    let (mut s, clip) = tracking_session();
    let ball = object(&mut s, clip, "Ball", 0..48, |f| 2.0 * f);
    s.execute("spatial.analyze", json!({"anchor": "center"})).unwrap();
    s.set_playhead(Tick(at(10)));
    let paths = |s: &mut Session| s.execute("program.overlay", json!({})).unwrap()["spatial"]["paths"].as_array().unwrap().clone();
    assert!(paths(&mut s).is_empty(), "switched off");
    s.execute("spatial.overlay.set", json!({"trajectories": true})).unwrap();
    let shown = paths(&mut s);
    assert_eq!((shown.len(), &shown[0]["object"]), (1, &json!(ball)));
    let point = |n: usize, k: usize| shown[0]["points"][n][k].as_f64().unwrap();
    assert!((point(10, 0) - 30.0).abs() < 1.0 && (point(10, 1) - 110.0).abs() < 1.0);
    s.execute("objects.remove", json!({"id": ball})).unwrap();
    assert!(paths(&mut s).is_empty(), "out of date");
}
