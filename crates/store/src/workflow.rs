//! Reading durable WorkPlan runs (CFA4-DONOR-UPSTASH-WORKFLOW-001, UI-1): `tasks.workplan_run`
//! and `tasks.workplan_step`, as JSON for the `workflow.*` queries. Read only, and only the runs of
//! the project asked for. What is stored is untrusted: every list is bounded and a column that
//! does not parse is left out, never an error for the whole answer.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::{Store, StoreConfig, StoreError};

/// A call that gets no answer in this time fails.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(3);
/// Runs one list answer holds at most.
pub const MAX_RUNS: usize = 200;
/// Attempt rows of one run that are read at most.
const MAX_ROWS: i64 = 2000;
/// Plan steps of one run that are read at most.
const MAX_STEPS: usize = 1000;
const QUEUE: usize = 8;

const RUN_COLUMNS: &str = "r.run_id::text AS run_id, r.workplan_id, r.workplan_version, r.state, r.wait_reason, r.hold, \
     r.parent_run_id::text AS parent_run_id, r.parent_step_id, \
     (extract(epoch from r.created_at) * 1000)::bigint AS created_ms, (extract(epoch from r.updated_at) * 1000)::bigint AS updated_ms";

fn text(row: &tokio_postgres::Row, column: &str) -> Option<String> {
    row.try_get::<_, Option<String>>(column).ok().flatten()
}

fn run_json(row: &tokio_postgres::Row) -> Map<String, Value> {
    let mut run = Map::new();
    for (key, column) in [
        ("runId", "run_id"),
        ("workplanId", "workplan_id"),
        ("state", "state"),
        ("waitReason", "wait_reason"),
        ("hold", "hold"),
        ("parentRunId", "parent_run_id"),
        ("parentStepId", "parent_step_id"),
    ] {
        run.insert(key.into(), json!(text(row, column)));
    }
    run.insert("workplanVersion".into(), json!(row.try_get::<_, i64>("workplan_version").ok()));
    run.insert("createdAt".into(), json!(row.try_get::<_, i64>("created_ms").ok()));
    run.insert("updatedAt".into(), json!(row.try_get::<_, i64>("updated_ms").ok()));
    run
}

/// One attempt, with what its task says about the resources and the progress.
fn attempt_json(row: &tokio_postgres::Row) -> Value {
    let recovery = row.try_get::<_, Option<Value>>("recovery").ok().flatten();
    let doc = row.try_get::<_, Option<Value>>("doc").ok().flatten();
    let of = |v: &Option<Value>, key: &str| v.as_ref().and_then(|v| v.get(key)).cloned().unwrap_or(Value::Null);
    json!({
        "attempt": row.try_get::<_, i32>("attempt").ok(),
        "state": text(row, "state"),
        "supersededBy": row.try_get::<_, Option<i32>>("superseded_by").ok().flatten(),
        "failureClass": text(row, "failure_class"),
        "failureCode": text(row, "failure_code"),
        "failureDetail": text(row, "failure_detail"),
        "output": row.try_get::<_, Option<Value>>("output_ref").ok().flatten(),
        "requested": of(&recovery, "requested"),
        "variant": of(&recovery, "variant"),
        "startedAt": row.try_get::<_, i64>("started_ms").ok(),
        "finishedAt": row.try_get::<_, Option<i64>>("finished_ms").ok().flatten(),
        "taskId": text(row, "task_id"),
        "taskState": text(row, "task_state"),
        "granted": of(&doc, "request"),
        "checkpoint": of(&doc, "checkpoint"),
    })
}

impl Store {
    /// The newest `limit` runs of `project`, each with the steps that are active now.
    pub async fn workflow_runs(&self, project: &str, limit: usize) -> Result<Value, StoreError> {
        let client = self.client().await?;
        let limit = i64::try_from(limit.min(MAX_RUNS)).unwrap_or(0);
        let sql = format!(
            "SELECT {RUN_COLUMNS}, ARRAY(SELECT s.step_id FROM tasks.workplan_step s WHERE s.run_id = r.run_id AND s.superseded_by IS NULL \
             AND s.state = 'WAITING' ORDER BY s.step_id LIMIT 20) AS active FROM tasks.workplan_run r WHERE r.project_uuid = $1 \
             ORDER BY r.created_at DESC, r.run_id LIMIT $2"
        );
        let rows = client.query(&sql, &[&project, &limit]).await.map_err(StoreError::query)?;
        let runs: Vec<Value> = rows
            .iter()
            .map(|row| {
                let mut run = run_json(row);
                run.insert("activeSteps".into(), json!(row.try_get::<_, Vec<String>>("active").unwrap_or_default()));
                Value::Object(run)
            })
            .collect();
        Ok(json!({ "runs": runs }))
    }

