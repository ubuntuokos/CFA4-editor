//! `ai.job.submit|list|cancel` (CFA4-AI-JOBS-001 WP8, editor side).

use crate::{EngineError, Session};
use cfa4_ai_jobs::{Checkpoint, JobJournal, Step};
use cfa4_approval::{Actor, ApprovalStatus};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const ASSET: &str = "0190a000-0000-7000-8000-000000000001";
const JOB: &str = "ai-job-0190a000-0000-7000-8000-000000000001-1";

fn submit(s: &mut Session) -> Value {
    s.execute("ai.job.submit", json!({"capability": "media.summary", "implementation": "llm-local", "assetId": ASSET})).unwrap()
}

#[derive(Clone, Default)]
struct Rec(Arc<Mutex<Vec<Value>>>);
impl JobJournal for Rec {
    fn checkpoint(&mut self, _: &Checkpoint) {}
    fn step(&mut self, _: &Step) {}
    fn audit(&mut self, event: &Value) {
        self.0.lock().unwrap().push(event.clone());
    }
}

fn pending(s: &Session, version: u32) {
    let mut l = s.approvals.lock().unwrap();
    l.register(JOB, version, &"a".repeat(64)).unwrap();
    l.transition(JOB, version, ApprovalStatus::PendingReview, Actor::Run("run-1".into()), false, false, "review").unwrap();
}

#[test]
fn submit_registers_the_job_once_and_lists_it() {
    let mut s = Session::default();
    let out = submit(&mut s);
    assert_eq!(out["id"], JOB);
    assert_eq!(out["existing"], false);
    assert_eq!(out["capability"], "media.summary");
    assert_eq!(s.tasks.task(JOB).map(|t| t.id), Some(JOB.to_owned()), "the task queue knows the job");
    let again = submit(&mut s);
    assert_eq!(again["existing"], true, "the same job twice is the same id");
    assert_eq!(s.ai_jobs.len(), 1);
    assert_eq!(s.ai_job_audit.events().len(), 1, "only the first submit is an event");
    let list = s.execute("ai.job.list", json!({})).unwrap();
    assert_eq!(list["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(list["jobs"][0]["id"], JOB);
    let none = s.execute("ai.job.list", json!({"state": "no-such-state"})).unwrap();
    assert!(none["jobs"].as_array().unwrap().is_empty());
}

#[test]
fn bad_input_is_refused_and_registers_nothing() {
    let mut s = Session::default();
    for p in [
        json!({"implementation": "x", "assetId": ASSET}),
        json!({"capability": "Media Summary", "implementation": "x", "assetId": ASSET}),
        json!({"capability": "a", "implementation": "x", "assetId": "not-a-uuid"}),
        json!({"capability": "a", "implementation": "x", "assetId": ASSET, "generation": 0}),
        json!({"capability": "a", "implementation": "x", "assetId": ASSET, "routeDecision": "text"}),
    ] {
        let err = s.execute("ai.job.submit", p.clone()).unwrap_err();
        assert!(matches!(err, EngineError::BadParams { .. }), "{p}: {err}");
    }
    assert!(s.ai_jobs.is_empty());
    assert!(s.ai_job_audit.events().is_empty());
    let err = s.execute("ai.job.cancel", json!({"id": JOB})).unwrap_err();
    assert!(matches!(err, EngineError::BadParams { .. }), "{err}");
}

#[test]
fn cancel_ends_the_task_and_rejects_pending_steps_never_approves() {
    let mut s = Session::default();
    submit(&mut s);
    pending(&s, 1);
    pending(&s, 2);
    s.approvals.lock().unwrap().transition(JOB, 2, ApprovalStatus::Approved, Actor::User("person".into()), false, false, "ok").unwrap();
    let before = s.execute("ai.job.list", json!({})).unwrap();
    assert_eq!(before["jobs"][0]["pendingApprovals"], json!([1]));
    let out = s.execute("ai.job.cancel", json!({"id": JOB})).unwrap();
    assert_eq!(out["rejectedSteps"], json!([1]));
    let l = s.approvals.lock().unwrap();
    assert_eq!(l.status(JOB, 1), Some(ApprovalStatus::Rejected));
    assert_eq!(l.status(JOB, 2), Some(ApprovalStatus::Approved), "an earlier decision of a person stays");
    drop(l);
    assert!(s.tasks.task(JOB).unwrap().state.is_terminal());
    let again = s.execute("ai.job.cancel", json!({"id": JOB})).unwrap();
    assert_eq!(again["id"], JOB, "cancelling a finished job is a no-op");
    assert_eq!(s.ai_job_audit.events().len(), 2, "submit and one cancel");
}

#[test]
fn the_audit_events_reach_the_bound_journal_and_approve_stays_human_only() {
    let mut s = Session::default();
    let rec = Rec::default();
    s.ai_jobs.set_journal(Box::new(rec.clone()));
    submit(&mut s);
    s.execute("ai.job.cancel", json!({"id": JOB})).unwrap();
    let got = rec.0.lock().unwrap().clone();
    assert_eq!(got.len(), 2);
    assert_eq!(got[0]["action"], "ai.job.submit");
    assert_eq!(got[1]["prev_hash"], got[0]["hash"], "one chain");
    let err = s.execute("ai.job.approve", json!({"id": JOB, "version": 1, "action": "approve"})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)));
    let list = s.execute("command.list", json!({})).unwrap();
    let ids: Vec<&str> = list.as_array().unwrap().iter().filter_map(|c| c["id"].as_str()).collect();
    for id in ["ai.job.submit", "ai.job.list", "ai.job.cancel", "ai.job.approve"] {
        assert!(ids.contains(&id), "{id}");
    }
    assert!(list.as_array().unwrap().iter().filter(|c| c["humanOnly"] == true).all(|c| c["id"] != "ai.job.submit" && c["id"] != "ai.job.cancel"));
}
