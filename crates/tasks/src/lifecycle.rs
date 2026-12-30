//! Display names and AI-job state mapping (CFA4-TECH-ADAPTATION-MASTER-001 1.3 §5.4).
//!
//! The persisted scheduler states stay [`crate::queue::State`] (SDK host report v2). AI jobs keep
//! the `CFA4-AI-JOBS-001` 1.6 machine (`tasks.task.doc` and `ai.job`): queue states, [`AgentStage`]
//! names from `vendor/cfa4-ai/cfa4-ai-jobs`, and `cfa4-approval` statuses. The §5.4 names below
//! are display names for AI jobs. This module does not add a second AI-job state machine, table
//! or database enum, and it does not retry an AI job: only `ai-runner` may retry, up to
//! [`MAX_ATTEMPTS`].
//!
//! Non-AI tasks keep the §5.4 lifecycle names; they still persist as [`crate::queue::State`].

use serde::{Deserialize, Serialize};

use crate::queue::State;

/// AI-job retries belong to `ai-runner` only (`CFA4-AI-JOBS-001` 1.6 §14.3 and §15.2).
pub const MAX_ATTEMPTS: u32 = 3;

/// The outer layer never retries an AI job after `ai-runner` has spent [`MAX_ATTEMPTS`].
pub const OUTER_LAYER_RETRIES_AI_JOB: bool = false;

/// Canonical capability identity is the SDK `capability.id`. These two names stay transitional
/// aliases until their developer assigns an SDK id; this crate does not invent one.
pub const TRANSITIONAL_CAPABILITY_ALIASES: [&str; 2] = ["video.decode.h264", "video.decode.hevc"];

/// Longest capability text accepted from a caller (hostile-input bound).
pub const MAX_CAPABILITY: usize = 64;

/// §5.4 names. For AI jobs these are display names only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobDisplayState {
    Draft,
    Validating,
    AwaitingApproval,
    Queued,
    Preparing,
    Running,
    Checkpointing,
    Paused,
    Resuming,
    Succeeded,
    Failed,
    Cancelled,
    BlockedByPolicy,
    BlockedByLicense,
    BlockedByDependency,
    ResourceUnavailable,
    NeedsUserInput,
}

impl JobDisplayState {
    /// Every §5.4 name, in plan order.
    pub const ALL: [JobDisplayState; 17] = [
        JobDisplayState::Draft,
        JobDisplayState::Validating,
        JobDisplayState::AwaitingApproval,
        JobDisplayState::Queued,
        JobDisplayState::Preparing,
        JobDisplayState::Running,
        JobDisplayState::Checkpointing,
        JobDisplayState::Paused,
        JobDisplayState::Resuming,
        JobDisplayState::Succeeded,
        JobDisplayState::Failed,
        JobDisplayState::Cancelled,
        JobDisplayState::BlockedByPolicy,
        JobDisplayState::BlockedByLicense,
        JobDisplayState::BlockedByDependency,
        JobDisplayState::ResourceUnavailable,
        JobDisplayState::NeedsUserInput,
    ];

    /// Whether this display name is one of the five blocking names.
    pub fn is_blocking(self) -> bool {
        matches!(
            self,
            JobDisplayState::BlockedByPolicy
                | JobDisplayState::BlockedByLicense
                | JobDisplayState::BlockedByDependency
                | JobDisplayState::ResourceUnavailable
                | JobDisplayState::NeedsUserInput
        )
    }
}

/// AI-JOBS 1.6 run stages (`vendor/cfa4-ai/cfa4-ai-jobs` `AgentStage` names).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiRunStage {
    PreparingModel,
    Loading,
    Planning,
    Step,
    Finalizing,
}

impl AiRunStage {
    /// The AI-JOBS stage name (`preparing_model`, `step`, …).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PreparingModel => "preparing_model",
            Self::Loading => "loading",
            Self::Planning => "planning",
            Self::Step => "step",
            Self::Finalizing => "finalizing",
        }
    }

    /// Parse an AI-JOBS stage name. `step(n)` is accepted as `step`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "preparing_model" => Some(Self::PreparingModel),
            "loading" => Some(Self::Loading),
            "planning" => Some(Self::Planning),
            "step" => Some(Self::Step),
            "finalizing" => Some(Self::Finalizing),
            other if other.starts_with("step(") && other.ends_with(')') => Some(Self::Step),
            _ => None,
        }
    }
}

