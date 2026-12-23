//! `ai.job.approve` (CFA4-AI-JOBS-001 WP5, D-G, ADR-0017): a person's decision on an AI job step's
//! writing tool call. The shared entry point refuses it; the GUI gesture path runs it, and it is
//! the only writer of `APPROVED` on the approval ledger.

use crate::{EngineError, Session};
use cfa4_approval::{Actor, ApprovalStatus};
use serde_json::json;

const JOB: &str = "ai-job-0190a000-0000-7000-8000-000000000001-1";

fn pending(s: &mut Session, id: &str, version: u32) {
    let hash = "a".repeat(64);
    s.approvals.register(id, version, &hash).unwrap();
    s.approvals.transition(id, version, ApprovalStatus::PendingReview, Actor::Run("run-1".into()), false, false, "step review").unwrap();
}

#[test]
fn the_shared_entry_point_refuses_ai_job_approve_and_writes_nothing() {
    let mut s = Session::default();
    pending(&mut s, JOB, 1);
    let err = s.execute("ai.job.approve", json!({"id": JOB, "version": 1, "action": "approve"})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
    assert_eq!(s.approvals.status(JOB, 1), Some(ApprovalStatus::PendingReview), "the agent path changed nothing");
    assert!(s.approvals.approved(JOB, 1).is_none(), "an agent can never obtain the Approved token");
    let list = s.execute("command.list", json!({})).unwrap();
    assert!(list.as_array().unwrap().iter().any(|c| c["id"] == "ai.job.approve" && c["humanOnly"] == true));
}

#[test]
fn a_person_approves_a_pending_step_and_the_version_is_checked() {
    let mut s = Session::default();
    pending(&mut s, JOB, 1);
    // a wrong or absent version is refused and changes nothing
    for version in [2u32, 99] {
        let err = s.execute_human("ai.job.approve", json!({"id": JOB, "version": version, "action": "approve"})).unwrap_err();
        assert!(matches!(err, EngineError::StaleVersion { .. }), "version {version}: {err}");
        assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
    }
    // version 0 is no step number at all
    assert!(s.execute_human("ai.job.approve", json!({"id": JOB, "version": 0, "action": "approve"})).is_err());
    assert_eq!(s.approvals.status(JOB, 1), Some(ApprovalStatus::PendingReview));
    let err = s.execute_human("ai.job.approve", json!({"id": "no-such-job", "version": 1, "action": "approve"})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
    assert!(s.approvals.approved(JOB, 1).is_none());

    let r = s.execute_human("ai.job.approve", json!({"id": JOB, "version": 1, "action": "approve", "note": "checked the clips"})).unwrap();
    assert_eq!(r["status"], "APPROVED");
    assert_eq!(r["note"], "checked the clips");
    assert_eq!(s.approvals.status(JOB, 1), Some(ApprovalStatus::Approved));
    assert!(s.approvals.approved(JOB, 1).is_some(), "the ledger hands out the Approved token");
    let log = s.approvals.log();
    let last = log.last().unwrap();
    assert_eq!((last.from, last.to), (ApprovalStatus::PendingReview, ApprovalStatus::Approved));
    assert!(matches!(last.actor, Actor::User(_)), "only a person approved it: {:?}", last.actor);

    // a decided version cannot be approved again
    let err = s.execute_human("ai.job.approve", json!({"id": JOB, "version": 1, "action": "approve"})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
    // unknown actions are refused before anything changes
    pending(&mut s, "ai-job-other-1", 1);
    let err = s.execute_human("ai.job.approve", json!({"id": "ai-job-other-1", "version": 1, "action": "later"})).unwrap_err();
    assert!(err.to_string().contains("unknown action"), "{err}");
    assert_eq!(s.approvals.status("ai-job-other-1", 1), Some(ApprovalStatus::PendingReview));
}

#[test]
fn reject_and_expire_close_the_review() {
    let mut s = Session::default();
    pending(&mut s, "job-reject", 1);
    let r = s.execute_human("ai.job.approve", json!({"id": "job-reject", "version": 1, "action": "reject", "note": "no"})).unwrap();
    assert_eq!(r["status"], "REJECTED");
    assert_eq!(s.approvals.status("job-reject", 1), Some(ApprovalStatus::Rejected));
    assert!(s.approvals.approved("job-reject", 1).is_none());

    // an expired review is closed with an expired note and cannot be approved afterwards
    pending(&mut s, "job-expire", 2);
    let r = s.execute_human("ai.job.approve", json!({"id": "job-expire", "version": 2, "action": "expire"})).unwrap();
    assert_eq!(r["status"], "REJECTED");
    assert_eq!(r["note"], "expired");
    assert_eq!(s.approvals.status("job-expire", 2), Some(ApprovalStatus::Rejected));
    let err = s.execute_human("ai.job.approve", json!({"id": "job-expire", "version": 2, "action": "approve"})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_VERSION"), "{err}");
}
