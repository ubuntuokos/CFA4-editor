//! CA1 acceptance: crate structure, schema defaults, round-trip, hostile input, units.

use cfa4_camera_apps::commands::{CTRL_COMMANDS, MARK_COMMANDS, QUERY_COMMANDS, TRACK_COMMANDS, all_command_ids, is_query};
use cfa4_camera_apps::ctrl::{CameraCtrlProject, CtrlBox};
use cfa4_camera_apps::mark::{CameraMarkProject, MarkShot};
use cfa4_camera_apps::track::CameraTrackProject;
use cfa4_camera_apps::{CameraEntity, CameraId, DisplayUnit, feet_to_metres, metres_to_feet};
use cfa4_time::Tick;

#[test]
fn crate_exposes_three_modules_and_f1_camera_entity() {
    let _ = CameraCtrlProject::default();
    let _ = CameraTrackProject::default();
    let _ = CameraMarkProject::default();
    let cam = CameraEntity::new(CameraId(1));
    assert_eq!(cam.id, CameraId(1));
}

#[test]
fn command_ids_use_the_three_namespaces() {
    assert!(CTRL_COMMANDS.iter().all(|id| id.starts_with("camera.ctrl.")));
    assert!(TRACK_COMMANDS.iter().all(|id| id.starts_with("camera.track.")));
    assert!(MARK_COMMANDS.iter().all(|id| id.starts_with("camera.mark.")));
    let ids: Vec<_> = all_command_ids().collect();
    assert_eq!(ids.len(), CTRL_COMMANDS.len() + TRACK_COMMANDS.len() + MARK_COMMANDS.len());
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "command ids are unique");
    assert!(QUERY_COMMANDS.iter().all(|id| is_query(id)));
    assert!(!is_query("camera.ctrl.track.start"));
}

#[test]
fn empty_json_loads_default_sections() {
    let ctrl: CameraCtrlProject = serde_json::from_str("{}").unwrap();
    let track: CameraTrackProject = serde_json::from_str("{}").unwrap();
    let mark: CameraMarkProject = serde_json::from_str("{}").unwrap();
    assert!(ctrl.is_empty());
    assert!(track.is_empty());
    assert!(mark.is_empty());
    ctrl.validate().unwrap();
    track.validate().unwrap();
    mark.validate().unwrap();
}

#[test]
fn sections_round_trip() {
    let mut ctrl = CameraCtrlProject { source: "clip-1".into(), script: "follow.py".into(), ..CameraCtrlProject::default() };
    ctrl.boxes.push(CtrlBox { id: 1, x: 10.0, y: 20.0, w: 30.0, h: 40.0 });
    let mut track = CameraTrackProject { input: "seq".into(), provenance: "synthetic".into(), ..CameraTrackProject::default() };
    track.reprojection_rms = Some(0.2);
    let mut mark = CameraMarkProject { display_unit: DisplayUnit::Feet, ..CameraMarkProject::default() };
    mark.shots.push(MarkShot { id: 3, name: "A".into(), duration: Tick(48), ..MarkShot::default() });

    let ctrl2: CameraCtrlProject = serde_json::from_str(&serde_json::to_string(&ctrl).unwrap()).unwrap();
    let track2: CameraTrackProject = serde_json::from_str(&serde_json::to_string(&track).unwrap()).unwrap();
    let mark2: CameraMarkProject = serde_json::from_str(&serde_json::to_string(&mark).unwrap()).unwrap();
    assert_eq!(ctrl, ctrl2);
    assert_eq!(track, track2);
    assert_eq!(mark, mark2);
}

#[test]
fn unknown_fields_are_ignored() {
    let v = serde_json::json!({"source": "a", "future": true, "boxes": [{"id": 1, "x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0, "extra": 9}]});
    let ctrl: CameraCtrlProject = serde_json::from_value(v).unwrap();
    assert_eq!(ctrl.source, "a");
    assert_eq!(ctrl.boxes.len(), 1);
}

#[test]
fn hostile_empty_box_and_missing_source_are_rejected() {
    let empty_box =
        CameraCtrlProject { source: "clip".into(), boxes: vec![CtrlBox { id: 1, x: 0.0, y: 0.0, w: 0.0, h: 10.0 }], ..CameraCtrlProject::default() };
    assert!(empty_box.validate().is_err());

    let missing = CameraCtrlProject { boxes: vec![CtrlBox { id: 1, x: 0.0, y: 0.0, w: 4.0, h: 4.0 }], ..CameraCtrlProject::default() };
    assert!(missing.validate().is_err());

    let nan = CameraCtrlProject { source: "clip".into(), boxes: vec![CtrlBox { id: 1, x: f64::NAN, y: 0.0, w: 4.0, h: 4.0 }], ..CameraCtrlProject::default() };
    assert!(nan.validate().is_err());
}

#[test]
fn unit_round_trip_stays_within_a_thousandth() {
    let metres = 12.5;
    let feet = metres_to_feet(metres).unwrap();
    let back = feet_to_metres(feet).unwrap();
    assert!((back - metres).abs() / metres <= 0.001);
    assert!(metres_to_feet(f64::INFINITY).is_err());
    assert!(feet_to_metres(f64::NAN).is_err());
}

#[test]
fn negative_shot_duration_is_rejected() {
    let mut mark = CameraMarkProject::default();
    mark.shots.push(MarkShot { duration: Tick(-1), ..MarkShot::default() });
    assert!(mark.validate().is_err());
}
