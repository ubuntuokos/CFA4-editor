//! F1 trait implementations for F2 calibration and tracking and F3 reconstruction.

use crate::apriltag::detect_tags;
use crate::board::BoardSpec;
use crate::calib::{calibrate_apriltag, calibrate_charuco, calibrate_checkerboard};
use crate::image::GrayImage;
use crate::pinhole::IntrinsicsK;
use crate::pnp::solve_pnp_planar;
use crate::sfm::reconstruct_from_tracks;
use crate::tracking::TrackRun;
use crate::tracking::{PatchTracker, PointTrackBackend, run_point_tracks};
use crate::traits::{
    CalibError, CalibInput, CalibOutput, Calibrator, ReconError, ReconInput, ReconOutput, Reconstructor, TrackError, TrackInput, TrackOutput, Tracker,
};

/// In-memory calibration that does not read paths (paths stay with the engine).
pub struct MemoryCalibrator {
    pub images: Vec<GrayImage>,
    pub spec: BoardSpec,
    pub method: crate::entity::CalibrationMethod,
    pub tag_size_m: f64,
}

impl Calibrator for MemoryCalibrator {
    fn name(&self) -> &str {
        "f2-memory-calibrator"
    }

    fn calibrate(&self, input: &CalibInput) -> Result<CalibOutput, CalibError> {
        if self.images.is_empty() && input.images.is_empty() {
            return Err(CalibError::Failed("empty calibration input".into()));
        }
        if self.images.is_empty() {
            return Err(CalibError::Failed("path loading is an engine responsibility; supply GrayImage views".into()));
        }
        let result = match self.method {
            crate::entity::CalibrationMethod::Charuco => calibrate_charuco(&self.images, &self.spec),
            crate::entity::CalibrationMethod::AprilTag => calibrate_apriltag(&self.images, self.tag_size_m),
            _ => calibrate_checkerboard(&self.images, &self.spec),
        }
        .map_err(|e| CalibError::Failed(e.to_string()))?;
        Ok(CalibOutput { residual_rms_px: Some(result.residual_rms_px) })
    }
}

/// Marker tracker: AprilTag centres across frames.
pub struct MarkerTracker {
    pub frames: Vec<GrayImage>,
}

impl Tracker for MarkerTracker {
    fn name(&self) -> &str {
        "apriltag"
    }

    fn track(&self, input: &TrackInput) -> Result<TrackOutput, TrackError> {
        if self.frames.is_empty() && input.frames.is_empty() {
            return Err(TrackError::Failed("empty track input".into()));
        }
        if self.frames.is_empty() {
            return Err(TrackError::Failed("path loading is an engine responsibility; supply GrayImage frames".into()));
        }
        let mut ids = Vec::new();
        for f in &self.frames {
            let tags = detect_tags(f).map_err(|e| TrackError::Failed(e.to_string()))?;
            for t in tags {
                if !ids.contains(&u64::from(t.id)) {
                    ids.push(u64::from(t.id));
                }
            }
        }
        if ids.is_empty() {
            return Err(TrackError::Failed("no markers tracked".into()));
        }
        Ok(TrackOutput { track_ids: ids })
    }
}

/// Point tracker using a backend (patch fallback, or the engine's render adapters).
pub struct BackendTracker<'a> {
    pub backend: &'a dyn PointTrackBackend,
    pub frames: Vec<GrayImage>,
    pub seeds: Vec<(f64, f64)>,
}

impl Tracker for BackendTracker<'_> {
    fn name(&self) -> &str {
        self.backend.name()
    }

    fn track(&self, input: &TrackInput) -> Result<TrackOutput, TrackError> {
        if self.frames.is_empty() && input.frames.is_empty() {
            return Err(TrackError::Failed("empty track input".into()));
        }
        let runs = run_point_tracks(self.backend, &self.frames, &self.seeds, 1).map_err(|e| TrackError::Failed(e.to_string()))?;
        Ok(TrackOutput { track_ids: runs.iter().map(|r| r.track_id).collect() })
    }
}

pub fn default_backend() -> PatchTracker {
    PatchTracker::default()
}

/// In-process sparse SfM reconstructor. Path loading stays with the engine.
pub struct SparseReconstructor {
    pub k: IntrinsicsK,
    pub tracks: Vec<TrackRun>,
    pub n_views: usize,
}

impl Reconstructor for SparseReconstructor {
    fn name(&self) -> &str {
        "cfa4-sparse-sfm"
    }

    fn reconstruct(&self, input: &ReconInput) -> Result<ReconOutput, ReconError> {
        if self.tracks.is_empty() && input.images.is_empty() {
            return Err(ReconError::Failed("empty reconstruction input".into()));
        }
        if self.tracks.is_empty() {
            return Err(ReconError::Failed("path loading is an engine responsibility; supply F2 tracks".into()));
        }
        let result = reconstruct_from_tracks(&self.k, &self.tracks, self.n_views).map_err(|e| ReconError::Failed(e.to_string()))?;
        Ok(ReconOutput { point_count: result.points.len() as u64 })
    }
}

/// Pose of the first detected tag, if K is known.
pub fn tag_pose(img: &GrayImage, k: &IntrinsicsK, size_m: f64) -> Result<crate::pinhole::Pose, TrackError> {
    let tags = detect_tags(img).map_err(|e| TrackError::Failed(e.to_string()))?;
    let tag = tags.first().ok_or_else(|| TrackError::Failed("no tag".into()))?;
    let obj = crate::apriltag::tag_object_corners(size_m).ok_or_else(|| TrackError::Failed("tag size".into()))?;
    solve_pnp_planar(k, &obj, &tag.corners).ok_or_else(|| TrackError::Failed("pnp failed".into()))
}
