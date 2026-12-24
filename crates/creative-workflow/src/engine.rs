//! Creative Workflow Engine facade: the only writer of project state (AC-03, AC-13, AC-20).

use cfa4_approval::{Actor, ApprovalLedger, ApprovalStatus};
use cfa4_gate::Production;
use cfa4_tasks::{Class, MissedStart, NewTask, Priority, Queue, QueueConfig, Request, StartMode};
use serde_json::json;

use crate::agents::{CreativeAgent, MutationProposal};
use crate::audit_chain::AuditChain;
use crate::canvas::{Canvas, CanvasObjectKind, ImpactPreview};
use crate::error::{CreativeError, Result};
use crate::project::{CreativeProject, ProjectState};
use crate::runtime::AiRuntimeState;
use crate::skills::{DefaultSkillEvaluator, DefaultSkillSpector, SkillRegistry, SkillVersion};
use crate::step::WorkflowStep;
use crate::workflow::{CreativeWorkflow, WorkflowExecution};

/// Proof that a person acted in the GUI. Agents, skills and automation cannot mint this (R5.12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HumanGesture {
    user: String,
}

impl HumanGesture {
    /// Only the GUI user-gesture path should call this.
    pub fn from_gui_user(user: impl Into<String>) -> Result<Self> {
        let user = user.into();
        if user.is_empty() {
            return Err(CreativeError::new("CREATIVE_HUMAN", "a human gesture needs a user id"));
        }
        Ok(Self { user })
    }

    pub fn user(&self) -> &str {
        &self.user
    }
}

/// In-process P0 engine. No UI, no database, no model download.
pub struct CreativeEngine {
    pub project: CreativeProject,
    pub workflow: CreativeWorkflow,
    pub execution: Option<WorkflowExecution>,
    pub canvas: Canvas,
    pub skills: SkillRegistry,
    pub ledger: ApprovalLedger,
    pub audit: AuditChain,
    pub queue: Queue,
    pub production: Production,
    pub runtime: AiRuntimeState,
    pub proposals: Vec<MutationProposal>,
    next_proposal: u32,
}

impl CreativeEngine {
    /// Creates a creative project and its empty canvas root (AC-01).
    pub fn create_project(id: &str, title: &str, goal: &str) -> Result<Self> {
        let project = CreativeProject::create(id, title, goal)?;
        let mut canvas = Canvas::new();
        canvas.insert(id, CanvasObjectKind::Project, title)?;
        let mut engine = Self {
            project,
            workflow: CreativeWorkflow::new(&format!("{id}-wf"), title)?,
            execution: None,
            canvas,
            skills: SkillRegistry::new(),
            ledger: ApprovalLedger::new(),
            audit: AuditChain::new(),
            queue: Queue::new(QueueConfig::default()),
            production: Production::new(),
            runtime: AiRuntimeState::Stopped,
            proposals: Vec::new(),
            next_proposal: 1,
        };
        engine.audit.append("creative.project.created", "user", id, json!({ "title": title }))?;
        Ok(engine)
    }

    pub fn set_runtime(&mut self, state: AiRuntimeState) {
        self.runtime = state;
    }

    pub fn add_step(&mut self, step: WorkflowStep) -> Result<()> {
        self.workflow.add_step(step)
    }

    pub fn start_execution(&mut self, execution_id: &str) -> Result<()> {
        let mut exec = WorkflowExecution::start(execution_id, &self.project.id, &self.workflow)?;
        exec.refresh_ready(self.runtime)?;
        self.execution = Some(exec);
        self.audit.append("creative.execution.started", "user", execution_id, json!({ "runtime": self.runtime.name() }))?;
        Ok(())
    }

    fn execution_mut(&mut self) -> Result<&mut WorkflowExecution> {
        self.execution.as_mut().ok_or_else(|| CreativeError::new("CREATIVE_EXEC_MISSING", "no execution is running"))
    }

    pub fn start_step(&mut self, step_id: &str) -> Result<()> {
        let runtime = self.runtime;
        self.execution_mut()?.start_step(step_id, runtime)?;
        self.audit.append("creative.step.started", "engine", step_id, json!({ "runtime": runtime.name() }))?;
        Ok(())
    }

