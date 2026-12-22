//! CA5 CAM-TRACK acceptance: known geometry, adversarial input, JSON/CSV export.

use cfa4_camera_apps::export::{export_csv, export_json, json_round_trip_counts};
use cfa4_camera_apps::pgm::{decode_pgm, encode_pgm};
use cfa4_camera_apps::solve::{SolveRequest, calibrate_from_views, solve, track_sequence};
use cfa4_camera_apps::track::{CalibrationPattern, CameraTrackProject, MotionType, TrackSolverSettings};
use cfa4_camera_core::{BoardSpec, CALIB_RMS_PX, CameraId, GrayImage, POSE_ORI_DEG, POSE_POS_FRAC, TRACK_DRIFT_PX_PER_100, TRACK_SURVIVAL, ViewObs, synth};

fn spec() -> BoardSpec {
    BoardSpec { cols: 7, rows: 5, square_m: 0.025 }
}

fn tracks_json_request() -> SolveRequest {
    let k = synth::default_k(640, 480);
    let poses = synth::sfm_arc_poses(6, 2.4);
    let cloud = synth::sfm_cloud(36);
    let tracks = synth::tracks_from_views(&k, &poses, &cloud).expect("project");
    let solver = TrackSolverSettings { fx: Some(k.fx), fy: Some(k.fy), cx: Some(k.cx), cy: Some(k.cy), ..TrackSolverSettings::default() };
    SolveRequest {
        input: "synthetic-sfm".into(),
        motion: MotionType::Path,
        calibration: CalibrationPattern::None,
        solver,
        frames: vec![],
        tracks,
        camera_id: CameraId(1),
    }
}

#[test]
fn calibration_rms_meets_ca5_threshold() {
    let spec = spec();
    let w = 320;
    let h = 240;
    let k = synth::default_k(w, h);
    let mut views = Vec::new();
    let yaws = [-18.0, -8.0, 0.0, 10.0, 16.0];
    let pitches = [10.0, -6.0, 4.0, -12.0, 8.0];
    for i in 0..5 {
        let pose = synth::look_at_board(0.55, yaws[i], pitches[i]);
        let (_img, corners) = synth::render_checkerboard(w, h, &spec, &k, &pose).unwrap();
        views.push(ViewObs { object: spec.object_points().unwrap(), image: corners });
    }
    let result = calibrate_from_views(CalibrationPattern::Checkerboard, &views).expect("calibrate");
    assert!(result.residual_rms_px <= CALIB_RMS_PX, "rms {}", result.residual_rms_px);
}

#[test]
fn pose_error_meets_ca5_threshold() {
    let req = tracks_json_request();
    let out = solve(&req, None).expect("solve");
    assert!(out.result.metrics.reprojection_rms.unwrap() <= 0.5, "rms {:?}", out.result.metrics.reprojection_rms);
    let k = synth::default_k(640, 480);
    let gt = synth::sfm_arc_poses(6, 2.4);
    let cloud = synth::sfm_cloud(36);
    let tracks = synth::tracks_from_views(&k, &gt, &cloud).unwrap();
    let sfm = cfa4_camera_core::reconstruct_from_tracks(&k, &tracks, gt.len()).unwrap();
    let (pos, ori, _) = cfa4_camera_core::pose_errors_against_gt(&sfm.poses, &gt).expect("align");
    assert!(pos <= POSE_POS_FRAC, "pos frac {pos}");
    assert!(ori <= POSE_ORI_DEG, "ori {ori}");
    assert_eq!(out.result.poses.len(), gt.len());
    assert!(out.result.points.len() >= 8);
    assert!(out.entity.reconstruction.point_count >= 8);
    assert_eq!(out.entity.motion.keyframes.len(), gt.len());
}

#[test]
fn tracking_survival_and_drift_meet_ca5_threshold() {
    let (frames, gt) = synth::translating_square(40, 160, 120, 40.0, 50.0, 1.0, 0.25, 18.0).unwrap();
    let runs = track_sequence(&frames, &[gt[0]], None).expect("track");
    let (surv, drift) = cfa4_camera_core::score_against_gt(&runs[0], &gt, 3.0);
    assert!(surv >= TRACK_SURVIVAL, "survival {surv}");
    assert!(drift <= TRACK_DRIFT_PX_PER_100, "drift {drift}");
}

#[test]
fn json_and_csv_export_round_trip() {
    let out = solve(&tracks_json_request(), None).expect("solve");
    let json = export_json(&out.result).expect("json");
    let (cams, pts) = json_round_trip_counts(&json).expect("parse");
    assert_eq!(cams, out.result.poses.len());
    assert_eq!(pts, out.result.points.len());
    let csv = export_csv(&out.result).expect("csv");
    assert!(csv.starts_with("kind,id,frame,time,x,y,z,qx,qy,qz,qw\n"));
    assert!(csv.contains("camera,"));
    assert!(csv.contains("point,"));
}

#[test]
fn empty_json_still_loads_ca1_defaults() {
    let track: CameraTrackProject = serde_json::from_str("{}").unwrap();
    assert!(track.is_empty());
    track.validate().unwrap();
    let ca1 = serde_json::json!({"input":"seq","motion":"dolly","calibration":"checkerboard","result_ref":"r1","reprojection_rms":0.2,"provenance":"ca1"});
    let loaded: CameraTrackProject = serde_json::from_value(ca1).unwrap();
    assert_eq!(loaded.input, "seq");
    loaded.validate().unwrap();
}

#[test]
fn adversarial_truncated_empty_and_bad_calibration() {
    assert!(decode_pgm(b"P5\n4 4\n255\n\x00\x01").is_err());
    assert!(decode_pgm(b"").is_err());
    assert!(decode_pgm(b"not-an-image").is_err());
    let empty = SolveRequest {
        input: "empty".into(),
        motion: MotionType::Tripod,
        calibration: CalibrationPattern::None,
        solver: TrackSolverSettings::default(),
        frames: vec![],
        tracks: vec![],
        camera_id: CameraId(1),
    };
    assert!(solve(&empty, None).is_err());

    let bad = TrackSolverSettings { square_m: -1.0, ..TrackSolverSettings::default() };
    let frames = vec![GrayImage::filled(16, 16, 0.4).unwrap(); 3];
    let req = SolveRequest {
        input: "bad-calib".into(),
        motion: MotionType::Handheld,
        calibration: CalibrationPattern::Checkerboard,
        solver: bad,
        frames,
        tracks: vec![],
        camera_id: CameraId(1),
    };
    assert!(solve(&req, None).is_err());
}

#[test]
fn pgm_round_trip_and_hostile_nan_rejected_by_gray() {
    let img = GrayImage::filled(8, 6, 0.5).unwrap();
    let bytes = encode_pgm(&img);
    let back = decode_pgm(&bytes).unwrap();
    assert_eq!(back.w, 8);
    assert_eq!(back.h, 6);
    assert!(GrayImage::new(2, 2, vec![f32::NAN; 4]).is_err());
}
