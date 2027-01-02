//! F2 Tracking & Calibration acceptance tests (synthetic, known geometry).

use cfa4_camera_core::*;
use cfa4_time::Tick;

fn spec() -> BoardSpec {
    BoardSpec { cols: 7, rows: 5, square_m: 0.025 }
}

fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[test]
fn hostile_empty_and_truncated_inputs_error() {
    assert!(GrayImage::new(0, 10, vec![]).is_err());
    assert!(GrayImage::new(4, 4, vec![0.0; 3]).is_err());
    assert!(GrayImage::new(4, 4, vec![f32::NAN; 16]).is_err());
    let spec = spec();
    assert!(calibrate_checkerboard(&[], &spec).is_err());
    assert!(calibrate_apriltag(&[], 0.16).is_err());
    let patch = PatchTracker::default();
    assert!(run_point_tracks(&patch, &[], &[(1.0, 1.0)], 1).is_err());
    let img = GrayImage::filled(8, 8, 0.5).unwrap();
    assert!(detect_checkerboard(&img, &spec).is_err());
    assert!(detect_tags(&img).unwrap().is_empty());
}

#[test]
fn convention_roundtrip_pose_and_units() {
    let pose = synth::look_at_board(0.8, 12.0, -8.0);
    let (pos, q) = pose_to_entity(&pose).expect("pose to entity");
    let back = entity_to_pose(pos, q).expect("entity to pose");
    let c0 = pose.center_world();
    let c1 = back.center_world();
    let d = norm3([c0[0] - c1[0], c0[1] - c1[1], c0[2] - c1[2]]);
    assert!(d < 1e-6, "position round-trip {d}");
    let deg = rad_to_deg(deg_to_rad(12.5));
    assert!((deg - 12.5).abs() < 1e-12);
}

#[test]
fn apriltag_detect_clean_and_pose() {
    let w = 320;
    let h = 240;
    let k = synth::default_k(w, h);
    let pose = synth::look_at_tag(0.7, 0.0, 0.0);
    let (img, gt_corners) = synth::render_tag(w, h, 0, 0.16, &k, &pose).unwrap();
    let tags = detect_tags(&img).unwrap();
    assert!(!tags.is_empty(), "expected tag36h11 id 0");
    let tag = tags.iter().find(|t| t.id == 0).expect("id 0");
    assert!(tag.confidence > 0.5);
    let mut err = 0.0;
    for i in 0..4 {
        err += (tag.corners[i].0 - gt_corners[i].0).hypot(tag.corners[i].1 - gt_corners[i].1);
    }
    err /= 4.0;
    assert!(err < 4.0, "corner error {err} px");
}

#[test]
fn checkerboard_detect_axis_aligned() {
    let spec = spec();
    let img = synth::axis_aligned_board(&spec, 20).unwrap();
    let det = detect_checkerboard(&img, &spec).expect("detect board");
    assert_eq!(det.corners.len(), spec.cols * spec.rows);
}

#[test]
fn calibration_rms_on_synthetic_views() {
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
    let result = calibrate_views(CalibrationMethod::Checkerboard, &views).expect("calibrate");
    assert!(result.residual_rms_px <= CALIB_RMS_PX, "rms {}", result.residual_rms_px);
    assert!((result.k.fx - k.fx).abs() / k.fx < 0.08, "fx {} vs {}", result.k.fx, k.fx);
}

#[test]
fn camera_pose_ground_truth() {
    let w = 320;
    let h = 240;
    let k = synth::default_k(w, h);
    let pose = synth::look_at_tag(0.75, 6.0, -4.0);
    let (img, _) = synth::render_tag(w, h, 1, 0.16, &k, &pose).unwrap();
    let tags = detect_tags(&img).unwrap();
    let tag = tags.iter().find(|t| t.id == 1).expect("tag 1");
    let obj = tag_object_corners(0.16).unwrap();
    let solved = solve_pnp_planar(&k, &obj, &tag.corners).expect("pnp");
    let c0 = pose.center_world();
    let c1 = solved.center_world();
    let dist = norm3(c0);
    let perr = norm3([c0[0] - c1[0], c0[1] - c1[1], c0[2] - c1[2]]);
    assert!(perr / dist <= POSE_POS_FRAC + 0.05, "pos frac {}", perr / dist);
}

#[test]
fn tracking_survival_drift_and_loss() {
    let (frames, gt) = synth::translating_square(40, 160, 120, 40.0, 50.0, 1.0, 0.25, 18.0).unwrap();
    let backend = PatchTracker { radius: 4 };
    let runs = run_point_tracks(&backend, &frames, &[gt[0]], 1).unwrap();
    let run = &runs[0];
    let (surv, drift) = score_against_gt(run, &gt, 3.0);
    assert!(surv >= TRACK_SURVIVAL, "survival {surv}");
    assert!(drift <= TRACK_DRIFT_PX_PER_100, "drift {drift}");

    let mut lost_frames = frames.clone();
    for f in lost_frames.iter_mut().skip(30) {
        *f = GrayImage::filled(160, 120, 0.2).unwrap();
    }
    let lost = run_point_tracks(&backend, &lost_frames, &[gt[0]], 1).unwrap();
    assert_eq!(lost[0].status, TrackStatus::Lost, "loss must be signalled");
}

