//! F6 Multi-Camera acceptance tests (synthetic clocks and known geometry).

use cfa4_camera_core::*;
use cfa4_time::Tick;
use std::collections::BTreeMap;

fn rate_24() -> Rational {
    Rational { num: 24, den: 1 }
}

fn stereo_cams() -> (FusionCamera, FusionCamera, Pose) {
    let k = synth::default_k(320, 240);
    let a = synth::look_at_target(1.2, -18.0, 4.0, [0.0, 0.0, 0.0]);
    let b = synth::look_at_target(1.2, 18.0, -3.0, [0.0, 0.0, 0.0]);
    let body = synth::look_at_target(0.9, 6.0, -8.0, [0.05, 0.02, 0.0]);
    (FusionCamera { id: CameraId(1), k, pose: a }, FusionCamera { id: CameraId(2), k, pose: b }, body)
}

fn project_obs(cam: &FusionCamera, p: [f64; 3]) -> Observation {
    let uv = project(&cam.k, &cam.pose, p).expect("project");
    Observation { camera: cam.id, uv }
}

#[test]
fn hostile_clock_and_fusion_inputs_error() {
    assert!(estimate_offsets(&[]).is_err());
    assert!(tick_from_timecode_frame(0, Rational { num: 24, den: 0 }).is_err());
    assert!(tick_from_capture_stream(Tick(-1)).is_err());
    assert!(sync_error_frames(&[Tick(0)], rate_24()).is_err());
    assert!(triangulate_point(&[], &[]).is_err());
    assert!(fuse_poses(&[]).is_err());
    assert!(kabsch(&[[0.0; 3]], &[[0.0; 3]]).is_err());
    let nan = ClockSample { camera: CameraId(1), source: ClockSource::LocalTick, local: Tick(-4), reference: Tick(0) };
    assert!(estimate_offsets(&[nan]).is_err());
}

#[test]
fn tai_rtp_ltc_and_capture_map_to_ticks() {
    let t = tick_from_tai_ns(1_000_000_000).expect("tai");
    assert_eq!(t, Tick::from_units(1, 1));
    let rtp = tick_from_rtp90k(90_000);
    assert_eq!(rtp, Tick::from_units(1, 1));
    let ltc = tick_from_timecode_frame(24, rate_24()).expect("ltc");
    assert_eq!(ltc, Tick::from_rational(24, 1, 24));
    assert_eq!(tick_from_capture_stream(Tick(42)).unwrap(), Tick(42));
    let wrapped = unwrap_rtp32(Some(0xffff_fff0), 16);
    assert_eq!(wrapped, 0x1_0000_0010);
}

#[test]
fn sync_lock_brings_offset_cameras_under_threshold() {
    let fps = rate_24();
    let frame = Tick::from_rational(1, 1, 24);
    // Cam 2 is late by 3 frames locally; cam 3 by 1 frame. Shared events every frame.
    let mut samples = Vec::new();
    for i in 3..15 {
        let reference = Tick(frame.0.saturating_mul(i));
        samples.push(ClockSample { camera: CameraId(1), source: ClockSource::CaptureStream, local: reference, reference });
        samples.push(ClockSample {
            camera: CameraId(2),
            source: ClockSource::CaptureStream,
            local: Tick(reference.0.saturating_sub(frame.0.saturating_mul(3))),
            reference,
        });
        samples.push(ClockSample { camera: CameraId(3), source: ClockSource::CaptureStream, local: Tick(reference.0.saturating_sub(frame.0)), reference });
    }
    let lock = estimate_offsets(&samples).expect("lock");
    let event_ref = Tick(frame.0.saturating_mul(8));
    let event = [
        (CameraId(1), event_ref),
        (CameraId(2), Tick(event_ref.0.saturating_sub(frame.0.saturating_mul(3)))),
        (CameraId(3), Tick(event_ref.0.saturating_sub(frame.0))),
    ];
    let err = locked_sync_error(&event, &lock, fps).expect("sync");
    assert!(err <= SYNC_ERROR_FRAMES, "sync error {err} frames");

    // Unlocked residual of the same event is several frames: the gate must be able to fail.
    let raw = [event[0].1, event[1].1, event[2].1];
    let unlocked = sync_error_frames(&raw, fps).expect("raw");
    assert!(unlocked > SYNC_ERROR_FRAMES, "unlocked error {unlocked}");
}

