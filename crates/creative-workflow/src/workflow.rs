//! Workflow definition and a concrete execution instance (§3.1, AC-02, AC-14).

use serde::{Deserialize, Serialize};

use crate::dag::topological_order;
use crate::error::{CreativeError, Result};
use crate::ids::{MAX_LOG, MAX_STEPS, check_id, check_text};
use crate::runtime::AiRuntimeState;
use crate::step::{AiStepState, ExecutionMode, ManualStepState, StepState, WorkflowStep};

/// Named workflow definition (aligns with BacklotHub `workflow_definition`; no parallel table).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreativeWorkflow {
    pub id: String,
    pub name: String,
    pub steps: Vec<WorkflowStep>,
}

impl CreativeWorkflow {
    pub fn new(id: &str, name: &str) -> Result<Self> {
        check_id(id)?;
        check_text("name", name)?;
        Ok(Self { id: id.to_string(), name: name.to_string(), steps: Vec::new() })
    }

    pub fn add_step(&mut self, step: WorkflowStep) -> Result<()> {
        if self.steps.len() >= MAX_STEPS {
            return Err(CreativeError::new("CREATIVE_DAG_LIMIT", "too many steps"));
        }
        if self.steps.iter().any(|s| s.id == step.id) {
            return Err(CreativeError::new("CREATIVE_DAG_DUP", format!("duplicate step id '{}'", step.id)));
        }
        for dep in &step.depends_on {
            if !self.steps.iter().any(|s| s.id == *dep) {
                return Err(CreativeError::new("CREATIVE_DAG_MISSING", format!("step '{}' depends on missing '{}'", step.id, dep)));
            }
        }
        self.steps.push(step);
        if let Err(e) = topological_order(&self.steps) {
            self.steps.pop();
            return Err(e);
        }
        Ok(())
    }

    pub fn schedule(&self) -> Result<Vec<String>> {
        topological_order(&self.steps)
    }
}

/// One log line of an execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionLog {
    pub step_id: String,
    pub message: String,
}

/// Concrete run of a workflow (aligns with BacklotHub `workflow_instance`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowExecution {
    pub id: String,
    pub workflow_id: String,
    pub project_id: String,
    pub steps: Vec<WorkflowStep>,
    pub log: Vec<ExecutionLog>,
    pub cancelled: bool,
    pub paused: bool,
}

impl WorkflowExecution {
    pub fn start(id: &str, project_id: &str, workflow: &CreativeWorkflow) -> Result<Self> {
        check_id(id)?;
        check_id(project_id)?;
        topological_order(&workflow.steps)?;
        Ok(Self {
            id: id.to_string(),
            workflow_id: workflow.id.clone(),
            project_id: project_id.to_string(),
            steps: workflow.steps.clone(),
            log: Vec::new(),
            cancelled: false,
            paused: false,
        })
    }

    pub fn step(&self, id: &str) -> Result<&WorkflowStep> {
        self.steps.iter().find(|s| s.id == id).ok_or_else(|| CreativeError::new("CREATIVE_STEP_MISSING", format!("no step '{id}'")))
    }

    fn step_mut(&mut self, id: &str) -> Result<&mut WorkflowStep> {
        self.steps.iter_mut().find(|s| s.id == id).ok_or_else(|| CreativeError::new("CREATIVE_STEP_MISSING", format!("no step '{id}'")))
    }

    fn push_log(&mut self, step_id: &str, message: impl Into<String>) -> Result<()> {
        if self.log.len() >= MAX_LOG {
            return Err(CreativeError::new("CREATIVE_LOG_FULL", "the execution log is full"));
        }
        self.log.push(ExecutionLog { step_id: step_id.to_string(), message: message.into() });
        Ok(())
    }

    fn deps_completed(&self, step: &WorkflowStep) -> bool {
        step.depends_on.iter().all(|d| self.steps.iter().any(|s| s.id == *d && s.state.is_completed()))
    }

