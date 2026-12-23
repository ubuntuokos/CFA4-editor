//! P0 acceptance tests for CFA4-CREATIVE-AI-WORKFLOW-001 (AC-01–AC-07, AC-11, AC-13, AC-14, AC-19, AC-20).

use cfa4_creative_workflow::{
    AgentRole, AiRuntimeState, AiStepState, CanvasObjectKind, CreativeAgent, CreativeEngine, CreativeProject, CreativeWorkflow, ExecutionMode, HumanGesture,
    ManualStepState, MutationProposal, ProjectState, SkillOrigin, SkillState, SkillVersion, StepState, WorkflowStep, topological_order,
};

fn gesture() -> HumanGesture {
    HumanGesture::from_gui_user("istvan").expect("gesture")
}

#[test]
fn ac01_create_creative_project() {
    let engine = CreativeEngine::create_project("proj-1", "Pilot", "short film").expect("create");
    assert_eq!(engine.project.state, ProjectState::Draft);
    assert_eq!(engine.project.title, "Pilot");
    engine.audit.verify().expect("audit");
}

#[test]
fn project_state_machine_rejects_invalid_hops() {
    let mut p = CreativeProject::create("p", "T", "g").unwrap();
    assert!(p.transition(ProjectState::Approved).is_err());
    p.transition(ProjectState::Planning).unwrap();
    p.transition(ProjectState::Review).unwrap();
    p.transition(ProjectState::Approved).unwrap();
    p.transition(ProjectState::InProgress).unwrap();
    p.pause().unwrap();
    assert_eq!(p.state, ProjectState::Paused);
    p.resume().unwrap();
    assert_eq!(p.state, ProjectState::InProgress);
    p.transition(ProjectState::Validation).unwrap();
    p.transition(ProjectState::Completed).unwrap();
    p.transition(ProjectState::Archived).unwrap();
    assert!(p.transition(ProjectState::Draft).is_err());
}

#[test]
fn ai_step_machine_and_manual_machine() {
    assert!(AiStepState::Pending.can_become(AiStepState::Ready));
    assert!(!AiStepState::Pending.can_become(AiStepState::Completed));
    assert!(ManualStepState::Running.can_become(ManualStepState::Completed));
    assert!(!ManualStepState::Running.can_become(ManualStepState::Ready));
}

#[test]
fn ac02_dag_order_and_cycle_block() {
    let mut wf = CreativeWorkflow::new("wf", "flow").unwrap();
    wf.add_step(WorkflowStep::new("a", "A", ExecutionMode::Manual).unwrap()).unwrap();
    let mut b = WorkflowStep::new("b", "B", ExecutionMode::AiAssisted).unwrap();
    b.depends_on.push("a".into());
    wf.add_step(b).unwrap();
    assert_eq!(wf.schedule().unwrap(), vec!["a".to_string(), "b".to_string()]);

    let mut cycle = wf.clone();
    cycle.steps[0].depends_on.push("b".into());
    assert_eq!(topological_order(&cycle.steps).unwrap_err().code, "CREATIVE_DAG_CYCLE");

    let mut self_dep = WorkflowStep::new("c", "C", ExecutionMode::Manual).unwrap();
    self_dep.depends_on.push("c".into());
    assert!(wf.add_step(self_dep).is_err());
}

#[test]
fn ac02_dependent_steps_wait() {
    let mut engine = CreativeEngine::create_project("proj-2", "Dag", "g").unwrap();
    engine.set_runtime(AiRuntimeState::Available);
    engine.add_step(WorkflowStep::new("a", "A", ExecutionMode::Manual).unwrap()).unwrap();
    let mut b = WorkflowStep::new("b", "B", ExecutionMode::Manual).unwrap();
    b.depends_on.push("a".into());
    engine.add_step(b).unwrap();
    engine.start_execution("ex-1").unwrap();
    let exec = engine.execution.as_ref().unwrap();
    assert_eq!(exec.step("a").unwrap().state, StepState::Ready);
    assert_eq!(exec.step("b").unwrap().state, StepState::Pending);
    assert!(engine.start_step("b").is_err());
    engine.start_step("a").unwrap();
    engine.complete_step("a").unwrap();
    engine.start_step("b").unwrap();
    engine.complete_step("b").unwrap();
    assert_eq!(engine.execution.as_ref().unwrap().step("b").unwrap().state, StepState::Completed);
}