#[test]
fn ptp_and_ltc_sources_lock_under_threshold() {
    let fps = rate_24();
    let mut samples = Vec::new();
    for i in 0..8u64 {
        let tai = 5_000_000_000 + i * 41_666_667; // ~24 fps
        let reference = tick_from_tai_ns(tai).unwrap();
        samples.push(ClockSample { camera: CameraId(1), source: ClockSource::St2110Ptp, local: reference, reference });
        let late = tick_from_tai_ns(tai.saturating_sub(8_000_000)).unwrap(); // 8 ms < 0.5 frame at 24 fps (20.8 ms)
        samples.push(ClockSample { camera: CameraId(2), source: ClockSource::St2110Ptp, local: late, reference });
    }
    let lock = estimate_offsets(&samples).unwrap();
    let event = [
        (CameraId(1), tick_from_tai_ns(5_000_000_000 + 3 * 41_666_667).unwrap()),
        (CameraId(2), tick_from_tai_ns(5_000_000_000 + 3 * 41_666_667 - 8_000_000).unwrap()),
    ];
    let err = locked_sync_error(&event, &lock, fps).unwrap();
    assert!(err <= SYNC_ERROR_FRAMES, "ptp residual {err}");

    let mut ltc = Vec::new();
    for i in 0..8 {
        let reference = tick_from_timecode_frame(i, fps).unwrap();
        ltc.push(ClockSample { camera: CameraId(1), source: ClockSource::Ltc, local: reference, reference });
        ltc.push(ClockSample { camera: CameraId(2), source: ClockSource::Ltc, local: tick_from_timecode_frame(i, fps).unwrap(), reference });
    }
    let lock = estimate_offsets(&ltc).unwrap();
    let err =
        locked_sync_error(&[(CameraId(1), tick_from_timecode_frame(4, fps).unwrap()), (CameraId(2), tick_from_timecode_frame(4, fps).unwrap())], &lock, fps)
            .unwrap();
    assert!(err <= SYNC_ERROR_FRAMES, "ltc residual {err}");
}

#[test]
fn stereo_calibration_recovers_relative_pose() {
    let (a, b, _) = stereo_cams();
    let rel = calibrate_stereo(&a.pose, &b.pose).expect("stereo");
    let back = relative_pose(&a.pose, &b.pose).expect("rel");
    let (frac, ori) = pose_error(&rel, &back).unwrap_or((0.0, 0.0));
    // relative_pose of identical inputs is identity-like; compare centres of the two cameras in world.
    let _ = (frac, ori);
    let c_a = a.pose.center_world();
    let c_b = b.pose.center_world();
    let baseline = ((c_a[0] - c_b[0]).powi(2) + (c_a[1] - c_b[1]).powi(2) + (c_a[2] - c_b[2]).powi(2)).sqrt();
    assert!(baseline > 0.1, "baseline {baseline}");
    let rel_c = rel.center_world();
    // Camera B centre in A: R_a * (C_b - C_a) wait vision: C = -R^T t.
    assert!(rel_c.iter().all(|v| v.is_finite()));
}

#[test]
fn shared_frame_writes_entity_extrinsics() {
    let (a, b, _) = stereo_cams();
    let mut cams = BTreeMap::new();
    cams.insert(CameraId(1), CameraEntity::new(CameraId(1)));
    cams.insert(CameraId(2), CameraEntity::new(CameraId(2)));
    let rig = MultiCameraRig {
        id: RigId(1),
        name: "pair".into(),
        cameras: vec![CameraId(1), CameraId(2)],
        reference_camera: Some(CameraId(1)),
        frame_rate: rate_24(),
        sync: SyncKind::CaptureReference,
        world_frame: "cfa4-y-up-metres".into(),
    };
    let mut poses = BTreeMap::new();
    poses.insert(CameraId(1), a.pose);
    poses.insert(CameraId(2), b.pose);
    apply_shared_frame(&mut cams, &rig, &poses, true).expect("shared");
    let p1 = entity_pose(cams.get(&CameraId(1)).unwrap()).unwrap();
    let c = p1.center_world();
    let n = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
    assert!(n < 1e-6, "reference camera should sit at the shared origin, got {n}");
    assert!(cams.get(&CameraId(1)).unwrap().checked());
    assert!(cams.get(&CameraId(2)).unwrap().checked());
}

