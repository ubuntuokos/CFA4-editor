//! CAM-MARK project section (`camera_mark`): plan elements, cameras, shots, keys, storyboard.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::CameraAppsError;
use crate::units::DisplayUnit;

/// Inventory kinds from the CAM-MARK plan (wall, track, road, sidewalk, floor, measure, label).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkElementKind {
    #[default]
    Wall,
    Track,
    Road,
    Sidewalk,
    Floor,
    Measure,
    Label,
}

/// One plan element. Positions are stored in metres (plan §3.5).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkElement {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub kind: MarkElementKind,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub x_m: f64,
    #[serde(default)]
    pub y_m: f64,
}

/// A camera mark on the plan. Pose details belong to Camera Entity (F1).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkCamera {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    /// Optional F1 Camera Entity id. `0` = none.
    #[serde(default)]
    pub camera_id: u64,
    #[serde(default)]
    pub focal_length_mm: f64,
}

/// One shot-list row. Length is exact time (R5.10).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkShot {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub camera_id: u64,
    #[serde(default)]
    pub duration: Tick,
    #[serde(default)]
    pub notes: String,
}

/// Additive `Project.camera_mark` section.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraMarkProject {
    #[serde(default)]
    pub display_unit: DisplayUnit,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<MarkElement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cameras: Vec<MarkCamera>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<MarkShot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub storyboard: Vec<String>,
}

impl CameraMarkProject {
    pub fn is_empty(&self) -> bool {
        self.display_unit == DisplayUnit::Metres && self.elements.is_empty() && self.cameras.is_empty() && self.shots.is_empty() && self.storyboard.is_empty()
    }

    pub fn validate(&self) -> Result<(), CameraAppsError> {
        for e in &self.elements {
            if ![e.x_m, e.y_m].iter().all(|v| v.is_finite()) {
                return Err(CameraAppsError::Invalid("camera_mark element position is not finite".into()));
            }
        }
        for c in &self.cameras {
            if !c.focal_length_mm.is_finite() || c.focal_length_mm < 0.0 {
                return Err(CameraAppsError::Invalid("camera_mark camera focal length is invalid".into()));
            }
        }
        for s in &self.shots {
            if s.duration.0 < 0 {
                return Err(CameraAppsError::Invalid("camera_mark shot duration is negative".into()));
            }
        }
        Ok(())
    }
}
