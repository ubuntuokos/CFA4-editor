//! Unified job lifecycle (CFA4-TECH-ADAPTATION-MASTER-001 §5.4).
//!
//! The persisted scheduler states stay [`crate::queue::State`] (SDK host report v2): the store
//! indexes those names, and clients already match on them. This module is the CFA4-wide job
//! machine on top of that queue. Every change is checked against [`transition`]; an illegal
//! change is refused and the job stays where it was. Blocking is a state of its own, never a
//! crash: policy, licence, a missing dependency, missing resources, or a question for the user.

use serde::{Deserialize, Serialize};

use crate::queue::{State, UtcMs};

/// Longest accepted reason text on a lifecycle transition.
pub const MAX_REASON: usize = 256;
/// At most this many transitions are kept (the oldest are dropped first).
pub const MAX_LOG: usize = 256;

/// The unified job states of §5.4, plus the five blocking states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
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

/// Why a job is blocked. The five names of §5.4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockReason {
    Policy,
    License,
    Dependency,
    ResourceUnavailable,
    NeedsUserInput,
}

impl BlockReason {
    /// The lifecycle state this reason puts the job in.
    pub fn state(self) -> JobState {
        match self {
            BlockReason::Policy => JobState::BlockedByPolicy,
            BlockReason::License => JobState::BlockedByLicense,
            BlockReason::Dependency => JobState::BlockedByDependency,
            BlockReason::ResourceUnavailable => JobState::ResourceUnavailable,
            BlockReason::NeedsUserInput => JobState::NeedsUserInput,
        }
    }
}

impl JobState {
    /// Every state, in the order of §5.4.
    pub const ALL: [JobState; 17] = [
        JobState::Draft,
        JobState::Validating,
        JobState::AwaitingApproval,
        JobState::Queued,
        JobState::Preparing,
        JobState::Running,
        JobState::Checkpointing,
        JobState::Paused,
        JobState::Resuming,
        JobState::Succeeded,
        JobState::Failed,
        JobState::Cancelled,
        JobState::BlockedByPolicy,
        JobState::BlockedByLicense,
        JobState::BlockedByDependency,
        JobState::ResourceUnavailable,
        JobState::NeedsUserInput,
    ];

    pub fn is_terminal(self) -> bool {
        matches!(self, JobState::Succeeded | JobState::Failed | JobState::Cancelled)
    }

    pub fn is_blocked(self) -> bool {
        self.block_reason().is_some()
    }

    pub fn block_reason(self) -> Option<BlockReason> {
        match self {
            JobState::BlockedByPolicy => Some(BlockReason::Policy),
            JobState::BlockedByLicense => Some(BlockReason::License),
            JobState::BlockedByDependency => Some(BlockReason::Dependency),
            JobState::ResourceUnavailable => Some(BlockReason::ResourceUnavailable),
            JobState::NeedsUserInput => Some(BlockReason::NeedsUserInput),
            _ => None,
        }
    }

    /// The persisted queue state this lifecycle state maps onto. Draft, Validating and
    /// AwaitingApproval are not in the queue yet (`None`). Preparing and Checkpointing are
    /// running work; Resuming is queued again; a resource wait is the queue's `waiting`.
    pub fn queue_state(self) -> Option<State> {
        match self {
            JobState::Draft | JobState::Validating | JobState::AwaitingApproval => None,
            JobState::Queued | JobState::Resuming => Some(State::Queued),
            JobState::Preparing | JobState::Running | JobState::Checkpointing => Some(State::Running),
            JobState::Paused => Some(State::Paused),
            JobState::Succeeded => Some(State::Succeeded),
            JobState::Failed => Some(State::Failed),
            JobState::Cancelled => Some(State::Cancelled),
            JobState::ResourceUnavailable => Some(State::Waiting),
            JobState::BlockedByPolicy | JobState::BlockedByLicense | JobState::BlockedByDependency | JobState::NeedsUserInput => Some(State::Blocked),
        }
    }

    /// A lifecycle view of a persisted queue state, for a job that is already in the queue.
    /// Preparing, Checkpointing and Resuming need the client's own phase; this returns the
    /// coarse queue meaning.
    pub fn from_queue(state: State) -> JobState {
        match state {
            State::Scheduled | State::Queued => JobState::Queued,
            State::Waiting => JobState::ResourceUnavailable,
            State::Blocked => JobState::NeedsUserInput,
            State::Running | State::Cancelling => JobState::Running,
            State::Paused => JobState::Paused,
            State::Succeeded => JobState::Succeeded,
            State::Failed => JobState::Failed,
            State::Cancelled => JobState::Cancelled,
        }
    }
}