#[test]
fn manual_step_runs_with_runtime_stopped_or_missing() {
    for runtime in [AiRuntimeState::Stopped, AiRuntimeState::Missing, AiRuntimeState::Offline] {
        let mut engine = CreativeEngine::create_project("proj-m", "Manual", "g").unwrap();
        engine.set_runtime(runtime);
        engine.add_step(WorkflowStep::new("cut", "Cut", ExecutionMode::Manual).unwrap()).unwrap();
        engine.start_execution("ex-m").unwrap();
        engine.start_step("cut").unwrap();
        engine.complete_step("cut").unwrap();
        let step = engine.execution.as_ref().unwrap().step("cut").unwrap();
        assert_eq!(step.state, StepState::Completed);
        assert!(!step.ran_as_ai);
        assert!(!step.log.iter().any(|l| l.contains("VALIDATING")));
    }
}

#[test]
fn ai_step_blocked_when_runtime_stopped() {
    let mut engine = CreativeEngine::create_project("proj-ai", "Ai", "g").unwrap();
    engine.set_runtime(AiRuntimeState::Stopped);
    engine.add_step(WorkflowStep::new("gen", "Gen", ExecutionMode::AiAssisted).unwrap()).unwrap();
    engine.start_execution("ex-ai").unwrap();
    assert_eq!(engine.execution.as_ref().unwrap().step("gen").unwrap().state, StepState::Blocked);
    assert!(engine.start_step("gen").is_err());
}

#[test]
fn ac19_hybrid_manual_and_ai_in_one_project() {
    let mut engine = CreativeEngine::create_project("proj-h", "Hybrid", "g").unwrap();
    engine.set_runtime(AiRuntimeState::Available);
    engine.add_step(WorkflowStep::new("edit", "Edit", ExecutionMode::Manual).unwrap()).unwrap();
    let mut gen_step = WorkflowStep::new("gen", "Gen", ExecutionMode::AiAssisted).unwrap();
    gen_step.depends_on.push("edit".into());
    engine.add_step(gen_step).unwrap();
    engine.add_step(WorkflowStep::new("mix", "Mix", ExecutionMode::Hybrid).unwrap()).unwrap();
    engine.start_execution("ex-h").unwrap();
    engine.start_step("edit").unwrap();
    engine.complete_step("edit").unwrap();
    engine.start_step("gen").unwrap();
    engine.complete_step("gen").unwrap();
    engine.start_step("mix").unwrap();
    engine.complete_step("mix").unwrap();
    let exec = engine.execution.as_ref().unwrap();
    assert_eq!(exec.step("edit").unwrap().state, StepState::Completed);
    assert_eq!(exec.step("gen").unwrap().state, StepState::Completed);
    assert_eq!(exec.step("mix").unwrap().state, StepState::Completed);
    assert!(exec.step("gen").unwrap().ran_as_ai);
    assert!(!exec.step("edit").unwrap().ran_as_ai);
}

#[test]
fn ac19_hybrid_falls_back_to_manual_when_runtime_stopped() {
    let mut engine = CreativeEngine::create_project("proj-hf", "HybridFall", "g").unwrap();
    engine.set_runtime(AiRuntimeState::Stopped);
    engine.add_step(WorkflowStep::new("mix", "Mix", ExecutionMode::Hybrid).unwrap()).unwrap();
    engine.start_execution("ex-hf").unwrap();
    engine.start_step("mix").unwrap();
    engine.complete_step("mix").unwrap();
    let step = engine.execution.as_ref().unwrap().step("mix").unwrap();
    assert_eq!(step.state, StepState::Completed);
    assert!(!step.ran_as_ai);
}

