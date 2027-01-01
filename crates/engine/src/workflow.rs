//! `workflow.list` and `workflow.get` (CFA4-DONOR-UPSTASH-WORKFLOW-001, UI-1): the durable
//! WorkPlan runs of the open project. Read only: this editor has no executor for them yet, so
//! there is no command that changes a run.

use serde_json::Value;

use crate::commands::{bad, str_p, u64_p};
use crate::{Result, Session};

const LIST: &str = "workflow.list";
const GET: &str = "workflow.get";
const DEFAULT_LIMIT: u64 = 50;
const MAX_LIMIT: u64 = 200;

/// Where the runs are read from, injected by the application (the database). Both calls answer
/// within a few seconds and see only the runs of `project`.
pub trait WorkflowReader: Send + Sync {
    fn runs(&self, project: &str, limit: usize) -> std::result::Result<Value, String>;
    /// `null` when the project has no such run.
    fn run(&self, project: &str, run_id: &str) -> std::result::Result<Value, String>;
}

fn reader<'a>(s: &'a Session, cmd: &str) -> Result<&'a dyn WorkflowReader> {
    s.tasks.workflows().ok_or_else(|| bad(cmd, "workflows are not available (they need the CFA4 PostgreSQL cluster)"))
}

pub(crate) fn list(s: &mut Session, p: &Value) -> Result<Value> {
    let limit = usize::try_from(u64_p(p, "limit").unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT)).unwrap_or(0);
    reader(s, LIST)?.runs(&s.project.project_uuid, limit).map_err(|e| bad(LIST, e))
}

pub(crate) fn get(s: &mut Session, p: &Value) -> Result<Value> {
    let id = str_p(p, "runId").filter(|id| (1..=64).contains(&id.len())).ok_or_else(|| bad(GET, "need `runId` (from `workflow.list`)"))?;
    let run = reader(s, GET)?.run(&s.project.project_uuid, id).map_err(|e| bad(GET, e))?;
    if run.is_null() {
        return Err(bad(GET, "this project has no such run"));
    }
    Ok(run)
}

#[cfg(test)]
mod tests;
