//! `aiRuntime.infer` / `inferPoll` / `cancel` (CFA4-DEV-OPENSET-LLM-002 H7): a generation is a task
//! of the CFA4 task queue (`cfa4-tasks`), streamed by the service (`/v1/infer/start` and `/poll`),
//! read in parts and cancellable. The request carries the open project's `project_uuid`. Neither
//! the prompt nor the answer is logged, journalled or written into the task record.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use cfa4_tasks::manager::Class;
use serde_json::{Value, json};

use crate::ai_runtime::{INFER_TIMEOUT, call_service, coded};
use crate::commands::{bad, bool_p, str_p, u64_p};
use crate::task_host::{Admission, Outcome};
use crate::{Result, Session};

/// Most generations open at once (the service holds as many).
const MAX_JOBS: usize = 4;
const MAX_ID_LEN: usize = 128;
/// Longest wait for the service to accept a job (it may have to load the model first).
const START_TIMEOUT: Duration = Duration::from_secs(120);
const POLL_TIMEOUT: Duration = Duration::from_secs(5);
/// A cancel must not stall the editor; the service cancels the token before it answers.
const CANCEL_TIMEOUT: Duration = Duration::from_secs(1);
const POLL_PAUSE: Duration = Duration::from_millis(100);

struct Job {
    task: String,
    /// The request, held until the queue lets the job start.
    waiting: Option<Value>,
    class: Class,
    /// A job of the local API (13A): its answer is not readable by commands.
    external: bool,
}

/// The session's open generations, by job id.
#[derive(Default)]
pub struct AiInfer {
    jobs: BTreeMap<String, Job>,
}

fn job_id(p: &Value) -> Result<String> {
    str_p(p, "jobId").filter(|s| !s.is_empty()).map(str::to_owned).ok_or_else(|| bad("aiRuntime.inferPoll", "`jobId` is required"))
}

/// Ends the job's task and forgets the job.
fn close(s: &mut Session, id: &str, outcome: Outcome) {
    if let Some(job) = s.ai_infer.jobs.remove(id) {
        s.tasks.end(&job.task, outcome);
    }
}

/// Whether the job is open and nobody cancelled its task (the Tasks panel may).
pub(crate) fn is_open(s: &Session, id: &str) -> bool {
    s.ai_infer.jobs.get(id).is_some_and(|j| !matches!(s.tasks.state(&j.task), Some(cfa4_tasks::State::Cancelling | cfa4_tasks::State::Cancelled)))
}

/// Cancels a job without waiting long for the service and forgets it.
pub(crate) fn abort(s: &mut Session, id: &str) {
    if s.ai_infer.jobs.get(id).is_some_and(|j| j.waiting.is_none()) {
        let _ = call_service("POST", "/v1/cancel", Some(&json!({"job_id": id})), CANCEL_TIMEOUT);
    }
    close(s, id, Outcome::Cancelled);
}

/// Ends every open generation (the service is being stopped).
pub(crate) fn close_all(s: &mut Session) {
    for (_, job) in std::mem::take(&mut s.ai_infer.jobs) {
        s.tasks.end(&job.task, Outcome::Cancelled);
    }
}

/// Hands a waiting job to the service once the queue admits it. `Ok(Some(reasons))`: still waiting.
fn launch(s: &mut Session, id: &str) -> Result<Option<Vec<String>>> {
    let Some(job) = s.ai_infer.jobs.get(id) else { return Err(bad("aiRuntime.infer", "no such job")) };
    if job.waiting.is_none() {
        return Ok(None);
    }
    let (task, class) = (job.task.clone(), job.class);
    match s.tasks.admit(&task, |h| h.fit(class, 0, 0)) {
        Admission::Wait(reasons) => return Ok(Some(reasons)),
        Admission::Refused(reason) => {
            close(s, id, Outcome::Failed);
            return Err(coded("RESOURCE_REJECTED", reason));
        }
        Admission::Start => {}
    }
    let Some(request) = s.ai_infer.jobs.get_mut(id).and_then(|j| j.waiting.take()) else { return Ok(None) };
    if let Err(e) = call_service("POST", "/v1/infer/start", Some(&request), START_TIMEOUT) {
        close(s, id, Outcome::Failed);
        return Err(e);
    }
    Ok(None)
}

