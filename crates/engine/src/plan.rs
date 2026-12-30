//! E1 Approval Gate: `plan.prepare`, `plan.commit`, `plan.discard`.
//!
//! `plan.prepare` runs the steps on a copy of the session and returns a token plus a diff; the live
//! project does not change. `plan.commit` applies the prepared `Arc<Project>` as **one** undo step
//! when the revision still matches, otherwise it returns `PLAN_REVISION_CONFLICT` and changes
//! nothing. `plan.discard` drops the token. Prepared plans live in session memory only.

use std::collections::BTreeMap;
use std::sync::Arc;

use cfa4_approval::plan::{self, MAX_PREPARED, PlanDiff, PlanStep, PreparedPlan};
use cfa4_project::Project;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{EditorState, EngineError, Result, Session};

/// One prepared plan held until commit or discard.
struct Held {
    base_revision: u64,
    project: Arc<Project>,
    state: EditorState,
}

/// Prepared plans of one session (never saved with the project).
#[derive(Default)]
pub struct PlanStore {
    next: u64,
    held: BTreeMap<String, Held>,
}

impl PlanStore {
    fn insert(&mut self, held: Held) -> Result<String> {
        if self.held.len() >= MAX_PREPARED {
            return Err(EngineError::Other(format!("at most {MAX_PREPARED} plans can wait for commit or discard")));
        }
        self.next = self.next.saturating_add(1);
        let token = plan::token_for(self.next);
        self.held.insert(token.clone(), held);
        Ok(token)
    }

    fn take(&mut self, token: &str) -> Option<Held> {
        self.held.remove(token)
    }

    fn get(&self, token: &str) -> Option<&Held> {
        self.held.get(token)
    }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let q = |id, label, params, run| CommandSpec {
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
    let c = |id, label, params, run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        q("plan.prepare", "Prepare Edit Plan", r#"{"plan":[{"id":str,"params":object}],"baseRevision":u64}"#, prepare),
        c("plan.commit", "Commit Edit Plan", r#"{"token":str}"#, commit),
        q("plan.discard", "Discard Edit Plan", r#"{"token":str}"#, discard),
    ]
}

fn parse_steps(cmd: &str, p: &Value) -> Result<Vec<PlanStep>> {
    let raw = p.get("plan").or_else(|| p.get("steps")).ok_or_else(|| bad(cmd, "need `plan` (an array of {id, params})"))?;
    let arr = raw.as_array().ok_or_else(|| bad(cmd, "`plan` must be an array"))?;
    let mut steps = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let id = item.get("id").and_then(Value::as_str).ok_or_else(|| bad(cmd, format!("step {i} needs `id`")))?;
        let params = item.get("params").cloned().unwrap_or_else(|| json!({}));
        steps.push(PlanStep { id: id.to_string(), params });
    }
    plan::check_steps(&steps).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(steps)
}

fn base_revision_p(cmd: &str, p: &Value) -> Result<u64> {
    u64_p(p, "baseRevision").or_else(|| u64_p(p, "base_revision")).ok_or_else(|| bad(cmd, "need `baseRevision`"))
}

fn conflict(expected: u64, current: u64) -> EngineError {
    EngineError::PlanRevisionConflict { expected, current }
}

/// A session that shares services and the media pool, with its own project copy. Persistence is
/// off, so the dry run writes no journal.
fn sandbox(s: &Session) -> Session {
    let mut t = Session::new(s.services.clone());
    t.project = s.project.clone();
    t.state = s.state.clone();
    t.revision = s.revision;
    t.saved_revision = s.saved_revision;
    t.path = s.path.clone();
    t.media = s.media.clone();
    t.prefs = s.prefs.clone();
    t.shortcuts = s.shortcuts.clone();
    t.loaded_schema = s.loaded_schema;
    t
}

fn prepare(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "plan.prepare";
    let steps = parse_steps(C, p)?;
    let base = base_revision_p(C, p)?;
    plan::check_revision(base, s.revision).map_err(|_| conflict(base, s.revision))?;
    let before = s.project.clone();
    let mut dry = sandbox(s);
    // later steps may name the layers earlier steps make (`ref`)
    dry.layer_refs = Some(Default::default());
    for step in &steps {
        if crate::commands::is_human_only(&step.id) {
            return Err(EngineError::Other(format!("{C}: step `{}` is human_only and cannot run in a plan", step.id)));
        }
        dry.execute(&step.id, step.params.clone()).map_err(|e| EngineError::Other(format!("{C}: step `{}` failed: {e}", step.id)))?;
    }
    let changed = *dry.project != *before;
    let diff = PlanDiff { steps: steps.iter().map(|st| st.id.clone()).collect(), project_changed: changed };
    let token = s.prepared_plans.insert(Held { base_revision: base, project: dry.project, state: dry.state })?;
    let prepared = PreparedPlan { token: token.clone(), diff: diff.clone(), base_revision: base };
    Ok(json!({
        "token": prepared.token,
        "diff": prepared.diff,
        "baseRevision": prepared.base_revision,
    }))
}

fn commit(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "plan.commit";
    let token = str_p(p, "token").ok_or_else(|| bad(C, "need `token`"))?;
    if !plan::valid_token(token) {
        return Err(bad(C, "token is not a plan token"));
    }
    let held = s.prepared_plans.get(token).ok_or_else(|| EngineError::Other(format!("{C}: no prepared plan `{token}`")))?;
    if plan::check_revision(held.base_revision, s.revision).is_err() {
        return Err(conflict(held.base_revision, s.revision));
    }
    let held = s.prepared_plans.take(token).ok_or_else(|| EngineError::Other(format!("{C}: no prepared plan `{token}`")))?;
    let project = held.project;
    let state = held.state;
    if *s.project == *project {
        s.state = state;
        return Ok(json!({ "revision": s.revision, "token": token }));
    }
    s.edit("Apply plan", |proj, st| {
        *proj = (*project).clone();
        *st = state;
        Ok(())
    })?;
    Ok(json!({ "revision": s.revision, "token": token }))
}

fn discard(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "plan.discard";
    let token = str_p(p, "token").ok_or_else(|| bad(C, "need `token`"))?;
    if !plan::valid_token(token) {
        return Err(bad(C, "token is not a plan token"));
    }
    match s.prepared_plans.take(token) {
        Some(_) => Ok(json!({ "token": token, "discarded": true })),
        None => Err(EngineError::Other(format!("{C}: no prepared plan `{token}`"))),
    }
}
