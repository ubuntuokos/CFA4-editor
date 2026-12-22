//! CAM-TRACK project section (`camera_track`): input, settings, result, metrics, provenance.

use serde::{Deserialize, Serialize};

use crate::CameraAppsError;

/// How the camera moved. CA5 fills the solver; CA1 stored the choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionType {
    #[default]
    Tripod,
    Handheld,
    /// Camera path (plan §4.2). CA1 wrote `dolly`; that name still loads.
    #[serde(alias = "dolly")]
    Path,
}

/// Calibration pattern named by CAMERA-INTELLIGENCE D6.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalibrationPattern {
    #[default]
    None,
    Checkerboard,
    Charuco,
    #[serde(alias = "april_tag", alias = "aprilTag")]
    AprilTag,
}

/// Solver knobs stored with the section. Missing fields take defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackSolverSettings {
    #[serde(default = "default_max_features")]
    pub max_features: u32,
    #[serde(default = "default_board_cols")]
    pub board_cols: u32,
    #[serde(default = "default_board_rows")]
    pub board_rows: u32,
    #[serde(default = "default_square_m")]
    pub square_m: f64,
    #[serde(default = "default_tag_size_m")]
    pub tag_size_m: f64,
    #[serde(default)]
    pub fx: Option<f64>,
    #[serde(default)]
    pub fy: Option<f64>,
    #[serde(default)]
    pub cx: Option<f64>,
    #[serde(default)]
    pub cy: Option<f64>,
}

fn default_max_features() -> u32 {
    48
}
fn default_board_cols() -> u32 {
    7
}
fn default_board_rows() -> u32 {
    5
}
fn default_square_m() -> f64 {
    0.025
}
fn default_tag_size_m() -> f64 {
    0.16
}

impl Default for TrackSolverSettings {
    fn default() -> Self {
        Self {
            max_features: default_max_features(),
            board_cols: default_board_cols(),
            board_rows: default_board_rows(),
            square_m: default_square_m(),
            tag_size_m: default_tag_size_m(),
            fx: None,
            fy: None,
            cx: None,
            cy: None,
        }
    }
}

/// Application-level metrics copied from F2/F3 after a solve.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reprojection_rms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibration_rms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_survival: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift_px_per_100: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose_pos_frac: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose_ori_deg: Option<f64>,
}

/// One solved camera pose (entity convention: Y-up metres).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackPoseSample {
    #[serde(default)]
    pub frame: u32,
    #[serde(default)]
    pub time: i64,
    #[serde(default)]
    pub position: [f64; 3],
    #[serde(default)]
    pub rotation: [f64; 4],
    #[serde(default)]
    pub matrix_col_major: [f64; 16],
}

/// Sparse 3D point handed to the project / camera-core.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackPoint {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub xyz: [f64; 3],
}

/// Solved CAM-TRACK result stored with the project (schema v23, additive).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackResult {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub poses: Vec<TrackPoseSample>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<TrackPoint>,
    #[serde(default)]
    pub metrics: TrackMetrics,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provenance: String,
}

/// Job state written by the engine commands. Not a schema bump: defaults to idle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackJobState {
    #[default]
    Idle,
    Running,
    Done,
    Failed,
    Stopped,
}

/// Additive `Project.camera_track` section.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraTrackProject {
    /// Clip or image-sequence reference. Empty = unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub input: String,
    #[serde(default)]
    pub motion: MotionType,
    #[serde(default)]
    pub calibration: CalibrationPattern,
    #[serde(default, skip_serializing_if = "is_default_solver")]
    pub solver: TrackSolverSettings,
    /// Opaque result handle written by a later solve. Empty = none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub result_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reprojection_rms: Option<f64>,
    #[serde(default, skip_serializing_if = "metrics_empty")]
    pub metrics: TrackMetrics,
    /// Where a derived result came from. Empty = none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provenance: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<TrackResult>,
    #[serde(default, skip_serializing_if = "job_idle")]
    pub job_state: TrackJobState,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub job_error: String,
}

fn is_default_solver(s: &TrackSolverSettings) -> bool {
    *s == TrackSolverSettings::default()
}
fn metrics_empty(m: &TrackMetrics) -> bool {
    *m == TrackMetrics::default()
}
fn job_idle(s: &TrackJobState) -> bool {
    *s == TrackJobState::Idle
}

impl CameraTrackProject {
    pub fn is_empty(&self) -> bool {
        self.input.is_empty()
            && self.motion == MotionType::Tripod
            && self.calibration == CalibrationPattern::None
            && self.solver == TrackSolverSettings::default()
            && self.result_ref.is_empty()
            && self.reprojection_rms.is_none()
            && self.metrics == TrackMetrics::default()
            && self.provenance.is_empty()
            && self.result.is_none()
            && self.job_state == TrackJobState::Idle
            && self.job_error.is_empty()
    }

    pub fn validate(&self) -> Result<(), CameraAppsError> {
        let check_rms = |rms: Option<f64>, what: &str| -> Result<(), CameraAppsError> {
            if let Some(v) = rms
                && (!v.is_finite() || v < 0.0)
            {
                return Err(CameraAppsError::Invalid(format!("camera_track {what} is invalid")));
            }
            Ok(())
        };
        check_rms(self.reprojection_rms, "reprojection RMS")?;
        check_rms(self.metrics.reprojection_rms, "reprojection RMS")?;
        check_rms(self.metrics.calibration_rms, "calibration RMS")?;
        if let Some(s) = self.metrics.track_survival
            && (!s.is_finite() || !(0.0..=1.0).contains(&s))
        {
            return Err(CameraAppsError::Invalid("camera_track track survival is invalid".into()));
        }
        if !self.result_ref.is_empty() && self.input.is_empty() {
            return Err(CameraAppsError::Invalid("camera_track result needs an input clip or sequence".into()));
        }
        if self.solver.max_features == 0 || self.solver.max_features > 4096 {
            return Err(CameraAppsError::Invalid("camera_track max_features is out of range".into()));
        }
        if !self.solver.square_m.is_finite() || self.solver.square_m <= 0.0 {
            return Err(CameraAppsError::Invalid("camera_track square size is invalid".into()));
        }
        if !self.solver.tag_size_m.is_finite() || self.solver.tag_size_m <= 0.0 {
            return Err(CameraAppsError::Invalid("camera_track tag size is invalid".into()));
        }
        if let Some(result) = &self.result {
            if result.poses.len() > 64 {
                return Err(CameraAppsError::Invalid("camera_track pose count exceeds limit".into()));
            }
            if result.points.len() > 4096 {
                return Err(CameraAppsError::Invalid("camera_track point count exceeds limit".into()));
            }
            for p in &result.poses {
                if p.position.iter().chain(p.rotation.iter()).chain(p.matrix_col_major.iter()).any(|v| !v.is_finite()) {
                    return Err(CameraAppsError::Invalid("camera_track pose is non-finite".into()));
                }
            }
            for p in &result.points {
                if p.xyz.iter().any(|v| !v.is_finite()) {
                    return Err(CameraAppsError::Invalid("camera_track point is non-finite".into()));
                }
            }
        }
        Ok(())
    }
}