    pub fn complete_step(&mut self, step_id: &str) -> Result<()> {
        let runtime = self.runtime;
        self.execution_mut()?.complete_step(step_id, runtime)?;
        self.audit.append("creative.step.completed", "engine", step_id, json!({}))?;
        Ok(())
    }

    /// Kill Switch for creative work: cancel the execution and queued generation jobs (AC-14).
    pub fn kill_switch(&mut self, now_ms: u64) -> Result<()> {
        let runtime = self.runtime;
        if let Some(exec) = self.execution.as_mut() {
            exec.cancel(runtime)?;
        }
        let ids: Vec<(String, u64)> = self.queue.tasks().iter().filter(|t| !t.state.is_terminal()).map(|t| (t.id.clone(), t.version)).collect();
        for (id, version) in ids {
            let _ = self.queue.cancel(&id, version, now_ms);
        }
        self.audit.append("creative.kill_switch", "user", &self.project.id, json!({}))?;
        Ok(())
    }

    pub fn pause_execution(&mut self) -> Result<()> {
        self.execution_mut()?.pause()?;
        if self.project.state.can_become(ProjectState::Paused) {
            self.project.pause()?;
        }
        self.audit.append("creative.execution.paused", "user", &self.project.id, json!({}))?;
        Ok(())
    }

    pub fn resume_execution(&mut self) -> Result<()> {
        let runtime = self.runtime;
        self.execution_mut()?.resume(runtime)?;
        if self.project.state == ProjectState::Paused {
            self.project.resume()?;
        }
        self.audit.append("creative.execution.resumed", "user", &self.project.id, json!({}))?;
        Ok(())
    }

    /// Agent entry: returns the proposal unchanged after role checks. Does not write the project.
    pub fn accept_proposal(&self, agent: &CreativeAgent, proposal: MutationProposal) -> Result<MutationProposal> {
        agent.propose(proposal)
    }

    /// Records a validated proposal for the approval gate. The project is not written.
    pub fn submit_proposal(&mut self, agent: &CreativeAgent, proposal: MutationProposal) -> Result<MutationProposal> {
        let accepted = self.accept_proposal(agent, proposal)?;
        if self.proposals.iter().any(|p| p.id == accepted.id) {
            return Err(CreativeError::new("CREATIVE_PROPOSAL_DUP", format!("proposal '{}' already exists", accepted.id)));
        }
        if self.proposals.len() >= 256 {
            return Err(CreativeError::new("CREATIVE_PROPOSAL_LIMIT", "too many pending proposals"));
        }
        self.audit.append("creative.proposal.submitted", accepted.role.name(), &accepted.target_id, json!({ "proposal": accepted.id }))?;
        self.proposals.push(accepted.clone());
        Ok(accepted)
    }

    pub fn list_proposals(&self) -> &[MutationProposal] {
        &self.proposals
    }

    /// Approves and applies a pending proposal. Critical changes need a human gesture.
    pub fn approve_proposal(&mut self, proposal_id: &str, gesture: Option<&HumanGesture>, confirmed: bool) -> Result<()> {
        let Some(index) = self.proposals.iter().position(|p| p.id == proposal_id) else {
            return Err(CreativeError::new("CREATIVE_PROPOSAL_MISSING", format!("no proposal '{proposal_id}'")));
        };
        let proposal = self.proposals.get(index).cloned().ok_or_else(|| CreativeError::new("CREATIVE_PROPOSAL_MISSING", "proposal vanished"))?;
        self.apply_proposal(&proposal, gesture, confirmed)?;
        self.proposals.retain(|p| p.id != proposal_id);
        Ok(())
    }

    /// Applies a previously accepted proposal. Critical changes need a human gesture and the approval ledger.
    pub fn apply_proposal(&mut self, proposal: &MutationProposal, gesture: Option<&HumanGesture>, confirmed: bool) -> Result<()> {
        let (kind, version, hash) = {
            let object = self.canvas.get(&proposal.target_id)?;
            (object.kind, object.current, object.current_version()?.content_hash.clone())
        };
        if kind != proposal.target_kind {
            return Err(CreativeError::new("CREATIVE_PROPOSAL_KIND", "the proposal kind does not match the canvas object"));
        }
        if proposal.critical {
            let Some(human) = gesture else {
                return Err(CreativeError::new("CREATIVE_APPROVAL_REQUIRED", "a critical change needs a human gesture"));
            };
            self.approve_artifact(&proposal.target_id, version, &hash, human, true, confirmed)?;
        }
        self.canvas.apply_targeted(&proposal.target_id, &proposal.patch)?;
        self.audit.append(
            "creative.proposal.applied",
            proposal.role.name(),
            &proposal.target_id,
            json!({ "proposal": proposal.id, "critical": proposal.critical }),
        )?;
        Ok(())
    }