/// `cfa4-approval` statuses used by AI-JOBS (`PENDING_REVIEW`, `APPROVED`, `REJECTED`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiApproval {
    PendingReview,
    Approved,
    Rejected,
}

/// Why a resource is not free.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceSituation {
    /// The resource is busy and the job stays in the queue (`waiting`, not `failed`).
    OccupiedStayQueued,
    /// The resource cannot be used (`Unavailable` → `block` in AI-JOBS 1.6).
    Unavailable,
}

/// What the licence gate is looking at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LicenseSubject {
    /// Code or dependency licence: may become `BlockedByLicense` / `block`.
    CodeOrDependency,
    /// User-downloaded model weight with an unknown licence: warning and acceptance, not a block.
    UserDownloadedModelWeight,
}

/// Authoritative AI-JOBS / queue facts the display mapping reads. Nothing here is persisted as a
/// second machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiJobObservation {
    /// `false`: no AI job has been submitted yet (`Draft` / `Validating`).
    pub submitted: bool,
    /// The caller is still validating the request, before submit.
    pub validating: bool,
    /// Persisted queue state, if the job is on the queue.
    pub queue: Option<State>,
    /// Current AI-JOBS run stage while `queue` is `running`.
    pub stage: Option<AiRunStage>,
    /// A checkpoint is being written to the existing `tasks.checkpoint` store.
    pub checkpointing: bool,
    /// The job was paused and has just been resumed (`running` after resume).
    pub resuming: bool,
    /// Step-level `cfa4-approval` status, if a review is in play.
    pub approval: Option<AiApproval>,
    /// Policy refused the job.
    pub blocked_by_policy: bool,
    /// Licence subject, if a licence gate is involved.
    pub license: Option<LicenseSubject>,
    /// A dependent subtask is still `PENDING` (AI-JOBS 1.6 §15.2).
    pub blocked_by_dependency: bool,
    /// Resource occupancy, if the job is waiting or blocked for a resource.
    pub resource: Option<ResourceSituation>,
    /// The job needs a person (other than model-weight licence acceptance).
    pub needs_user_input: bool,
    /// J11: model-weight licence acceptance is waiting for the caller (`NeedsAcceptance`).
    pub needs_acceptance: bool,
}

/// The AI-JOBS 1.6 name the observation maps to (queue, stage, approval, `PENDING`, `block`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiJobsName {
    NotStarted,
    Scheduled,
    Queued,
    Waiting,
    Block,
    Pending,
    PendingReview,
    Approved,
    Rejected,
    Running,
    Stage(AiRunStage),
    Paused,
    Cancelling,
    Succeeded,
    Failed,
    Cancelled,
}

impl AiApproval {
    /// The AI-JOBS / `cfa4-approval` result name.
    pub fn ai_jobs_name(self) -> AiJobsName {
        match self {
            Self::PendingReview => AiJobsName::PendingReview,
            Self::Approved => AiJobsName::Approved,
            Self::Rejected => AiJobsName::Rejected,
        }
    }
}

