//! Identifiers for the Camera Core.

use serde::{Deserialize, Serialize};

/// A camera identifier. Allocated from `Project::alloc_id()` (see `cfa4_project::Project`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CameraId(pub u64);
