//! F3 sparse reconstruction: ingest F2 tracks, run Camera Core SfM, and hand the
//! camera path to the project / scene3d-compatible sample list. No F4 UI and no
//! `camera.track.*` commands (those belong to CFA4-CAMERA-APPS-001).

use cfa4_camera_core::{CameraEntity, IntrinsicsK, Scene3dCameraSample, SfmResult, TrackRun, apply_sfm, reconstruct_from_tracks};
use cfa4_time::Tick;

/// Reconstruct a sparse camera path from F2 tracks.
pub fn reconstruct_camera(k: &IntrinsicsK, tracks: &[TrackRun], n_views: usize) -> Result<SfmResult, String> {
    reconstruct_from_tracks(k, tracks, n_views).map_err(|e| e.to_string())
}

/// Fill the Camera Entity and return the scene3d-compatible path.
pub fn apply_camera_reconstruction(
    entity: &mut CameraEntity,
    result: &SfmResult,
    at: Tick,
    start: Tick,
    frame_ticks: i64,
) -> Result<Vec<Scene3dCameraSample>, String> {
    apply_sfm(entity, result, at, start, frame_ticks).map_err(|e| e.to_string())
}
