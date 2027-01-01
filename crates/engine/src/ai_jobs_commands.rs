//! `ai.job.submit|list|cancel` (CFA4-AI-JOBS-001 WP8, editor side). Together with the human-only
//! `ai.job.approve` (WP5, `commands.rs`) they are the only way the editor (GUI, CLI, control
//! channel, MCP) reaches an AI job. A job is one capability served by one implementation, and one
//! task of the CFA4 task queue (ACS-6): `submit` validates the [`AiJobSpec`], registers the job
//! and asks the queue to admit it; the separate `AgentHost` process (the AI-JOBS thread) runs it.
//! Nothing here runs a model or a tool, and nothing here writes `APPROVED`: `cancel` only moves
//! the job's pending steps to `REJECTED`, the safe direction (D-G).
//!
//! The registry is in memory, like the task queue. `submit` and `cancel` go into the same
//! `cfa4-audit` hash chain as `ai.job.approve` (`Session.ai_job_audit`) and, when the application
//! binds one, into a [`JobJournal`] (write-behind, never blocks and never fails a command).

use std::collections::BTreeMap;

use cfa4_ai_jobs::{AiJobSpec, ID_PREFIX, JobJournal};
use cfa4_approval::{Actor, ApprovalStatus};
use cfa4_tasks::State;
use cfa4_tasks::manager::Class;
use serde_json::{Map, Value, json};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::task_host::{Admission, Outcome};
use crate::{EngineError, Result, Session};

/// Most jobs the registry keeps (hostile-input bound; finished jobs are dropped first).
pub const MAX_JOBS: usize = 1000;
/// Longest label kept.
const MAX_LABEL: usize = 200;

/// One registered job.
#[derive(Clone, Debug)]
pub struct JobRecord {
    pub spec: AiJobSpec,
    pub asset_id: String,
    pub generation: u64,
    pub label: String,
}

/// The session's AI jobs, by task id, and the optional write-behind journal.
#[derive(Default)]
pub struct AiJobs {
    jobs: BTreeMap<String, JobRecord>,
    journal: Option<Box<dyn JobJournal>>,
}

impl AiJobs {
    /// Binds the write-behind journal the application provides (`cfa4-cli serve`).
    pub fn set_journal(&mut self, journal: Box<dyn JobJournal>) {
        self.journal = Some(journal);
    }

    /// Whether a journal is bound.
    pub fn has_journal(&self) -> bool {
        self.journal.is_some()
    }

    /// The job with this task id.
    pub fn get(&self, id: &str) -> Option<&JobRecord> {
        self.jobs.get(id)
    }

    /// How many jobs are registered.
    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    /// Whether no job is registered.
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }
}

fn state_name(state: State) -> String {
    serde_json::to_value(state).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| format!("{state:?}"))
}

/// The steps of job `id` that wait for a person: the last ledger record of the step is
/// `PENDING_REVIEW`.
fn pending_steps(s: &Session, id: &str) -> Vec<u32> {
    let ledger = s.approvals.lock().unwrap_or_else(|e| e.into_inner());
    let mut last: BTreeMap<u32, ApprovalStatus> = BTreeMap::new();
    for r in ledger.log().iter().filter(|r| r.artifact == id) {
        last.insert(r.version, r.to);
    }
    last.into_iter().filter(|(_, st)| *st == ApprovalStatus::PendingReview).map(|(v, _)| v).collect()
}

fn job_json(s: &Session, rec: &JobRecord) -> Value {
    let id = &rec.spec.task_id;
    let task = s.tasks.task(id);
    let (state, version, reasons) = match &task {
        Some(t) => (state_name(t.state), t.version, t.wait_reasons.iter().map(crate::task_host::describe).collect::<Vec<_>>()),
        None => ("dropped".to_owned(), 0, Vec::new()),
    };
    json!({
        "id": id,
        "capability": rec.spec.capability,
        "implementation": rec.spec.implementation,
        "assetId": rec.asset_id,
        "generation": rec.generation,
        "routeDecision": rec.spec.route_decision,
        "label": rec.label,
        "state": state,
        "version": version,
        "reasons": reasons,
        "pendingApprovals": pending_steps(s, id),
    })
}

/// One audit event on the session's chain, then (write-behind) on the journal.
fn audit(s: &mut Session, cmd: &str, action: &str, fields: Map<String, Value>) -> Result<Value> {
    let event = s.ai_job_audit.next(action, fields).map_err(|e| bad(cmd, e.to_string()))?;
    if let Some(j) = s.ai_jobs.journal.as_mut() {
        j.audit(&event);
    }
    Ok(event)
}

