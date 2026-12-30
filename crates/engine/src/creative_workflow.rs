//! Creative Workflow engine commands (CFA4-CREATIVE-AI-WORKFLOW-001 P0 step 2).
//!
//! The Qt GUI, CLI, control channel and MCP reach the L2 `cfa4-creative-workflow` core only
//! through these ids. Manual steps run with the AI runtime stopped. Persistence snapshots are
//! produced here; the `story` schema lives in `cfa4-store` and is reached from `cfa4-cli serve`.
//! Approval, skill activation and model-licence acceptance are `human_only` (R5.12).

use std::collections::BTreeMap;

use cfa4_creative_workflow::{
    AgentRole, AiRuntimeState, CanvasObjectKind, CreativeAgent, CreativeEngine, CreativeSnapshot, ExecutionMode, HumanGesture, MutationProposal, ProjectState,
    SkillOrigin, SkillVersion, WorkflowStep,
};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// Session-local creative workspace. Editing never depends on PostgreSQL.
#[derive(Default)]
pub struct CreativeSession {
    pub active: Option<CreativeEngine>,
    pub saved: BTreeMap<String, CreativeSnapshot>,
}

fn other(e: cfa4_creative_workflow::CreativeError) -> EngineError {
    EngineError::Other(e.to_string())
}

fn need_engine(s: &mut Session) -> Result<&mut CreativeEngine> {
    s.creative.active.as_mut().ok_or_else(|| EngineError::Other("CREATIVE_NO_PROJECT: create a creative project first".into()))
}

fn need_engine_ref(s: &Session) -> Result<&CreativeEngine> {
    s.creative.active.as_ref().ok_or_else(|| EngineError::Other("CREATIVE_NO_PROJECT: create a creative project first".into()))
}

fn req_str<'a>(p: &'a Value, cmd: &str, key: &str) -> Result<&'a str> {
    str_p(p, key).ok_or_else(|| bad(cmd, format!("`{key}` must be a string")))
}

fn parse_mode(raw: &str) -> Result<ExecutionMode> {
    match raw {
        "MANUAL" | "Manual" | "manual" => Ok(ExecutionMode::Manual),
        "AI_ASSISTED" | "AiAssisted" | "ai" => Ok(ExecutionMode::AiAssisted),
        "HYBRID" | "Hybrid" | "hybrid" => Ok(ExecutionMode::Hybrid),
        _ => Err(EngineError::Other(format!("CREATIVE_MODE: unknown execution mode '{raw}'"))),
    }
}

fn parse_kind(raw: &str) -> Result<CanvasObjectKind> {
    match raw {
        "PROJECT" => Ok(CanvasObjectKind::Project),
        "SCRIPT" => Ok(CanvasObjectKind::Script),
        "SCENE" => Ok(CanvasObjectKind::Scene),
        "SHOT" => Ok(CanvasObjectKind::Shot),
        "STORYBOARD_FRAME" => Ok(CanvasObjectKind::StoryboardFrame),
        "CHARACTER" => Ok(CanvasObjectKind::Character),
        "LOCATION" => Ok(CanvasObjectKind::Location),
        "VISUAL_REFERENCE" => Ok(CanvasObjectKind::VisualReference),
        "GENERATED_IMAGE" => Ok(CanvasObjectKind::GeneratedImage),
        "GENERATED_VIDEO" => Ok(CanvasObjectKind::GeneratedVideo),
        "AUDIO_ASSET" => Ok(CanvasObjectKind::AudioAsset),
        "SKILL" => Ok(CanvasObjectKind::Skill),
        "GENERATION_JOB" => Ok(CanvasObjectKind::GenerationJob),
        _ => Err(EngineError::Other(format!("CREATIVE_CANVAS_KIND: unknown object kind '{raw}'"))),
    }
}

fn parse_role(raw: &str) -> Result<AgentRole> {
    AgentRole::ALL.into_iter().find(|r| r.name() == raw).ok_or_else(|| EngineError::Other(format!("CREATIVE_AGENT_ROLE: unknown role '{raw}'")))
}

