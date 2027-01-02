//! Zones and their analysis: the event is on the exact timeline frame, whatever the clip does.

use cfa4_geom::Rect;
use cfa4_project::ClipId;
use cfa4_project::object::{ObjectId, ObjectSample, ObjectSource, ObjectTrack};
use cfa4_time::{FrameRate, Tick};
use serde_json::{Value, json};

use crate::Session;
use crate::masks_tests::tracking_session;

const RATE: FrameRate = FrameRate::FPS_24;

fn at(frame: i64) -> i64 {
    RATE.tick_of(frame).0
}

/// A 320 × 240 sequence with one 48-frame clip and a 20 × 20 object whose left edge is at
/// `x(frame)` on the media frames `frames`; its lower edge is at y = 120.
fn moving(frames: impl Iterator<Item = i64>, x: impl Fn(i64) -> f64) -> (Session, ClipId, u64) {
    let (mut s, clip) = tracking_session();
    let item = s.active_sequence().unwrap().find_item(clip).unwrap().1.item;
    let id = s
        .edit("object", |p, _| {
            let id = ObjectId(p.alloc_id());
            let mut t = ObjectTrack::new(id, "Ball", ObjectSource::Manual);
            t.class = Some("ball".into());
            for f in frames {
                t.insert_sample(ObjectSample { time: Tick(at(f)), bbox: Rect::new(x(f), 100.0, 20.0, 20.0), score: 1.0, mask: None }).unwrap();
            }
            p.objects.entry(item).or_default().push(t);
            Ok(id)
        })
        .unwrap();
    (s, clip, id.0)
}

fn area(s: &mut Session, x0: f64, x1: f64) -> u64 {
    let r = s.execute("spatial.zone.set", json!({"area": [[x0, 0], [x1, 0], [x1, 240], [x0, 240]]})).unwrap();
    r["id"].as_u64().unwrap()
}

/// (kind, start frame, length in frames) of the events.
fn events(r: &Value) -> Vec<(String, i64, i64)> {
    let frame = |v: &Value| {
        let t = Tick(v.as_i64().unwrap());
        assert_eq!(RATE.tick_of(RATE.frame_at(t)), t, "on a frame boundary");
        RATE.frame_at(t)
    };
    r["events"].as_array().unwrap().iter().map(|e| (e["kind"].as_str().unwrap().to_string(), frame(&e["start"]), frame(&e["duration"]))).collect()
}

fn ev(kind: &str, start: i64, len: i64) -> (String, i64, i64) {
    (kind.into(), start, len)
}

#[test]
fn zones_are_undoable_project_data() {
    let (mut s, _) = tracking_session();
    let a = area(&mut s, 10.0, 50.0);
    let l = s.execute("spatial.zone.set", json!({"line": [[0, 1], [5, 1.5]], "name": " Gate "})).unwrap();
    assert_eq!(l["name"], "Gate");
    let list = s.execute("spatial.zone.list", json!({})).unwrap();
    assert_eq!(list["frame"], json!([320, 240]));
    assert_eq!(list["zones"][0]["name"], "Zone 1");
    assert_eq!(list["zones"][1]["line"], json!([[0.0, 1.0], [5.0, 1.5]]));
    // a change keeps what it does not name
    s.execute("spatial.zone.set", json!({"id": a, "name": "Door"})).unwrap();
    let list = s.execute("spatial.zone.list", json!({})).unwrap();
    assert_eq!((&list["zones"][0]["name"], &list["zones"][0]["area"][1]), (&json!("Door"), &json!([50.0, 0.0])));
    s.execute("spatial.zone.remove", json!({"id": a})).unwrap();
    assert_eq!(s.active_sequence().unwrap().zones.len(), 1);
    s.undo();
    assert_eq!(s.active_sequence().unwrap().zones.len(), 2);
    s.undo();
    assert_eq!(s.active_sequence().unwrap().zones[0].name, "Zone 1");
}