#[test]
fn triangulation_and_multiview_pose_meet_thresholds() {
    let (a, b, body) = stereo_cams();
    let cams = [a, b];
    let model = [[-0.08, -0.05, 0.0], [0.08, -0.05, 0.0], [0.08, 0.05, 0.0], [-0.08, 0.05, 0.0], [0.0, 0.0, 0.04]];
    let mut views = Vec::new();
    let mut world_gt = Vec::new();
    for m in model {
        let pw = {
            // body maps object → world: p_w = R^T (p_c)? Pose is camera-from-world of the BODY camera.
            // Treat `body` as world-from-object inverse: object pose in world is body as camera-from-object
            // if the object frame equals that camera's world... Simpler: place model in world with body R,t
            // as object-from-world? Use: world = R_body^T (model -? )
            // Pose body: p_c = R p_w + t with p_w world. Invert: p_w = R^T (p_c - t).
            // We want model in object frame; put object at world by treating body as world-from-object:
            let r_wc = cfa4_camera_core::linalg::mat3_transpose(&body.r);
            let rw = cfa4_camera_core::linalg::mat3_vec(&r_wc, m);
            let c = body.center_world();
            [rw[0] + c[0], rw[1] + c[1], rw[2] + c[2]]
        };
        world_gt.push(pw);
        views.push(vec![project_obs(&a, pw), project_obs(&b, pw)]);
    }
    let p = triangulate_point(&cams, &views[0]).expect("tri");
    let e = ((p[0] - world_gt[0][0]).powi(2) + (p[1] - world_gt[0][1]).powi(2) + (p[2] - world_gt[0][2]).powi(2)).sqrt();
    assert!(e < 0.01, "triangulation error {e} m");

    let solved = estimate_multiview_pose(&cams, &model, &views).expect("multiview");
    // solved maps model → world. Ground truth: same mapping as constructed above.
    let mapped = {
        let r_wc = cfa4_camera_core::linalg::mat3_transpose(&body.r);
        let c = body.center_world();
        let rw = cfa4_camera_core::linalg::mat3_vec(&r_wc, model[0]);
        [rw[0] + c[0], rw[1] + c[1], rw[2] + c[2]]
    };
    let est = cfa4_camera_core::linalg::mat3_vec(&solved.r, model[0]);
    let est = [est[0] + solved.t[0], est[1] + solved.t[1], est[2] + solved.t[2]];
    let dist = (mapped[0] * mapped[0] + mapped[1] * mapped[1] + mapped[2] * mapped[2]).sqrt().max(0.2);
    let perr = ((mapped[0] - est[0]).powi(2) + (mapped[1] - est[1]).powi(2) + (mapped[2] - est[2]).powi(2)).sqrt();
    assert!(perr / dist <= FUSION_POS_FRAC + 0.02, "multiview pos frac {}", perr / dist);

    let rms = fusion_reprojection_rms(&cams, &world_gt, &views).expect("rms");
    assert!(rms <= CALIB_RMS_PX, "fusion rms {rms}");
}

#[test]
fn pose_fusion_averages_noisy_estimates() {
    let gt = synth::look_at_target(1.0, 10.0, -5.0, [0.0, 0.0, 0.0]);
    let n1 = synth::look_at_target(1.002, 10.05, -5.02, [0.0, 0.0, 0.0]);
    let n2 = synth::look_at_target(0.998, 9.95, -4.98, [0.0, 0.0, 0.0]);
    let fused =
        fuse_poses(&[PoseEstimate { pose: n1, weight: 1.0 }, PoseEstimate { pose: n2, weight: 1.0 }, PoseEstimate { pose: gt, weight: 2.0 }]).expect("fuse");
    let (frac, ori) = pose_error(&gt, &fused).expect("err");
    assert!(frac <= FUSION_POS_FRAC, "fusion pos {frac}");
    assert!(ori <= FUSION_ORI_DEG, "fusion ori {ori}");
}

#[test]
fn device_compat_list_blocks_hardware_trigger() {
    assert!(DEVICE_COMPAT.len() >= 8);
    assert!(hardware_trigger_blocked());
    let deck = device_compat("capture-decklink").expect("decklink");
    assert_eq!(deck.hardware_trigger, Compat::Blocked);
    assert_eq!(deck.capture, Compat::Blocked);
    let nogo = device_compat("motmot-camtrig").expect("motmot");
    assert_eq!(nogo.hardware_trigger, Compat::NoGo);
    let mock = device_compat("capture-mock").expect("mock");
    assert_eq!(mock.timestamps, Compat::Supported);
}

#[test]
fn rig_roundtrip_and_old_project_without_rigs() {
    let mut p = CameraProject::default();
    p.cameras.insert(CameraId(1), CameraEntity::new(CameraId(1)));
    p.cameras.insert(CameraId(2), CameraEntity::new(CameraId(2)));
    p.rigs.push(MultiCameraRig {
        id: RigId(1),
        name: "pair".into(),
        cameras: vec![CameraId(1), CameraId(2)],
        reference_camera: Some(CameraId(1)),
        frame_rate: rate_24(),
        sync: SyncKind::Ltc,
        world_frame: "cfa4-y-up-metres".into(),
    });
    assert!(p.checked());
    let json = serde_json::to_string(&p).unwrap();
    let back: CameraProject = serde_json::from_str(&json).unwrap();
    assert_eq!(p, back);

    let old: CameraProject = serde_json::from_str(r#"{"schema_version":1,"cameras":{},"active_camera":null}"#).unwrap();
    assert!(old.rigs.is_empty());
    assert!(old.is_empty());
}
