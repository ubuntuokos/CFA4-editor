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

// ---- OM-A6b-2: `masks.setSource` and the render hookup ----

use crate::masks_tests::truth;
use cfa4_geom::Vec2;
use cfa4_time::Tick;

fn render(s: &mut Session, f: i64) -> cfa4_render::Image {
    s.set_playhead(RATE.tick_of(f));
    s.render_program(1.0).unwrap()
}

fn pixel(img: &cfa4_render::Image, x: f64, y: f64) -> [f32; 4] {
    img.get((x.round() as usize).min(img.w - 1), (y.round() as usize).min(img.h - 1))
}

fn far(a: [f32; 4], b: [f32; 4]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)
}

/// A tracked box around the moving disc, and an opacity mask of the clip cut from it.
fn tracked_disc() -> (Session, u64) {
    let (mut s, _) = tracking_session();
    let c = truth(10.0).apply(Vec2::ZERO);
    let r = s.execute("objects.createFromBox", json!({"box": [c.x - 40.0, c.y - 40.0, 80, 80], "mediaTime": RATE.tick_of(10).0})).unwrap();
    let id = r["id"].as_u64().unwrap();
    s.execute("objects.track", json!({"id": id, "frames": 12, "wait": true})).unwrap();
    (s, id)
}

/// A small drawn square near the corner as an opacity mask of the clip.
fn add_corner_mask(s: &mut Session) {
    s.set_playhead(RATE.tick_of(10));
    s.execute("masks.add", json!({"effect": "opacity", "shape": "rectangle", "center": [5, 5], "size": [4, 4]})).unwrap();
}

#[test]
fn set_source_validates_lists_and_undoes() {
    let (mut s, id) = tracked_disc();
    add_corner_mask(&mut s);
    let before = s.execute("masks.list", json!({})).unwrap()["masks"][0]["source"].clone();
    assert_eq!(before, "path");
    s.execute("masks.setSource", json!({"mask": 0, "source": {"object": id}})).unwrap();
    assert_eq!(s.execute("masks.list", json!({})).unwrap()["masks"][0]["source"], json!({"object": id}));
    s.undo();
    assert_eq!(s.execute("masks.list", json!({})).unwrap()["masks"][0]["source"], "path");
    s.redo();
    s.execute("masks.setSource", json!({"source": "path"})).unwrap();
    assert_eq!(s.execute("masks.list", json!({})).unwrap()["masks"][0]["source"], "path");
    for p in [
        json!({}),
        json!({"source": "object"}),
        json!({"source": 3}),
        json!({"source": null}),
        json!({"source": {}}),
        json!({"source": {"object": "a"}}),
        json!({"source": {"object": -1}}),
        json!({"source": {"object": 1.5}}),
        json!({"source": {"object": id + 1_000}}),
        json!({"source": {"object": id, "x": 1}}),
        json!({"source": {"object": id}, "mask": 7}),
        json!({"source": {"object": id}, "effect": 99}),
        json!({"source": {"object": id}, "clip": 999_999}),
    ] {
        assert!(s.execute("masks.setSource", p.clone()).is_err(), "must refuse {p}");
    }
    assert_eq!(s.execute("masks.list", json!({})).unwrap()["masks"][0]["source"], "path", "refusals change nothing");
}

#[test]
fn an_object_of_another_media_item_is_refused() {
    let (mut s, _) = tracked_disc();
    add_corner_mask(&mut s);
    // an object that exists, but under a different media item
    let mut p = (*s.project).clone();
    let other = p.alloc_id();
    p.objects
        .insert(cfa4_project::ItemId(other), vec![cfa4_project::object::ObjectTrack::new(cfa4_project::object::ObjectId(other + 1), "x", Default::default())]);
    s.project = std::sync::Arc::new(p);
    assert!(s.execute("masks.setSource", json!({"source": {"object": other + 1}})).is_err());
}

#[test]
fn an_object_mask_follows_the_box_in_the_render() {
    let (mut s, id) = tracked_disc();
    let plain10 = render(&mut s, 10);
    let plain16 = render(&mut s, 16);
    add_corner_mask(&mut s);
    s.execute("masks.setSource", json!({"source": {"object": id}})).unwrap();
    for f in [10, 16] {
        let plain = if f == 10 { &plain10 } else { &plain16 };
        let img = render(&mut s, f);
        let c = truth(f as f64).apply(Vec2::ZERO);
        assert!(far(pixel(&img, c.x, c.y), pixel(plain, c.x, c.y)) < 0.02, "inside the box at frame {f}: the clip shows");
        assert!(img.get(2, 2)[3] < 0.01 || far(img.get(2, 2), [0.0; 4]) < 0.02, "outside the box at frame {f}: the clip is cut away");
    }
    // preview and export see the same thing: a second render of the same time is identical
    let a = render(&mut s, 13);
    let b = render(&mut s, 13);
    assert_eq!(a.px, b.px);
    // switching back to the drawn path restores the drawn shape (4×4 px square near the corner)
    s.execute("masks.setSource", json!({"source": "path"})).unwrap();
    let back = render(&mut s, 10);
    let c = truth(10.0).apply(Vec2::ZERO);
    assert!(far(pixel(&back, c.x, c.y), [0.0; 4]) < 0.02, "the drawn square is not over the disc");
    let _ = Tick::ZERO;
}

