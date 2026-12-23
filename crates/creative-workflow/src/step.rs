//! Workflow steps, execution modes and the two step state machines (§7.2, §7.5).

use serde::{Deserialize, Serialize};

use crate::error::{CreativeError, Result};
use crate::ids::{check_id, check_text};
use crate::runtime::AiRuntimeState;

/// How a step is carried out. Manual, AI and hybrid are equal first-class modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExecutionMode {
    Manual,
    AiAssisted,
    Hybrid,
}

impl ExecutionMode {
    pub fn name(self) -> &'static str {
        match self {
            ExecutionMode::Manual => "MANUAL",
            ExecutionMode::AiAssisted => "AI_ASSISTED",
            ExecutionMode::Hybrid => "HYBRID",
        }
    }

    /// Manual steps never need the AI runtime. Hybrid may fall back to the manual machine.
    pub fn uses_ai_machine(self, runtime: AiRuntimeState) -> bool {
        match self {
            ExecutionMode::Manual => false,
            ExecutionMode::AiAssisted => true,
            ExecutionMode::Hybrid => runtime.allows_ai(),
        }
    }
}

/// AI / hybrid step states (§7.2). Manual steps use [`ManualStepState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiStepState {
    Pending,
    Ready,
    Running,
    Validating,
    Completed,
    Blocked,
    Failed,
    RetryPending,
    Cancelled,
}

impl AiStepState {
    pub fn name(self) -> &'static str {
        match self {
            AiStepState::Pending => "PENDING",
            AiStepState::Ready => "READY",
            AiStepState::Running => "RUNNING",
            AiStepState::Validating => "VALIDATING",
            AiStepState::Completed => "COMPLETED",
            AiStepState::Blocked => "BLOCKED",
            AiStepState::Failed => "FAILED",
            AiStepState::RetryPending => "RETRY_PENDING",
            AiStepState::Cancelled => "CANCELLED",
        }
    }

    pub fn can_become(self, to: AiStepState) -> bool {
        use AiStepState::*;
        match (self, to) {
            (Pending, Ready | Blocked | Cancelled) => true,
            (Ready, Running | Blocked | Cancelled) => true,
            (Running, Validating | Failed | Cancelled | Blocked) => true,
            (Validating, Completed | Failed | Cancelled) => true,
            (Blocked, Ready | Cancelled | Failed) => true,
            (Failed, RetryPending | Cancelled) => true,
            (RetryPending, Ready | Cancelled) => true,
            (Completed | Cancelled, _) => false,
            _ => false,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, AiStepState::Completed | AiStepState::Cancelled)
    }
}

/// Traditional (manual) editing step (§7.5): no model or VRAM check, no AI validating stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ManualStepState {
    Pending,
    Ready,
    Running,
    Completed,
    Cancelled,
}

impl ManualStepState {
    pub fn name(self) -> &'static str {
        match self {
            ManualStepState::Pending => "PENDING",
            ManualStepState::Ready => "READY",
            ManualStepState::Running => "RUNNING",
            ManualStepState::Completed => "COMPLETED",
            ManualStepState::Cancelled => "CANCELLED",
        }
    }

    pub fn can_become(self, to: ManualStepState) -> bool {
        use ManualStepState::*;
        match (self, to) {
            (Pending, Ready | Cancelled) => true,
            (Ready, Running | Cancelled) => true,
            (Running, Completed | Cancelled) => true,
            (Completed | Cancelled, _) => false,
            _ => false,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, ManualStepState::Completed | ManualStepState::Cancelled)
    }
}

/// Unified view of a step's current state for logs and scheduling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StepState {
    Pending,
    Ready,
    Running,
    Validating,
    Completed,
    Blocked,
    Failed,
    RetryPending,
    Cancelled,
}

impl StepState {
    pub fn name(self) -> &'static str {
        match self {
            StepState::Pending => "PENDING",
            StepState::Ready => "READY",
            StepState::Running => "RUNNING",
            StepState::Validating => "VALIDATING",
            StepState::Completed => "COMPLETED",
            StepState::Blocked => "BLOCKED",
            StepState::Failed => "FAILED",
            StepState::RetryPending => "RETRY_PENDING",
            StepState::Cancelled => "CANCELLED",
        }
    }

    pub fn is_completed(self) -> bool {
        matches!(self, StepState::Completed)
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, StepState::Completed | StepState::Cancelled)
    }
}

