//! Version and approval metadata. These are the F1 form of the shared `VersionedArtifact` and
//! `ApprovalStatus` contracts (F0 contract pack, S1/S3); the shared services will own them later.

use serde::{Deserialize, Serialize};

/// Where a version stands in review. Only a person moves a version to `Approved`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ApprovalStatus {
    Draft,
    PendingReview,
    Approved,
    Rejected,
    Superseded,
    Quarantined,
}

impl ApprovalStatus {
    /// The allowed transitions: forward through review, `Superseded` only from `Approved`,
    /// `Quarantined` from anywhere except itself, and back to `Draft` only from `Rejected`.
    pub fn can_become(self, to: ApprovalStatus) -> bool {
        use ApprovalStatus::*;
        match (self, to) {
            (Draft, PendingReview) | (PendingReview, Approved) | (PendingReview, Rejected) | (Rejected, Draft) | (Approved, Superseded) => true,
            (Quarantined, _) => false,
            (_, Quarantined) => true,
            _ => false,
        }
    }

    /// Whether a recipe in this state may be offered for use.
    pub fn usable(self) -> bool {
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