#[test]
fn hostile_parameters_change_nothing() {
    let (mut s, _, _) = moving(0..48, |f| f as f64);
    let a = area(&mut s, 10.0, 50.0);
    let before = s.project.clone();
    for p in [
        json!({}),
        json!({"id": 999, "name": "x"}),
        json!({"id": "a"}),
        json!({"id": a, "name": ""}),
        json!({"id": a, "name": 3}),
        json!({"area": [[0, 0], [1, 1]]}),
        json!({"area": [[0, 0], [1, 1], [2]]}),
        json!({"area": "x"}),
        json!({"area": vec![[0, 0]; 5000]}),
        json!({"line": [[0, 0], [0, 0]]}),
        json!({"line": [[0, 0], [1e300, 0]]}),
        json!({"line": [[0, 0], [1, 0], [2, 0]]}),
        json!({"line": [[0, 0], [1, 0]], "area": [[0, 0], [1, 0], [1, 1]]}),
    ] {
        assert!(s.execute("spatial.zone.set", p.clone()).is_err(), "{p}");
    }
    for p in [json!({}), json!({"id": 999}), json!({"id": -1})] {
        assert!(s.execute("spatial.zone.remove", p.clone()).is_err(), "{p}");
    }
    for p in [
        json!({"clips": [999]}),
        json!({"clips": 1}),
        json!({"objects": [999]}),
        json!({"zones": [999]}),
        json!({"anchor": "top"}),
        json!({"minDwell": -1}),
        json!({"minDwell": i64::MAX}),
    ] {
        assert!(s.execute("spatial.analyze", p.clone()).is_err(), "{p}");
    }
    for p in [
        json!({"kinds": ["x"]}),
        json!({"list": "x"}),
        json!({"list": 1}),
        json!({"kinds": "zoneEnter"}),
        json!({"from": 0.5}),
        json!({"offset": -1}),
        json!({"zones": ["a"]}),
    ] {
        assert!(s.execute("spatial.results", p.clone()).is_err(), "{p}");
    }
    for p in [json!({"zones": 1}), json!({"hiddenClasses": "a"}), json!({"hiddenClasses": [1]})] {
        assert!(s.execute("spatial.overlay.set", p.clone()).is_err(), "{p}");
    }
    assert_eq!(*s.project, *before);
}

#[test]
fn nothing_to_analyze_is_an_error() {
    let (mut s, _) = tracking_session();
    assert!(s.execute("spatial.analyze", json!({})).is_err(), "no object");
    let r = s.execute("spatial.results", json!({})).unwrap();
    assert_eq!((&r["run"], &r["events"]), (&Value::Null, &json!([])));
}

/// The centre is at 5 f + 10: in [100, 150] on the frames 18 to 28.
#[test]
fn entering_leaving_and_staying_are_on_the_exact_frame() {
    let (mut s, clip, object) = moving(0..48, |f| 5.0 * f as f64);
    let z = area(&mut s, 100.0, 150.0);
    let r = s.execute("spatial.analyze", json!({"minDwell": 0})).unwrap();
    // of one moment, the stay is listed at its start, with the entry
    assert_eq!(events(&r), [ev("zoneEnter", 18, 1), ev("zoneDwell", 18, 11), ev("zoneExit", 29, 1)]);
    let e = &r["events"][0];
    assert_eq!((e["zone"].as_u64(), e["clip"].as_u64(), e["object"].as_u64()), (Some(z), Some(clip.0), Some(object)));
    assert_eq!(r["counts"][0]["entered"], 1);
    assert_eq!(r["counts"][0]["dwell"], at(11));
    // eleven frames are not a second
    let r = s.execute("spatial.analyze", json!({})).unwrap();
    assert_eq!(events(&r), [ev("zoneEnter", 18, 1), ev("zoneExit", 29, 1)]);
}

