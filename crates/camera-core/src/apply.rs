//! Fill Camera Entity Tracking / Calibration / Reconstruction from F2/F3 results.

use crate::CameraError;
use crate::calib::CalibResult;
use crate::entity::{Calibration, CalibrationMethod, CalibrationSource, CameraEntity, Derivation};
use crate::pinhole::pose_to_entity;
use crate::tracking::{TrackRun, fill_tracking};
use crate::validate::validate_entity;
use cfa4_time::Tick;

fn bump(entity: &mut CameraEntity, op: &str, at: Tick) {
    entity.provenance.revision = entity.provenance.revision.saturating_add(1);
    entity.provenance.derived.push(Derivation { op: op.into(), inputs: vec![entity.provenance.source.path.clone()], at });
}

/// Apply a calibration result. Original `provenance.source` is kept.
pub fn apply_calibration(entity: &mut CameraEntity, result: &CalibResult, at: Tick, width_px: f64, height_px: f64) -> Result<(), CameraError> {
    let sensor_w = entity.intrinsics.sensor_width_mm;
    let sensor_h = entity.intrinsics.sensor_height_mm;
    let intr = result.k.to_entity(width_px, height_px, sensor_w, sensor_h).ok_or_else(|| CameraError::Invalid("cannot map K to entity".into()))?;
    entity.intrinsics = intr;
    entity.calibration = Calibration {
        method: result.method,
        intrinsic_matrix: Some(result.k.matrix()),
        distortion_coeffs: vec![result.k.k1, result.k.k2, result.k.p1, result.k.p2, result.k.k3],
        residual_rms_px: Some(result.residual_rms_px),
        calibrated_at: Some(at),
        source: CalibrationSource { description: format!("{:?}", result.method) },
    };
    if let Some(pose) = result.poses.first()
        && let Some((pos, q)) = pose_to_entity(pose)
    {
        entity.extrinsics.position = pos;
        entity.extrinsics.rotation = q;
    }
    bump(entity, "f2.calibrate", at);
    validate_entity(entity)
}

/// Apply tracking runs. Original source data is kept; revision increases.
pub fn apply_tracking(entity: &mut CameraEntity, runs: &[TrackRun], at: Tick) -> Result<(), CameraError> {
    fill_tracking(&mut entity.tracking, runs, at);
    bump(entity, "f2.track", at);
    validate_entity(entity)
}

/// Rerun: previous derived results stay in provenance; revision increases again.
pub fn rerun_tracking(entity: &mut CameraEntity, runs: &[TrackRun], at: Tick) -> Result<(), CameraError> {
    apply_tracking(entity, runs, at)
}

/// Apply a sparse reconstruction. Original `provenance.source` is kept.
pub fn apply_sfm(
    entity: &mut CameraEntity,
    result: &crate::sfm::SfmResult,
    at: Tick,
    start: Tick,
    frame_ticks: i64,
) -> Result<Vec<crate::sfm::Scene3dCameraSample>, CameraError> {
    crate::sfm::apply_reconstruction(entity, result, at, start, frame_ticks)
}

pub fn method_name(m: CalibrationMethod) -> &'static str {
    match m {
        CalibrationMethod::Manual => "manual",
        CalibrationMethod::Checkerboard => "checkerboard",
        CalibrationMethod::Charuco => "charuco",
        CalibrationMethod::AprilTag => "apriltag",
        CalibrationMethod::Imported => "imported",
    }
}
