//! The real approval port of the `cfa4-ai-jobs` loop (CFA4-AI-JOBS-001 WP5, D-I, D10): the
//! adapter reads the session's `cfa4-approval` ledger and never approves by itself.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cfa4_ai_jobs::{ApprovalDecision, ApprovalPort, ApprovalRequest, ApprovalStatus};
use cfa4_approval::{Actor, ApprovalLedger, ApprovalStatus as LedgerStatus};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::ai_jobs_approval::LedgerApprovalPort;

const JOB: &str = "ai-job-0190a000-0000-7000-8000-000000000001-1";

fn request(version: u32) -> ApprovalRequest {
    ApprovalRequest { task_id: JOB.into(), version, tool: "tasks.check".into(), input: json!({"id": "t"}) }
}

fn ledger() -> Arc<Mutex<ApprovalLedger>> {
    Arc::new(Mutex::new(ApprovalLedger::new()))
}

#[tokio::test]
async fn a_new_request_waits_in_pending_review_and_writes_no_approval() {
    let ledger = ledger();
    let port = LedgerApprovalPort::new(ledger.clone());
    let status = port.request_review(&request(1)).await.unwrap();
    assert_eq!(status, ApprovalStatus::PendingReview);
    {
        let l = ledger.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(l.status(JOB, 1), Some(LedgerStatus::PendingReview));
        assert!(l.approved(JOB, 1).is_none(), "the adapter can never hand out the Approved token");
        let last = l.log().last().unwrap();
        assert_eq!(last.to, LedgerStatus::PendingReview);
        assert_eq!(last.actor, Actor::Run("ai-job".into()));
    }
    // asking again for the same pending review is a no-op, not a second record
    assert_eq!(port.request_review(&request(1)).await.unwrap(), ApprovalStatus::PendingReview);
    assert_eq!(ledger.lock().unwrap_or_else(|e| e.into_inner()).log().len(), 1);
}

#[tokio::test]
async fn approved_after_a_person_approves() {
    let ledger = ledger();
    let port = LedgerApprovalPort::new(ledger.clone());
    assert_eq!(port.request_review(&request(1)).await.unwrap(), ApprovalStatus::PendingReview);
    ledger.lock().unwrap_or_else(|e| e.into_inner()).transition(JOB, 1, LedgerStatus::Approved, Actor::User("person".into()), false, false, "ok").unwrap();
    let decision = port.decision(JOB, 1, u64::MAX, &CancellationToken::new()).await;
    assert_eq!(decision, ApprovalDecision::Approved);
    assert_eq!(port.request_review(&request(1)).await.unwrap(), ApprovalStatus::Approved, "an approved review stays approved");
}

#[tokio::test]
async fn rejected_and_quarantined_are_rejected() {
    for (to, note) in [(LedgerStatus::Rejected, "no"), (LedgerStatus::Quarantined, "bad")] {
        let ledger = ledger();
        let port = LedgerApprovalPort::new(ledger.clone());
        assert_eq!(port.request_review(&request(1)).await.unwrap(), ApprovalStatus::PendingReview);
        ledger.lock().unwrap_or_else(|e| e.into_inner()).transition(JOB, 1, to, Actor::User("person".into()), false, false, note).unwrap();
        let decision = port.decision(JOB, 1, u64::MAX, &CancellationToken::new()).await;
        assert_eq!(decision, ApprovalDecision::Rejected, "{to:?}");
    }
}

#[tokio::test]
async fn a_past_deadline_expires_and_a_cancelled_token_cancels() {
    let ledger = ledger();
    let now = Arc::new(AtomicU64::new(1_000));
    let clock_now = now.clone();
    let port = LedgerApprovalPort::with_clock(ledger.clone(), Arc::new(move || clock_now.load(Ordering::Relaxed)));
    assert_eq!(port.request_review(&request(1)).await.unwrap(), ApprovalStatus::PendingReview);
    assert_eq!(port.decision(JOB, 1, 1_000, &CancellationToken::new()).await, ApprovalDecision::Expired, "the deadline is reached");

    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let waiting = tokio::spawn(async move { port.decision(JOB, 1, u64::MAX, &cancel).await });
    tokio::task::yield_now().await;
    token.cancel();
    assert_eq!(waiting.await.unwrap(), ApprovalDecision::Cancelled);
}

#[tokio::test]
async fn a_bad_version_or_already_decided_review_is_refused() {
    let ledger = ledger();
    let port = LedgerApprovalPort::new(ledger.clone());
    let err = port.request_review(&request(0)).await.unwrap_err();
    assert_eq!(err.code(), "AIJOB_APPROVAL");

    assert_eq!(port.request_review(&request(2)).await.unwrap(), ApprovalStatus::PendingReview);
    ledger.lock().unwrap_or_else(|e| e.into_inner()).transition(JOB, 2, LedgerStatus::Rejected, Actor::User("person".into()), false, false, "no").unwrap();
    let err = port.request_review(&request(2)).await.unwrap_err();
    assert_eq!(err.code(), "AIJOB_APPROVAL");
    assert!(err.to_string().contains("REJECTED"), "{err}");
}