    fn deps_failed(&self, step: &WorkflowStep) -> bool {
        step.depends_on
            .iter()
            .any(|d| self.steps.iter().any(|s| s.id == *d && matches!(s.state, StepState::Failed | StepState::Cancelled | StepState::Blocked)))
    }

    /// Marks steps whose dependencies are done as READY. Manual steps ignore the AI runtime.
    pub fn refresh_ready(&mut self, runtime: AiRuntimeState) -> Result<()> {
        if self.cancelled || self.paused {
            return Ok(());
        }
        let snapshot = self.steps.clone();
        for step in &snapshot {
            if step.state != StepState::Pending && step.state != StepState::Blocked {
                continue;
            }
            let deps_ok = step.depends_on.iter().all(|d| snapshot.iter().any(|s| s.id == *d && s.state.is_completed()));
            let deps_bad = step
                .depends_on
                .iter()
                .any(|d| snapshot.iter().any(|s| s.id == *d && matches!(s.state, StepState::Failed | StepState::Cancelled | StepState::Blocked)));
            if deps_bad {
                if step.mode.uses_ai_machine(runtime) && step.state != StepState::Blocked {
                    let id = step.id.clone();
                    self.step_mut(&id)?.transition_ai(AiStepState::Blocked)?;
                    self.push_log(&id, "blocked by a failed dependency")?;
                }
                continue;
            }
            if !deps_ok {
                continue;
            }
            let id = step.id.clone();
            if step.mode.uses_ai_machine(runtime) {
                if !runtime.allows_ai() {
                    if step.state != StepState::Blocked {
                        self.step_mut(&id)?.transition_ai(AiStepState::Blocked)?;
                        self.step_mut(&id)?.ran_as_ai = true;
                        self.push_log(&id, format!("blocked: AI runtime {}", runtime.name()))?;
                    }
                } else if step.state == StepState::Pending {
                    self.step_mut(&id)?.transition_ai(AiStepState::Ready)?;
                    self.step_mut(&id)?.ran_as_ai = true;
                    self.push_log(&id, "ready")?;
                } else if step.state == StepState::Blocked {
                    self.step_mut(&id)?.transition_ai(AiStepState::Ready)?;
                    self.step_mut(&id)?.ran_as_ai = true;
                    self.push_log(&id, "unblocked")?;
                }
            } else if step.state == StepState::Pending {
                self.step_mut(&id)?.transition_manual(ManualStepState::Ready)?;
                self.step_mut(&id)?.ran_as_ai = false;
                self.push_log(&id, "ready (manual)")?;
            }
        }
        Ok(())
    }

    /// Starts a READY step. Manual steps run even when the AI runtime is stopped or missing (§7.5, AC-19).
    pub fn start_step(&mut self, step_id: &str, runtime: AiRuntimeState) -> Result<()> {
        self.ensure_active()?;
        let step = self.step(step_id)?.clone();
        if !self.deps_completed(&step) {
            return Err(CreativeError::new("CREATIVE_STEP_DEPS", format!("step '{step_id}' still waits for dependencies")));
        }
        if self.deps_failed(&step) {
            return Err(CreativeError::new("CREATIVE_STEP_DEPS", format!("step '{step_id}' is blocked by a failed dependency")));
        }
        if step.mode.uses_ai_machine(runtime) {
            if !runtime.allows_ai() {
                return Err(CreativeError::new("CREATIVE_AI_RUNTIME", format!("AI step '{step_id}' needs the runtime, which is {}", runtime.name())));
            }
            self.step_mut(step_id)?.transition_ai(AiStepState::Running)?;
            self.step_mut(step_id)?.ran_as_ai = true;
        } else {
            if matches!(step.mode, ExecutionMode::AiAssisted) {
                return Err(CreativeError::new("CREATIVE_AI_RUNTIME", format!("AI step '{step_id}' needs the runtime, which is {}", runtime.name())));
            }
            self.step_mut(step_id)?.transition_manual(ManualStepState::Running)?;
            self.step_mut(step_id)?.ran_as_ai = false;
        }
        self.push_log(step_id, "running")
    }