#[test]
fn rerun_increments_revision_and_keeps_source() {
    let mut cam = CameraEntity::new(CameraId(1));
    cam.provenance.source.path = "clip.mov".into();
    cam.provenance.revision = 1;
    let (frames, gt) = synth::translating_square(12, 128, 96, 30.0, 40.0, 0.8, 0.0, 16.0).unwrap();
    let backend = PatchTracker { radius: 4 };
    let runs = run_point_tracks(&backend, &frames, &[gt[0]], 7).unwrap();
    apply_tracking(&mut cam, &runs, Tick(10)).unwrap();
    assert_eq!(cam.provenance.source.path, "clip.mov");
    assert_eq!(cam.provenance.revision, 2);
    assert_eq!(cam.tracking.tracks.len(), 1);
    rerun_tracking(&mut cam, &runs, Tick(20)).unwrap();
    assert_eq!(cam.provenance.revision, 3);
    assert_eq!(cam.provenance.source.path, "clip.mov");
    assert_eq!(cam.provenance.derived.len(), 2);
}

#[test]
fn apply_calibration_fills_entity() {
    let spec = spec();
    let w = 320;
    let h = 240;
    let k = synth::default_k(w, h);
    let mut views = Vec::new();
    for i in 0..4 {
        let pose = synth::look_at_board(0.6, -10.0 + 7.0 * i as f64, 5.0 - 3.0 * i as f64);
        let (_img, corners) = synth::render_checkerboard(w, h, &spec, &k, &pose).unwrap();
        views.push(ViewObs { object: spec.object_points().unwrap(), image: corners });
    }
    let result = calibrate_views(CalibrationMethod::Checkerboard, &views).unwrap();
    let mut cam = CameraEntity::new(CameraId(3));
    cam.intrinsics.sensor_width_mm = 36.0;
    cam.intrinsics.sensor_height_mm = 24.0;
    apply_calibration(&mut cam, &result, Tick(5), w as f64, h as f64).unwrap();
    assert_eq!(cam.calibration.method, CalibrationMethod::Checkerboard);
    assert!(cam.calibration.residual_rms_px.unwrap() <= CALIB_RMS_PX);
    assert!(cam.calibration.intrinsic_matrix.is_some());
    assert!(cam.checked());
}

#[test]
fn metrics_gate_requires_every_field() {
    let mut r = MetricsReport::empty();
    assert!(!r.gate_pass());
    r.calib_rms_px = Some(0.2);
    r.pose_pos_frac = Some(0.005);
    r.pose_ori_deg = Some(0.2);
    r.track_survival = Some(0.99);
    r.track_drift_px_per_100 = Some(1.0);
    r.marker_detect_rate = Some(1.0);
    r.marker_pos_mm = Some(0.4);
    r.marker_ori_deg = Some(0.2);
    assert!(r.gate_pass());
}

#[test]
fn marker_detection_rate_on_clean_set() {
    let w = 280;
    let h = 220;
    let k = synth::default_k(w, h);
    let mut hit = 0;
    let n = 20;
    for i in 0..n {
        let pose = synth::look_at_tag(0.65, (i as f64) * 1.5 - 10.0, (i as f64) * 0.7 - 5.0);
        let (img, _) = synth::render_tag(w, h, (i % 8) as u32, 0.16, &k, &pose).unwrap();
        let tags = detect_tags(&img).unwrap();
        if tags.iter().any(|t| t.id == (i % 8) as u32) {
            hit += 1;
        }
    }
    let rate = hit as f64 / n as f64;
    assert!(rate >= MARKER_DETECT_RATE, "detect rate {rate}");
}

#[test]
fn calibrator_and_tracker_traits() {
    let empty = MemoryCalibrator { images: vec![], spec: spec(), method: CalibrationMethod::Checkerboard, tag_size_m: 0.16 };
    assert!(empty.calibrate(&CalibInput { images: vec![] }).is_err());
    let marker = MarkerTracker { frames: vec![] };
    assert!(marker.track(&TrackInput { camera_id: None, frames: vec![] }).is_err());
}

#[test]
fn charuco_detects_board_and_optional_tags() {
    let spec = spec();
    let mut img = synth::axis_aligned_board(&spec, 20).unwrap();
    blit_tag(&mut img, 2, 4, 4, 3).unwrap();
    let det = detect_charuco(&img, &spec).expect("charuco");
    assert_eq!(det.board.corners.len(), spec.cols * spec.rows);
}
