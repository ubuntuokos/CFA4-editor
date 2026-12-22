//! CA3 acceptance: Plan View units, schema round-trip, FOV geometry, hostile input.

use cfa4_camera_apps::mark::{
    CameraMarkProject, MarkCamera, MarkElement, MarkElementKind, MarkMarker, MarkMarkerKind, MarkPathKey, fit_viewport, fov_cone, fov_degrees, zoom_viewport,
};
use cfa4_camera_apps::{DisplayUnit, feet_to_metres, metres_to_feet};
use cfa4_time::Tick;

fn ids() -> impl FnMut() -> u64 {
    let mut n = 1u64;
    move || {
        let id = n;
        n += 1;
        id
    }
}

#[test]
fn unit_round_trip_error_stays_within_a_thousandth() {
    for metres in [0.001, 0.3048, 1.0, 12.5, 100.0, 1234.567] {
        let feet = metres_to_feet(metres).unwrap();
        let back = feet_to_metres(feet).unwrap();
        let err = (back - metres).abs() / metres;
        assert!(err <= 0.001, "round-trip error {err} for {metres} m");
        let shown = cfa4_camera_apps::mark::display_length(metres, DisplayUnit::Feet).unwrap();
        let stored = cfa4_camera_apps::mark::store_length(shown, DisplayUnit::Feet).unwrap();
        assert!((stored - metres).abs() / metres <= 0.001);
    }
}

#[test]
fn schema_round_trip_keeps_plans_elements_library_cameras_and_paths() {
    let mut mark = CameraMarkProject::default();
    let mut alloc = ids();
    let plan = mark.add_plan("Stage".into(), Some(0.5), Some(12.0), Some(8.0), &mut alloc).unwrap();
    mark.add_element(
        MarkElement { plan_id: plan, kind: MarkElementKind::Wall, name: "North".into(), x_m: 0.0, y_m: 0.0, x2_m: 4.0, y2_m: 0.0, ..MarkElement::default() },
        &mut alloc,
    )
    .unwrap();
    mark.add_camera(
        MarkCamera {
            plan_id: plan,
            name: "A".into(),
            x_m: 2.0,
            y_m: 1.0,
            heading_deg: 90.0,
            path: vec![MarkPathKey { time: Tick(0), x_m: 2.0, y_m: 1.0, heading_deg: 90.0, focal_length_mm: 50.0, ..MarkPathKey::default() }],
            ..MarkCamera::default()
        },
        &mut alloc,
    )
    .unwrap();
    mark.add_marker(MarkMarker { plan_id: plan, kind: MarkMarkerKind::Actor, name: "Lead".into(), x_m: 3.0, y_m: 2.0, ..MarkMarker::default() }, &mut alloc)
        .unwrap();
    mark.display_unit = DisplayUnit::Feet;
    let json = serde_json::to_string(&mark).unwrap();
    let back: CameraMarkProject = serde_json::from_str(&json).unwrap();
    back.validate().unwrap();
    assert_eq!(mark, back);
    assert!(!back.library.is_empty());
    let snap = back.snapshot().unwrap();
    assert_eq!(snap["plans"].as_array().unwrap().len(), 1);
    assert!(snap["cameras"][0]["fov"]["hfov_deg"].as_f64().unwrap() > 0.0);
}

#[test]
fn old_ca1_json_without_new_fields_still_loads() {
    let raw = r#"{"display_unit":"feet","elements":[{"id":1,"kind":"wall","name":"W","x_m":1.0,"y_m":2.0}],"cameras":[{"id":2,"name":"A","camera_id":0,"focal_length_mm":35.0}]}"#;
    let mark: CameraMarkProject = serde_json::from_str(raw).unwrap();
    mark.validate().unwrap();
    assert_eq!(mark.elements.len(), 1);
    assert_eq!(mark.cameras[0].focal_length_mm, 35.0);
    assert_eq!(mark.cameras[0].sensor_width_mm, 36.0);
    assert!(mark.plans.is_empty());
}

#[test]
fn fov_cone_matches_known_full_frame_fifty_mm() {
    let (hfov, vfov) = fov_degrees(50.0, 36.0, 24.0).unwrap();
    // 2*atan(36/(2*50)) ≈ 39.5978°, 2*atan(24/(2*50)) ≈ 26.9915°
    assert!((hfov - 39.5978).abs() < 0.01, "hfov {hfov}");
    assert!((vfov - 26.9915).abs() < 0.01, "vfov {vfov}");
    let cam = MarkCamera { x_m: 0.0, y_m: 0.0, heading_deg: 0.0, ..MarkCamera::default() };
    let cone = fov_cone(&cam, 10.0).unwrap();
    assert!(cone.left_y_m > 0.0);
    assert!(cone.right_y_m < 0.0);
    assert!((cone.left_x_m - cone.right_x_m).abs() < 1e-9);
}

#[test]
fn hostile_fov_and_ids_are_rejected() {
    assert!(fov_degrees(0.0, 36.0, 24.0).is_err());
    assert!(fov_degrees(-50.0, 36.0, 24.0).is_err());
    assert!(fov_degrees(50.0, 0.0, 24.0).is_err());
    assert!(fov_degrees(50.0, 36.0, -1.0).is_err());
    assert!(fov_degrees(f64::NAN, 36.0, 24.0).is_err());

    let mut mark = CameraMarkProject::default();
    let mut alloc = ids();
    assert!(mark.add_element(MarkElement { plan_id: 99, ..MarkElement::default() }, &mut alloc).is_err());
    assert!(mark.remove_element(0).is_err());
    assert!(mark.remove_element(7).is_err());
    assert!(mark.set_camera(3, &MarkCamera::default()).is_err());
    assert!(mark.add_camera(MarkCamera { focal_length_mm: 0.0, ..MarkCamera::default() }, &mut alloc).is_err());
    assert!(mark.add_camera(MarkCamera { sensor_width_mm: -36.0, ..MarkCamera::default() }, &mut alloc).is_err());
}

#[test]
fn malformed_json_import_is_rejected() {
    let mut mark = CameraMarkProject::default();
    assert!(mark.import_json("{", false).is_err());
    assert!(mark.import_json("[]", false).is_err());
    assert!(mark.import_json(r#"{"cameras":[{"focal_length_mm":"nope"}]}"#, false).is_err());
    assert!(mark.import_json(r#"{"viewport":{"zoom":0.0}}"#, false).is_err());
    mark.import_json(r#"{"display_unit":"feet"}"#, true).unwrap();
    assert_eq!(mark.display_unit, DisplayUnit::Feet);
}

#[test]
fn zoom_and_fit_stay_in_range() {
    let mut mark = CameraMarkProject::default();
    let mut alloc = ids();
    mark.add_plan("Stage".into(), None, Some(20.0), Some(10.0), &mut alloc).unwrap();
    let plan = mark.plans[0].clone();
    let fitted = fit_viewport(&plan, 800.0, 600.0).unwrap();
    assert!(fitted.fit);
    assert!((fitted.zoom - 40.0).abs() < 1e-9);
    let zoomed = zoom_viewport(&fitted, 1.5).unwrap();
    assert!(!zoomed.fit);
    assert!((zoomed.zoom - 60.0).abs() < 1e-9);
    assert!(zoom_viewport(&fitted, 0.0).is_err());
    assert!(fit_viewport(&plan, 0.0, 600.0).is_err());
}
