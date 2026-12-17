//! The real [`ApprovalPort`] of the `cfa4-ai-jobs` loop and the `ai.job.approve` audit chain
//! (CFA4-AI-JOBS-001 WP5, D-G, D-I, D10).
//!
//! The loop only asks for `PENDING_REVIEW` and reads the person's decision: [`LedgerApprovalPort`]
//! binds that request to the session's `cfa4-approval` ledger (`Session.approvals`). The adapter
//! never writes `APPROVED`; that entry comes only from the human-only `ai.job.approve` command,
//! which runs on the GUI's own user-gesture path (ADR-0017). The same command writes each decision
//! into the `cfa4-audit` hash chain ([`AiJobAudit`]).

use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use cfa4_ai_jobs::{AiJobsError, ApprovalDecision, ApprovalPort, ApprovalRequest, ApprovalStatus};
use cfa4_approval::ApprovalStatus as LedgerStatus;
use cfa4_approval::{Actor, ApprovalLedger};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

/// How often the adapter reads the ledger while it waits for a person's decision.
const POLL_MS: u64 = 10;

/// The domain tag of the step review's content hash.
const REVIEW_HASH_DOMAIN: &[u8] = b"cfa4-ai-jobs/step-review/v1";

/// The hash chain of the `ai.job.approve` decisions, on the `cfa4-audit` rules: an event is a JSON
/// object with `seq`, `prev_hash`, `action`, the event's fields and `hash`
/// (`SHA-256("cfa4-audit/v1" || 0x00 || canonical bytes)` over every field except `hash`).
#[derive(Clone, Debug)]
pub struct AiJobAudit {
    seq: u64,
    prev_hash: String,
    events: Vec<Value>,
}

impl Default for AiJobAudit {
    fn default() -> Self {
        Self::new()
    }
}

impl AiJobAudit {
    /// A new chain at `seq = 1` with the genesis `prev_hash` of `cfa4-audit`.
    pub fn new() -> Self {
        Self { seq: 1, prev_hash: cfa4_audit::to_hex(&cfa4_audit::GENESIS_PREV_HASH), events: Vec::new() }
    }

    /// Appends the next event (`seq`, `prev_hash`, `action`, `fields`, `hash`) and returns it.
    /// Fields follow the `cfa4-audit` rules: only integers in the `int64` range, no floats.
    pub fn next(&mut self, action: &str, fields: Map<String, Value>) -> Result<Value, cfa4_audit::AuditError> {
        let mut event = Map::new();
        event.insert("seq".into(), Value::from(self.seq));
        event.insert("prev_hash".into(), Value::String(self.prev_hash.clone()));
        event.insert("action".into(), Value::String(action.to_owned()));
        for (key, value) in fields {
            event.insert(key, value);
        }
        let hash = cfa4_audit::event_hash(&Value::Object(event.clone()))?;
        let hex = cfa4_audit::to_hex(&hash);
        event.insert("hash".into(), Value::String(hex.clone()));
        self.seq = self.seq.saturating_add(1);
        self.prev_hash = hex;
        let event = Value::Object(event);
        self.events.push(event.clone());
        Ok(event)
    }

    /// Every event of the chain, in order.
    pub fn events(&self) -> &[Value] {
        &self.events
    }

    /// The last event, if any.
    pub fn last(&self) -> Option<&Value> {
        self.events.last()
    }
}

/// The real approval port: the session's `cfa4-approval` ledger behind a shared lock. The job loop
/// holds one, the `ai.job.approve` command holds the same ledger on the session.
#[derive(Clone)]
pub struct LedgerApprovalPort {
    ledger: Arc<Mutex<ApprovalLedger>>,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl LedgerApprovalPort {
    /// The port reads the system clock for the deadline.
    pub fn new(ledger: Arc<Mutex<ApprovalLedger>>) -> Self {
        Self::with_clock(ledger, Arc::new(system_now_ms))
    }

    /// The port reads `clock` (UTC milliseconds) for the deadline; tests use a fixed clock.
    pub fn with_clock(ledger: Arc<Mutex<ApprovalLedger>>, clock: Arc<dyn Fn() -> u64 + Send + Sync>) -> Self {
        Self { ledger, clock }
    }

    fn ledger(&self) -> MutexGuard<'_, ApprovalLedger> {
        self.ledger.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The 64 lower-case hex SHA-256 of the step review (task id, step, tool, input).
fn content_hash(request: &ApprovalRequest) -> String {
    let mut h = Sha256::new();
    h.update(REVIEW_HASH_DOMAIN);
    h.update([0u8]);
    let bytes = serde_json::to_vec(request).unwrap_or_default();
    h.update(&bytes);
    cfa4_audit::to_hex(&h.finalize())
}

#[async_trait]
impl ApprovalPort for LedgerApprovalPort {
    async fn request_review(&self, request: &ApprovalRequest) -> Result<ApprovalStatus, AiJobsError> {
        if request.version == 0 {
            return Err(AiJobsError::Approval("the step number must be 1 or more".into()));
        }
        let mut ledger = self.ledger();
        match ledger.status(&request.task_id, request.version) {
            Some(LedgerStatus::Approved) => return Ok(ApprovalStatus::Approved),
            Some(LedgerStatus::PendingReview) => return Ok(ApprovalStatus::PendingReview),
            Some(other) => {
                return Err(AiJobsError::Approval(format!("job `{}` step {} is {}, not PENDING_REVIEW", request.task_id, request.version, other.name())));
            }
            None => {}
        }
        // A new review: DRAFT, then PENDING_REVIEW with the run as the actor. Never APPROVED.
        ledger.register(&request.task_id, request.version, &content_hash(request)).map_err(|e| AiJobsError::Approval(e.to_string()))?;
        ledger
            .transition(&request.task_id, request.version, LedgerStatus::PendingReview, Actor::Run("ai-job".into()), false, false, "step review")
            .map_err(|e| AiJobsError::Approval(e.to_string()))?;
        Ok(ApprovalStatus::PendingReview)
    }

    async fn decision(&self, task_id: &str, version: u32, deadline_ms: u64, cancel: &CancellationToken) -> ApprovalDecision {
        loop {
            if cancel.is_cancelled() {
                return ApprovalDecision::Cancelled;
            }
            match self.ledger().status(task_id, version) {
                Some(LedgerStatus::Approved) => return ApprovalDecision::Approved,
                Some(LedgerStatus::Rejected | LedgerStatus::Superseded | LedgerStatus::Quarantined) => return ApprovalDecision::Rejected,
                Some(LedgerStatus::PendingReview | LedgerStatus::Draft) | None => {}
            }
            if (self.clock)() >= deadline_ms {
                return ApprovalDecision::Expired;
            }
            tokio::select! {
                _ = cancel.cancelled() => return ApprovalDecision::Cancelled,
                _ = tokio::time::sleep(std::time::Duration::from_millis(POLL_MS)) => {}
            }
        }
    }
}

/// UTC milliseconds of the system clock.
pub fn system_now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)).unwrap_or(0)
}