fn parse_project_state(raw: &str) -> Result<ProjectState> {
    match raw {
        "DRAFT" => Ok(ProjectState::Draft),
        "PLANNING" => Ok(ProjectState::Planning),
        "REVIEW" => Ok(ProjectState::Review),
        "APPROVED" => Ok(ProjectState::Approved),
        "IN_PROGRESS" => Ok(ProjectState::InProgress),
        "VALIDATION" => Ok(ProjectState::Validation),
        "COMPLETED" => Ok(ProjectState::Completed),
        "PAUSED" => Ok(ProjectState::Paused),
        "FAILED" => Ok(ProjectState::Failed),
        "CANCELLED" => Ok(ProjectState::Cancelled),
        "ARCHIVED" => Ok(ProjectState::Archived),
        _ => Err(EngineError::Other(format!("CREATIVE_PROJECT_STATE: unknown state '{raw}'"))),
    }
}

fn parse_origin(raw: &str) -> Result<SkillOrigin> {
    match raw {
        "BUILTIN" => Ok(SkillOrigin::Builtin),
        "USER" => Ok(SkillOrigin::User),
        "EXTERNAL" => Ok(SkillOrigin::External),
        "UNKNOWN" => Ok(SkillOrigin::Unknown),
        _ => Err(EngineError::Other(format!("CREATIVE_SKILL_ORIGIN: unknown origin '{raw}'"))),
    }
}

fn runtime_from_status(status: &Value) -> AiRuntimeState {
    match status.get("state").and_then(Value::as_str) {
        Some("running") => AiRuntimeState::Available,
        Some("notInstalled") => AiRuntimeState::Missing,
        Some("unreachable") => AiRuntimeState::Offline,
        _ => AiRuntimeState::Stopped,
    }
}

fn sync_runtime(s: &mut Session) -> Result<()> {
    let status = crate::ai_runtime::commands()
        .into_iter()
        .find(|c| c.id == "aiRuntime.status")
        .map(|c| (c.run)(s, &json!({})))
        .transpose()?
        .unwrap_or(json!({"state": "stopped"}));
    if let Some(engine) = s.creative.active.as_mut() {
        engine.set_runtime(runtime_from_status(&status));
    }
    Ok(())
}

fn remember(s: &mut Session) {
    if let Some(engine) = s.creative.active.as_ref() {
        s.creative.saved.insert(engine.project.id.clone(), engine.snapshot());
    }
}

fn project_json(engine: &CreativeEngine) -> Value {
    json!({
        "id": engine.project.id,
        "title": engine.project.title,
        "goal": engine.project.goal,
        "state": engine.project.state.name(),
        "revision": engine.project.revision,
        "runtime": engine.runtime.name(),
    })
}

fn workflow_json(engine: &CreativeEngine) -> Value {
    let steps: Vec<Value> = engine
        .workflow
        .steps
        .iter()
        .map(|st| {
            json!({
                "id": st.id,
                "label": st.label,
                "mode": st.mode.name(),
                "state": st.state.name(),
                "dependsOn": st.depends_on,
                "requiresApproval": st.requires_approval,
                "skillId": st.skill_id,
            })
        })
        .collect();
    let execution = engine.execution.as_ref().map(|ex| {
        let esteps: Vec<Value> = ex
            .steps
            .iter()
            .map(|st| json!({"id": st.id, "label": st.label, "mode": st.mode.name(), "state": st.state.name(), "ranAsAi": st.ran_as_ai}))
            .collect();
        json!({
            "id": ex.id,
            "paused": ex.paused,
            "cancelled": ex.cancelled,
            "steps": esteps,
            "activeStep": ex.steps.iter().find(|st| matches!(st.state, cfa4_creative_workflow::StepState::Running | cfa4_creative_workflow::StepState::Validating)).map(|st| st.id.clone()),
            "waitingApproval": ex.steps.iter().filter(|st| st.requires_approval && !st.state.is_completed() && !st.state.is_terminal()).map(|st| st.id.clone()).collect::<Vec<_>>(),
        })
    });
    json!({
        "id": engine.workflow.id,
        "name": engine.workflow.name,
        "steps": steps,
        "execution": execution,
    })
}

