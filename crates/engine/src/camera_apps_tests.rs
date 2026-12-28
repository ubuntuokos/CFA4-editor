use cfa4_camera_apps::CA1_NOT_IMPLEMENTED;
use cfa4_camera_apps::commands::all_command_ids;
use serde_json::json;

use super::*;

fn session() -> Session {
    Session::default()
}

#[test]
fn every_camera_apps_command_is_registered() {
    let mut s = session();
    for id in all_command_ids() {
        let spec = crate::commands::find(id).unwrap_or_else(|| panic!("{id} is not registered"));
        assert_ne!(spec.label, id, "{id} still uses the command id as its label");
        let result = s.execute(id, json!({}));
        if cfa4_camera_apps::commands::is_query(id) {
            assert!(result.is_ok(), "{id} query failed: {result:?}");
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
