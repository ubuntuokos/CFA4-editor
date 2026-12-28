//! Adapter trait contracts (F1 §9). Implementations live in F2/F3/F8.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackInput {
    #[serde(default)]
    pub camera_id: Option<u64>,
    #[serde(default)]
    pub frames: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackOutput {
    #[serde(default)]
    pub track_ids: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum TrackError {
    #[error("track failed: {0}")]
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReconInput {
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReconOutput {
    #[serde(default)]
    pub point_count: u64,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ReconError {
    #[error("reconstruction failed: {0}")]
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalibInput {
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalibOutput {
    #[serde(default)]
    pub residual_rms_px: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum CalibError {
    #[error("calibration failed: {0}")]
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterKind {
    InProcess,
    Worker { descriptor_path: String },
}

pub trait Tracker: Send + Sync {
    fn name(&self) -> &str;
    fn track(&self, input: &TrackInput) -> Result<TrackOutput, TrackError>;
}

pub trait Reconstructor: Send + Sync {
    fn name(&self) -> &str;
    fn reconstruct(&self, input: &ReconInput) -> Result<ReconOutput, ReconError>;
}

pub trait Calibrator: Send + Sync {
    fn name(&self) -> &str;
    fn calibrate(&self, input: &CalibInput) -> Result<CalibOutput, CalibError>;
}
