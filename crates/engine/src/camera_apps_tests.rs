use cfa4_camera_apps::CA1_NOT_IMPLEMENTED;
use cfa4_camera_apps::commands::all_command_ids;
use serde_json::json;

use super::*;

fn session() -> Session {
    Session::default()
}

fn is_ca3_mark_mutation(id: &str) -> bool {
    matches!(
        id,
        "camera.mark.plan.add"
            | "camera.mark.element.add"
            | "camera.mark.element.set"
            | "camera.mark.element.remove"
            | "camera.mark.camera.add"
            | "camera.mark.camera.set"
            | "camera.mark.import.json"
    )
}

fn is_ca4_mark_mutation(id: &str) -> bool {
    matches!(
        id,
        "camera.mark.shot.add"
            | "camera.mark.shot.set"
            | "camera.mark.shot.remove"
            | "camera.mark.storyboard.add"
            | "camera.mark.export.pdf"
            | "camera.mark.export.csv"
            | "camera.mark.export.video"
    )
}

#[test]
fn every_camera_apps_command_is_registered() {
    let mut s = session();
    for id in all_command_ids() {
        assert!(crate::commands::find(id).is_some(), "{id} is not registered");
        let result = s.execute(id, json!({}));
        if cfa4_camera_apps::commands::is_query(id) {
            assert!(result.is_ok(), "{id} query failed: {result:?}");
        } else if is_ca3_mark_mutation(id) {
            // Empty params: add commands succeed with defaults; set/remove/import need ids or JSON.
            if matches!(id, "camera.mark.plan.add" | "camera.mark.element.add" | "camera.mark.camera.add") {
                assert!(result.is_ok(), "{id} CA3 add failed: {result:?}");
            } else {
                assert!(result.is_err(), "{id} should reject empty params");
                let err = result.unwrap_err().to_string();
                assert!(!err.contains(CA1_NOT_IMPLEMENTED), "{id} still unimplemented: {err}");
            }
        } else if is_ca4_mark_mutation(id) {
            if matches!(id, "camera.mark.shot.set" | "camera.mark.shot.remove") {
                assert!(result.is_err(), "{id} should reject empty params");
                let err = result.unwrap_err().to_string();
                assert!(!err.contains(CA1_NOT_IMPLEMENTED), "{id} still unimplemented: {err}");
            } else {
                assert!(result.is_ok(), "{id} CA4 command failed: {result:?}");
            }
        } else {
            let err = result.unwrap_err().to_string();
            assert!(err.contains(CA1_NOT_IMPLEMENTED), "{id}: {err}");
        }
    }
}

#[test]
fn query_commands_return_empty_defaults() {
    let mut s = session();
    let tracks = s.execute("camera.ctrl.track.list", json!({})).unwrap();
    assert_eq!(tracks["tracks"].as_array().unwrap().len(), 0);
    let bindings = s.execute("camera.ctrl.binding.list", json!({})).unwrap();
    assert_eq!(bindings["bindings"].as_array().unwrap().len(), 0);
    let status = s.execute("camera.track.solve.status", json!({})).unwrap();
    assert_eq!(status["state"], "idle");
    let result = s.execute("camera.track.result.get", json!({})).unwrap();
    assert!(result["result"].is_null());
    let results = s.execute("camera.track.result.list", json!({})).unwrap();
    assert_eq!(results["results"].as_array().unwrap().len(), 0);
    let shots = s.execute("camera.mark.shot.list", json!({})).unwrap();
    assert_eq!(shots["shots"].as_array().unwrap().len(), 0);
    let plan = s.execute("camera.mark.plan.get", json!({})).unwrap();
    assert_eq!(plan["plans"].as_array().unwrap().len(), 0);
}

#[test]
fn hostile_params_do_not_crash_dispatch() {
    let mut s = session();
    let listed = s.execute("camera.ctrl.track.list", json!({"boxes": "nope", "n": 1e99})).unwrap();
    assert!(listed["tracks"].is_array());
    let err = s.execute("camera.ctrl.track.start", json!({"clip": null})).unwrap_err().to_string();
    assert!(err.contains(CA1_NOT_IMPLEMENTED), "{err}");
}

