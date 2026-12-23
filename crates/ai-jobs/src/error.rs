//! Stable error codes of the AI job client.

use cfa4_tasks::{Denied, JobState, LifecycleError, QueueError};
use thiserror::Error;

/// Why a job client call failed. Callers match on [`AiJobsError::code`].
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum AiJobsError {
    #[error("AIJOB_JOB_FIELD: {0}")]
    JobField(String),
    #[error("AIJOB_JOB_TOO_LARGE: {0}")]
    JobTooLarge(String),
    #[error("AIJOB_STATE: {from:?} → {to:?} is not allowed")]
    State { from: JobState, to: JobState },
    #[error("AIJOB_LIFECYCLE: {0}")]
    Lifecycle(String),
    #[error("AIJOB_QUEUE: {0}")]
    Queue(String),
    #[error("AIJOB_PLAN: {0}")]
    Plan(String),
    #[error("AIJOB_DENIED: {0}")]
    Denied(String),
    #[error("AIJOB_NOT_FOUND: {0}")]
    NotFound(String),
    #[error("AIJOB_CANCELLED")]
    Cancelled,
}

impl AiJobsError {
    /// Stable code, independent of the Display text.
    pub fn code(&self) -> &'static str {
        match self {
            AiJobsError::JobField(_) => "AIJOB_JOB_FIELD",
            AiJobsError::JobTooLarge(_) => "AIJOB_JOB_TOO_LARGE",
            AiJobsError::State { .. } => "AIJOB_STATE",
            AiJobsError::Lifecycle(_) => "AIJOB_LIFECYCLE",
            AiJobsError::Queue(_) => "AIJOB_QUEUE",
            AiJobsError::Plan(_) => "AIJOB_PLAN",
            AiJobsError::Denied(_) => "AIJOB_DENIED",
            AiJobsError::NotFound(_) => "AIJOB_NOT_FOUND",
            AiJobsError::Cancelled => "AIJOB_CANCELLED",
        }
    }
}

impl From<LifecycleError> for AiJobsError {
    fn from(value: LifecycleError) -> Self {
        match value {
            LifecycleError::NotAllowed { from, to } => AiJobsError::State { from, to },
            LifecycleError::Invalid { reason } => AiJobsError::Lifecycle(reason),
        }
    }
}

impl From<QueueError> for AiJobsError {
    fn from(value: QueueError) -> Self {
        AiJobsError::Queue(format!("{value:?}"))
    }
}

/// Text of a reservation denial, without treating it as a crash.
pub fn denied_text(denied: &Denied) -> String {
    format!("{denied:?}")
}