impl AiJobsName {
    /// The AI-JOBS / queue token (`scheduled`, `waiting`, `block`, `PENDING`, …).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotStarted => "not_started",
            Self::Scheduled => "scheduled",
            Self::Queued => "queued",
            Self::Waiting => "waiting",
            Self::Block => "block",
            Self::Pending => "PENDING",
            Self::PendingReview => "PENDING_REVIEW",
            Self::Approved => "APPROVED",
            Self::Rejected => "REJECTED",
            Self::Running => "running",
            Self::Stage(stage) => stage.as_str(),
            Self::Paused => "paused",
            Self::Cancelling => "cancelling",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// J11 signal that reaches the caller when model-weight licence acceptance is required.
pub const NEEDS_ACCEPTANCE: &str = "NeedsAcceptance";

/// Map an AI-job observation to the §5.4 display name. The persisted state stays the AI-JOBS /
/// queue name from [`ai_jobs_name`].
pub fn display_ai_job(obs: &AiJobObservation) -> JobDisplayState {
    if !obs.submitted {
        return if obs.validating { JobDisplayState::Validating } else { JobDisplayState::Draft };
    }
    if matches!(obs.approval, Some(AiApproval::PendingReview)) {
        return JobDisplayState::AwaitingApproval;
    }
    if obs.blocked_by_policy {
        return JobDisplayState::BlockedByPolicy;
    }
    if matches!(obs.license, Some(LicenseSubject::CodeOrDependency)) {
        return JobDisplayState::BlockedByLicense;
    }
    if obs.blocked_by_dependency {
        return JobDisplayState::BlockedByDependency;
    }
    if obs.needs_acceptance || matches!(obs.license, Some(LicenseSubject::UserDownloadedModelWeight)) || obs.needs_user_input {
        return JobDisplayState::NeedsUserInput;
    }
    if matches!(obs.resource, Some(ResourceSituation::Unavailable)) {
        return JobDisplayState::ResourceUnavailable;
    }
    if matches!(obs.resource, Some(ResourceSituation::OccupiedStayQueued)) {
        return JobDisplayState::ResourceUnavailable;
    }
    match obs.queue {
        None | Some(State::Scheduled) => JobDisplayState::Queued,
        Some(State::Queued) => JobDisplayState::Queued,
        Some(State::Waiting) => JobDisplayState::ResourceUnavailable,
        Some(State::Blocked) => JobDisplayState::ResourceUnavailable,
        Some(State::Paused) => JobDisplayState::Paused,
        Some(State::Cancelling) => JobDisplayState::Cancelled,
        Some(State::Succeeded) => JobDisplayState::Succeeded,
        Some(State::Failed) => JobDisplayState::Failed,
        Some(State::Cancelled) => JobDisplayState::Cancelled,
        Some(State::Running) => {
            if obs.resuming {
                JobDisplayState::Resuming
            } else if obs.checkpointing {
                JobDisplayState::Checkpointing
            } else {
                match obs.stage {
                    Some(AiRunStage::PreparingModel | AiRunStage::Loading | AiRunStage::Planning) => JobDisplayState::Preparing,
                    Some(AiRunStage::Step | AiRunStage::Finalizing) | None => JobDisplayState::Running,
                }
            }
        }
    }
}

/// The authoritative AI-JOBS 1.6 name for this observation (§5.4 mapping table).
pub fn ai_jobs_name(obs: &AiJobObservation) -> AiJobsName {
    if !obs.submitted {
        return AiJobsName::NotStarted;
    }
    if matches!(obs.approval, Some(AiApproval::PendingReview)) {
        return AiJobsName::PendingReview;
    }
    if matches!(obs.approval, Some(AiApproval::Rejected)) {
        return AiJobsName::Rejected;
    }
    if obs.blocked_by_policy || matches!(obs.license, Some(LicenseSubject::CodeOrDependency)) {
        return AiJobsName::Block;
    }
    if obs.blocked_by_dependency {
        return AiJobsName::Pending;
    }
    if obs.needs_acceptance || matches!(obs.license, Some(LicenseSubject::UserDownloadedModelWeight)) || obs.needs_user_input {
        return AiJobsName::Waiting;
    }
    if matches!(obs.resource, Some(ResourceSituation::Unavailable)) {
        return AiJobsName::Block;
    }
    if matches!(obs.resource, Some(ResourceSituation::OccupiedStayQueued)) {
        return AiJobsName::Waiting;
    }
    match obs.queue {
        None => AiJobsName::Scheduled,
        Some(State::Scheduled) => AiJobsName::Scheduled,
        Some(State::Queued) => AiJobsName::Queued,
        Some(State::Waiting) => AiJobsName::Waiting,
        Some(State::Blocked) => AiJobsName::Block,
        Some(State::Paused) => AiJobsName::Paused,
        Some(State::Cancelling) => AiJobsName::Cancelling,
        Some(State::Succeeded) => AiJobsName::Succeeded,
        Some(State::Failed) => AiJobsName::Failed,
        Some(State::Cancelled) => AiJobsName::Cancelled,
        Some(State::Running) => match obs.stage {
            Some(stage) => AiJobsName::Stage(stage),
            None => AiJobsName::Running,
        },
    }
}

/// Display name for a non-AI task from its persisted queue state. Non-AI tasks keep the §5.4
/// lifecycle; they do not use AI-JOBS stages.
pub fn display_non_ai(queue: State, validating: bool) -> JobDisplayState {
    match queue {
        State::Scheduled | State::Queued => {
            if validating {
                JobDisplayState::Validating
            } else {
                JobDisplayState::Queued
            }
        }
        State::Waiting => JobDisplayState::ResourceUnavailable,
        State::Blocked => JobDisplayState::BlockedByPolicy,
        State::Running => JobDisplayState::Running,
        State::Paused => JobDisplayState::Paused,
        State::Cancelling | State::Cancelled => JobDisplayState::Cancelled,
        State::Succeeded => JobDisplayState::Succeeded,
        State::Failed => JobDisplayState::Failed,
    }
}

/// Whether `name` is a transitional decode alias. No SDK id is invented for these names.
pub fn is_transitional_capability_alias(name: &str) -> bool {
    TRANSITIONAL_CAPABILITY_ALIASES.contains(&name)
}

/// Whether `id` looks like an SDK `capability.id` (`AU-010`, `AU-035`). Does not invent ids.
pub fn is_sdk_capability_id(id: &str) -> bool {
    if id.is_empty() || id.len() > MAX_CAPABILITY {
        return false;
    }
    let Some((head, tail)) = id.split_once('-') else {
        return false;
    };
    !head.is_empty() && head.bytes().all(|b| b.is_ascii_uppercase()) && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit())
}

