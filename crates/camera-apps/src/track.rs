//! CAM-TRACK project section (`camera_track`): input, settings, result, metrics, provenance.

use serde::{Deserialize, Serialize};

use crate::CameraAppsError;

/// How the camera moved. CA5 fills the solver; CA1 only stores the choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionType {
    #[default]
    Tripod,
    Handheld,
    Dolly,
}

/// Calibration pattern named by CAMERA-INTELLIGENCE D6. CA1 stores the name only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalibrationPattern {
    #[default]
    None,
    Checkerboard,
    Charuco,
    AprilTag,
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
    /// Opaque result handle written by a later solve. Empty = none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub result_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reprojection_rms: Option<f64>,
    /// Where a derived result came from. Empty = none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provenance: String,
}

impl CameraTrackProject {
    pub fn is_empty(&self) -> bool {
        self.input.is_empty()
            && self.motion == MotionType::Tripod
            && self.calibration == CalibrationPattern::None
            && self.result_ref.is_empty()
            && self.reprojection_rms.is_none()
            && self.provenance.is_empty()
    }

    pub fn validate(&self) -> Result<(), CameraAppsError> {
        if let Some(rms) = self.reprojection_rms
            && (!rms.is_finite() || rms < 0.0)
        {
            return Err(CameraAppsError::Invalid("camera_track reprojection RMS is invalid".into()));
        }
        if !self.result_ref.is_empty() && self.input.is_empty() {
            return Err(CameraAppsError::Invalid("camera_track result needs an input clip or sequence".into()));
        }
        Ok(())
    }
}
