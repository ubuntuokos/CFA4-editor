use cfa4_camera_core::*;
use serde_json::json;

fn sample_project() -> CameraProject {
    let mut p = CameraProject::default();
    let mut cam = CameraEntity::new(CameraId(1));
    cam.identity.name = "test".into();
    p.cameras.insert(CameraId(1), cam);
    p.active_camera = Some(CameraId(1));
    p
}

#[test]
fn roundtrip_camera_project() {
    let p = sample_project();
    let json = serde_json::to_string(&p).unwrap();
    let back: CameraProject = serde_json::from_str(&json).unwrap();
    assert_eq!(p, back);
}

#[test]
fn unknown_fields_are_ignored() {
    let p = sample_project();
    let mut v = serde_json::to_value(&p).unwrap();
    v["future_section"] = json!({"note": "kept by a newer writer"});
    v["cameras"]["1"]["future_camera_field"] = json!(true);
    let back: CameraProject = serde_json::from_value(v).unwrap();
    assert_eq!(back.cameras.len(), 1);
    assert_eq!(back.active_camera, Some(CameraId(1)));
}

#[test]
fn old_project_without_camera_key() {
    let p: CameraProject = serde_json::from_str("{}").unwrap();
    assert!(p.is_empty());
    assert_eq!(p.schema_version, 1);
}

#[test]
fn omitted_camera_id_deserializes_as_zero() {
    let mut v = serde_json::to_value(CameraEntity::new(CameraId(7))).unwrap();
    v.as_object_mut().unwrap().remove("id");
    let cam: CameraEntity = serde_json::from_value(v).unwrap();
    assert_eq!(cam.id, CameraId(0));
    assert!(cam.checked());
}

#[test]
fn hostile_nan_inf_and_negative_size_rejected() {
    let mut c = CameraEntity::new(CameraId(1));
    c.intrinsics.focal_length_mm = f64::NAN;
    assert!(!c.checked());
    c.intrinsics.focal_length_mm = f64::INFINITY;
    assert!(!c.checked());
    c.intrinsics.focal_length_mm = -1.0;
    assert!(!c.checked());
}

#[test]
fn hostile_negative_tick_rejected() {
    let mut c = CameraEntity::new(CameraId(1));
    c.timeline.start = cfa4_time::Tick(-1);
    assert!(!c.checked());
    let mut c = CameraEntity::new(CameraId(1));
    c.motion.keyframes.push(MotionKeyframe { time: cfa4_time::Tick(-5), position: [0.0, 0.0, 0.0], rotation: [1.0, 0.0, 0.0, 0.0], focal_length_mm: None });
    assert!(!c.checked());
}

#[test]
fn hostile_drop_frame_mismatch_rejected() {
    let mut c = CameraEntity::new(CameraId(1));
    c.timeline.drop_frame = true;
    c.timeline.timecode_format = TimecodeFormat::Unknown;
    assert!(!c.checked());
    c.timeline.timecode_format = TimecodeFormat::Atsc;
    assert!(!c.checked());
    c.timeline.timecode_format = TimecodeFormat::Smpte12M;
    assert!(c.checked());
}

#[test]
fn hostile_quaternions_rejected() {
    let mut c = CameraEntity::new(CameraId(1));
    c.extrinsics.rotation = [0.0, 0.0, 0.0, 0.0];
    assert!(!c.checked());
    c.extrinsics.rotation = [2.0, 0.0, 0.0, 0.0];
    assert!(!c.checked(), "non-unit quaternion must be rejected");
    c.extrinsics.rotation = [f64::NAN, 0.0, 0.0, 0.0];
    assert!(!c.checked());
    c.extrinsics.rotation = [1.0, 0.0, 0.0, 0.0];
    assert!(c.checked());
}

#[test]
fn hostile_frame_rate_rejected() {
    let mut c = CameraEntity::new(CameraId(1));
    c.timeline.frame_rate = Rational { num: 24, den: 0 };
    assert!(!c.checked());
    c.timeline.frame_rate = Rational { num: 0, den: 1 };
    assert!(!c.checked());
}

