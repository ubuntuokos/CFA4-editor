use cfa4_camera_core::{CameraEntity, CameraId, Rational, SYNC_ERROR_FRAMES, Tick, synth};
use cfa4_capture::FrameClocks;
use cfa4_st2110::clock::PtpTime;
use cfa4_tcsync::ltc::LtcFrame;
use cfa4_time::FrameRate;
use serde_json::json;

use super::*;
use crate::camera_f6::{hardware_trigger_status, sample_from_capture, tick_from_ltc, tick_from_st2110_ptp, tick_from_st2110_rtp};

fn session() -> Session {
    Session::default()
}

fn put_camera(s: &mut Session, name: &str) -> u64 {
    let mut cam = CameraEntity::new(CameraId(0));
    cam.identity.name = name.into();
    let v = serde_json::to_value(&cam).unwrap();
    s.execute("camera.set", json!({"camera": v})).unwrap()["id"].as_u64().unwrap()
}

#[test]
fn rig_list_set_delete() {
    let mut s = session();
    let a = put_camera(&mut s, "A");
    let b = put_camera(&mut s, "B");
    let id = s
        .execute(
            "camera.rig.set",
            json!({"rig": {"name": "pair", "cameras": [a, b], "reference_camera": a, "frame_rate": {"num": 24, "den": 1}, "sync": "Ltc", "world_frame": "cfa4-y-up-metres"}}),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    let listed = s.execute("camera.rig.list", json!({})).unwrap();
    assert_eq!(listed["rigs"].as_array().unwrap().len(), 1);
    s.execute("camera.rig.delete", json!({"id": id})).unwrap();
    let listed = s.execute("camera.rig.list", json!({})).unwrap();
    assert_eq!(listed["rigs"].as_array().unwrap().len(), 0);
}

#[test]
fn camera_delete_removes_id_from_rigs() {
    let mut s = session();
    let a = put_camera(&mut s, "A");
    let b = put_camera(&mut s, "B");
    s.execute(
        "camera.rig.set",
        json!({"rig": {"name": "pair", "cameras": [a, b], "reference_camera": a, "frame_rate": {"num": 24, "den": 1}, "world_frame": "cfa4-y-up-metres"}}),
    )
    .unwrap();
    s.execute("camera.delete", json!({"id": a})).unwrap();
    let listed = s.execute("camera.rig.list", json!({})).unwrap();
    let rigs = listed["rigs"].as_array().unwrap();
    assert_eq!(rigs.len(), 1);
    assert_eq!(rigs[0]["cameras"].as_array().unwrap(), &vec![json!(b)]);
    s.execute("camera.delete", json!({"id": b})).unwrap();
    let listed = s.execute("camera.rig.list", json!({})).unwrap();
    assert_eq!(listed["rigs"].as_array().unwrap().len(), 0);
}

#[test]
fn rig_sync_command_meets_threshold() {
    let mut s = session();
    let frame = Tick::from_rational(1, 1, 24).0;
    let mut samples = Vec::new();
    for i in 2..10 {
        let reference = frame * i;
        samples.push(json!({"camera": 1, "source": "captureStream", "local": reference, "reference": reference}));
        samples.push(json!({"camera": 2, "source": "captureStream", "local": reference - 2 * frame, "reference": reference}));
    }
    let event = json!([
        {"camera": 1, "local": frame * 5},
        {"camera": 2, "local": frame * 5 - 2 * frame}
    ]);
    let out = s.execute("camera.rig.sync", json!({"samples": samples, "event": event, "rateNum": 24, "rateDen": 1})).unwrap();
    let err = out["syncErrorFrames"].as_f64().unwrap();
    assert!(err <= SYNC_ERROR_FRAMES, "sync {err}");
    assert_eq!(out["pass"], true);
}

#[test]
fn capture_st2110_ltc_adapters_map_to_ticks() {
    let clocks = FrameClocks { stream: Tick(100), hw_reference_ns: None, host_monotonic_ns: 0, tai_ns: Some(1_000_000_000) };
    let sample = sample_from_capture(CameraId(1), &clocks, Tick::from_units(1, 1)).unwrap();
    assert_eq!(sample.local, Tick::from_units(1, 1));

    let ptp = PtpTime::new(2, 0).unwrap();
    assert_eq!(tick_from_st2110_ptp(ptp).unwrap(), Tick::from_units(2, 1));
    assert_eq!(tick_from_st2110_rtp(None, 90_000), Tick::from_units(1, 1));

    let rate = FrameRate::new(24, 1);
    let ltc = LtcFrame::from_frame_number(24, rate, false);
    assert_eq!(tick_from_ltc(&ltc, rate).unwrap(), Tick::from_rational(24, 1, 24));
}

#[test]
fn devices_command_reports_blocked_hardware_trigger() {
    let mut s = session();
    let out = s.execute("camera.rig.devices", json!({})).unwrap();
    assert_eq!(out["hardwareTriggerBlocked"], true);
    assert_eq!(hardware_trigger_status("hw-trigger-gpio"), Some("BLOCKED"));
    assert_eq!(hardware_trigger_status("motmot-camtrig"), Some("NO-GO"));
}

#[test]
fn fuse_command_from_pose_estimates() {
    let mut s = session();
    let gt = synth::look_at_target(1.0, 4.0, -2.0, [0.0, 0.0, 0.0]);
    let out = s
        .execute(
            "camera.rig.fuse",
            json!({"estimates": [
                {"r": gt.r, "t": gt.t, "weight": 1.0},
                {"r": gt.r, "t": gt.t, "weight": 1.0}
            ]}),
        )
        .unwrap();
    assert!(out["center"].as_array().unwrap().len() == 3);
}

#[test]
fn calibrate_writes_shared_frame() {
    let mut s = session();
    let a = put_camera(&mut s, "A");
    let b = put_camera(&mut s, "B");
    let pa = synth::look_at_target(1.1, -12.0, 3.0, [0.0, 0.0, 0.0]);
    let pb = synth::look_at_target(1.1, 12.0, -2.0, [0.0, 0.0, 0.0]);
    for (id, pose) in [(a, pa), (b, pb)] {
        let mut cam = CameraEntity::new(CameraId(id));
        cam.identity.name = format!("C{id}");
        cfa4_camera_core::apply_pose_to_entity(&mut cam, &pose).unwrap();
        let v = serde_json::to_value(&cam).unwrap();
        s.execute("camera.set", json!({"camera": v})).unwrap();
    }
    let rig = s
        .execute(
            "camera.rig.set",
            json!({"rig": {"name": "pair", "cameras": [a, b], "reference_camera": a, "frame_rate": {"num": 24, "den": 1}, "world_frame": "cfa4-y-up-metres"}}),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    s.execute("camera.rig.calibrate", json!({"id": rig, "rebase": true})).unwrap();
    let got = s.execute("camera.get", json!({"id": a})).unwrap();
    let pos = got["camera"]["extrinsics"]["position"].as_array().unwrap();
    let n = pos.iter().map(|v| v.as_f64().unwrap().powi(2)).sum::<f64>().sqrt();
    assert!(n < 1e-5, "reference at origin, got {n}");
    let _ = Rational { num: 24, den: 1 };
}