/// The outer layer must not retry an AI job. `attempts` is the count `ai-runner` already used.
pub fn outer_layer_may_retry(attempts: u32) -> bool {
    OUTER_LAYER_RETRIES_AI_JOB && attempts < MAX_ATTEMPTS
}

/// Occupied resources keep the job in `waiting`; they do not become `failed`.
pub fn occupied_resource_fails_job() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn submitted() -> AiJobObservation {
        AiJobObservation { submitted: true, queue: Some(State::Scheduled), ..AiJobObservation::default() }
    }

    #[test]
    fn draft_and_validating_mean_no_ai_job_has_started() {
        let draft = AiJobObservation::default();
        assert_eq!(display_ai_job(&draft), JobDisplayState::Draft);
        assert_eq!(ai_jobs_name(&draft), AiJobsName::NotStarted);
        let validating = AiJobObservation { validating: true, ..AiJobObservation::default() };
        assert_eq!(display_ai_job(&validating), JobDisplayState::Validating);
        assert_eq!(ai_jobs_name(&validating), AiJobsName::NotStarted);
        let after_submit = submitted();
        assert_eq!(ai_jobs_name(&after_submit), AiJobsName::Scheduled);
        assert_eq!(display_ai_job(&after_submit), JobDisplayState::Queued);
    }

    #[test]
    fn awaiting_approval_is_pending_review_and_ends_approved_or_rejected() {
        let pending = AiJobObservation { approval: Some(AiApproval::PendingReview), queue: Some(State::Running), ..submitted() };
        assert_eq!(display_ai_job(&pending), JobDisplayState::AwaitingApproval);
        assert_eq!(ai_jobs_name(&pending), AiJobsName::PendingReview);
        let approved = AiJobObservation { approval: Some(AiApproval::Approved), queue: Some(State::Running), stage: Some(AiRunStage::Step), ..submitted() };
        assert_eq!(display_ai_job(&approved), JobDisplayState::Running);
        assert_eq!(ai_jobs_name(&approved), AiJobsName::Stage(AiRunStage::Step));
        assert_eq!(AiApproval::Approved.ai_jobs_name(), AiJobsName::Approved);
        let rejected = AiJobObservation { approval: Some(AiApproval::Rejected), queue: Some(State::Running), ..submitted() };
        assert_eq!(ai_jobs_name(&rejected), AiJobsName::Rejected);
        assert_eq!(AiApproval::Rejected.ai_jobs_name(), AiJobsName::Rejected);
    }

    #[test]
    fn queued_is_scheduled_then_queued() {
        let scheduled = submitted();
        assert_eq!(ai_jobs_name(&scheduled), AiJobsName::Scheduled);
        assert_eq!(display_ai_job(&scheduled), JobDisplayState::Queued);
        let queued = AiJobObservation { queue: Some(State::Queued), ..submitted() };
        assert_eq!(ai_jobs_name(&queued), AiJobsName::Queued);
        assert_eq!(display_ai_job(&queued), JobDisplayState::Queued);
    }

    #[test]
    fn preparing_and_running_follow_agent_stages() {
        for stage in [AiRunStage::PreparingModel, AiRunStage::Loading, AiRunStage::Planning] {
            let obs = AiJobObservation { queue: Some(State::Running), stage: Some(stage), ..submitted() };
            assert_eq!(display_ai_job(&obs), JobDisplayState::Preparing, "{stage:?}");
            assert_eq!(ai_jobs_name(&obs), AiJobsName::Stage(stage));
        }
        for stage in [AiRunStage::Step, AiRunStage::Finalizing] {
            let obs = AiJobObservation { queue: Some(State::Running), stage: Some(stage), ..submitted() };
            assert_eq!(display_ai_job(&obs), JobDisplayState::Running, "{stage:?}");
            assert_eq!(ai_jobs_name(&obs), AiJobsName::Stage(stage));
        }
        assert_eq!(AiRunStage::parse("step(3)"), Some(AiRunStage::Step));
        assert_eq!(AiRunStage::PreparingModel.as_str(), "preparing_model");
    }

    #[test]
    fn checkpointing_stays_running_and_uses_tasks_checkpoint() {
        let obs = AiJobObservation { queue: Some(State::Running), stage: Some(AiRunStage::Step), checkpointing: true, ..submitted() };
        assert_eq!(display_ai_job(&obs), JobDisplayState::Checkpointing);
        assert_eq!(ai_jobs_name(&obs), AiJobsName::Stage(AiRunStage::Step));
    }

    #[test]
    fn paused_and_resuming() {
        let paused = AiJobObservation { queue: Some(State::Paused), ..submitted() };
        assert_eq!(display_ai_job(&paused), JobDisplayState::Paused);
        assert_eq!(ai_jobs_name(&paused), AiJobsName::Paused);
        let resuming = AiJobObservation { queue: Some(State::Running), resuming: true, stage: Some(AiRunStage::Step), ..submitted() };
        assert_eq!(display_ai_job(&resuming), JobDisplayState::Resuming);
        assert_eq!(ai_jobs_name(&resuming), AiJobsName::Stage(AiRunStage::Step));
    }

    #[test]
    fn terminal_states_and_cancelling() {
        let succeeded = AiJobObservation { queue: Some(State::Succeeded), ..submitted() };
        assert_eq!(display_ai_job(&succeeded), JobDisplayState::Succeeded);
        let failed = AiJobObservation { queue: Some(State::Failed), ..submitted() };
        assert_eq!(display_ai_job(&failed), JobDisplayState::Failed);
        let cancelled = AiJobObservation { queue: Some(State::Cancelled), ..submitted() };
        assert_eq!(display_ai_job(&cancelled), JobDisplayState::Cancelled);
        let cancelling = AiJobObservation { queue: Some(State::Cancelling), ..submitted() };
        assert_eq!(display_ai_job(&cancelling), JobDisplayState::Cancelled);
        assert_eq!(ai_jobs_name(&cancelling), AiJobsName::Cancelling);
    }

    #[test]
    fn policy_and_code_license_block_dependency_is_pending() {
        let policy = AiJobObservation { blocked_by_policy: true, queue: Some(State::Blocked), ..submitted() };
        assert_eq!(display_ai_job(&policy), JobDisplayState::BlockedByPolicy);
        assert_eq!(ai_jobs_name(&policy), AiJobsName::Block);
        let license = AiJobObservation { license: Some(LicenseSubject::CodeOrDependency), queue: Some(State::Blocked), ..submitted() };
        assert_eq!(display_ai_job(&license), JobDisplayState::BlockedByLicense);
        assert_eq!(ai_jobs_name(&license), AiJobsName::Block);
        let dep = AiJobObservation { blocked_by_dependency: true, ..submitted() };
        assert_eq!(display_ai_job(&dep), JobDisplayState::BlockedByDependency);
        assert_eq!(ai_jobs_name(&dep), AiJobsName::Pending);
    }

    #[test]
    fn occupied_resource_waits_unavailable_resource_blocks() {
        let occupied = AiJobObservation { resource: Some(ResourceSituation::OccupiedStayQueued), queue: Some(State::Waiting), ..submitted() };
        assert_eq!(display_ai_job(&occupied), JobDisplayState::ResourceUnavailable);
        assert_eq!(ai_jobs_name(&occupied), AiJobsName::Waiting);
        assert!(!occupied_resource_fails_job());
        let unavailable = AiJobObservation { resource: Some(ResourceSituation::Unavailable), queue: Some(State::Blocked), ..submitted() };
        assert_eq!(display_ai_job(&unavailable), JobDisplayState::ResourceUnavailable);
        assert_eq!(ai_jobs_name(&unavailable), AiJobsName::Block);
    }

    #[test]
    fn needs_user_input_waits_and_model_weight_license_is_needs_acceptance() {
        let input = AiJobObservation { needs_user_input: true, queue: Some(State::Waiting), ..submitted() };
        assert_eq!(display_ai_job(&input), JobDisplayState::NeedsUserInput);
        assert_eq!(ai_jobs_name(&input), AiJobsName::Waiting);
        let weight = AiJobObservation { license: Some(LicenseSubject::UserDownloadedModelWeight), needs_acceptance: true, ..submitted() };
        assert_eq!(display_ai_job(&weight), JobDisplayState::NeedsUserInput);
        assert_eq!(ai_jobs_name(&weight), AiJobsName::Waiting);
        assert_ne!(display_ai_job(&weight), JobDisplayState::BlockedByLicense);
        assert_eq!(NEEDS_ACCEPTANCE, "NeedsAcceptance");
    }

    #[test]
    fn max_attempts_is_three_and_the_outer_layer_does_not_retry() {
        assert_eq!(MAX_ATTEMPTS, 3);
        const { assert!(!OUTER_LAYER_RETRIES_AI_JOB) };
        assert!(!outer_layer_may_retry(0));
        assert!(!outer_layer_may_retry(3));
        assert!(!outer_layer_may_retry(u32::MAX));
    }

    #[test]
    fn canonical_capability_is_sdk_id_and_decode_names_stay_aliases() {
        assert!(is_sdk_capability_id("AU-010"));
        assert!(is_sdk_capability_id("AU-035"));
        assert!(!is_sdk_capability_id("video.decode.h264"));
        assert!(is_transitional_capability_alias("video.decode.h264"));
        assert!(is_transitional_capability_alias("video.decode.hevc"));
        assert!(!is_transitional_capability_alias("AU-010"));
        assert!(!is_sdk_capability_id(""));
        assert!(!is_sdk_capability_id(&"A".repeat(MAX_CAPABILITY + 1)));
    }

    #[test]
    fn vendor_agent_stage_and_approval_names_match_the_mapping() {
        assert_eq!(AiRunStage::parse("preparing_model"), Some(AiRunStage::PreparingModel));
        assert_eq!(AiRunStage::parse("loading"), Some(AiRunStage::Loading));
        assert_eq!(AiRunStage::parse("planning"), Some(AiRunStage::Planning));
        assert_eq!(AiRunStage::parse("finalizing"), Some(AiRunStage::Finalizing));
        assert_eq!(serde_json::to_string(&AiApproval::PendingReview).ok().as_deref(), Some("\"PENDING_REVIEW\""));
        assert_eq!(serde_json::to_string(&AiApproval::Approved).ok().as_deref(), Some("\"APPROVED\""));
        assert_eq!(serde_json::to_string(&AiApproval::Rejected).ok().as_deref(), Some("\"REJECTED\""));
        assert_eq!(serde_json::to_string(&State::Blocked).ok().as_deref(), Some("\"blocked\""));
        assert_eq!(serde_json::to_string(&State::Waiting).ok().as_deref(), Some("\"waiting\""));
    }

    #[test]
    fn non_ai_tasks_keep_the_display_lifecycle_on_queue_states() {
        assert_eq!(display_non_ai(State::Queued, false), JobDisplayState::Queued);
        assert_eq!(display_non_ai(State::Running, false), JobDisplayState::Running);
        assert_eq!(display_non_ai(State::Paused, false), JobDisplayState::Paused);
        assert_eq!(display_non_ai(State::Succeeded, false), JobDisplayState::Succeeded);
        assert_eq!(JobDisplayState::ALL.len(), 17);
        assert!(JobDisplayState::NeedsUserInput.is_blocking());
        assert!(!JobDisplayState::Running.is_blocking());
    }
}
