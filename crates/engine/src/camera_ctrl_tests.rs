use serde_json::json;

use super::*;

fn session() -> Session {
    Session::default()
}

#[test]
fn synthetic_known_geometry_meets_survival_drift_and_loss() {
    let mut s = session();
    let r = s
        .execute(
            "camera.ctrl.track.start",
            json!({
                "source": "synthetic",
                "frames": 120,
                "fps": 30,
                "tracker": "points",
                "detections": true,
                "synthetic": {
                    "width": 160,
                    "height": 120,
                    "objects": [{"x": 40.0, "y": 50.0, "w": 32.0, "h": 32.0, "vx": 1.0, "vy": 0.5, "gone_at": 110}]
                }
            }),
        )
        .unwrap();
    let survival = r["survival"].as_f64().unwrap();
    let drift = r["drift"].as_f64().unwrap();
    assert!(survival >= 0.95, "survival {survival}");
    assert!(drift <= 2.0, "drift {drift}");
    assert_eq!(r["lost"], true);
    let listed = s.execute("camera.ctrl.track.list", json!({})).unwrap();
    assert!(!listed["tracks"].as_array().unwrap().is_empty());

    let mut pictured = session();
    let pic = pictured
        .execute(
            "camera.ctrl.track.start",
            json!({
                "source": "synthetic",
                "frames": 12,
                "fps": 30,
                "tracker": "points",
                "synthetic": {
                    "width": 160,
                    "height": 120,
                    "objects": [{"x": 40.0, "y": 40.0, "w": 36.0, "h": 36.0, "vx": 1.0, "vy": 0.0}]
                }
            }),
        )
        .unwrap();
    assert!(pic["tracks"].as_array().unwrap().len() <= 4);
}

#[test]
fn control_output_latency_is_at_most_one_frame_at_30_fps() {
    let mut s = session();
    s.execute("camera.ctrl.binding.set", json!({"event": "lock", "command": "camera.ctrl.track.list"})).unwrap();
    s.execute("camera.ctrl.binding.set", json!({"event": "loss", "command": "camera.ctrl.binding.list"})).unwrap();
    let r = s
        .execute(
            "camera.ctrl.track.start",
            json!({
                "source": "synthetic",
                "frames": 120,
                "fps": 30,
                "detections": true,
                "synthetic": {
                    "width": 160,
                    "height": 120,
                    "objects": [{"x": 40.0, "y": 50.0, "w": 24.0, "h": 24.0, "vx": 1.0, "vy": 0.5, "gone_at": 110}]
                }
            }),
        )
        .unwrap();
    let fired = r["fired"].as_array().unwrap();
    assert!(!fired.is_empty(), "bindings must fire");
    // lock is on frame 1 of the state machine (apply_frame increments from 0)
    let lock = fired.iter().find(|f| f["event"] == "lock").expect("lock fired");
    assert!(lock["frame"].as_u64().unwrap() <= 1, "lock latency {:?}", lock);
    let loss = fired.iter().find(|f| f["event"] == "loss").expect("loss fired");
    // object gone_at 110 → first empty frame index 110; state frame = 111
    let loss_frame = loss["frame"].as_u64().unwrap();
    assert!(loss_frame <= 111, "loss frame {loss_frame}");
    assert!(fired.iter().all(|f| f["ok"] == true));
}

#[test]
fn hostile_empty_box_missing_clip_and_invalid_binding() {
    let mut s = session();
    let empty = s
        .execute("camera.ctrl.track.start", json!({"source": "synthetic", "boxes": [{"id": 1, "x": 0.0, "y": 0.0, "w": 0.0, "h": 4.0}]}))
        .unwrap_err()
        .to_string();
    assert!(empty.contains("empty"), "{empty}");

    let missing =
        s.execute("camera.ctrl.track.start", json!({"source": "999999", "boxes": [{"x": 1.0, "y": 1.0, "w": 8.0, "h": 8.0}]})).unwrap_err().to_string();
    assert!(missing.contains("missing clip"), "{missing}");

    let bad = s.execute("camera.ctrl.binding.set", json!({"event": "lock", "command": "file.save"})).unwrap_err().to_string();
    assert!(bad.contains("not allowed"), "{bad}");

    let unknown = s.execute("camera.ctrl.binding.set", json!({"event": "explode", "command": "markers.add"})).unwrap_err().to_string();
    assert!(unknown.contains("unknown event"), "{unknown}");
}

#[test]
fn track_stop_clear_and_script_arm_do_not_crash() {
    let mut s = session();
    s.execute("camera.ctrl.track.start", json!({"source": "synthetic", "frames": 4, "detections": true})).unwrap();
    s.execute("camera.ctrl.track.stop", json!({})).unwrap();
    let cleared = s.execute("camera.ctrl.track.clear", json!({})).unwrap();
    assert_eq!(cleared["tracks"].as_array().unwrap().len(), 0);
    let run = s.execute("camera.ctrl.script.run", json!({"source": "command('camera.ctrl.track.list')"})).unwrap();
    assert_eq!(run["running"], true);
    s.execute("camera.ctrl.script.stop", json!({})).unwrap();
    assert!(s.execute("camera.ctrl.script.run", json!({})).is_err());
}

#[test]
fn project_round_trip_keeps_camera_ctrl() {
    let mut s = session();
    s.execute("camera.ctrl.binding.set", json!({"event": "delta", "command": "playhead.step", "params": {"frames": 1}})).unwrap();
    s.execute("camera.ctrl.track.start", json!({"source": "synthetic", "frames": 3, "detections": true})).unwrap();
    let saved = serde_json::to_value(&*s.project).unwrap();
    let loaded: cfa4_project::Project = serde_json::from_value(saved).unwrap();
    assert_eq!(loaded.camera_ctrl.source, "synthetic");
    assert!(!loaded.camera_ctrl.tracks.is_empty());
    assert_eq!(loaded.camera_ctrl.bindings.len(), 1);
}