    /// Direct agent write is refused (AC-03).
    pub fn agent_write_project(&self, _agent: &CreativeAgent) -> Result<()> {
        Err(CreativeError::new("CREATIVE_AGENT_WRITE", "agents cannot modify project state"))
    }

    pub fn preview_impact(&self, object_id: &str, plan: &str) -> Result<ImpactPreview> {
        self.canvas.impact_preview(object_id, plan)
    }

    pub fn apply_targeted(&mut self, object_id: &str, payload: &str, gesture: Option<&HumanGesture>, critical: bool, confirmed: bool) -> Result<ImpactPreview> {
        let preview = self.canvas.impact_preview(object_id, payload)?;
        if critical {
            let Some(human) = gesture else {
                return Err(CreativeError::new("CREATIVE_APPROVAL_REQUIRED", "a critical canvas change needs a human gesture"));
            };
            let (version, hash) = {
                let obj = self.canvas.get(object_id)?;
                (obj.current, obj.current_version()?.content_hash.clone())
            };
            self.approve_artifact(object_id, version, &hash, human, true, confirmed)?;
        }
        self.canvas.apply_targeted(object_id, payload)?;
        self.audit.append("creative.canvas.updated", "user", object_id, json!({ "affected": preview.affected.len() as u64 }))?;
        Ok(preview)
    }

    pub fn undo_canvas(&mut self) -> Result<String> {
        let id = self.canvas.undo()?;
        self.audit.append("creative.canvas.undo", "user", &id, json!({}))?;
        Ok(id)
    }

    pub fn import_skill(&mut self, version: SkillVersion) -> Result<()> {
        let id = version.skill_id.clone();
        self.skills.import(version)?;
        self.audit.append("creative.skill.imported", "user", &id, json!({}))?;
        Ok(())
    }

    pub fn review_skill(&mut self, id: &str, version: u32) -> Result<()> {
        let state = self.skills.review(id, version, &DefaultSkillSpector, &DefaultSkillEvaluator)?;
        self.audit.append("creative.skill.reviewed", "engine", id, json!({ "state": state.name() }))?;
        Ok(())
    }

    pub fn make_skill_available(&mut self, id: &str, version: u32, gesture: &HumanGesture) -> Result<()> {
        let _ = gesture;
        self.skills.make_available(id, version)?;
        self.audit.append("creative.skill.available", gesture.user(), id, json!({}))?;
        Ok(())
    }

    pub fn run_skill(&mut self, id: &str, version: u32, want_fs: bool, want_net: bool) -> Result<()> {
        self.skills.authorize_run(id, version, want_fs, want_net)?;
        self.audit.append("creative.skill.run", "engine", id, json!({ "fs": want_fs, "net": want_net }))?;
        Ok(())
    }

    /// Project approval: only a person, through the shared ledger.
    pub fn approve_project(&mut self, gesture: &HumanGesture, confirmed: bool) -> Result<()> {
        let hash = self.canvas.get(&self.project.id)?.current_version()?.content_hash.clone();
        let project_id = self.project.id.clone();
        let revision = self.project.revision;
        self.approve_artifact(&project_id, revision, &hash, gesture, true, confirmed)?;
        if self.project.state == ProjectState::Draft {
            self.project.transition(ProjectState::Planning)?;
        }
        if self.project.state == ProjectState::Planning {
            self.project.transition(ProjectState::Review)?;
        }
        if self.project.state == ProjectState::Review {
            self.project.transition(ProjectState::Approved)?;
        }
        self.audit.append("creative.project.approved", gesture.user(), &self.project.id, json!({}))?;
        Ok(())
    }