#[test]
fn unknown_camera_apps_command_is_rejected() {
    let mut s = session();
    assert!(s.execute("camera.ctrl.does.not.exist", json!({})).is_err());
}

#[test]
fn ca3_plan_element_camera_round_trip() {
    let mut s = session();
    let plan = s.execute("camera.mark.plan.add", json!({"name": "Stage", "width_m": 12.0, "height_m": 8.0})).unwrap();
    let plan_id = plan["id"].as_u64().unwrap();
    let wall = s
        .execute("camera.mark.element.add", json!({"kind": "wall", "plan_id": plan_id, "name": "North", "x_m": 0.0, "y_m": 0.0, "x2_m": 4.0, "y2_m": 0.0}))
        .unwrap();
    let wall_id = wall["id"].as_u64().unwrap();
    s.execute("camera.mark.element.set", json!({"id": wall_id, "x_m": 1.0})).unwrap();
    let cam = s
        .execute(
            "camera.mark.camera.add",
            json!({"plan_id": plan_id, "name": "A", "x_m": 2.0, "y_m": 1.0, "heading_deg": 45.0, "focal_length_mm": 35.0, "sensor_width_mm": 36.0, "sensor_height_mm": 24.0}),
        )
        .unwrap();
    let cam_id = cam["id"].as_u64().unwrap();
    s.execute("camera.mark.camera.set", json!({"id": cam_id, "key": {"time": 0, "x_m": 2.0, "y_m": 1.0, "heading_deg": 45.0, "focal_length_mm": 35.0}}))
        .unwrap();
    s.execute("camera.mark.camera.add", json!({"kind": "actor", "plan_id": plan_id, "name": "Lead", "x_m": 3.0, "y_m": 2.0})).unwrap();
    let snap = s.execute("camera.mark.plan.get", json!({})).unwrap();
    assert_eq!(snap["plans"].as_array().unwrap().len(), 1);
    assert_eq!(snap["elements"][0]["x_m"], 1.0);
    assert_eq!(snap["cameras"].as_array().unwrap().len(), 1);
    assert!(snap["cameras"][0]["fov"]["hfov_deg"].as_f64().unwrap() > 0.0);
    assert_eq!(snap["markers"].as_array().unwrap().len(), 1);
    assert_eq!(snap["cameras"][0]["path"].as_array().unwrap().len(), 1);
    let entity_id = snap["cameras"][0]["camera_id"].as_u64().unwrap();
    assert!(entity_id > 0);
    assert!(s.project.camera.cameras.contains_key(&cfa4_camera_core::CameraId(entity_id)));

    let exported = serde_json::to_string(&s.project.camera_mark).unwrap();
    let mut s2 = session();
    s2.execute("camera.mark.import.json", json!({"json": exported})).unwrap();
    let again = s2.execute("camera.mark.plan.get", json!({})).unwrap();
    assert_eq!(again["elements"][0]["name"], "North");
    s.execute("camera.mark.element.remove", json!({"id": wall_id})).unwrap();
    let after = s.execute("camera.mark.plan.get", json!({})).unwrap();
    assert_eq!(after["elements"].as_array().unwrap().len(), 0);
}

#[test]
fn ca3_hostile_mark_commands_are_rejected() {
    let mut s = session();
    s.execute("camera.mark.plan.add", json!({"name": "Stage"})).unwrap();
    assert!(s.execute("camera.mark.element.add", json!({"kind": "wall", "plan_id": 999})).is_err());
    assert!(s.execute("camera.mark.element.set", json!({"id": 999, "x_m": 1.0})).is_err());
    assert!(s.execute("camera.mark.element.remove", json!({"id": 999})).is_err());
    assert!(s.execute("camera.mark.camera.add", json!({"focal_length_mm": 0.0})).is_err());
    assert!(s.execute("camera.mark.camera.add", json!({"focal_length_mm": -10.0})).is_err());
    assert!(s.execute("camera.mark.camera.add", json!({"sensor_width_mm": 0.0})).is_err());
    assert!(s.execute("camera.mark.camera.set", json!({"id": 999, "focal_length_mm": 50.0})).is_err());
    assert!(s.execute("camera.mark.import.json", json!({"json": "{"})).is_err());
    assert!(s.execute("camera.mark.import.json", json!({"json": "[]"})).is_err());
    let listed = s.execute("camera.mark.plan.get", json!({"n": 1e99})).unwrap();
    assert!(listed["plans"].is_array());
}