#[test]
fn rational_validation() {
    assert!(Rational::new(24, 1).is_some());
    assert!(Rational::new(1, 0).is_none());
    let r = Rational { num: 2, den: 4 }.normalized();
    assert_eq!(r, Rational { num: 1, den: 2 });
}

#[test]
fn checked_project_rejects_bad_keys_active_and_parent() {
    let mut p = CameraProject::default();
    let mut cam = CameraEntity::new(CameraId(1));
    cam.intrinsics.focal_length_mm = 0.0;
    p.cameras.insert(CameraId(1), cam);
    assert!(!p.checked());

    let mut p = CameraProject::default();
    p.cameras.insert(CameraId(1), CameraEntity::new(CameraId(2)));
    assert!(!p.checked(), "map key must match camera id");

    let mut p = CameraProject::default();
    p.cameras.insert(CameraId(1), CameraEntity::new(CameraId(1)));
    p.active_camera = Some(CameraId(99));
    assert!(!p.checked(), "active_camera must exist");

    let mut p = CameraProject::default();
    let mut child = CameraEntity::new(CameraId(2));
    child.extrinsics.parent = Some(CameraId(1));
    p.cameras.insert(CameraId(2), child);
    assert!(!p.checked(), "parent must exist");

    let mut p = CameraProject::default();
    let mut cam = CameraEntity::new(CameraId(1));
    cam.extrinsics.parent = Some(CameraId(1));
    p.cameras.insert(CameraId(1), cam);
    assert!(!p.checked(), "parent must not be self");

    let mut p = CameraProject::default();
    let mut a = CameraEntity::new(CameraId(1));
    let mut b = CameraEntity::new(CameraId(2));
    a.extrinsics.parent = Some(CameraId(2));
    b.extrinsics.parent = Some(CameraId(1));
    p.cameras.insert(CameraId(1), a);
    p.cameras.insert(CameraId(2), b);
    assert!(!p.checked(), "parent cycles must be rejected");

    let mut p = CameraProject::default();
    p.cameras.insert(CameraId(1), CameraEntity::new(CameraId(1)));
    let mut child = CameraEntity::new(CameraId(2));
    child.extrinsics.parent = Some(CameraId(1));
    p.cameras.insert(CameraId(2), child);
    p.active_camera = Some(CameraId(2));
    assert!(p.checked());
}

#[test]
fn camera_ids_are_distinct() {
    let a = CameraId(1);
    let b = CameraId(2);
    assert_ne!(a, b);
    assert!(a < b);
}

#[test]
fn sanitize_drops_damaged_cameras_and_clears_bad_references() {
    let mut p = CameraProject::default();
    for id in 1..=5 {
        p.cameras.insert(CameraId(id), CameraEntity::new(CameraId(id)));
    }
    let parents = [(1, 2), (2, 1), (3, 1), (4, 5)];
    for (child, parent) in parents {
        if let Some(c) = p.cameras.get_mut(&CameraId(child)) {
            c.extrinsics.parent = Some(CameraId(parent));
        }
    }
    if let Some(c) = p.cameras.get_mut(&CameraId(5)) {
        c.intrinsics.focal_length_mm = -1.0;
    }
    p.active_camera = Some(CameraId(5));
    assert!(!p.checked());

    assert!(p.sanitize() > 0);
    assert!(p.checked());
    assert!(!p.cameras.contains_key(&CameraId(5)));
    assert_eq!(p.cameras[&CameraId(3)].extrinsics.parent, Some(CameraId(1)), "a valid link survives");
    assert_eq!(p.cameras[&CameraId(4)].extrinsics.parent, None);
    assert_eq!(p.active_camera, None);
    assert_eq!(p.sanitize(), 0, "a repaired section stays as it is");
}

#[test]
fn horizontal_fov() {
    let mut i = Intrinsics { focal_length_mm: 18.0, sensor_width_mm: 36.0, ..Intrinsics::default() };
    let fov = i.fov_h_rad().unwrap();
    assert!((fov - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    i.focal_length_mm = 0.0;
    assert_eq!(i.fov_h_rad(), None);
}