impl From<AiStepState> for StepState {
    fn from(s: AiStepState) -> Self {
        match s {
            AiStepState::Pending => StepState::Pending,
            AiStepState::Ready => StepState::Ready,
            AiStepState::Running => StepState::Running,
            AiStepState::Validating => StepState::Validating,
            AiStepState::Completed => StepState::Completed,
            AiStepState::Blocked => StepState::Blocked,
            AiStepState::Failed => StepState::Failed,
            AiStepState::RetryPending => StepState::RetryPending,
            AiStepState::Cancelled => StepState::Cancelled,
        }
    }
}

impl From<ManualStepState> for StepState {
    fn from(s: ManualStepState) -> Self {
        match s {
            ManualStepState::Pending => StepState::Pending,
            ManualStepState::Ready => StepState::Ready,
            ManualStepState::Running => StepState::Running,
            ManualStepState::Completed => StepState::Completed,
            ManualStepState::Cancelled => StepState::Cancelled,
        }
    }
}

/// One workflow step: id, I/O, dependencies, log, error, approval flag (§3.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub id: String,
    pub label: String,
    pub mode: ExecutionMode,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub depends_on: Vec<String>,
    pub requires_approval: bool,
    pub skill_id: Option<String>,
    pub skill_version: Option<u32>,
    pub state: StepState,
    pub error: Option<String>,
    pub log: Vec<String>,
    /// True when this run used the AI/hybrid machine (§7.2); false for the manual machine (§7.5).
    pub ran_as_ai: bool,
}

impl WorkflowStep {
    pub fn new(id: &str, label: &str, mode: ExecutionMode) -> Result<Self> {
        check_id(id)?;
        check_text("label", label)?;
        Ok(Self {
            id: id.to_string(),
            label: label.to_string(),
            mode,
            inputs: Vec::new(),
            outputs: Vec::new(),
            depends_on: Vec::new(),
            requires_approval: false,
            skill_id: None,
            skill_version: None,
            state: StepState::Pending,
            error: None,
            log: Vec::new(),
            ran_as_ai: false,
        })
    }

    pub fn transition_ai(&mut self, to: AiStepState) -> Result<()> {
        let from = match self.state {
            StepState::Pending => AiStepState::Pending,
            StepState::Ready => AiStepState::Ready,
            StepState::Running => AiStepState::Running,
            StepState::Validating => AiStepState::Validating,
            StepState::Completed => AiStepState::Completed,
            StepState::Blocked => AiStepState::Blocked,
            StepState::Failed => AiStepState::Failed,
            StepState::RetryPending => AiStepState::RetryPending,
            StepState::Cancelled => AiStepState::Cancelled,
        };
        if !from.can_become(to) {
            return Err(CreativeError::new("CREATIVE_STEP_TRANSITION", format!("{} cannot become {}", from.name(), to.name())));
        }
        self.state = to.into();
        self.log.push(format!("{} -> {}", from.name(), to.name()));
        Ok(())
    }

    pub fn transition_manual(&mut self, to: ManualStepState) -> Result<()> {
        let from = match self.state {
            StepState::Pending => ManualStepState::Pending,
            StepState::Ready => ManualStepState::Ready,
            StepState::Running => ManualStepState::Running,
            StepState::Completed => ManualStepState::Completed,
            StepState::Cancelled => ManualStepState::Cancelled,
            other => {
                return Err(CreativeError::new("CREATIVE_STEP_TRANSITION", format!("manual step cannot be in {}", other.name())));
            }
        };
        if !from.can_become(to) {
            return Err(CreativeError::new("CREATIVE_STEP_TRANSITION", format!("{} cannot become {}", from.name(), to.name())));
        }
        self.state = to.into();
        self.log.push(format!("{} -> {}", from.name(), to.name()));
        Ok(())
    }
}
