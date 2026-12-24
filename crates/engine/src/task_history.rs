//! `tasks.history` (CFA4-TASK-CONTROL-CENTER-001 T2): the ended tasks the journal kept, also of
//! sessions that have since stopped. Read only; an old task never starts again by itself.

use cfa4_tasks::{HistoryCursor, MAX_HISTORY};
use serde_json::Value;

use crate::commands::{bad, u64_p};
use crate::{Result, Session};

const CMD: &str = "tasks.history";
const DEFAULT_LIMIT: u64 = 100;

pub(crate) fn history(s: &mut Session, p: &Value) -> Result<Value> {
    let store = s.tasks.history().ok_or_else(|| bad(CMD, "the task history is not available (it needs the CFA4 PostgreSQL cluster; tasks run without it)"))?;
    let limit = u64_p(p, "limit").unwrap_or(DEFAULT_LIMIT).min(MAX_HISTORY as u64);
    let limit = usize::try_from(limit).unwrap_or(MAX_HISTORY);
    let before: Option<HistoryCursor> = match p.get("before") {
        None | Some(Value::Null) => None,
        Some(v) => Some(serde_json::from_value(v.clone()).map_err(|_| bad(CMD, "`before` is the `next` of an earlier answer"))?),
    };
    let page = store.history(limit, before.as_ref()).map_err(|e| bad(CMD, e))?;
    serde_json::to_value(page).map_err(|e| bad(CMD, format!("cannot encode the answer: {e}")))
}

#[cfg(test)]
mod tests;