    /// Completes a running step. AI/hybrid-with-runtime go through VALIDATING; manual skips it.
    pub fn complete_step(&mut self, step_id: &str, runtime: AiRuntimeState) -> Result<()> {
        self.ensure_active()?;
        let step = self.step(step_id)?.clone();
        if step.ran_as_ai {
            if step.state == StepState::Running {
                self.step_mut(step_id)?.transition_ai(AiStepState::Validating)?;
            }
            self.step_mut(step_id)?.transition_ai(AiStepState::Completed)?;
        } else {
            self.step_mut(step_id)?.transition_manual(ManualStepState::Completed)?;
        }
        self.push_log(step_id, "completed")?;
        self.refresh_ready(runtime)
    }

    pub fn fail_step(&mut self, step_id: &str, reason: &str, runtime: AiRuntimeState) -> Result<()> {
        self.ensure_active()?;
        let step = self.step(step_id)?.clone();
        if !step.ran_as_ai {
            return Err(CreativeError::new("CREATIVE_STEP_TRANSITION", "a manual step is cancelled or completed, it does not enter FAILED"));
        }
        {
            let s = self.step_mut(step_id)?;
            s.transition_ai(AiStepState::Failed)?;
            s.error = Some(reason.to_string());
        }
        self.push_log(step_id, format!("failed: {reason}"))?;
        self.refresh_ready(runtime)
    }

    pub fn retry_step(&mut self, step_id: &str, runtime: AiRuntimeState) -> Result<()> {
        let _ = runtime;
        self.ensure_active()?;
        {
            let s = self.step_mut(step_id)?;
            s.transition_ai(AiStepState::RetryPending)?;
            s.transition_ai(AiStepState::Ready)?;
            s.error = None;
        }
        self.push_log(step_id, "retry pending -> ready")
    }

    /// Kill Switch / user cancel: every non-terminal step becomes CANCELLED (AC-14).
    pub fn cancel(&mut self, runtime: AiRuntimeState) -> Result<()> {
        let _ = runtime;
        self.cancelled = true;
        let ids: Vec<String> = self.steps.iter().filter(|s| !s.state.is_terminal()).map(|s| s.id.clone()).collect();
        for id in ids {
            let step = self.step(&id)?.clone();
            if step.ran_as_ai || matches!(step.state, StepState::Validating | StepState::Blocked | StepState::Failed | StepState::RetryPending) {
                self.step_mut(&id)?.transition_ai(AiStepState::Cancelled)?;
            } else if matches!(step.state, StepState::Pending | StepState::Ready | StepState::Running) {
                self.step_mut(&id)?.transition_manual(ManualStepState::Cancelled)?;
            }
            self.push_log(&id, "cancelled")?;
        }
        Ok(())
    }

    pub fn pause(&mut self) -> Result<()> {
        if self.cancelled {
            return Err(CreativeError::new("CREATIVE_EXEC_CANCELLED", "a cancelled execution cannot pause"));
        }
        self.paused = true;
        self.push_log("-", "paused")
    }

    /// Continues a paused execution from the last completed steps (AC-14).
    pub fn resume(&mut self, runtime: AiRuntimeState) -> Result<()> {
        if self.cancelled {
            return Err(CreativeError::new("CREATIVE_EXEC_CANCELLED", "a cancelled execution cannot resume"));
        }
        self.paused = false;
        self.push_log("-", "resumed")?;
        self.refresh_ready(runtime)
    }

    fn ensure_active(&self) -> Result<()> {
        if self.cancelled {
            return Err(CreativeError::new("CREATIVE_EXEC_CANCELLED", "the execution is cancelled"));
        }
        if self.paused {
            return Err(CreativeError::new("CREATIVE_EXEC_PAUSED", "the execution is paused"));
        }
        Ok(())
    }
}
