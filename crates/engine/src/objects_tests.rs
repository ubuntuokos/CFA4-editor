use serde_json::json;

use crate::Session;
use crate::masks_tests::tracking_session;
use cfa4_time::FrameRate;

const RATE: FrameRate = FrameRate::FPS_24;

fn count(s: &Session) -> usize {
    s.project.objects.values().map(Vec::len).sum()
}

#[test]
fn create_list_remove_round_trip_with_undo() {
    let (mut s, clip) = tracking_session();
    let r = s
        .execute("objects.createFromBox", json!({"clip": clip.0, "box": [10, 20, 100, 80], "mediaTime": RATE.tick_of(5).0, "label": "Disc", "class": "ball"}))
        .unwrap();
    let id = r["id"].as_u64().unwrap();
    // an object box given as a map, on the selected clip, with the defaults
    let r2 = s.execute("objects.createFromBox", json!({"box": {"x": 0, "y": 0, "w": 50.5, "h": 40}})).unwrap();
    assert_ne!(r2["id"], r["id"]);
    assert_eq!(r2["mediaTime"], 0);
    let l = s.execute("objects.list", json!({})).unwrap();
    let v = l["objects"].as_array().unwrap();
    assert_eq!(v.len(), 2);
    assert_eq!(v[0]["label"], "Disc");
    assert_eq!(v[0]["class"], "ball");
    assert_eq!(v[0]["samples"], 1);
    assert_eq!(v[0]["firstBox"]["w"], 100.0);
    assert_eq!(v[0]["source"], "manual");
    assert_eq!(v[1]["label"], "Object 2");
    let item = v[0]["item"].as_u64().unwrap();
    assert_eq!(s.execute("objects.list", json!({"item": item})).unwrap()["objects"].as_array().unwrap().len(), 2);
    assert!(s.execute("objects.list", json!({"item": 999_999})).is_err());
    // remove, undo, redo
    let rm = s.execute("objects.remove", json!({"id": id})).unwrap();
    assert_eq!(rm["wasUsedByMask"], false);
    assert_eq!(count(&s), 1);
    s.undo();
    assert_eq!(count(&s), 2);
    s.redo();
    assert_eq!(count(&s), 1);
    s.execute("objects.remove", json!({"id": r2["id"]})).unwrap();
    assert!(s.project.objects.is_empty(), "an item with no objects leaves no entry");
    assert!(s.execute("objects.remove", json!({"id": id})).is_err(), "already gone");
}

#[test]
fn the_created_object_can_be_tracked() {
    let (mut s, _) = tracking_session();
    let r = s.execute("objects.createFromBox", json!({"box": [100, 80, 80, 80], "mediaTime": RATE.tick_of(10).0})).unwrap();
    let id = r["id"].as_u64().unwrap();
    s.execute("objects.track", json!({"id": id, "frames": 3, "wait": true})).unwrap();
    assert!(s.execute("objects.list", json!({})).unwrap()["objects"][0]["samples"].as_u64().unwrap() > 1);
}

#[test]
fn hostile_parameters_are_refused() {
    let (mut s, clip) = tracking_session();
    let nan = f64::NAN;
    for p in [
        json!({}),
        json!({"box": [1, 2, 3]}),
        json!({"box": [1, 2, 3, 4, 5]}),
        json!({"box": "1,2,3,4"}),
        json!({"box": ["a", 2, 3, 4]}),
        json!({"box": [0, 0, 0, 10]}),
        json!({"box": [0, 0, 10, 0.5]}),
        json!({"box": [0, 0, -10, 10]}),
        json!({"box": [1e9, 0, 10, 10]}),
        json!({"box": [0, 0, 1e9, 10]}),
        json!({"box": [-1e9, 0, 10, 10]}),
        json!({"box": [5000, 0, 10, 10]}),
        json!({"box": [0, 5000, 10, 10]}),
        json!({"box": [-50, 0, 10, 10]}),
        json!({"box": [0, 0, 10, 10], "mediaTime": -1}),
        json!({"box": [0, 0, 10, 10], "mediaTime": "now"}),
        json!({"box": [0, 0, 10, 10], "mediaTime": i64::MAX}),
        json!({"box": [0, 0, 10, 10], "label": 7}),
        json!({"box": [0, 0, 10, 10], "label": "x".repeat(300)}),
        json!({"box": [0, 0, 10, 10], "class": "a\u{0}b"}),
        json!({"box": [0, 0, 10, 10], "item": "x"}),
        json!({"box": [0, 0, 10, 10], "item": -1}),
        json!({"box": [0, 0, 10, 10], "item": 424242}),
        json!({"box": [0, 0, 10, 10], "clip": 424242}),
        json!({"box": [0, 0, 10, 10], "clip": "x"}),
    ] {
        assert!(s.execute("objects.createFromBox", p.clone()).is_err(), "{p}");
    }
    // a non-finite number cannot arrive through JSON text, but can through a `Value`
    assert!(s.execute("objects.createFromBox", json!({"box": [nan, 0, 10, 10]})).is_err());
    assert_eq!(count(&s), 0);
    for p in [json!({}), json!({"id": "x"}), json!({"id": -1}), json!({"id": 424242})] {
        assert!(s.execute("objects.remove", p.clone()).is_err(), "{p}");
    }
    // a box that only touches the picture is accepted
    s.execute("objects.createFromBox", json!({"clip": clip.0, "box": [-5, -5, 10, 10]})).unwrap();
    assert_eq!(count(&s), 1);
}

#[test]
fn an_item_holds_a_bounded_number_of_objects() {
    let (mut s, _) = tracking_session();
    let item = s.active_sequence().unwrap().video_tracks[0].items[0].item;
    s.edit("fill", move |pr, _| {
        for _ in 0..crate::objects::MAX_OBJECTS_PER_ITEM {
            let id = cfa4_project::object::ObjectId(pr.alloc_id());
            pr.objects.entry(item).or_default().push(cfa4_project::object::ObjectTrack::new(id, "x", cfa4_project::object::ObjectSource::Manual));
        }
        Ok(())
    })
    .unwrap();
    assert!(s.execute("objects.createFromBox", json!({"box": [0, 0, 10, 10]})).is_err());
}

#[test]
fn removing_an_object_a_mask_uses_is_reported() {
    let (mut s, clip) = tracking_session();
    let id = s.execute("objects.createFromBox", json!({"box": [0, 0, 50, 50]})).unwrap()["id"].as_u64().unwrap();
    s.edit("use", move |pr, st| {
        let seq = st.active_sequence.unwrap();
        let q = pr.sequence_mut(seq).unwrap();
        let (_, it) = q.find_item_mut(clip).unwrap();
        let mut m = cfa4_project::Mask::new("m", cfa4_project::MaskPath::ellipse(cfa4_geom::Vec2::new(10.0, 10.0), cfa4_geom::Vec2::new(5.0, 5.0)));
        m.source = cfa4_project::MaskSource::Object(cfa4_project::object::ObjectId(id));
        it.effects.first_mut().ok_or_else(|| crate::EngineError::Other("no effect".into()))?.masks.push(m);
        Ok(())
    })
    .unwrap();
    let rm = s.execute("objects.remove", json!({"id": id})).unwrap();
    assert_eq!(rm["wasUsedByMask"], true);
}
