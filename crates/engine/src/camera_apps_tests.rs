use cfa4_camera_apps::CA1_NOT_IMPLEMENTED;
use cfa4_camera_apps::commands::all_command_ids;
use cfa4_camera_core::synth;
use serde_json::json;

use super::*;

fn session() -> Session {
    Session::default()
}

fn tracks_param() -> serde_json::Value {
    let k = synth::default_k(640, 480);
    let poses = synth::sfm_arc_poses(6, 2.4);
    let cloud = synth::sfm_cloud(36);
    let tracks = synth::tracks_from_views(&k, &poses, &cloud).unwrap();
    let rows: Vec<serde_json::Value> = tracks
        .iter()
        .map(|t| {
            json!({
                "track_id": t.track_id,
                "samples": t.samples.iter().map(|s| json!({"frame": s.frame, "xy": s.xy.map(|(x,y)| vec![x,y])})).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!(rows)
}

#[test]
fn every_camera_apps_command_is_registered() {
    let mut s = session();
    for id in all_command_ids() {
        assert!(crate::commands::find(id).is_some(), "{id} is not registered");
        if id.starts_with("camera.track.") {
            continue;
        }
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
    let empty = s.execute("camera.track.solve.start", json!({"input": ""})).unwrap_err().to_string();
    assert!(!empty.is_empty());
    let bad = s.execute("camera.track.solve.start", json!({"input": "x", "square_m": -2.0, "calibration": "checkerboard"})).unwrap_err().to_string();
    assert!(bad.contains("bad calibration") || bad.contains("invalid") || bad.contains("missing") || !bad.is_empty());
}

#[test]
fn unknown_camera_apps_command_is_rejected() {
    let mut s = session();
    assert!(s.execute("camera.ctrl.does.not.exist", json!({})).is_err());
}

#[test]
fn camera_track_solve_round_trip_and_export() {
    let mut s = session();
    let start = s
        .execute(
            "camera.track.solve.start",
            json!({
                "input": "synthetic-sfm",
                "motion": "path",
                "calibration": "none",
                "wait": true,
                "fx": 600.0,
                "fy": 600.0,
                "cx": 320.0,
                "cy": 240.0,
                "tracks": tracks_param(),
            }),
        )
        .expect("start");
    assert_eq!(start["state"], "done");
    let status = s.execute("camera.track.solve.status", json!({})).unwrap();
    assert_eq!(status["state"], "done");
    let got = s.execute("camera.track.result.get", json!({})).unwrap();
    assert!(got["result"]["poses"].as_array().unwrap().len() >= 2);
    let listed = s.execute("camera.track.result.list", json!({})).unwrap();
    assert_eq!(listed["results"].as_array().unwrap().len(), 1);
    let json_ex = s.execute("camera.track.export", json!({"format": "json"})).unwrap();
    assert!(json_ex["body"].as_str().unwrap().contains("cfa4.camera.tracking"));
    let csv_ex = s.execute("camera.track.export", json!({"format": "csv"})).unwrap();
    assert!(csv_ex["body"].as_str().unwrap().contains("camera,"));
    let stop = s.execute("camera.track.solve.stop", json!({})).unwrap();
    assert_eq!(stop["state"], "stopped");
    assert!(!s.project.camera.cameras.is_empty(), "solve must hand off a Camera Entity");
}

#[test]
fn camera_track_adversarial_start_is_structured_error() {
    let mut s = session();
    assert!(s.execute("camera.track.solve.start", json!({"input": "/no/such/cfa4-ca5-seq"})).is_err());
    assert!(s.execute("camera.track.export", json!({"format": "usd"})).is_err());
    assert!(s.execute("camera.track.export", json!({"format": "json"})).is_err());
}
