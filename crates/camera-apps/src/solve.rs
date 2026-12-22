//! CAM-TRACK solve: delegate calibration, tracking and SfM to `camera-core` F2/F3.
//!
//! This module does not implement SfM or bundle adjustment. It sequences the
//! Camera Core traits and solvers and returns an application result.

use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_camera_core::{
    BoardSpec, CalibrationMethod, CameraEntity, CameraId, GrayImage, IntrinsicsK, PatchTracker, PointTrackBackend, TrackRun, apply_calibration, apply_sfm,
    apply_tracking, calibrate_apriltag, calibrate_charuco, calibrate_checkerboard, reconstruct_from_tracks, run_point_tracks, synth,
};
use cfa4_time::Tick;

use crate::CameraAppsError;
use crate::track::{
    CalibrationPattern, CameraTrackProject, MotionType, TrackJobState, TrackMetrics, TrackPoint, TrackPoseSample, TrackResult, TrackSolverSettings,
};

/// Hard cap on frames accepted from hostile input.
pub const MAX_SOLVE_FRAMES: usize = 64;

/// Inputs for one CAM-TRACK solve.
#[derive(Clone, Debug)]
pub struct SolveRequest {
    pub input: String,
    pub motion: MotionType,
    pub calibration: CalibrationPattern,
    pub solver: TrackSolverSettings,
    pub frames: Vec<GrayImage>,
    /// Optional F2 tracks. When empty, tracks are measured from `frames`.
    pub tracks: Vec<TrackRun>,
    pub camera_id: CameraId,
}

/// Outcome of a successful solve, ready to hand to the project.
#[derive(Clone, Debug)]
pub struct SolveOutcome {
    pub result: TrackResult,
    pub entity: CameraEntity,
    pub tracks: Vec<TrackRun>,
}

fn map_err(e: impl ToString) -> CameraAppsError {
    CameraAppsError::Invalid(e.to_string())
}

fn method_of(pattern: CalibrationPattern) -> Option<CalibrationMethod> {
    match pattern {
        CalibrationPattern::None => Option::None,
        CalibrationPattern::Checkerboard => Some(CalibrationMethod::Checkerboard),
        CalibrationPattern::Charuco => Some(CalibrationMethod::Charuco),
        CalibrationPattern::AprilTag => Some(CalibrationMethod::AprilTag),
    }
}

fn board_spec(solver: &TrackSolverSettings) -> Result<BoardSpec, CameraAppsError> {
    let spec = BoardSpec { cols: solver.board_cols as usize, rows: solver.board_rows as usize, square_m: solver.square_m };
    if !spec.checked() {
        return Err(CameraAppsError::Invalid("bad calibration parameters".into()));
    }
    Ok(spec)
}

fn known_k(solver: &TrackSolverSettings, w: usize, h: usize) -> IntrinsicsK {
    let mut k = synth::default_k(w, h);
    if let Some(fx) = solver.fx
        && fx.is_finite()
        && fx > 0.0
    {
        k.fx = fx;
    }
    if let Some(fy) = solver.fy
        && fy.is_finite()
        && fy > 0.0
    {
        k.fy = fy;
    }
    if let Some(cx) = solver.cx
        && cx.is_finite()
    {
        k.cx = cx;
    }
    if let Some(cy) = solver.cy
        && cy.is_finite()
    {
        k.cy = cy;
    }
    k
}