#[test]
fn ac03_agents_are_isolated_and_cannot_write() {
    assert_eq!(AgentRole::ALL.len(), 10);
    let writer = CreativeAgent::new(AgentRole::Screenwriter);
    assert!(MutationProposal::new("p1", AgentRole::Screenwriter, "ch-1", CanvasObjectKind::Character, "no", "x", false).is_err());
    let proposal = MutationProposal::new("p2", AgentRole::Screenwriter, "sc-1", CanvasObjectKind::Script, "draft", "INT. ROOM", false).unwrap();
    assert!(writer.propose(proposal).is_ok());
    let engine = CreativeEngine::create_project("proj-a", "Agents", "g").unwrap();
    assert_eq!(engine.agent_write_project(&writer).unwrap_err().code, "CREATIVE_AGENT_WRITE");
}

#[test]
fn ac03_ac13_critical_proposal_needs_human_approval() {
    let mut engine = CreativeEngine::create_project("proj-ap", "Approve", "g").unwrap();
    engine.canvas.insert("sc-1", CanvasObjectKind::Script, "old").unwrap();
    let proposal = MutationProposal::new("p3", AgentRole::Screenwriter, "sc-1", CanvasObjectKind::Script, "rewrite", "NEW", true).unwrap();
    assert_eq!(engine.apply_proposal(&proposal, None, false).unwrap_err().code, "CREATIVE_APPROVAL_REQUIRED");
    assert!(engine.agent_approve("sc-1", 1).is_err());
    engine.apply_proposal(&proposal, Some(&gesture()), true).unwrap();
    assert_eq!(engine.canvas.get("sc-1").unwrap().current_version().unwrap().payload, "NEW");
    engine.audit.verify().unwrap();
    assert!(!engine.ledger.log().is_empty());
}

#[test]
fn ac04_ac05_skill_review_and_untrusted_block() {
    let mut engine = CreativeEngine::create_project("proj-s", "Skills", "g").unwrap();
    let trusted = SkillVersion::new("skill-ok", 1, "Board", "d", "p", "GPL-3.0-or-later", SkillOrigin::User, "body").unwrap();
    engine.import_skill(trusted).unwrap();
    engine.review_skill("skill-ok", 1).unwrap();
    assert_eq!(engine.skills.get("skill-ok", 1).unwrap().state, SkillState::Approved);
    assert_eq!(engine.run_skill("skill-ok", 1, false, false).unwrap_err().code, "CREATIVE_SKILL_BLOCKED");
    engine.make_skill_available("skill-ok", 1, &gesture()).unwrap();
    engine.run_skill("skill-ok", 1, false, false).unwrap();
    assert_eq!(engine.run_skill("skill-ok", 1, true, false).unwrap_err().code, "CREATIVE_SKILL_FS");
    assert_eq!(engine.run_skill("skill-ok", 1, false, true).unwrap_err().code, "CREATIVE_SKILL_NET");

    let unknown = SkillVersion::new("skill-bad", 1, "X", "d", "p", "unknown", SkillOrigin::Unknown, "body").unwrap();
    engine.import_skill(unknown).unwrap();
    engine.review_skill("skill-bad", 1).unwrap();
    assert_eq!(engine.skills.get("skill-bad", 1).unwrap().state, SkillState::Rejected);
    assert_eq!(engine.run_skill("skill-bad", 1, false, false).unwrap_err().code, "CREATIVE_SKILL_BLOCKED");

    let external = SkillVersion::new("skill-ext", 1, "E", "d", "p", "MIT", SkillOrigin::External, "body").unwrap();
    engine.import_skill(external).unwrap();
    engine.review_skill("skill-ext", 1).unwrap();
    assert_eq!(engine.skills.get("skill-ext", 1).unwrap().state, SkillState::Quarantined);
    assert!(engine.run_skill("skill-ext", 1, false, false).is_err());
}

#[test]
fn skill_invalid_transition_rejected() {
    let mut v = SkillVersion::new("s", 1, "n", "d", "p", "MIT", SkillOrigin::User, "b").unwrap();
    assert!(v.transition(SkillState::Available).is_err());
}