    /// One run of `project` with its plan's steps, their dependencies and attempts; `None` when
    /// the project has no such run.
    pub async fn workflow_run(&self, project: &str, run_id: &str) -> Result<Option<Value>, StoreError> {
        let client = self.client().await?;
        let sql = format!("SELECT {RUN_COLUMNS}, r.plan FROM tasks.workplan_run r WHERE r.project_uuid = $1 AND r.run_id::text = $2");
        let Some(row) = client.query_opt(&sql, &[&project, &run_id]).await.map_err(StoreError::query)? else { return Ok(None) };
        let plan = row.try_get::<_, Value>("plan").unwrap_or(Value::Null);
        let rows = client
            .query(
                "SELECT s.step_id, s.attempt, s.state, s.superseded_by, s.failure_class, s.failure_code, s.failure_detail, s.output_ref, s.recovery, \
                 s.task_id, (extract(epoch from s.started_at) * 1000)::bigint AS started_ms, (extract(epoch from s.finished_at) * 1000)::bigint AS finished_ms, \
                 t.state AS task_state, t.doc FROM tasks.workplan_step s LEFT JOIN tasks.task t ON t.id = s.task_id \
                 WHERE s.run_id::text = $1 ORDER BY s.step_id, s.attempt LIMIT $2",
                &[&run_id, &MAX_ROWS],
            )
            .await
            .map_err(StoreError::query)?;
        let mut attempts: std::collections::BTreeMap<String, Vec<Value>> = std::collections::BTreeMap::new();
        for row in &rows {
            if let Some(step) = text(row, "step_id") {
                attempts.entry(step).or_default().push(attempt_json(row));
            }
        }
        let steps: Vec<Value> = plan
            .get("subtasks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(MAX_STEPS)
            .filter_map(|step| {
                let id = step.get("id")?.as_str()?;
                let depends: Vec<&str> =
                    step.get("depends_on").and_then(Value::as_array).into_iter().flatten().take(MAX_STEPS).filter_map(Value::as_str).collect();
                Some(json!({
                    "id": id,
                    "domain": step.get("domain"),
                    "capability": step.get("capability"),
                    "nodeType": step.get("node_type"),
                    "dependsOn": depends,
                    "attempts": attempts.remove(id).unwrap_or_default(),
                }))
            })
            .collect();
        let mut run = run_json(&row);
        run.insert("steps".into(), Value::Array(steps));
        Ok(Some(Value::Object(run)))
    }
}

enum Request {
    Runs(String, usize),
    Run(String, String),
}

type Call = (Request, SyncSender<Result<Value, StoreError>>);

/// A thread of its own holds the database connection; a call waits at most [`CALL_TIMEOUT`].
pub struct StoreWorkflows {
    tx: SyncSender<Call>,
}

impl StoreWorkflows {
    /// Connect and start the reader thread; waits at most `startup`.
    pub fn start(config: StoreConfig, startup: Duration) -> Result<StoreWorkflows, StoreError> {
        let (tx, rx) = sync_channel::<Call>(QUEUE);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), StoreError>>();
        std::thread::Builder::new()
            .name("cfa4-workflows".into())
            .spawn(move || {
                // the reader must never take the process down
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(config, rx, ready_tx)));
            })
            .map_err(StoreError::unavailable)?;
        match ready_rx.recv_timeout(startup) {
            Ok(Ok(())) => Ok(StoreWorkflows { tx }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(StoreError::unavailable(std::io::Error::new(std::io::ErrorKind::TimedOut, "the workflow reader did not start"))),
        }
    }

    pub fn runs(&self, project: &str, limit: usize) -> Result<Value, String> {
        self.call(Request::Runs(project.to_owned(), limit))
    }

    /// `null` when the project has no such run.
    pub fn run(&self, project: &str, run_id: &str) -> Result<Value, String> {
        self.call(Request::Run(project.to_owned(), run_id.to_owned()))
    }

    fn call(&self, request: Request) -> Result<Value, String> {
        let (reply_tx, reply_rx) = sync_channel(1);
        self.tx.try_send((request, reply_tx)).map_err(|_| "the workflow reader is busy or stopped".to_owned())?;
        match reply_rx.recv_timeout(CALL_TIMEOUT) {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(RecvTimeoutError::Timeout) => Err("the database did not answer in time".into()),
            Err(RecvTimeoutError::Disconnected) => Err("the workflow reader stopped".into()),
        }
    }
}

fn serve(config: StoreConfig, rx: Receiver<Call>, ready: std::sync::mpsc::Sender<Result<(), StoreError>>) {
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = ready.send(Err(StoreError::unavailable(e)));
            return;
        }
    };
    let opened = rt.block_on(async {
        let store = Store::connect(&config).await?;
        store.migrate().await?;
        Ok::<_, StoreError>(store)
    });
    let store = match opened {
        Ok(s) => {
            let _ = ready.send(Ok(()));
            s
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    // ends when the sender is dropped
    while let Ok((request, reply)) = rx.recv() {
        let answer = rt.block_on(async {
            match request {
                Request::Runs(project, limit) => store.workflow_runs(&project, limit).await,
                Request::Run(project, run_id) => Ok(store.workflow_run(&project, &run_id).await?.unwrap_or(Value::Null)),
            }
        });
        let _ = reply.send(answer);
    }
}

#[cfg(test)]
mod tests;