/// The chunks from `after` on; a finished job is forgotten once they have been handed out.
pub(crate) fn step(s: &mut Session, id: &str, after: u64) -> Result<Value> {
    if let Some(reasons) = launch(s, id)? {
        return Ok(json!({"jobId": id, "state": "waiting", "waitReasons": reasons, "chunks": [], "next": 0, "done": false, "error": null}));
    }
    let body = json!({"job_id": id, "after": after});
    let mut reply = match call_service("POST", "/v1/infer/poll", Some(&body), POLL_TIMEOUT) {
        Ok(v) if v.is_object() => v,
        Ok(_) => {
            close(s, id, Outcome::Failed);
            return Err(coded("UNREADABLE", "the AI service sent an unreadable answer"));
        }
        // the service or its engine went away: the editor carries on, the job is over
        Err(e) => {
            close(s, id, Outcome::Failed);
            return Err(e);
        }
    };
    let done = reply["done"].as_bool() == Some(true);
    reply["jobId"] = json!(id);
    reply["state"] = json!(if done { "done" } else { "running" });
    if done {
        let outcome = match reply["error"]["kind"].as_str() {
            None if reply["error"].is_null() => Outcome::Succeeded,
            Some("cancelled") => Outcome::Cancelled,
            _ => Outcome::Failed,
        };
        close(s, id, outcome);
    }
    Ok(reply)
}

/// `wait: true`: collects the whole answer (command line and scripts).
fn collect(s: &mut Session, id: &str) -> Result<Value> {
    let started = Instant::now();
    let mut chunks: Vec<Value> = Vec::new();
    let mut after = 0;
    loop {
        let mut reply = step(s, id, after)?;
        if let Some(c) = reply["chunks"].as_array_mut() {
            chunks.append(c);
        }
        if reply["done"].as_bool() == Some(true) {
            reply["next"] = json!(chunks.len());
            reply["chunks"] = Value::Array(chunks);
            return Ok(reply);
        }
        after = reply["next"].as_u64().unwrap_or(after);
        if started.elapsed() > INFER_TIMEOUT {
            let _ = call_service("POST", "/v1/cancel", Some(&json!({"job_id": id})), POLL_TIMEOUT);
            close(s, id, Outcome::Cancelled);
            return Err(coded("TIMEOUT", "the generation did not finish in time"));
        }
        std::thread::sleep(POLL_PAUSE);
    }
}

/// Opens a job; [`step`] starts it when the queue admits it.
pub(crate) fn submit(s: &mut Session, mut request: Value, class: Class, label: &str, external: bool) -> Result<String> {
    if s.ai_infer.jobs.len() >= MAX_JOBS {
        return Err(coded("RESOURCE_REJECTED", "too many open generations; read or cancel one first"));
    }
    let task = s.tasks.new_id("ai-infer");
    let id = match request.get("job_id").and_then(Value::as_str).filter(|v| !v.is_empty()) {
        Some(v) => v.to_owned(),
        None => task.clone(),
    };
    if id.len() > MAX_ID_LEN || s.ai_infer.jobs.contains_key(&id) {
        return Err(coded("INVALID_REQUEST", "the job id is too long or already open"));
    }
    request["job_id"] = json!(id);
    // the open project, never what the caller claims
    request["project_uuid"] = json!(s.project.project_uuid);
    s.tasks.set_label(&task, label);
    s.ai_infer.jobs.insert(id.clone(), Job { task, waiting: Some(request), class, external });
    Ok(id)
}

pub(crate) fn infer(s: &mut Session, p: &Value) -> Result<Value> {
    let request = p.get("request").filter(|r| r.is_object()).cloned().ok_or_else(|| bad("aiRuntime.infer", "`request` (an object) is required"))?;
    crate::ai_api::preempt(s);
    let id = submit(s, request, Class::Interactive, "AI generation", false)?;
    if bool_p(p, "wait") == Some(true) {
        return collect(s, &id);
    }
    Ok(match launch(s, &id)? {
        None => json!({"jobId": id, "state": "running"}),
        Some(reasons) => json!({"jobId": id, "state": "waiting", "waitReasons": reasons}),
    })
}

pub(crate) fn poll(s: &mut Session, p: &Value) -> Result<Value> {
    let id = job_id(p)?;
    if !s.ai_infer.jobs.get(&id).is_some_and(|j| !j.external) {
        return Err(coded("INVALID_REQUEST", "no such job"));
    }
    step(s, &id, u64_p(p, "after").unwrap_or(0))
}

pub(crate) fn cancel(s: &mut Session, p: &Value) -> Result<Value> {
    let id = job_id(p)?;
    if s.ai_infer.jobs.get(&id).is_some_and(|j| j.external) {
        return Err(coded("INVALID_REQUEST", "no such job"));
    }
    if s.ai_infer.jobs.get(&id).is_some_and(|j| j.waiting.is_some()) {
        close(s, &id, Outcome::Cancelled);
        return Ok(json!({"ok": true}));
    }
    let reply = call_service("POST", "/v1/cancel", Some(&json!({"job_id": id})), POLL_TIMEOUT)?;
    // the queue slot is free now; the partial answer can still be polled
    if let Some(job) = s.ai_infer.jobs.get(&id) {
        let task = job.task.clone();
        s.tasks.end(&task, Outcome::Cancelled);
    }
    Ok(reply)
}