/// Pick high-contrast seeds on a grid. Used when the caller did not supply tracks.
pub fn seed_features(frame: &GrayImage, max_features: usize) -> Vec<(f64, f64)> {
    let max_features = max_features.clamp(1, 4096);
    let step_x = (frame.w / 8).max(4);
    let step_y = (frame.h / 8).max(4);
    let mut scored: Vec<(f64, f64, f64)> = Vec::new();
    let mut y = 4usize;
    while y + 4 < frame.h {
        let mut x = 4usize;
        while x + 4 < frame.w {
            let c = frame.get(x, y).unwrap_or(0.0);
            let r = frame.get((x + 2).min(frame.w - 1), y).unwrap_or(c);
            let d = frame.get(x, (y + 2).min(frame.h - 1)).unwrap_or(c);
            let score = f64::from((c - r).abs() + (c - d).abs());
            scored.push((score, x as f64, y as f64));
            x = x.saturating_add(step_x);
        }
        y = y.saturating_add(step_y);
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(max_features).map(|(_, x, y)| (x, y)).collect()
}

fn mean_survival(runs: &[TrackRun]) -> f64 {
    if runs.is_empty() {
        return 0.0;
    }
    runs.iter().map(|r| r.survival).sum::<f64>() / runs.len() as f64
}

fn mean_drift_per_100(runs: &[TrackRun], n_frames: usize) -> f64 {
    if runs.is_empty() || n_frames == 0 {
        return 0.0;
    }
    let per_frame = runs.iter().map(|r| r.drift_px_per_frame).sum::<f64>() / runs.len() as f64;
    per_frame * 100.0
}

/// Calibrate from already-associated F2 views (known-geometry tests).
pub fn calibrate_from_views(pattern: CalibrationPattern, views: &[cfa4_camera_core::ViewObs]) -> Result<cfa4_camera_core::CalibResult, CameraAppsError> {
    let method = method_of(pattern).ok_or_else(|| CameraAppsError::Invalid("calibration pattern is none".into()))?;
    cfa4_camera_core::calibrate_views(method, views).map_err(map_err)
}

/// Calibrate from frames with the F2 solvers. `None` pattern skips calibration.
pub fn calibrate_sequence(
    frames: &[GrayImage],
    pattern: CalibrationPattern,
    solver: &TrackSolverSettings,
) -> Result<Option<cfa4_camera_core::CalibResult>, CameraAppsError> {
    let Some(_method) = method_of(pattern) else {
        return Ok(None);
    };
    if frames.is_empty() {
        return Err(CameraAppsError::Invalid("empty sequence".into()));
    }
    let result = match pattern {
        CalibrationPattern::Checkerboard => {
            let spec = board_spec(solver)?;
            calibrate_checkerboard(frames, &spec).map_err(map_err)?
        }
        CalibrationPattern::Charuco => {
            let spec = board_spec(solver)?;
            calibrate_charuco(frames, &spec).map_err(map_err)?
        }
        CalibrationPattern::AprilTag => {
            if !solver.tag_size_m.is_finite() || solver.tag_size_m <= 0.0 {
                return Err(CameraAppsError::Invalid("bad calibration parameters".into()));
            }
            calibrate_apriltag(frames, solver.tag_size_m).map_err(map_err)?
        }
        CalibrationPattern::None => return Ok(None),
    };
    Ok(Some(result))
}

/// Track seeds through the sequence with the Camera Core patch fallback (F2).
pub fn track_sequence(frames: &[GrayImage], seeds: &[(f64, f64)], cancel: Option<&AtomicBool>) -> Result<Vec<TrackRun>, CameraAppsError> {
    if frames.is_empty() {
        return Err(CameraAppsError::Invalid("empty sequence".into()));
    }
    if let Some(flag) = cancel
        && flag.load(Ordering::Relaxed)
    {
        return Err(CameraAppsError::Invalid("solve stopped".into()));
    }
    let backend = PatchTracker { radius: 4 };
    run_point_tracks(&backend as &dyn PointTrackBackend, frames, seeds, 1).map_err(map_err)
}

fn check_frames(frames: &[GrayImage]) -> Result<(usize, usize), CameraAppsError> {
    if frames.is_empty() {
        return Err(CameraAppsError::Invalid("empty sequence".into()));
    }
    if frames.len() > MAX_SOLVE_FRAMES {
        return Err(CameraAppsError::Invalid("frame sequence exceeds limit".into()));
    }
    let w = frames[0].w;
    let h = frames[0].h;
    if w == 0 || h == 0 {
        return Err(CameraAppsError::Invalid("truncated or empty image".into()));
    }
    for f in frames {
        if f.w != w || f.h != h {
            return Err(CameraAppsError::Invalid("frame size changed".into()));
        }
        if f.px.len() != f.w.saturating_mul(f.h) {
            return Err(CameraAppsError::Invalid("truncated image".into()));
        }
    }
    Ok((w, h))
}

/// Run the CAM-TRACK pipeline: F2 calibration/tracking, then F3 SfM.
pub fn solve(req: &SolveRequest, cancel: Option<&AtomicBool>) -> Result<SolveOutcome, CameraAppsError> {
    if req.input.trim().is_empty() && req.frames.is_empty() && req.tracks.is_empty() {
        return Err(CameraAppsError::Invalid("missing input clip or sequence".into()));
    }
    if let Some(flag) = cancel
        && flag.load(Ordering::Relaxed)
    {
        return Err(CameraAppsError::Invalid("solve stopped".into()));
    }

    let (w, h) = if req.frames.is_empty() { (640, 480) } else { check_frames(&req.frames)? };

    let mut entity = CameraEntity::new(req.camera_id);
    entity.provenance.source.path = req.input.clone();
    entity.identity.name = "CAM-TRACK".into();
    if entity.intrinsics.sensor_width_mm <= 0.0 {
        entity.intrinsics.sensor_width_mm = 36.0;
    }
    if entity.intrinsics.sensor_height_mm <= 0.0 {
        entity.intrinsics.sensor_height_mm = 24.0;
    }

    let mut k = known_k(&req.solver, w, h);
    let mut calib_rms = None;
    if req.calibration != CalibrationPattern::None {
        if req.frames.len() < 3 {
            return Err(CameraAppsError::Invalid("calibration needs at least 3 views".into()));
        }
        let calib = calibrate_sequence(&req.frames, req.calibration, &req.solver)?.ok_or_else(|| CameraAppsError::Invalid("calibration failed".into()))?;
        calib_rms = Some(calib.residual_rms_px);
        k = calib.k;
        apply_calibration(&mut entity, &calib, Tick(0), w as f64, h as f64).map_err(map_err)?;
    }

    let tracks = if !req.tracks.is_empty() {
        req.tracks.clone()
    } else {
        let seeds = seed_features(req.frames.first().ok_or_else(|| CameraAppsError::Invalid("empty sequence".into()))?, req.solver.max_features as usize);
        if seeds.is_empty() {
            return Err(CameraAppsError::Invalid("no features to track".into()));
        }
        track_sequence(&req.frames, &seeds, cancel)?
    };
    if tracks.is_empty() {
        return Err(CameraAppsError::Invalid("no tracks".into()));
    }
    apply_tracking(&mut entity, &tracks, Tick(0)).map_err(map_err)?;

    let n_views = if req.frames.is_empty() { tracks.iter().map(|t| t.samples.len()).max().unwrap_or(0) } else { req.frames.len() };
    if n_views < 2 {
        return Err(CameraAppsError::Invalid("need at least two views".into()));
    }

    if let Some(flag) = cancel
        && flag.load(Ordering::Relaxed)
    {
        return Err(CameraAppsError::Invalid("solve stopped".into()));
    }

    let sfm = reconstruct_from_tracks(&k, &tracks, n_views).map_err(map_err)?;
    let path = apply_sfm(&mut entity, &sfm, Tick(0), Tick(0), 1000).map_err(map_err)?;

    let metrics = TrackMetrics {
        reprojection_rms: Some(sfm.reprojection_rms_px),
        calibration_rms: calib_rms,
        track_survival: Some(mean_survival(&tracks)),
        drift_px_per_100: Some(mean_drift_per_100(&tracks, n_views)),
        pose_count: Some(sfm.poses.len() as u64),
        point_count: Some(sfm.points.len() as u64),
        pose_pos_frac: None,
        pose_ori_deg: None,
    };

    let poses = path
        .iter()
        .enumerate()
        .map(|(i, s)| TrackPoseSample { frame: i as u32, time: s.time.0, position: s.position, rotation: s.rotation, matrix_col_major: s.matrix_col_major })
        .collect();
    let points = sfm.points.iter().enumerate().map(|(i, xyz)| TrackPoint { id: sfm.point_ids.get(i).copied().unwrap_or(i as u64 + 1), xyz: *xyz }).collect();

    let result = TrackResult {
        id: "cam-track-1".into(),
        camera_id: Some(entity.id.0),
        poses,
        points,
        metrics,
        provenance: format!("cfa4-camera-apps CA5; f2+f3; motion={:?}", req.motion),
    };
    Ok(SolveOutcome { result, entity, tracks })
}

/// Write a successful outcome into the additive project section.
pub fn apply_outcome(section: &mut CameraTrackProject, outcome: &SolveOutcome) {
    section.result_ref = outcome.result.id.clone();
    section.reprojection_rms = outcome.result.metrics.reprojection_rms;
    section.metrics = outcome.result.metrics.clone();
    section.provenance = outcome.result.provenance.clone();
    section.result = Some(outcome.result.clone());
    section.job_state = TrackJobState::Done;
    section.job_error.clear();
}
