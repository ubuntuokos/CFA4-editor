//! F2 / F3 acceptance thresholds and metrics report (plan 10.6, recorded by F2/F3).

use serde::{Deserialize, Serialize};

/// Calibration / residual RMS, pixels.
pub const CALIB_RMS_PX: f64 = 0.5;
/// Position error as a fraction of camera-to-target distance.
pub const POSE_POS_FRAC: f64 = 0.01;
/// Orientation error, degrees.
pub const POSE_ORI_DEG: f64 = 0.5;
/// Track survival on a known scene.
pub const TRACK_SURVIVAL: f64 = 0.95;
/// Allowed drift over 100 frames, pixels.
pub const TRACK_DRIFT_PX_PER_100: f64 = 2.0;
/// Marker detection rate on clean synthetic images.
pub const MARKER_DETECT_RATE: f64 = 0.98;
/// Marker pose position error, millimetres.
pub const MARKER_POS_MM: f64 = 1.0;
/// Marker pose orientation error, degrees.
pub const MARKER_ORI_DEG: f64 = 0.5;
/// F3 reconstruction reprojection RMS, pixels (same gate as calibration).
pub const RECON_RMS_PX: f64 = 0.5;
/// F3 camera-path position error as a fraction of mean camera distance, after similarity alignment.
pub const RECON_POS_FRAC: f64 = 0.01;
/// F3 camera-path orientation error, degrees, after similarity alignment.
pub const RECON_ORI_DEG: f64 = 0.5;
/// F3 path drift: growth of aligned position error over the sequence, as a fraction of mean distance.
pub const RECON_DRIFT_FRAC: f64 = 0.01;
/// Multi-camera timestamp residual after clock lock, frames (plan 10.6).
pub const SYNC_ERROR_FRAMES: f64 = 0.5;
/// Multi-view fusion position error as a fraction of camera-to-target distance.
pub const FUSION_POS_FRAC: f64 = 0.01;
/// Multi-view fusion orientation error, degrees.
pub const FUSION_ORI_DEG: f64 = 0.5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetricsReport {
    pub calib_rms_px: Option<f64>,
    pub pose_pos_frac: Option<f64>,
    pub pose_ori_deg: Option<f64>,
    pub track_survival: Option<f64>,
    pub track_drift_px_per_100: Option<f64>,
    pub marker_detect_rate: Option<f64>,
    pub marker_pos_mm: Option<f64>,
    pub marker_ori_deg: Option<f64>,
}

impl MetricsReport {
    pub fn empty() -> Self {
        Self {
            calib_rms_px: None,
            pose_pos_frac: None,
            pose_ori_deg: None,
            track_survival: None,
            track_drift_px_per_100: None,
            marker_detect_rate: None,
            marker_pos_mm: None,
            marker_ori_deg: None,
        }
    }

    /// `true` when every measured field meets its threshold. Unmeasured fields do not pass.
    pub fn gate_pass(&self) -> bool {
        let ok = |v: Option<f64>, pred: fn(f64) -> bool| v.is_some_and(pred);
        ok(self.calib_rms_px, |v| v.is_finite() && v <= CALIB_RMS_PX)
            && ok(self.pose_pos_frac, |v| v.is_finite() && v <= POSE_POS_FRAC)
            && ok(self.pose_ori_deg, |v| v.is_finite() && v <= POSE_ORI_DEG)
            && ok(self.track_survival, |v| v.is_finite() && v >= TRACK_SURVIVAL)
            && ok(self.track_drift_px_per_100, |v| v.is_finite() && v <= TRACK_DRIFT_PX_PER_100)
            && ok(self.marker_detect_rate, |v| v.is_finite() && v >= MARKER_DETECT_RATE)
            && ok(self.marker_pos_mm, |v| v.is_finite() && v <= MARKER_POS_MM)
            && ok(self.marker_ori_deg, |v| v.is_finite() && v <= MARKER_ORI_DEG)
    }
}

pub fn drift_per_100(drift_px_per_frame: f64, frames: usize) -> f64 {
    if frames <= 1 {
        return 0.0;
    }
    drift_px_per_frame * 100.0
}