#[test]
fn ca4_viewfinder_shots_checks_and_exports() {
    let mut s = session();
    let plan = s.execute("camera.mark.plan.add", json!({"name": "Stage", "width_m": 20.0, "height_m": 12.0})).unwrap();
    let plan_id = plan["id"].as_u64().unwrap();
    let cam_a = s
        .execute("camera.mark.camera.add", json!({"plan_id": plan_id, "name": "A", "x_m": 4.0, "y_m": 2.0, "heading_deg": 90.0, "focal_length_mm": 50.0}))
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    let cam_b = s.execute("camera.mark.camera.add", json!({"plan_id": plan_id, "name": "B", "x_m": 9.0, "y_m": 10.0, "heading_deg": 270.0})).unwrap()["id"]
        .as_u64()
        .unwrap();
    let lead = s.execute("camera.mark.camera.add", json!({"kind": "actor", "plan_id": plan_id, "name": "Lead", "x_m": 8.0, "y_m": 6.0})).unwrap()["id"]
        .as_u64()
        .unwrap();
    let partner = s.execute("camera.mark.camera.add", json!({"kind": "actor", "plan_id": plan_id, "name": "Partner", "x_m": 10.0, "y_m": 6.0})).unwrap()["id"]
        .as_u64()
        .unwrap();
    let preview = s.execute("camera.mark.viewfinder.preview", json!({"camera_id": cam_a, "png": true})).unwrap();
    assert!(preview["hfov_deg"].as_f64().unwrap() > 0.0);
    assert!(preview["png_base64"].as_str().unwrap().len() > 8);
    let shot1 = s
        .execute(
            "camera.mark.shot.add",
            json!({"name": "Wide", "camera_id": cam_a, "duration": 24, "actor_ids": [lead, partner], "subject_id": lead, "notes": "open"}),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    s.execute("camera.mark.shot.add", json!({"name": "Cross", "camera_id": cam_b, "duration": 24, "actor_ids": [lead, partner], "subject_id": lead})).unwrap();
    let listed = s.execute("camera.mark.shot.list", json!({})).unwrap();
    assert_eq!(listed["shots"].as_array().unwrap().len(), 2);
    s.execute("camera.mark.shot.set", json!({"id": shot1, "notes": "open wide"})).unwrap();
    let checks = s.execute("camera.mark.checks.run", json!({})).unwrap();
    assert_eq!(checks["advisory"], true);
    assert!(checks["findings"].as_array().unwrap().iter().any(|f| f["rule_id"] == "continuity.180"));
    let board = s.execute("camera.mark.storyboard.add", json!({"set": "Board", "camera_id": cam_a, "shot_id": shot1})).unwrap();
    assert!(board["frame_id"].as_u64().unwrap() > 0);
    let pdf = s.execute("camera.mark.export.pdf", json!({})).unwrap();
    assert!(pdf["pages"].as_u64().unwrap() >= 1);
    let csv = s.execute("camera.mark.export.csv", json!({})).unwrap();
    assert!(csv["csv"].as_str().unwrap().contains("Wide"));
    let video = s.execute("camera.mark.export.video", json!({})).unwrap();
    assert!(video["frames"].as_u64().unwrap() >= 1);
    let exported = serde_json::to_string(&s.project.camera_mark).unwrap();
    let mut s2 = session();
    s2.execute("camera.mark.import.json", json!({"json": exported})).unwrap();
    assert_eq!(s2.project.camera_mark.shots.len(), 2);
    assert_eq!(s2.project.camera_mark.storyboard_sets.len(), 1);
    s.execute("camera.mark.shot.remove", json!({"id": shot1})).unwrap();
    assert_eq!(s.execute("camera.mark.shot.list", json!({})).unwrap()["shots"].as_array().unwrap().len(), 1);
}
