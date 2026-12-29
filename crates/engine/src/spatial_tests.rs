//! Object tracks survive the spatial contract and its JSON unchanged.

use crate::spatial::{Picture, merge_samples, to_document};
use cfa4_geom::Rect;
use cfa4_project::object::{MaskRef, ObjectId, ObjectSample, ObjectSource, ObjectTrack};
use cfa4_spatial_model as sm;
use cfa4_time::{FrameRate, Tick};
use proptest::prelude::*;

const PICTURE: Picture = Picture { width: 1920, height: 1080, rate: FrameRate::FPS_29_97 };

fn header() -> sm::Header {
    sm::Header {
        schema_version: sm::SCHEMA_VERSION,
        project_uuid: None,
        asset_sha256: "a".repeat(64),
        stream_index: 0,
        run_id: "run-1".into(),
        provenance: sm::Provenance { analyzer: "test".into(), analyzer_version: "1".into(), model: None, backend: None, device: None },
    }
}

fn track(id: u64, class: Option<&str>, samples: &[(i64, Rect, f32, bool)]) -> ObjectTrack {
    let mut t = ObjectTrack::new(ObjectId(id), format!("Object {id}"), ObjectSource::Segmented);
    t.class = class.map(Into::into);
    for (time, bbox, score, masked) in samples {
        let mask = masked.then(|| MaskRef::new("c".repeat(64), 1920, 1080).unwrap());
        t.insert_sample(ObjectSample { time: Tick(*time), bbox: *bbox, score: *score, mask }).unwrap();
    }
    t
}

/// The track without its samples: what the project keeps and the contract does not carry.
fn shell(t: &ObjectTrack) -> ObjectTrack {
    let mut s = ObjectTrack::new(t.id, t.label.clone(), t.source);
    s.class = t.class.clone();
    s
}

fn there_and_back(tracks: &[ObjectTrack]) -> Vec<ObjectTrack> {
    let snap = to_document(header(), PICTURE, tracks).unwrap();
    assert_eq!(snap.skipped, 0);
    let read = sm::SpatialDocument::from_json(&snap.document.to_json().unwrap()).unwrap();
    assert_eq!(read, snap.document);
    tracks.iter().map(|t| merge_samples(&read, &shell(t)).unwrap()).collect()
}

#[test]
fn frame_number_class_and_owner_are_written() {
    let fd = FrameRate::FPS_29_97.tick_of(10).0;
    let b = Rect::new(-3.5, 4.0, 10.0, 20.0);
    let tracks = [track(7, Some("kutya"), &[(fd, b, 0.5, true)]), track(9, None, &[(fd, b, 1.0, false)]), track(11, Some("autó"), &[(0, b, 1.0, false)])];
    let doc = to_document(header(), PICTURE, &tracks).unwrap().document;
    let d = &doc.detections;
    assert_eq!(d[0].frame.frame_index, 10);
    assert_eq!((d[0].class_id, d[1].class_id, d[2].class_id), (2, 0, 1), "numbered by name, 0 without a class");
    assert_eq!(d[1].class_name, None);
    assert_eq!(d[0].track.as_ref().unwrap().local_id, 7);
    assert_eq!(there_and_back(&tracks), tracks);
}

#[test]
fn values_the_contract_refuses_are_counted_not_lost_silently() {
    let good = Rect::new(0.0, 0.0, 5.0, 5.0);
    let t = track(
        1,
        Some("a\nb"),
        &[(-5, good, 1.0, false), (0, Rect::new(0.0, 0.0, 0.0, 5.0), 1.0, false), (1, Rect::new(1e300, 0.0, 5.0, 5.0), 1.0, false), (2, good, 1.0, false)],
    );
    let snap = to_document(header(), PICTURE, std::slice::from_ref(&t)).unwrap();
    assert_eq!((snap.skipped, snap.document.detections.len()), (3, 1));
    assert_eq!(snap.document.detections[0].class_name, None);
    // merging into the project's own track keeps the samples the document could not take
    assert_eq!(merge_samples(&snap.document, &t).unwrap(), t);
}

#[test]
fn only_boxes_in_source_pixels_of_the_same_object_come_back() {
    let b = Rect::new(0.0, 0.0, 5.0, 5.0);
    let mut doc = to_document(header(), PICTURE, &[track(1, None, &[(0, b, 1.0, false), (1, b, 1.0, false), (2, b, 1.0, false)])]).unwrap().document;
    doc.frames.push(sm::CoordinateFrame { id: sm::FrameId(1), kind: sm::FrameKind::NormalizedImage, unit: sm::Unit::Unscaled, parent: None });
    doc.detections[1].geometry = sm::Geometry::AxisBox { frame: sm::FrameId(1), rect: b };
    doc.detections[2].track = Some(doc.header.track(2));
    let empty = track(1, None, &[]);
    assert_eq!(merge_samples(&doc, &empty).unwrap(), track(1, None, &[(0, b, 1.0, false)]));
    doc.detections[0].score = 2.0;
    assert!(merge_samples(&doc, &empty).is_err(), "a damaged document is refused");
}

#[test]
fn a_damaged_header_or_picture_is_refused() {
    let t = [track(1, None, &[(0, Rect::new(0.0, 0.0, 1.0, 1.0), 1.0, false)])];
    assert!(to_document(sm::Header { asset_sha256: "x".into(), ..header() }, PICTURE, &t).is_err());
    assert!(to_document(header(), Picture { width: 0, ..PICTURE }, &t).is_err());
}

proptest! {
    /// Any box, score and time: exactly the same numbers come back, also through JSON.
    #[test]
    fn tracks_survive_unchanged(
        raw in proptest::collection::btree_map(0i64..1 << 60, (-1e9f64..1e9, -1e9f64..1e9, 1e-9f64..1e9, 1e-9f64..1e9, 0f32..=1.0, any::<bool>()), 0..40),
    ) {
        let samples: Vec<_> = raw.into_iter().map(|(t, (x, y, w, h, s, m))| (t, Rect::new(x, y, w, h), s, m)).collect();
        let tracks = [track(3, Some("dog"), &samples)];
        prop_assert_eq!(there_and_back(&tracks), tracks);
    }
}
