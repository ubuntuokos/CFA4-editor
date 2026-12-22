use thiserror::Error;

use crate::stage::Stage;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum GateError {
    #[error("unknown rule `{0}`")]
    UnknownRule(String),
    #[error("rule `{0}` is subjective: its only answer is a review question")]
    SubjectiveRule(String),
    #[error("rule `{0}` is measured: it cannot ask a review question")]
    MeasuredRule(String),
    #[error("stage {0:?} has not been reached: an earlier stage is not passed")]
    NotReached(Stage),
    #[error("stage {0:?} is not applicable: a justification is required")]
    NoJustification(Stage),
    #[error("a reviewer name is required")]
    NoReviewer,
    #[error("stage {0:?} has nothing to review yet")]
    NothingToReview(Stage),
    #[error("artefact id `{0}` is empty or too long")]
    BadArtifactId(String),
    #[error("artefact hash must be 64 hex characters")]
    BadHash,
    #[error("beat grid: {0}")]
    BadBeatGrid(&'static str),
    #[error("not ready for approval: {0}")]
    NotReadyForApproval(String),
    #[error("too many entries (limit {0})")]
    TooMany(usize),
}
