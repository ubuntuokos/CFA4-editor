//! Engine command I/O types for the `camera.*` namespace (F1 §8).

use crate::entity::CameraEntity;
use crate::ids::CameraId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraSummary {
    pub id: CameraId,
    pub name: String,
    pub source_kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraListInput {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraListOutput {
    pub cameras: Vec<CameraSummary>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraGetInput {
    pub id: CameraId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraGetOutput {
    pub camera: CameraEntity,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraSetInput {
    pub camera: CameraEntity,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraSetOutput {
    pub id: CameraId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraDeleteInput {
    pub id: CameraId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraDeleteOutput {}