#[test]
fn ac06_ac07_ac11_targeted_canvas_edit_preview_undo() {
    let mut engine = CreativeEngine::create_project("proj-c", "Canvas", "g").unwrap();
    engine.canvas.insert("char-1", CanvasObjectKind::Character, "coat:red").unwrap();
    engine.canvas.insert("frame-1", CanvasObjectKind::StoryboardFrame, "frame-a").unwrap();
    engine.canvas.insert("frame-2", CanvasObjectKind::StoryboardFrame, "frame-b").unwrap();
    engine.canvas.insert("shot-9", CanvasObjectKind::Shot, "unrelated").unwrap();
    engine.canvas.link("char-1", "frame-1").unwrap();
    engine.canvas.link("frame-1", "frame-2").unwrap();

    let original = engine.canvas.version_hash("char-1", 1).unwrap().to_string();
    let preview = engine.preview_impact("char-1", "coat:blue").unwrap();
    assert_eq!(preview.affected, vec!["frame-1".to_string(), "frame-2".to_string()]);
    assert!(!preview.affected.iter().any(|id| id == "shot-9"));
    assert_eq!(engine.canvas.get("frame-1").unwrap().current_version().unwrap().payload, "frame-a");

    engine.apply_targeted("char-1", "coat:blue", None, false, false).unwrap();
    assert_eq!(engine.canvas.get("char-1").unwrap().current, 2);
    assert_eq!(engine.canvas.version_hash("char-1", 1).unwrap(), original);
    assert_eq!(engine.canvas.get("frame-1").unwrap().current_version().unwrap().payload, "frame-a");
    assert_eq!(engine.canvas.get("shot-9").unwrap().current, 1);

    engine.undo_canvas().unwrap();
    assert_eq!(engine.canvas.get("char-1").unwrap().current, 1);
    assert_eq!(engine.canvas.get("char-1").unwrap().current_version().unwrap().payload, "coat:red");
}

#[test]
fn ac14_kill_switch_and_resume() {
    let mut engine = CreativeEngine::create_project("proj-k", "Kill", "g").unwrap();
    engine.set_runtime(AiRuntimeState::Available);
    engine.add_step(WorkflowStep::new("a", "A", ExecutionMode::Manual).unwrap()).unwrap();
    engine.add_step(WorkflowStep::new("b", "B", ExecutionMode::Manual).unwrap()).unwrap();
    engine.start_execution("ex-k").unwrap();
    engine.start_step("a").unwrap();
    engine.pause_execution().unwrap();
    assert!(engine.start_step("b").is_err());
    engine.resume_execution().unwrap();
    engine.complete_step("a").unwrap();
    engine.submit_generation_job("job-1", 1).unwrap();
    engine.kill_switch(2).unwrap();
    let exec = engine.execution.as_ref().unwrap();
    assert!(exec.cancelled);
    assert_eq!(exec.step("b").unwrap().state, StepState::Cancelled);
    assert!(engine.queue.get("job-1").unwrap().state.is_terminal() || engine.queue.get("job-1").unwrap().state == cfa4_tasks::State::Cancelled);
}

#[test]
fn ac20_no_model_download_or_license_by_agent() {
    let engine = CreativeEngine::create_project("proj-l", "Lic", "g").unwrap();
    assert_eq!(engine.request_model_download("agent").unwrap_err().code, "CREATIVE_MODEL_DOWNLOAD");
    assert_eq!(engine.accept_model_license(None).unwrap_err().code, "CREATIVE_MODEL_LICENSE");
    assert!(engine.accept_model_license(Some(&gesture())).is_err());
}

#[test]
fn approve_project_only_with_human_gesture() {
    let mut engine = CreativeEngine::create_project("proj-ok", "Ok", "g").unwrap();
    engine.approve_project(&gesture(), true).unwrap();
    assert_eq!(engine.project.state, ProjectState::Approved);
    engine.audit.verify().unwrap();
}

#[test]
fn snapshot_roundtrip_keeps_canvas_and_skills() {
    let mut engine = CreativeEngine::create_project("proj-s", "Snap", "g").unwrap();
    engine.canvas.insert("frame-1", CanvasObjectKind::StoryboardFrame, "wide").unwrap();
    engine.canvas.apply_targeted("frame-1", "close").unwrap();
    let snap = engine.snapshot();
    let restored = CreativeEngine::restore(snap).unwrap();
    assert_eq!(restored.project.id, "proj-s");
    assert_eq!(restored.canvas.get("frame-1").unwrap().current, 2);
    restored.audit.verify().unwrap();
}
