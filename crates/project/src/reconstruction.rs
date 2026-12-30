//! Finished 3D reconstructions of the project (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-13): where
//! each result lies and what its files were when it was added. The files stay where they are.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reconstruction {
    /// Folder of the result, with its `recon-manifest.json`.
    pub dir: String,
    pub job_id: String,
    pub engine: String,
    pub engine_version: String,
    pub profile: String,
    /// Unit of the world; `unscaled` when the size of the scene is not known.
    pub unit: String,
    pub files: Vec<ReconstructionFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconstructionFile {
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
    pub splats: u64,
}
