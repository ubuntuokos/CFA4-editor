use cfa4_camera_core::*;
use serde_json;

#[test]
fn roundtrip_camera_project() {
    let mut p = CameraProject::default();
    let mut cam = CameraEntity::new(CameraId(1));
    cam.identity.name = "test".into();
    p.cameras.insert(CameraId(1), cam);
    p.active_camera = Some(CameraId(1));
    let json = serde_json::to_string(&p).unwrap();
    let back: CameraProject = serde_json::from_str(&json).unwrap();
    assert_eq!(p, back);
}

#[test]
fn old_project_without_camera_key() {
    // CameraProject alone: empty default
    let p: CameraProject = serde_json::from_str("{}").unwrap();
    assert!(p.is_empty());
    assert_eq!(p.schema_version, 1);
}

#[test]
fn hostile_nan_rejected() {
    let mut c = CameraEntity::new(CameraId(1));
    c.intrinsics.focal_length_mm = f64::NAN;
    assert!(!c.checked());
    c.intrinsics.focal_length_mm = -1.0;
    assert!(!c.checked());
    let mut c2 = CameraEntity::new(CameraId(2));
    c2.extrinsics.rotation = [0.0, 0.0, 0.0, 0.0];
    assert!(!c2.checked());
}

#[test]
fn rational_validation() {
    assert!(Rational::new(24, 1).is_some());
    assert!(Rational::new(1, 0).is_none());
    let r = Rational { num: 2, den: 4 }.normalized();
    assert_eq!(r, Rational { num: 1, den: 2 });
}

#[test]
fn checked_project() {
    let mut p = CameraProject::default();
    let mut cam = CameraEntity::new(CameraId(1));
    cam.intrinsics.focal_length_mm = 0.0; // invalid
    p.cameras.insert(CameraId(1), cam);
    assert!(!p.checked());
}
