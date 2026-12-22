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
