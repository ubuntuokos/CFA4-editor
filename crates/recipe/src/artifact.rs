//! Version and approval metadata. These are the F1 form of the shared `VersionedArtifact` and
//! `ApprovalStatus` contracts (F0 contract pack, S1/S3); the shared services will own them later.

use serde::{Deserialize, Serialize};

/// Where a version stands in review: the one shared type of `cfa4-approval` (J-3: the recipe crate
/// no longer keeps a copy). Only a person moves a version to `Approved`.
pub use cfa4_approval::ApprovalStatus;

/// What a recipe library does with a status. Policy of this crate, not of the shared type.
pub trait RecipeUse {
    /// Whether a recipe in this state may be offered for use (J-10: a Draft stays applicable, with a
    /// warning, until the approval gate of E1 exists).
    fn usable(self) -> bool;
}

impl RecipeUse for ApprovalStatus {
    fn usable(self) -> bool {
        matches!(self, ApprovalStatus::Approved | ApprovalStatus::Draft | ApprovalStatus::PendingReview)
    }
}

/// Identity of one stored version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactMeta {
    pub id: String,
    /// 1 for the first version of an id, then +1.
    pub version: u32,
    pub parent: Option<u32>,
    /// SHA-256 of the canonical content, lowercase hex.
    pub content_hash: String,
    pub approval: ApprovalStatus,
}
