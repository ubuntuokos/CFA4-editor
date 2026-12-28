//! CAM-CTRL project section (`camera_ctrl`): source, boxes, tracks, script, bindings.

use serde::{Deserialize, Serialize};

use crate::CameraAppsError;

/// One axis-aligned tracking box in source pixels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CtrlBox {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
}

/// One tracked object recorded in the project (CA2 fills the samples).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CtrlTrack {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub lost: bool,
}

/// One control-surface binding from a tracking event to an engine command.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CtrlBinding {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub event: String,
    #[serde(default)]
    pub command: String,
}

/// Additive `Project.camera_ctrl` section. Missing in older files; defaults to empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraCtrlProject {
    /// Clip or camera source reference (path or item id as text). Empty = unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<CtrlBox>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<CtrlTrack>,
    /// Path of the user script, if any. The script itself is not stored here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub script: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<CtrlBinding>,
}

impl CameraCtrlProject {
    pub fn is_empty(&self) -> bool {
        self.source.is_empty() && self.boxes.is_empty() && self.tracks.is_empty() && self.script.is_empty() && self.bindings.is_empty()
    }

    /// Hostile input: empty or non-finite boxes, and a missing source when boxes exist.
    pub fn validate(&self) -> Result<(), CameraAppsError> {
        if !self.boxes.is_empty() && self.source.is_empty() {
            return Err(CameraAppsError::Invalid("camera_ctrl boxes need a source clip".into()));
        }
        for b in &self.boxes {
            if ![b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite()) {
                return Err(CameraAppsError::Invalid("camera_ctrl box has a non-finite edge".into()));
            }
            if b.w <= 0.0 || b.h <= 0.0 {
                return Err(CameraAppsError::Invalid("camera_ctrl box is empty".into()));
            }
        }
        for t in &self.tracks {
            if !t.confidence.is_finite() {
                return Err(CameraAppsError::Invalid("camera_ctrl track confidence is not finite".into()));
            }
        }
        Ok(())
    }
}
