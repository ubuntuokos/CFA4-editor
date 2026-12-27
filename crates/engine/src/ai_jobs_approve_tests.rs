//! `ai.job.approve` (CFA4-AI-JOBS-001 WP5, D-G, ADR-0017): a person's decision on an AI job step's
//! writing tool call. The shared entry point refuses it; the GUI gesture path runs it, and it is
//! the only writer of `APPROVED` on the approval ledger. Each decision goes into the audit chain.

use crate::{EngineError, Session};
use cfa4_approval::{Actor, ApprovalStatus};
use serde_json::{Value, json};

const JOB: &str = "ai-job-0190a000-0000-7000-8000-000000000001-1";

fn pending(s: &mut Session, id: &str, version: u32) {
    let hash = "a".repeat(64);
    let mut ledger = s.approvals.lock().unwrap_or_else(|e| e.into_inner());
    ledger.register(id, version, &hash).unwrap();
    ledger.transition(id, version, ApprovalStatus::PendingReview, Actor::Run("run-1".into()), false, false, "step review").unwrap();
}

fn status(s: &Session, id: &str, version: u32) -> Option<ApprovalStatus> {
    s.approvals.lock().unwrap_or_else(|e| e.into_inner()).status(id, version)
}

fn approved(s: &Session, id: &str, version: u32) -> bool {
    s.approvals.lock().unwrap_or_else(|e| e.into_inner()).approved(id, version).is_some()
}

#[test]
fn the_shared_entry_point_refuses_ai_job_approve_and_writes_nothing() {
    let mut s = Session::default();
    pending(&mut s, JOB, 1);
    let err = s.execute("ai.job.approve", json!({"id": JOB, "version": 1, "action": "approve"})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
    assert_eq!(status(&s, JOB, 1), Some(ApprovalStatus::PendingReview), "the agent path changed nothing");
    assert!(!approved(&s, JOB, 1), "an agent can never obtain the Approved token");
    assert!(s.ai_job_audit.events().is_empty(), "a refused call writes no audit event");
    let list = s.execute("command.list", json!({})).unwrap();
    assert!(list.as_array().unwrap().iter().any(|c| c["id"] == "ai.job.approve" && c["humanOnly"] == true));
}

#[test]
fn a_person_approves_a_pending_step_and_the_version_is_checked() {
    let mut s = Session::default();
    pending(&mut s, JOB, 1);
    // a wrong or absent version is refused and changes nothing
    for version in [2u32, 99] {
        let err = s.execute_human_from_gui("ai.job.approve", json!({"id": JOB, "version": version, "action": "approve"})).unwrap_err();
        assert!(matches!(err, EngineError::StaleVersion { .. }), "version {version}: {err}");
        assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
    }
    // version 0 is no step number at all
    assert!(s.execute_human_from_gui("ai.job.approve", json!({"id": JOB, "version": 0, "action": "approve"})).is_err());
    assert_eq!(status(&s, JOB, 1), Some(ApprovalStatus::PendingReview));
    let err = s.execute_human_from_gui("ai.job.approve", json!({"id": "no-such-job", "version": 1, "action": "approve"})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
    assert!(!approved(&s, JOB, 1));
    assert!(s.ai_job_audit.events().is_empty(), "no refused decision is audited");

    let r = s.execute_human_from_gui("ai.job.approve", json!({"id": JOB, "version": 1, "action": "approve", "note": "checked the clips"})).unwrap();
    assert_eq!(r["status"], "APPROVED");
    assert_eq!(r["note"], "checked the clips");
    assert_eq!(r["audit"]["seq"], json!(1));
    assert_eq!(status(&s, JOB, 1), Some(ApprovalStatus::Approved));
    assert!(approved(&s, JOB, 1), "the ledger hands out the Approved token");
    let log = s.approvals.lock().unwrap_or_else(|e| e.into_inner()).log().to_vec();
    let last = log.last().unwrap();
    assert_eq!((last.from, last.to), (ApprovalStatus::PendingReview, ApprovalStatus::Approved));
    assert!(matches!(last.actor, Actor::User(_)), "only a person approved it: {:?}", last.actor);

    // a decided version cannot be approved again
    let err = s.execute_human_from_gui("ai.job.approve", json!({"id": JOB, "version": 1, "action": "approve"})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
    // unknown actions are refused before anything changes
    pending(&mut s, "ai-job-other-1", 1);
    let err = s.execute_human_from_gui("ai.job.approve", json!({"id": "ai-job-other-1", "version": 1, "action": "later"})).unwrap_err();
    assert!(err.to_string().contains("unknown action"), "{err}");
    assert_eq!(status(&s, "ai-job-other-1", 1), Some(ApprovalStatus::PendingReview));
}

#[test]
fn reject_and_expire_close_the_review() {
    let mut s = Session::default();
    pending(&mut s, "job-reject", 1);
    let r = s.execute_human_from_gui("ai.job.approve", json!({"id": "job-reject", "version": 1, "action": "reject", "note": "no"})).unwrap();
    assert_eq!(r["status"], "REJECTED");
    assert_eq!(status(&s, "job-reject", 1), Some(ApprovalStatus::Rejected));
    assert!(!approved(&s, "job-reject", 1));

    // an expired review is closed with an expired note and cannot be approved afterwards
    pending(&mut s, "job-expire", 2);
    let r = s.execute_human_from_gui("ai.job.approve", json!({"id": "job-expire", "version": 2, "action": "expire"})).unwrap();
    assert_eq!(r["status"], "REJECTED");
    assert_eq!(r["note"], "expired");
    assert_eq!(status(&s, "job-expire", 2), Some(ApprovalStatus::Rejected));
    let err = s.execute_human_from_gui("ai.job.approve", json!({"id": "job-expire", "version": 2, "action": "approve"})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
}

#[test]
fn each_decision_goes_into_the_audit_chain() {
    let mut s = Session::default();
    pending(&mut s, "job-a", 1);
    let first = s.execute_human_from_gui("ai.job.approve", json!({"id": "job-a", "version": 1, "action": "approve", "note": "ok"})).unwrap();
    pending(&mut s, "job-b", 3);
    let second = s.execute_human_from_gui("ai.job.approve", json!({"id": "job-b", "version": 3, "action": "reject", "note": "no"})).unwrap();
    assert_eq!(second["audit"]["seq"], json!(2));

    let events = s.ai_job_audit.events().to_vec();
    assert_eq!(events.len(), 2);
    let e1 = &events[0];
    assert_eq!(e1["seq"], json!(1));
    assert_eq!(e1["action"], json!("ai.job.approve"));
    assert_eq!(e1["prev_hash"], json!(cfa4_audit::to_hex(&cfa4_audit::GENESIS_PREV_HASH)));
    assert_eq!(e1["task_id"], json!("job-a"));
    assert_eq!(e1["step"], json!(1));
    assert_eq!(e1["decision"], json!("APPROVED"));
    assert_eq!(e1["actor"], json!("person"));
    assert_eq!(e1["note"], json!("ok"));
    assert_eq!(e1["ledger_seq"], json!(1));
    assert_eq!(first["audit"]["hash"], e1["hash"]);
    let e2 = &events[1];
    assert_eq!(e2["prev_hash"], e1["hash"], "the chain links the events");
    assert_eq!(e2["decision"], json!("REJECTED"));
    assert_eq!(e2["step"], json!(3));
    assert_eq!(s.ai_job_audit.last(), Some(e2));
    for event in &events {
        let hash = cfa4_audit::event_hash(event).unwrap();
        assert_eq!(event["hash"], Value::String(cfa4_audit::to_hex(&hash)));
    }
}