#[test]
fn an_object_mask_survives_save_and_load() {
    let (mut s, id) = tracked_disc();
    add_corner_mask(&mut s);
    s.execute("masks.setSource", json!({"source": {"object": id}})).unwrap();
    let json = serde_json::to_string(&*s.project).unwrap();
    let back: cfa4_project::Project = serde_json::from_str(&json).unwrap();
    let q = back.sequences().filter_map(|i| back.sequence(i.id)).next().unwrap();
    let m = &q.video_tracks[0].items[0].effects.iter().find(|e| e.effect == "opacity").unwrap().masks[0];
    assert_eq!(m.source.object(), Some(cfa4_project::object::ObjectId(id)));
    let n = |p: &cfa4_project::Project| p.objects.values().flatten().map(|t| t.samples().len()).sum::<usize>();
    assert_eq!(n(&back), n(&s.project));
}

/// Share of the pixels of `plain` that the masked render `img` keeps (same colour), and of those
/// it cuts away (transparent or black), over the whole canvas.
fn kept_and_cut(img: &cfa4_render::Image, plain: &cfa4_render::Image) -> (f64, f64) {
    assert_eq!((img.w, img.h), (plain.w, plain.h));
    let (mut kept, mut cut, mut covered) = (0usize, 0usize, 0usize);
    for y in 0..img.h {
        for x in 0..img.w {
            let (a, b) = (img.get(x, y), plain.get(x, y));
            if b[3] < 0.5 {
                continue;
            }
            covered += 1;
            if far(a, b) < 0.02 && a[3] > 0.9 {
                kept += 1;
            } else if a[3] < 0.02 || far(a, [0.0; 4]) < 0.02 {
                cut += 1;
            }
        }
    }
    (kept as f64 / covered.max(1) as f64, cut as f64 / covered.max(1) as f64)
}

/// OSR-6 (CFA4-OPENSHOT-ELEMZES-002): the object's box is in the clip's source pixels, so under a clip
/// transform (here Motion scale 50 %) the mask moves and shrinks with the picture, it does not stay in
/// canvas coordinates.
#[test]
fn an_object_mask_follows_the_source_under_a_clip_transform() {
    let (mut s, id) = tracked_disc();
    let clip = s.state.selection[0].0;
    s.execute("effects.setParam", json!({"clip": clip, "effect": "motion", "param": "scale", "value": 50.0})).unwrap();
    let plain = render(&mut s, 10);
    add_corner_mask(&mut s);
    s.execute("masks.setSource", json!({"source": {"object": id}})).unwrap();
    let img = render(&mut s, 10);
    // the scaled picture is centred: a source point p is drawn at centre + (p - centre) / 2
    let c = truth(10.0).apply(Vec2::ZERO);
    let (cx, cy) = (160.0 + (c.x - 160.0) * 0.5, 120.0 + (c.y - 120.0) * 0.5);
    assert!(
        far(pixel(&img, cx, cy), pixel(&plain, cx, cy)) < 0.02 && img.get(cx as usize, cy as usize)[3] > 0.9,
        "the disc is shown where the scaled picture draws it"
    );
    // source point (20, 20) is far from the box and is drawn at (90, 70), inside the scaled picture
    let corner = img.get(90, 70);
    assert!(plain.get(90, 70)[3] > 0.9, "the scaled picture covers (90, 70)");
    assert!(corner[3] < 0.02 || far(corner, [0.0; 4]) < 0.02, "outside the box the clip is cut away: {corner:?}");
    // the box of 80×80 source pixels covers about 1/12 of the picture, whatever the scale
    let (kept, cut) = kept_and_cut(&img, &plain);
    assert!((0.04..0.16).contains(&kept), "kept share {kept}");
    assert!(cut > 0.8, "cut share {cut}");
}

/// The same, on a canvas larger than the media: the box keeps its share of the picture.
#[test]
fn an_object_mask_keeps_its_share_of_the_picture_on_a_larger_canvas() {
    let (mut s, id) = tracked_disc();
    let seq = s.state.active_sequence.unwrap();
    let mut p = (*s.project).clone();
    if let Some(q) = p.sequence_mut(seq) {
        q.settings.width = 640;
        q.settings.height = 480;
    }
    s.project = std::sync::Arc::new(p);
    let plain = render(&mut s, 10);
    add_corner_mask(&mut s);
    s.execute("masks.setSource", json!({"source": {"object": id}})).unwrap();
    let img = render(&mut s, 10);
    let (kept, cut) = kept_and_cut(&img, &plain);
    assert!((0.04..0.16).contains(&kept), "kept share {kept}");
    assert!(cut > 0.8, "cut share {cut}");
}