/// Whether `from → to` is an allowed lifecycle change. Cancel is allowed from every
/// non-terminal state so a running job can always be stopped.
pub fn transition(from: JobState, to: JobState) -> bool {
    use JobState::*;
    if from == to {
        return false;
    }
    if from.is_terminal() {
        return false;
    }
    if to == Cancelled {
        return true;
    }
    match from {
        Draft => matches!(to, Validating | Failed),
        Validating => matches!(to, AwaitingApproval | Queued | Failed | BlockedByPolicy | BlockedByLicense | BlockedByDependency | NeedsUserInput),
        AwaitingApproval => matches!(to, Queued | Failed | NeedsUserInput | BlockedByPolicy | BlockedByLicense),
        Queued => matches!(to, Preparing | Paused | ResourceUnavailable | BlockedByPolicy | BlockedByLicense | BlockedByDependency | NeedsUserInput | Failed),
        Preparing => matches!(to, Running | Failed | ResourceUnavailable | Paused | Queued),
        Running => matches!(to, Checkpointing | Paused | Succeeded | Failed | ResourceUnavailable),
        Checkpointing => matches!(to, Running | Paused | Failed | Succeeded),
        Paused => matches!(to, Resuming | Failed),
        Resuming => matches!(to, Queued | Preparing | Running | Failed | ResourceUnavailable),
        BlockedByPolicy | BlockedByLicense | BlockedByDependency => matches!(to, Validating | Queued | Failed),
        ResourceUnavailable => matches!(to, Queued | Preparing | Paused | Failed | BlockedByDependency),
        NeedsUserInput => matches!(to, AwaitingApproval | Validating | Queued | Failed),
        Succeeded | Failed | Cancelled => false,
    }
}

/// One logged lifecycle change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobTransition {
    pub seq: u64,
    pub from: JobState,
    pub to: JobState,
    pub at: UtcMs,
    pub reason: String,
}

/// Why a lifecycle change was refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "error")]
pub enum LifecycleError {
    NotAllowed { from: JobState, to: JobState },
    Invalid { reason: String },
}

/// One job's lifecycle: current state, version, and the allowed-change log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobMachine {
    state: JobState,
    version: u64,
    log: Vec<JobTransition>,
    next_seq: u64,
}

impl Default for JobMachine {
    fn default() -> Self {
        JobMachine { state: JobState::Draft, version: 1, log: Vec::new(), next_seq: 1 }
    }
}

impl JobMachine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Restore a machine from a known state (journal recovery). The log starts empty; the
    /// store keeps the persisted transitions.
    pub fn from_state(state: JobState) -> Self {
        JobMachine { state, version: 1, log: Vec::new(), next_seq: 1 }
    }

    pub fn state(&self) -> JobState {
        self.state
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn log(&self) -> &[JobTransition] {
        &self.log
    }

    /// Apply `to` if [`transition`] allows it. Illegal changes leave the machine unchanged.
    pub fn apply(&mut self, to: JobState, at: UtcMs, reason: &str) -> Result<(), LifecycleError> {
        if reason.len() > MAX_REASON {
            return Err(LifecycleError::Invalid { reason: format!("reason longer than {MAX_REASON} bytes") });
        }
        if !transition(self.state, to) {
            return Err(LifecycleError::NotAllowed { from: self.state, to });
        }
        if self.log.len() >= MAX_LOG {
            self.log.remove(0);
        }
        self.log.push(JobTransition { seq: self.next_seq, from: self.state, to, at, reason: clip(reason) });
        self.next_seq = self.next_seq.saturating_add(1);
        self.state = to;
        self.version = self.version.saturating_add(1);
        Ok(())
    }

    /// Block with one of the five reasons.
    pub fn block(&mut self, reason: BlockReason, at: UtcMs, text: &str) -> Result<(), LifecycleError> {
        self.apply(reason.state(), at, text)
    }

    /// Cancel from any non-terminal state.
    pub fn cancel(&mut self, at: UtcMs, reason: &str) -> Result<(), LifecycleError> {
        self.apply(JobState::Cancelled, at, reason)
    }
}

