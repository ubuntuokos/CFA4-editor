//! The §5.4 job contract. The input snapshot is stored once and never mutated.

use cfa4_tasks::{Class, ExecutionPath, Job, Priority};
use serde::{Deserialize, Serialize};

use crate::error::AiJobsError;

/// Longest accepted id, adapter name or error code.
pub const MAX_TEXT: usize = 256;
/// Largest input snapshot kept with the job (1 MiB).
pub const MAX_INPUT_BYTES: usize = 1 << 20;
/// Progress is stored in thousandths (0..=1000).
pub const MAX_PROGRESS: u16 = 1000;

/// How a failed attempt may be retried. Integrity, licence and policy failures never retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetryPolicy {
    pub max_attempts: u32,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy { max_attempts: 1 }
    }
}

/// Immutable job contract of §5.4.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSpec {
    pub job_id: String,
    pub workflow_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_job_id: Option<String>,
    /// Snapshot of the input at submit time; later edits do not change a running job.
    pub input_snapshot: Vec<u8>,
    pub adapter_id: String,
    pub adapter_version: String,
    pub class: Class,
    pub priority: Priority,
    /// Wall-clock limit in milliseconds; `None`: no timeout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    pub retry: RetryPolicy,
    /// Validated execution paths with the numbers resolved for this job.
    pub paths: Vec<ExecutionPath>,
    /// Work units for the time estimate; `None`: unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_units: Option<u64>,
    /// Approval token id when a person has approved a result-changing path; never written by
    /// this crate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_token: Option<String>,
}

impl JobSpec {
    /// Check every field. Hostile sizes and empty ids are refused with a stable code.
    pub fn validate(&self) -> Result<(), AiJobsError> {
        check_text("job_id", &self.job_id)?;
        check_text("workflow_id", &self.workflow_id)?;
        if let Some(parent) = &self.parent_job_id {
            check_text("parent_job_id", parent)?;
        }
        check_text("adapter_id", &self.adapter_id)?;
        check_text("adapter_version", &self.adapter_version)?;
        if let Some(token) = &self.approval_token {
            check_text("approval_token", token)?;
        }
        if self.input_snapshot.len() > MAX_INPUT_BYTES {
            return Err(AiJobsError::JobTooLarge(format!("input snapshot is {} bytes, at most {MAX_INPUT_BYTES}", self.input_snapshot.len())));
        }
        if self.retry.max_attempts == 0 || self.retry.max_attempts > 16 {
            return Err(AiJobsError::JobField("retry.max_attempts must be 1..=16".into()));
        }
        if self.paths.is_empty() {
            return Err(AiJobsError::JobField("at least one execution path is required".into()));
        }
        Ok(())
    }

    /// The planner's job view (class and work units). Resource numbers stay on the paths.
    pub fn plan_job(&self) -> Job {
        Job { class: self.class, work_units: self.work_units }
    }
}

/// Live fields of a submitted job: progress, checkpoint, result, error.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub progress_milli: u16,
    pub checkpoint: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

impl JobProgress {
    pub fn set_progress(&mut self, milli: u16) -> Result<(), AiJobsError> {
        if milli > MAX_PROGRESS {
            return Err(AiJobsError::JobField(format!("progress {milli} is over {MAX_PROGRESS}")));
        }
        self.progress_milli = milli;
        Ok(())
    }
}

fn check_text(what: &str, text: &str) -> Result<(), AiJobsError> {
    if text.is_empty() || text.len() > MAX_TEXT {
        return Err(AiJobsError::JobField(format!("{what}: empty or longer than {MAX_TEXT} bytes")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_tasks::{Metric, Provider, Tolerance};

    fn path(id: &str, reference: bool) -> ExecutionPath {
        ExecutionPath {
            id: id.into(),
            reference,
            provider: Provider::Cpu,
            ram_bytes: Some(1 << 30),
            vram_bytes: None,
            cpu_milli: 1000,
            units_per_second: Some(10.0),
            tolerance: (!reference).then_some(Tolerance { metric: Metric::Exact, value: 0.0, automatic: true }),
            validated_profile: None,
        }
    }

    fn spec() -> JobSpec {
        JobSpec {
            job_id: "job-1".into(),
            workflow_id: "wf-1".into(),
            parent_job_id: None,
            input_snapshot: b"clip".to_vec(),
            adapter_id: "cpu-ref".into(),
            adapter_version: "1".into(),
            class: Class::Background,
            priority: Priority::Normal,
            timeout_ms: Some(60_000),
            retry: RetryPolicy::default(),
            paths: vec![path("ref", true)],
            work_units: Some(100),
            approval_token: None,
        }
    }

    #[test]
    fn valid_spec_is_accepted_and_empty_id_is_refused() {
        spec().validate().unwrap();
        let mut bad = spec();
        bad.job_id.clear();
        let err = bad.validate().unwrap_err();
        assert_eq!(err.code(), "AIJOB_JOB_FIELD");
    }

    #[test]
    fn oversized_snapshot_is_refused_without_panic() {
        let mut bad = spec();
        bad.input_snapshot = vec![0; MAX_INPUT_BYTES + 1];
        let err = bad.validate().unwrap_err();
        assert_eq!(err.code(), "AIJOB_JOB_TOO_LARGE");
    }
}