/// The clip starts at frame 100, and the media at its frame 10: the media frame 18 is shown on 108.
#[test]
fn a_moved_and_trimmed_clip_reports_timeline_frames() {
    let (mut s, clip, _) = moving(0..48, |f| 5.0 * f as f64);
    area(&mut s, 100.0, 150.0);
    s.edit_sequence("move", |q, _, _| {
        let it = q.find_item_mut(clip).unwrap().1;
        (it.start, it.source_in, it.duration) = (Tick(at(100)), Tick(at(10)), Tick(at(30)));
        Ok(())
    })
    .unwrap();
    let r = s.execute("spatial.analyze", json!({"minDwell": 0})).unwrap();
    assert_eq!(events(&r), [ev("zoneEnter", 108, 1), ev("zoneDwell", 108, 11), ev("zoneExit", 119, 1)]);
}

/// At double speed the frame n shows the media frame 2 n: 18, 20, … 28 are inside.
#[test]
fn speed_and_motion_are_followed() {
    let (mut s, clip, _) = moving(0..48, |f| 5.0 * f as f64);
    area(&mut s, 100.0, 150.0);
    s.edit_sequence("speed", |q, _, _| {
        let it = q.find_item_mut(clip).unwrap().1;
        (it.speed, it.duration) = (2.0, Tick(at(24)));
        Ok(())
    })
    .unwrap();
    let r = s.execute("spatial.analyze", json!({"minDwell": 0})).unwrap();
    assert_eq!(events(&r), [ev("zoneEnter", 9, 1), ev("zoneDwell", 9, 6), ev("zoneExit", 15, 1)]);
    // the picture moved 50 pixels to the right: ten media frames earlier
    s.execute("effects.setParam", json!({"clip": clip.0, "effect": "motion", "param": "position", "value": [210.0, 120.0]})).unwrap();
    let r = s.execute("spatial.analyze", json!({"minDwell": 0})).unwrap();
    assert_eq!(events(&r), [ev("zoneEnter", 4, 1), ev("zoneDwell", 4, 6), ev("zoneExit", 10, 1)]);
}

#[test]
fn a_line_is_crossed_with_a_direction() {
    let (mut s, _, _) = moving(0..48, |f| 5.0 * f as f64);
    s.execute("spatial.zone.set", json!({"line": [[102, 0], [102, 240]]})).unwrap();
    s.execute("spatial.zone.set", json!({"line": [[102, 240], [102, 0]]})).unwrap();
    // the path passes above this one
    s.execute("spatial.zone.set", json!({"line": [[102, 130], [102, 240]]})).unwrap();
    let r = s.execute("spatial.analyze", json!({})).unwrap();
    assert_eq!(events(&r), [ev("lineCross", 19, 1), ev("lineCross", 19, 1)]);
    let way = |i: usize| r["events"][i]["direction"].as_str().unwrap();
    assert_ne!(way(0), way(1));
    // looking along the line, down the screen, the screen's left is on the right hand
    assert_eq!(way(0), "rightToLeft");
}

/// The object is not seen between the media frames 5 and 40: it may have done anything there.
#[test]
fn nothing_is_invented_while_the_object_is_not_seen() {
    let (mut s, _, _) = moving((0..6).chain(40..48), |f| 5.0 * f as f64);
    area(&mut s, 100.0, 150.0);
    let r = s.execute("spatial.analyze", json!({"minDwell": 0})).unwrap();
    assert_eq!(events(&r), []);
}