fn submit(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "ai.job.submit";
    let capability = str_p(p, "capability").ok_or_else(|| bad(C, "need `capability`"))?;
    let implementation = str_p(p, "implementation").ok_or_else(|| bad(C, "need `implementation`"))?;
    let asset = str_p(p, "assetId").ok_or_else(|| bad(C, "need `assetId` (the asset's UUID, lower case)"))?;
    let generation = match p.get("generation") {
        None | Some(Value::Null) => 1,
        Some(_) => u64_p(p, "generation").filter(|g| *g >= 1).ok_or_else(|| bad(C, "`generation` must be a whole number, 1 or more"))?,
    };
    let route = match p.get("routeDecision") {
        None | Some(Value::Null) => json!({}),
        Some(v @ Value::Object(_)) => v.clone(),
        Some(_) => return Err(bad(C, "`routeDecision` must be an object")),
    };
    let task_id = AiJobSpec::make_task_id(ID_PREFIX.trim_end_matches('-'), asset, generation).map_err(|e| bad(C, e.to_string()))?;
    let spec = AiJobSpec::new(capability, implementation, &task_id, route).map_err(|e| bad(C, e.to_string()))?;
    // the same job twice is the same id (the task id says which job it is): nothing new happens
    if let Some(rec) = s.ai_jobs.jobs.get(&task_id) {
        let mut out = job_json(s, rec);
        out["existing"] = json!(true);
        return Ok(out);
    }
    if s.ai_jobs.jobs.len() >= MAX_JOBS {
        let finished: Vec<String> = s
            .ai_jobs
            .jobs
            .keys()
            .filter(|k| s.tasks.task(k).is_none_or(|t| t.state.is_terminal()))
            .take(s.ai_jobs.jobs.len() - MAX_JOBS + 1)
            .cloned()
            .collect();
        for k in finished {
            s.ai_jobs.jobs.remove(&k);
        }
        if s.ai_jobs.jobs.len() >= MAX_JOBS {
            return Err(bad(C, format!("{MAX_JOBS} AI jobs are already registered and none has finished; cancel one first")));
        }
    }
    let label: String =
        str_p(p, "label").filter(|l| !l.is_empty()).map_or_else(|| format!("{capability} ({implementation})"), str::to_owned).chars().take(MAX_LABEL).collect();
    // the resources the job really needs are planned by the agent host (`cfa4_tasks::plan`) when
    // it starts; here the queue only learns that the job exists
    let admission = s.tasks.admit(&task_id, |h| h.fit(Class::Background, 0, 0));
    if let Admission::Refused(why) = &admission {
        return Err(bad(C, format!("the task queue refused the job: {why}")));
    }
    s.tasks.set_label(&task_id, &label);
    let rec = JobRecord { spec, asset_id: asset.to_owned(), generation, label };
    let mut fields = Map::new();
    fields.insert("task_id".into(), json!(task_id));
    fields.insert("capability".into(), json!(rec.spec.capability));
    fields.insert("implementation".into(), json!(rec.spec.implementation));
    audit(s, C, "ai.job.submit", fields)?;
    s.ai_jobs.jobs.insert(task_id.clone(), rec.clone());
    let mut out = job_json(s, &rec);
    out["existing"] = json!(false);
    Ok(out)
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    s.tasks.tick();
    let want = str_p(p, "state");
    let jobs: Vec<Value> = s.ai_jobs.jobs.values().map(|r| job_json(s, r)).filter(|j| want.is_none_or(|w| j["state"] == w)).collect();
    Ok(json!({ "jobs": jobs, "journal": s.ai_jobs.has_journal() }))
}

fn cancel(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "ai.job.cancel";
    let id = str_p(p, "id").filter(|v| !v.is_empty()).ok_or_else(|| bad(C, "need `id` (the AI job task id)"))?;
    if !s.ai_jobs.jobs.contains_key(id) {
        return Err(bad(C, format!("no AI job `{id}`")));
    }
    if s.tasks.task(id).is_some_and(|t| t.state.is_terminal()) {
        let rec = s.ai_jobs.jobs.get(id).cloned().ok_or_else(|| bad(C, "the job vanished"))?;
        return Ok(job_json(s, &rec));
    }
    // pending steps close on the safe side: REJECTED, never APPROVED (only `ai.job.approve` writes that)
    let pending = pending_steps(s, id);
    let mut rejected = Vec::new();
    {
        let mut ledger = s.approvals.lock().unwrap_or_else(|e| e.into_inner());
        for v in pending {
            if ledger.transition(id, v, ApprovalStatus::Rejected, Actor::Agent(C.into()), false, false, "job cancelled").is_ok() {
                rejected.push(v);
            }
        }
    }
    s.tasks.end(id, Outcome::Cancelled);
    let mut fields = Map::new();
    fields.insert("task_id".into(), json!(id));
    fields.insert("rejected_steps".into(), json!(rejected));
    audit(s, C, "ai.job.cancel", fields)?;
    let rec = s.ai_jobs.jobs.get(id).cloned().ok_or_else(|| EngineError::Other("the job vanished".into()))?;
    let mut out = job_json(s, &rec);
    out["rejectedSteps"] = json!(rejected);
    Ok(out)
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        spec(
            "ai.job.submit",
            "Submit an AI Job",
            r#"{"capability":str,"implementation":str,"assetId":str,"generation":u64=1,"routeDecision":object={},"label":str?}"#,
            submit,
        ),
        spec("ai.job.list", "List AI Jobs", r#"{"state":str?}"#, list),
        spec("ai.job.cancel", "Cancel an AI Job", r#"{"id":str}"#, cancel),
    ]
}