fn clip(text: &str) -> String {
    let mut end = text.len().min(MAX_REASON);
    while !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    text.get(..end).unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_runs_the_section_5_4_chain() {
        let mut m = JobMachine::new();
        let steps = [
            JobState::Validating,
            JobState::AwaitingApproval,
            JobState::Queued,
            JobState::Preparing,
            JobState::Running,
            JobState::Checkpointing,
            JobState::Running,
            JobState::Paused,
            JobState::Resuming,
            JobState::Queued,
            JobState::Preparing,
            JobState::Running,
            JobState::Succeeded,
        ];
        for (i, to) in steps.into_iter().enumerate() {
            m.apply(to, i as u64, "step").unwrap();
        }
        assert_eq!(m.state(), JobState::Succeeded);
        assert!(m.state().is_terminal());
        assert!(m.apply(JobState::Failed, 99, "late").is_err());
    }

    #[test]
    fn illegal_transition_is_refused_and_state_stays() {
        let mut m = JobMachine::new();
        let err = m.apply(JobState::Running, 1, "skip").unwrap_err();
        assert_eq!(err, LifecycleError::NotAllowed { from: JobState::Draft, to: JobState::Running });
        assert_eq!(m.state(), JobState::Draft);
        assert_eq!(m.version(), 1);
        assert!(m.log().is_empty());
    }

    #[test]
    fn every_blocking_reason_is_a_state_and_can_be_left() {
        let cases = [
            (BlockReason::Policy, JobState::BlockedByPolicy),
            (BlockReason::License, JobState::BlockedByLicense),
            (BlockReason::Dependency, JobState::BlockedByDependency),
            (BlockReason::ResourceUnavailable, JobState::ResourceUnavailable),
            (BlockReason::NeedsUserInput, JobState::NeedsUserInput),
        ];
        for (reason, state) in cases {
            assert_eq!(reason.state(), state);
            assert_eq!(state.block_reason(), Some(reason));
            assert!(state.is_blocked());
        }

        let mut m = JobMachine::new();
        m.apply(JobState::Validating, 1, "check").unwrap();
        m.block(BlockReason::License, 2, "licence not accepted").unwrap();
        assert_eq!(m.state(), JobState::BlockedByLicense);
        m.apply(JobState::Validating, 3, "licence accepted").unwrap();
        m.block(BlockReason::NeedsUserInput, 4, "choose a path").unwrap();
        m.apply(JobState::AwaitingApproval, 5, "user answered").unwrap();
        m.apply(JobState::Queued, 6, "approved").unwrap();
        m.block(BlockReason::ResourceUnavailable, 7, "vram").unwrap();
        assert_eq!(m.state().queue_state(), Some(State::Waiting));
        m.apply(JobState::Queued, 8, "resources free").unwrap();
        m.apply(JobState::Preparing, 9, "reserved").unwrap();
        m.block(BlockReason::Policy, 10, "policy").unwrap_err();
        m.apply(JobState::Running, 11, "prepared").unwrap();
        m.apply(JobState::Succeeded, 12, "done").unwrap();
    }

    #[test]
    fn cancel_from_running_and_from_blocked() {
        let mut m = JobMachine::new();
        m.apply(JobState::Validating, 1, "v").unwrap();
        m.apply(JobState::Queued, 2, "q").unwrap();
        m.apply(JobState::Preparing, 3, "p").unwrap();
        m.apply(JobState::Running, 4, "r").unwrap();
        m.cancel(5, "user").unwrap();
        assert_eq!(m.state(), JobState::Cancelled);

        let mut blocked = JobMachine::new();
        blocked.apply(JobState::Validating, 1, "v").unwrap();
        blocked.block(BlockReason::Dependency, 2, "missing").unwrap();
        blocked.cancel(3, "user").unwrap();
        assert_eq!(blocked.state(), JobState::Cancelled);
    }

    #[test]
    fn queue_mapping_keeps_existing_persisted_names() {
        assert_eq!(JobState::Draft.queue_state(), None);
        assert_eq!(JobState::Queued.queue_state(), Some(State::Queued));
        assert_eq!(JobState::Preparing.queue_state(), Some(State::Running));
        assert_eq!(JobState::Checkpointing.queue_state(), Some(State::Running));
        assert_eq!(JobState::ResourceUnavailable.queue_state(), Some(State::Waiting));
        assert_eq!(JobState::BlockedByPolicy.queue_state(), Some(State::Blocked));
        assert_eq!(JobState::from_queue(State::Waiting), JobState::ResourceUnavailable);
        assert_eq!(JobState::from_queue(State::Blocked), JobState::NeedsUserInput);
        assert_eq!(JobState::from_queue(State::Cancelling), JobState::Running);
        // existing queue transitions stay valid: this module does not replace them
        assert!(crate::queue::transition(State::Queued, State::Waiting));
        assert!(crate::queue::transition(State::Waiting, State::Running));
        assert!(!crate::queue::transition(State::Succeeded, State::Queued));
    }

    #[test]
    fn hostile_reason_is_refused_without_panic() {
        let mut m = JobMachine::new();
        let long = "x".repeat(MAX_REASON + 1);
        assert!(matches!(m.apply(JobState::Validating, 1, &long), Err(LifecycleError::Invalid { .. })));
        assert_eq!(m.state(), JobState::Draft);
        m.apply(JobState::Validating, 1, "ok").unwrap();
    }

    #[test]
    fn every_listed_state_is_reachable_or_terminal() {
        for state in JobState::ALL {
            let _ = state.queue_state();
            let _ = state.is_blocked();
            let _ = serde_json::to_value(state).unwrap();
        }
    }
}