#[test]
fn results_are_filtered_paged_and_marked_stale() {
    let (mut s, _, object) = moving(0..48, |f| 5.0 * f as f64);
    let a = area(&mut s, 100.0, 150.0);
    let b = area(&mut s, 30.0, 60.0);
    let all = s.execute("spatial.analyze", json!({"minDwell": 0})).unwrap();
    assert_eq!((&all["total"], &all["matching"], &all["stale"]), (&json!(6), &json!(6), &json!(false)));
    let mut get = |p: Value| s.execute("spatial.results", p).unwrap();
    assert_eq!(get(json!({"zones": [a]}))["matching"], 3);
    assert_eq!(get(json!({"kinds": ["zoneEnter"]}))["matching"], 2);
    assert_eq!(get(json!({"objects": [object + 1000]}))["matching"], 0);
    assert_eq!(events(&get(json!({"from": at(29), "to": at(30)}))), [ev("zoneExit", 29, 1)]);
    let page = get(json!({"offset": 1, "limit": 2}));
    assert_eq!((page["matching"].as_u64(), page["events"].as_array().unwrap().len()), (Some(6), 2));
    assert_eq!(page["events"][0], all["events"][1]);
    assert_eq!(get(json!({})), all, "filtering loses nothing");

    s.execute("spatial.zone.set", json!({"id": b, "name": "Other"})).unwrap();
    assert_eq!(s.execute("spatial.results", json!({})).unwrap()["stale"], true);
    s.undo();
    assert_eq!(s.execute("spatial.results", json!({})).unwrap()["stale"], false);
    s.execute("objects.remove", json!({"id": object})).unwrap();
    let r = s.execute("spatial.results", json!({})).unwrap();
    assert_eq!((&r["stale"], &r["total"]), (&json!(true), &json!(6)));
}

#[test]
fn the_overlay_shows_what_is_switched_on() {
    let (mut s, clip, object) = moving(0..48, |f| 5.0 * f as f64);
    area(&mut s, 100.0, 150.0);
    let before = s.project.clone();
    s.set_playhead(Tick(at(10)));
    let o = s.execute("program.overlay", json!({})).unwrap()["spatial"].clone();
    assert_eq!((&o["boxes"], &o["zoneShapes"], &o["zones"]), (&json!([]), &json!([]), &json!(false)));
    s.execute("spatial.overlay.set", json!({"zones": true, "objects": true})).unwrap();
    let o = s.execute("program.overlay", json!({})).unwrap()["spatial"].clone();
    assert_eq!(o["zoneShapes"].as_array().unwrap().len(), 1);
    let quad = json!([[50.0, 100.0], [70.0, 100.0], [70.0, 120.0], [50.0, 120.0]]);
    assert_eq!(o["boxes"], json!([{"object": object, "clip": clip.0, "label": "Ball", "class": "ball", "quad": quad}]));
    let r = s.execute("spatial.overlay.set", json!({"hiddenClasses": ["ball"]})).unwrap();
    assert_eq!(r, json!({"zones": true, "objects": true, "labels": true, "trajectories": false, "hiddenClasses": ["ball"]}));
    assert_eq!(s.execute("program.overlay", json!({})).unwrap()["spatial"]["boxes"], json!([]));
    assert_eq!(*s.project, *before, "the overlay is not project data");
}

/// Plan exit condition of S2: zones and the overlay are guides, the export is the same bit for bit.
#[test]
fn zones_and_the_overlay_leave_the_export_bit_identical() {
    fn export(s: &mut Session, tag: &str) -> Vec<(std::ffi::OsString, Vec<u8>)> {
        let dir = std::env::temp_dir().join(format!("cfa4-spatial-export-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        s.execute("file.exportMedia", json!({"path": dir.join("f.png"), "format": "png", "wait": true})).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap())
            // the receipt has the run's times in it
            .filter(|e| !e.file_name().to_string_lossy().ends_with(cfa4_export::receipt::SUFFIX))
            .map(|e| (e.file_name(), std::fs::read(e.path()).unwrap()))
            .collect();
        files.sort();
        let _ = std::fs::remove_dir_all(&dir);
        files
    }
    let plain = export(&mut moving(0..48, |f| 6.0 * f as f64).0, "plain");
    let (mut s, _, _) = moving(0..48, |f| 6.0 * f as f64);
    area(&mut s, 100.0, 200.0);
    s.execute("spatial.zone.set", json!({"line": [[160, 0], [160, 240]]})).unwrap();
    s.execute("spatial.overlay.set", json!({"zones": true, "objects": true, "labels": true})).unwrap();
    let r = s.execute("spatial.analyze", json!({})).unwrap();
    assert!(!r["events"].as_array().unwrap().is_empty(), "the zones and the object are in play");
    let drawn = export(&mut s, "zones");
    assert_eq!(plain.len(), 48);
    assert!(plain == drawn, "the exported frames differ");
}