    fn approve_artifact(&mut self, artifact: &str, version: u32, hash: &str, gesture: &HumanGesture, critical: bool, confirmed: bool) -> Result<()> {
        if self.ledger.status(artifact, version).is_none() {
            self.ledger.register(artifact, version, hash).map_err(|e| CreativeError::new(e.code, e.message))?;
        }
        if self.ledger.status(artifact, version) == Some(ApprovalStatus::Draft) {
            self.ledger
                .transition(artifact, version, ApprovalStatus::PendingReview, Actor::User(gesture.user.clone()), critical, false, "review")
                .map_err(|e| CreativeError::new(e.code, e.message))?;
        }
        self.ledger
            .transition(artifact, version, ApprovalStatus::Approved, Actor::User(gesture.user.clone()), critical, confirmed, "approved")
            .map_err(|e| CreativeError::new(e.code, e.message))?;
        let _token = self.ledger.approved(artifact, version).ok_or_else(|| CreativeError::new("CREATIVE_APPROVAL_REQUIRED", "approval token missing"))?;
        Ok(())
    }

    /// Agents cannot approve (ledger rule + this gate).
    pub fn agent_approve(&mut self, artifact: &str, version: u32) -> Result<()> {
        let _ = (artifact, version);
        Err(CreativeError::new("CREATIVE_APPROVAL_AGENT", "only a person approves"))
    }

    /// Submits a generation job onto the shared `cfa4-tasks` queue. Manual work never calls this.
    pub fn submit_generation_job(&mut self, job_id: &str, now_ms: u64) -> Result<()> {
        if !self.runtime.allows_ai() {
            return Err(CreativeError::new("CREATIVE_AI_RUNTIME", "generation needs the AI runtime"));
        }
        let task = NewTask {
            id: job_id.to_string(),
            request: Request { class: Class::Background, ram_bytes: 0, cpu_milli: 0, gpu: None },
            priority: Priority::Normal,
            start: StartMode::WhenResources,
            missed: MissedStart::AskUser,
            resumable: true,
            time_zone: None,
        };
        self.queue.submit(task, now_ms).map_err(|e| CreativeError::new("CREATIVE_TASK", format!("{e:?}")))?;
        self.audit.append("creative.generation.queued", "engine", job_id, json!({}))?;
        Ok(())
    }

    /// AC-20: agents and skills cannot download a model.
    pub fn request_model_download(&self, actor: &str) -> Result<()> {
        Err(CreativeError::new("CREATIVE_MODEL_DOWNLOAD", format!("{actor} cannot download a model; the user starts every download")))
    }

    /// AC-20: licence acceptance is human_only.
    pub fn accept_model_license(&self, gesture: Option<&HumanGesture>) -> Result<()> {
        match gesture {
            Some(_) => Err(CreativeError::new(
                "CREATIVE_MODEL_LICENSE",
                "P0 core records the human_only rule; licence acceptance stays on the Model Manager / aiRuntime path",
            )),
            None => Err(CreativeError::new("CREATIVE_MODEL_LICENSE", "licence acceptance is human_only")),
        }
    }

    pub fn next_proposal_id(&mut self) -> String {
        let id = format!("prop-{}", self.next_proposal);
        self.next_proposal = self.next_proposal.saturating_add(1);
        id
    }

    /// Durable snapshot for persistence. The approval ledger and task queue stay in their own stores.
    pub fn snapshot(&self) -> crate::snapshot::CreativeSnapshot {
        crate::snapshot::CreativeSnapshot {
            project: self.project.clone(),
            workflow: self.workflow.clone(),
            execution: self.execution.clone(),
            canvas: self.canvas.snapshot(),
            skills: self.skills.skills().to_vec(),
            proposals: self.proposals.clone(),
            audit: self.audit.events().to_vec(),
            runtime: self.runtime,
            next_proposal: self.next_proposal,
        }
    }

    /// Rebuilds an engine from a snapshot. Ledger and queue start empty; they are not a second store.
    pub fn restore(snapshot: crate::snapshot::CreativeSnapshot) -> Result<Self> {
        let canvas = Canvas::restore(snapshot.canvas)?;
        let skills = SkillRegistry::restore(snapshot.skills)?;
        let audit = AuditChain::restore(snapshot.audit)?;
        Ok(Self {
            project: snapshot.project,
            workflow: snapshot.workflow,
            execution: snapshot.execution,
            canvas,
            skills,
            ledger: ApprovalLedger::new(),
            audit,
            queue: Queue::new(QueueConfig::default()),
            production: Production::new(),
            runtime: snapshot.runtime,
            proposals: snapshot.proposals,
            next_proposal: snapshot.next_proposal.max(1),
        })
    }
}