fn canvas_json(engine: &CreativeEngine) -> Result<Value> {
    let snap = engine.canvas.snapshot();
    let objects: Vec<Value> = snap
        .objects
        .iter()
        .map(|o| {
            json!({
                "id": o.id,
                "kind": o.kind.name(),
                "current": o.current,
                "versions": o.versions.iter().map(|v| json!({"version": v.version, "hash": v.content_hash, "payload": v.payload})).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({
        "objects": objects,
        "edges": snap.edges.iter().map(|e| json!({"from": e.from, "to": e.to})).collect::<Vec<_>>(),
    }))
}

fn skills_json(engine: &CreativeEngine) -> Value {
    let rows: Vec<Value> = engine
        .skills
        .skills()
        .iter()
        .flat_map(|sk| {
            sk.versions.iter().map(|v| {
                let mut row = json!({
                    "id": v.skill_id,
                    "version": v.version,
                    "name": v.name,
                    "state": v.state.name(),
                    "origin": match v.origin {
                        SkillOrigin::Builtin => "BUILTIN",
                        SkillOrigin::User => "USER",
                        SkillOrigin::External => "EXTERNAL",
                        SkillOrigin::Unknown => "UNKNOWN",
                    },
                    "license": v.license,
                    "blocked": !v.state.executable(),
                    "hash": v.content_hash,
                });
                if !v.steps.is_empty() {
                    row["steps"] = json!(v.steps);
                }
                row
            })
        })
        .collect();
    json!({ "skills": rows })
}

fn create_project(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.project.create", "id")?;
    let title = req_str(p, "creative.project.create", "title")?;
    let goal = str_p(p, "goal").unwrap_or("");
    remember(s);
    let engine = CreativeEngine::create_project(id, title, goal).map_err(other)?;
    let out = project_json(&engine);
    s.creative.active = Some(engine);
    remember(s);
    Ok(out)
}

fn list_projects(s: &mut Session, _: &Value) -> Result<Value> {
    remember(s);
    let rows: Vec<Value> = s
        .creative
        .saved
        .values()
        .map(|snap| json!({"id": snap.project.id, "title": snap.project.title, "state": snap.project.state.name(), "revision": snap.project.revision}))
        .collect();
    Ok(json!({ "projects": rows, "active": s.creative.active.as_ref().map(|e| e.project.id.clone()) }))
}

fn load_project(s: &mut Session, p: &Value) -> Result<Value> {
    remember(s);
    if let Some(raw) = p.get("snapshot") {
        let snap: CreativeSnapshot = serde_json::from_value(raw.clone()).map_err(|e| bad("creative.project.load", e.to_string()))?;
        let engine = CreativeEngine::restore(snap).map_err(other)?;
        let out = project_json(&engine);
        s.creative.active = Some(engine);
        remember(s);
        return Ok(out);
    }
    let id = req_str(p, "creative.project.load", "id")?;
    let snap = s.creative.saved.get(id).cloned().ok_or_else(|| EngineError::Other(format!("CREATIVE_PROJECT_MISSING: no saved project '{id}'")))?;
    let engine = CreativeEngine::restore(snap).map_err(other)?;
    let out = project_json(&engine);
    s.creative.active = Some(engine);
    Ok(out)
}

fn project_state(s: &mut Session, _: &Value) -> Result<Value> {
    sync_runtime(s)?;
    match s.creative.active.as_ref() {
        Some(engine) => Ok(project_json(engine)),
        None => Ok(json!({ "id": null, "state": null })),
    }
}

fn transition_project(s: &mut Session, p: &Value) -> Result<Value> {
    let to = parse_project_state(req_str(p, "creative.project.transition", "state")?)?;
    if to == ProjectState::Approved {
        return Err(EngineError::Other("CREATIVE_APPROVAL_REQUIRED: project approval is human_only (creative.project.approve)".into()));
    }
    let engine = need_engine(s)?;
    engine.project.transition(to).map_err(other)?;
    remember(s);
    Ok(project_json(need_engine_ref(s)?))
}

fn approve_project(s: &mut Session, p: &Value) -> Result<Value> {
    let user = str_p(p, "user").unwrap_or("gui");
    let confirmed = bool_p(p, "confirmed").unwrap_or(false);
    let gesture = HumanGesture::from_gui_user(user).map_err(other)?;
    need_engine(s)?.approve_project(&gesture, confirmed).map_err(other)?;
    remember(s);
    Ok(project_json(need_engine_ref(s)?))
}

fn snapshot_cmd(s: &mut Session, _: &Value) -> Result<Value> {
    remember(s);
    let engine = need_engine_ref(s)?;
    serde_json::to_value(engine.snapshot()).map_err(|e| EngineError::Other(e.to_string()))
}

fn add_step(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.workflow.addStep", "id")?;
    let label = req_str(p, "creative.workflow.addStep", "label")?;
    let mode = parse_mode(str_p(p, "mode").unwrap_or("MANUAL"))?;
    let mut step = WorkflowStep::new(id, label, mode).map_err(other)?;
    if let Some(deps) = p.get("dependsOn").and_then(Value::as_array) {
        for d in deps {
            let Some(dep) = d.as_str() else {
                return Err(bad("creative.workflow.addStep", "`dependsOn` must be strings"));
            };
            step.depends_on.push(dep.to_string());
        }
    }
    step.requires_approval = bool_p(p, "requiresApproval").unwrap_or(false);
    need_engine(s)?.add_step(step).map_err(other)?;
    remember(s);
    Ok(workflow_json(need_engine_ref(s)?))
}

fn workflow_state(s: &mut Session, _: &Value) -> Result<Value> {
    sync_runtime(s)?;
    Ok(workflow_json(need_engine_ref(s)?))
}

fn start_execution(s: &mut Session, p: &Value) -> Result<Value> {
    sync_runtime(s)?;
    let id = str_p(p, "id").unwrap_or("exec-1");
    need_engine(s)?.start_execution(id).map_err(other)?;
    remember(s);
    Ok(workflow_json(need_engine_ref(s)?))
}

fn start_step(s: &mut Session, p: &Value) -> Result<Value> {
    sync_runtime(s)?;
    let id = req_str(p, "creative.step.start", "id")?;
    need_engine(s)?.start_step(id).map_err(other)?;
    remember(s);
    Ok(workflow_json(need_engine_ref(s)?))
}

fn complete_step(s: &mut Session, p: &Value) -> Result<Value> {
    sync_runtime(s)?;
    let id = req_str(p, "creative.step.complete", "id")?;
    need_engine(s)?.complete_step(id).map_err(other)?;
    remember(s);
    Ok(workflow_json(need_engine_ref(s)?))
}

fn pause_execution(s: &mut Session, _: &Value) -> Result<Value> {
    need_engine(s)?.pause_execution().map_err(other)?;
    remember(s);
    Ok(workflow_json(need_engine_ref(s)?))
}

fn resume_execution(s: &mut Session, _: &Value) -> Result<Value> {
    sync_runtime(s)?;
    need_engine(s)?.resume_execution().map_err(other)?;
    remember(s);
    Ok(workflow_json(need_engine_ref(s)?))
}

fn cancel_execution(s: &mut Session, _: &Value) -> Result<Value> {
    let now = u64_p(&json!({}), "nowMs").unwrap_or(0);
    need_engine(s)?.kill_switch(now).map_err(other)?;
    remember(s);
    Ok(workflow_json(need_engine_ref(s)?))
}

fn kill_switch(s: &mut Session, p: &Value) -> Result<Value> {
    let now = u64_p(p, "nowMs").unwrap_or(0);
    if s.creative.active.is_some() {
        need_engine(s)?.kill_switch(now).map_err(other)?;
        remember(s);
    }
    let _ = s.execute("aiRuntime.stop", json!({}));
    Ok(json!({ "stopped": true }))
}

fn submit_proposal(s: &mut Session, p: &Value) -> Result<Value> {
    let role = parse_role(req_str(p, "creative.proposal.submit", "role")?)?;
    let target = req_str(p, "creative.proposal.submit", "targetId")?;
    let kind = parse_kind(req_str(p, "creative.proposal.submit", "targetKind")?)?;
    let summary = req_str(p, "creative.proposal.submit", "summary")?;
    let patch = req_str(p, "creative.proposal.submit", "patch")?;
    let critical = bool_p(p, "critical").unwrap_or(false);
    let engine = need_engine(s)?;
    let id = engine.next_proposal_id();
    let proposal = MutationProposal::new(&id, role, target, kind, summary, patch, critical).map_err(other)?;
    let agent = CreativeAgent::new(role);
    let accepted = engine.submit_proposal(&agent, proposal).map_err(other)?;
    remember(s);
    serde_json::to_value(accepted).map_err(|e| EngineError::Other(e.to_string()))
}

fn list_proposals(s: &mut Session, _: &Value) -> Result<Value> {
    let engine = need_engine_ref(s)?;
    Ok(json!({ "proposals": engine.list_proposals() }))
}

fn approve_proposal(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.proposal.approve", "id")?;
    let user = str_p(p, "user").unwrap_or("gui");
    let confirmed = bool_p(p, "confirmed").unwrap_or(true);
    let gesture = HumanGesture::from_gui_user(user).map_err(other)?;
    need_engine(s)?.approve_proposal(id, Some(&gesture), confirmed).map_err(other)?;
    remember(s);
    canvas_json(need_engine_ref(s)?)
}

/// The text-only guides that ship with CFA4 (OF-3). Importing one puts it in the usual skill
/// lifecycle: it still needs review and a person's release before an agent may use it. Nothing
/// runs: a skill is text.
fn builtin_skill(name: &str) -> Option<Result<SkillVersion>> {
    let body = match name {
        "graphics-scene" => include_str!("skills/graphics-scene.md"),
        _ => return None,
    };
    let skill = SkillVersion::new(
        "graphics-scene",
        1,
        "Write and check a graphic scene",
        "How to read, change and check a graphic clip",
        "Graphic scene authoring",
        "GPL-3.0-or-later",
        SkillOrigin::Builtin,
        body,
    )
    .map(|mut sk| {
        sk.steps = body.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
        sk
    });
    Some(skill.map_err(other))
}

fn import_skill(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(name) = str_p(p, "builtin") {
        let skill = builtin_skill(name).ok_or_else(|| bad("creative.skill.import", "no such built-in skill"))??;
        need_engine(s)?.import_skill(skill).map_err(other)?;
        remember(s);
        return Ok(skills_json(need_engine_ref(s)?));
    }
    let id = req_str(p, "creative.skill.import", "id")?;
    let version = u64_p(p, "version").unwrap_or(1) as u32;
    let name = req_str(p, "creative.skill.import", "name")?;
    let description = str_p(p, "description").unwrap_or(name);
    let purpose = str_p(p, "purpose").unwrap_or(name);
    let license = req_str(p, "creative.skill.import", "license")?;
    let origin = parse_origin(str_p(p, "origin").unwrap_or("USER"))?;
    let body = str_p(p, "body").unwrap_or(name);
    let skill = SkillVersion::new(id, version, name, description, purpose, license, origin, body).map_err(other)?;
    need_engine(s)?.import_skill(skill).map_err(other)?;
    remember(s);
    Ok(skills_json(need_engine_ref(s)?))
}

fn review_skill(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.skill.review", "id")?;
    let version = u64_p(p, "version").unwrap_or(1) as u32;
    need_engine(s)?.review_skill(id, version).map_err(other)?;
    remember(s);
    Ok(skills_json(need_engine_ref(s)?))
}

fn make_skill_available(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.skill.makeAvailable", "id")?;
    let version = u64_p(p, "version").unwrap_or(1) as u32;
    let user = str_p(p, "user").unwrap_or("gui");
    let gesture = HumanGesture::from_gui_user(user).map_err(other)?;
    need_engine(s)?.make_skill_available(id, version, &gesture).map_err(other)?;
    remember(s);
    Ok(skills_json(need_engine_ref(s)?))
}

fn run_skill(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.skill.run", "id")?;
    let version = u64_p(p, "version").unwrap_or(1) as u32;
    let fs = bool_p(p, "filesystem").unwrap_or(false);
    let net = bool_p(p, "network").unwrap_or(false);
    need_engine(s)?.run_skill(id, version, fs, net).map_err(other)?;
    Ok(json!({ "ran": true, "id": id, "version": version }))
}

fn list_skills(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(skills_json(need_engine_ref(s)?))
}

fn canvas_state(s: &mut Session, _: &Value) -> Result<Value> {
    canvas_json(need_engine_ref(s)?)
}

fn canvas_insert(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.canvas.insert", "id")?;
    let kind = parse_kind(req_str(p, "creative.canvas.insert", "kind")?)?;
    let payload = str_p(p, "payload").unwrap_or("");
    need_engine(s)?.canvas.insert(id, kind, payload).map_err(other)?;
    remember(s);
    canvas_json(need_engine_ref(s)?)
}

fn canvas_link(s: &mut Session, p: &Value) -> Result<Value> {
    let from = req_str(p, "creative.canvas.link", "from")?;
    let to = req_str(p, "creative.canvas.link", "to")?;
    need_engine(s)?.canvas.link(from, to).map_err(other)?;
    remember(s);
    canvas_json(need_engine_ref(s)?)
}

fn canvas_preview(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.canvas.preview", "id")?;
    let plan = str_p(p, "plan").unwrap_or("");
    let preview = need_engine_ref(s)?.preview_impact(id, plan).map_err(other)?;
    serde_json::to_value(preview).map_err(|e| EngineError::Other(e.to_string()))
}

fn canvas_apply(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.canvas.apply", "id")?;
    let payload = req_str(p, "creative.canvas.apply", "payload")?;
    let critical = bool_p(p, "critical").unwrap_or(false);
    if critical {
        return Err(EngineError::Other("CREATIVE_APPROVAL_REQUIRED: a critical canvas change is human_only (creative.canvas.applyCritical)".into()));
    }
    let preview = need_engine(s)?.apply_targeted(id, payload, None, false, false).map_err(other)?;
    remember(s);
    Ok(json!({ "preview": preview, "canvas": canvas_json(need_engine_ref(s)?)? }))
}

fn canvas_apply_critical(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.canvas.applyCritical", "id")?;
    let payload = req_str(p, "creative.canvas.applyCritical", "payload")?;
    let user = str_p(p, "user").unwrap_or("gui");
    let confirmed = bool_p(p, "confirmed").unwrap_or(true);
    let gesture = HumanGesture::from_gui_user(user).map_err(other)?;
    let preview = need_engine(s)?.apply_targeted(id, payload, Some(&gesture), true, confirmed).map_err(other)?;
    remember(s);
    Ok(json!({ "preview": preview, "canvas": canvas_json(need_engine_ref(s)?)? }))
}

fn canvas_undo(s: &mut Session, _: &Value) -> Result<Value> {
    let id = need_engine(s)?.undo_canvas().map_err(other)?;
    remember(s);
    Ok(json!({ "undone": id, "canvas": canvas_json(need_engine_ref(s)?)? }))
}

fn canvas_restore_version(s: &mut Session, p: &Value) -> Result<Value> {
    let id = req_str(p, "creative.canvas.restoreVersion", "id")?;
    let version = u64_p(p, "version").ok_or_else(|| bad("creative.canvas.restoreVersion", "`version` must be an integer"))? as u32;
    need_engine(s)?.canvas.restore_version(id, version).map_err(other)?;
    remember(s);
    canvas_json(need_engine_ref(s)?)
}

fn model_recommend(_: &mut Session, p: &Value) -> Result<Value> {
    let function = str_p(p, "function").unwrap_or("storyboard");
    Ok(json!({
        "function": function,
        "distributesModels": false,
        "downloadStartedBy": "user",
        "licenseDecision": "human_only",
        "manualEditingUnaffected": true,
        "recommendations": [
            {
                "function": function,
                "name": "local-storyboard-helper",
                "vramGb": 8,
                "hardware": "CPU fallback available; 8 GiB VRAM recommended",
                "source": "user-chosen external source (CFA4 does not distribute models)",
                "license": "the model's own terms; only the user accepts them"
            }
        ]
    }))
}

fn model_download(s: &mut Session, p: &Value) -> Result<Value> {
    let actor = str_p(p, "actor").unwrap_or("agent");
    match need_engine_ref(s) {
        Ok(engine) => engine.request_model_download(actor).map_err(other)?,
        Err(_) => {
            return Err(EngineError::Other(format!("CREATIVE_MODEL_DOWNLOAD: {actor} cannot download a model; the user starts every download")));
        }
    }
    Ok(json!({}))
}

fn model_accept_license(s: &mut Session, p: &Value) -> Result<Value> {
    let user = str_p(p, "user").unwrap_or("gui");
    let gesture = HumanGesture::from_gui_user(user).map_err(other)?;
    match s.creative.active.as_ref() {
        Some(engine) => engine.accept_model_license(Some(&gesture)).map_err(other)?,
        None => {
            return Err(EngineError::Other(
                "CREATIVE_MODEL_LICENSE: P0 records the human_only rule; licence acceptance stays on the Model Manager / aiRuntime path".into(),
            ));
        }
    }
    Ok(json!({}))
}

fn spec(id: &'static str, label: &'static str, params: &'static str, run: crate::commands::Run, journal: bool) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal, named: crate::commands::NamedKeys::NONE }
}

/// Creative workflow command registry.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        spec("creative.project.create", "Create Creative Project", r#"{"id":str,"title":str,"goal":str?}"#, create_project, true),
        spec("creative.project.list", "List Creative Projects", "{}", list_projects, false),
        spec("creative.project.load", "Load Creative Project", r#"{"id":str?,"snapshot":object?}"#, load_project, true),
        spec("creative.project.state", "Creative Project State", "{}", project_state, false),
        spec("creative.project.transition", "Change Creative Project State", r#"{"state":str}"#, transition_project, true),
        spec("creative.project.approve", "Approve Creative Project", r#"{"user":str?,"confirmed":bool}"#, approve_project, true),
        spec("creative.project.snapshot", "Creative Project Snapshot", "{}", snapshot_cmd, false),
        spec(
            "creative.workflow.addStep",
            "Add Creative Workflow Step",
            r#"{"id":str,"label":str,"mode":str?,"dependsOn":[str]?,"requiresApproval":bool?}"#,
            add_step,
            true,
        ),
        spec("creative.workflow.state", "Creative Workflow State", "{}", workflow_state, false),
        spec("creative.execution.start", "Start Creative Execution", r#"{"id":str?}"#, start_execution, true),
        spec("creative.execution.pause", "Pause Creative Execution", "{}", pause_execution, true),
        spec("creative.execution.resume", "Resume Creative Execution", "{}", resume_execution, true),
        spec("creative.execution.cancel", "Cancel Creative Execution", "{}", cancel_execution, true),
        spec("creative.step.start", "Start Creative Step", r#"{"id":str}"#, start_step, true),
        spec("creative.step.complete", "Complete Creative Step", r#"{"id":str}"#, complete_step, true),
        spec("creative.killSwitch", "Creative Kill Switch", r#"{"nowMs":int?}"#, kill_switch, true),
        spec(
            "creative.proposal.submit",
            "Submit Creative Proposal",
            r#"{"role":str,"targetId":str,"targetKind":str,"summary":str,"patch":str,"critical":bool?}"#,
            submit_proposal,
            true,
        ),
        spec("creative.proposal.list", "List Creative Proposals", "{}", list_proposals, false),
        spec("creative.proposal.approve", "Approve Creative Proposal", r#"{"id":str,"user":str?,"confirmed":bool?}"#, approve_proposal, true),
        spec(
            "creative.skill.import",
            "Import Creative Skill",
            r#"{"builtin":"graphics-scene"} or {"id":str,"version":int?,"name":str,"license":str,"origin":str?,"body":str?}"#,
            import_skill,
            true,
        ),
        spec("creative.skill.review", "Review Creative Skill", r#"{"id":str,"version":int?}"#, review_skill, true),
        spec("creative.skill.makeAvailable", "Make Creative Skill Available", r#"{"id":str,"version":int?,"user":str?}"#, make_skill_available, true),
        spec("creative.skill.run", "Run Creative Skill", r#"{"id":str,"version":int?,"filesystem":bool?,"network":bool?}"#, run_skill, true),
        spec("creative.skill.list", "List Creative Skills", "{}", list_skills, false),
        spec("creative.canvas.state", "Creative Canvas State", "{}", canvas_state, false),
        spec("creative.canvas.insert", "Insert Canvas Object", r#"{"id":str,"kind":str,"payload":str?}"#, canvas_insert, true),
        spec("creative.canvas.link", "Link Canvas Objects", r#"{"from":str,"to":str}"#, canvas_link, true),
        spec("creative.canvas.preview", "Preview Canvas Impact", r#"{"id":str,"plan":str?}"#, canvas_preview, false),
        spec("creative.canvas.apply", "Apply Canvas Change", r#"{"id":str,"payload":str,"critical":bool?}"#, canvas_apply, true),
        spec(
            "creative.canvas.applyCritical",
            "Apply Critical Canvas Change",
            r#"{"id":str,"payload":str,"user":str?,"confirmed":bool?}"#,
            canvas_apply_critical,
            true,
        ),
        spec("creative.canvas.undo", "Undo Canvas Change", "{}", canvas_undo, true),
        spec("creative.canvas.restoreVersion", "Restore Canvas Version", r#"{"id":str,"version":int}"#, canvas_restore_version, true),
        spec("creative.model.recommend", "Recommend Creative Model", r#"{"function":str?}"#, model_recommend, false),
        spec("creative.model.download", "Download Creative Model", r#"{"actor":str?}"#, model_download, true),
        spec("creative.model.acceptLicense", "Accept Creative Model License", r#"{"user":str?}"#, model_accept_license, true),
    ]
}
