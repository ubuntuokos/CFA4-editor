//! EF-R1: the first Rust audit writer (ADR 0008, master plan §5.3).
//!
//! [`AuditWriter::append`] hash-chains an [`cfa4_audit::AuditEvent`] into the existing
//! `cfa4_audit` schema (`lock_head` + `append`, installed by Python `cfa4_audit.migrate`; this
//! crate does not recreate that schema). When the database is missing or down the event is
//! written to [`crate::outbox::AuditOutbox`] and [`AuditWriter::flush`] delivers it later, so
//! editing never depends on PostgreSQL (AC-10) and no event is dropped.

use cfa4_audit::{AuditEvent, EventId, GENESIS_PREV_HASH, event_hash, parse_timestamp};

use crate::outbox::AuditOutbox;
use crate::{Store, StoreError};

/// Durable audit append: PostgreSQL when it is there, otherwise the local outbox.
pub struct AuditWriter {
    store: Option<Store>,
    outbox: AuditOutbox,
}

/// What a successful [`AuditWriter::append`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Appended {
    /// Written to `cfa4_audit.event`.
    Stored { event_id: EventId, seq: i64 },
    /// Queued locally; [`AuditWriter::flush`] will store it.
    Queued { event_id: EventId },
}

impl Appended {
    pub fn event_id(&self) -> &EventId {
        match self {
            Appended::Stored { event_id, .. } | Appended::Queued { event_id } => event_id,
        }
    }
}

/// Writer failures. Every variant is a value; CFA4 keeps running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuditWriteError {
    Invalid(cfa4_audit::AuditError),
    Store(StoreError),
    Chain { code: &'static str, detail: String },
}

impl AuditWriteError {
    pub fn code(&self) -> &'static str {
        match self {
            AuditWriteError::Invalid(e) => e.code(),
            AuditWriteError::Store(e) => e.code().as_str(),
            AuditWriteError::Chain { code, .. } => code,
        }
    }
}

impl std::fmt::Display for AuditWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuditWriteError::Invalid(e) => write!(f, "{e}"),
            AuditWriteError::Store(e) => write!(f, "{e}"),
            AuditWriteError::Chain { code, detail } => write!(f, "{code}: {detail}"),
        }
    }
}

impl std::error::Error for AuditWriteError {}

impl From<cfa4_audit::AuditError> for AuditWriteError {
    fn from(e: cfa4_audit::AuditError) -> Self {
        AuditWriteError::Invalid(e)
    }
}

impl From<StoreError> for AuditWriteError {
    fn from(e: StoreError) -> Self {
        AuditWriteError::Store(e)
    }
}

impl AuditWriter {
    /// Local-only writer: every append is queued. Used when there is no database.
    pub fn local(outbox_dir: impl Into<std::path::PathBuf>) -> Result<Self, AuditWriteError> {
        Ok(AuditWriter { store: None, outbox: AuditOutbox::open(outbox_dir)? })
    }

    /// Writer that tries `store` first and falls back to the outbox on unavailability.
    pub fn with_store(store: Store, outbox_dir: impl Into<std::path::PathBuf>) -> Result<Self, AuditWriteError> {
        Ok(AuditWriter { store: Some(store), outbox: AuditOutbox::open(outbox_dir)? })
    }

    /// Persist `event`. Returns its [`EventId`] (the plan's `AuditWriter::append`).
    pub async fn append(&self, event: AuditEvent) -> Result<EventId, AuditWriteError> {
        Ok(self.append_detailed(event).await?.event_id().clone())
    }

    /// Like [`Self::append`], and says whether the row is in PostgreSQL or in the outbox.
    pub async fn append_detailed(&self, event: AuditEvent) -> Result<Appended, AuditWriteError> {
        event.validate()?;
        if let Some(store) = &self.store {
            match write_postgres(store, &event).await {
                Ok(seq) => return Ok(Appended::Stored { event_id: event.event_id.clone(), seq }),
                Err(err) if is_unavailable(&err) => {}
                Err(err) => return Err(err),
            }
        }
        self.outbox.enqueue(&event)?;
        Ok(Appended::Queued { event_id: event.event_id.clone() })
    }

    /// Write queued events to PostgreSQL in order. Without a store this is a no-op that keeps the queue.
    pub async fn flush(&self) -> Result<usize, AuditWriteError> {
        let Some(store) = &self.store else { return Ok(0) };
        let pending = self.outbox.pending_events()?;
        let mut n = 0usize;
        for event in pending {
            match write_postgres(store, &event).await {
                Ok(_) => {
                    self.outbox.mark_flushed(event.event_id.as_str())?;
                    n = n.saturating_add(1);
                }
                Err(err) if is_unavailable(&err) => break,
                Err(AuditWriteError::Chain { code: "AUDIT_CHAIN_CONFLICT", detail }) if detail.contains("event_id") => {
                    self.outbox.mark_flushed(event.event_id.as_str())?;
                    n = n.saturating_add(1);
                }
                Err(err) => return Err(err),
            }
        }
        Ok(n)
    }

    /// Events waiting in the local queue.
    pub fn pending(&self) -> Result<usize, AuditWriteError> {
        Ok(self.outbox.pending_count()?)
    }
}

fn is_unavailable(err: &AuditWriteError) -> bool {
    matches!(err, AuditWriteError::Store(StoreError::Unavailable { .. })) || matches!(err, AuditWriteError::Chain { code: "AUDIT_SCHEMA_MISSING", .. })
}

async fn write_postgres(store: &Store, event: &AuditEvent) -> Result<i64, AuditWriteError> {
    let mut client = store.client().await?;
    let tx = client.transaction().await.map_err(StoreError::postgres)?;
    let present = tx.query_one("SELECT to_regclass('cfa4_audit.chain_head') IS NOT NULL", &[]).await.map_err(StoreError::postgres)?;
    let ready: bool = present.try_get(0).map_err(StoreError::postgres)?;
    if !ready {
        return Err(AuditWriteError::Chain { code: "AUDIT_SCHEMA_MISSING", detail: "cfa4_audit is not installed".into() });
    }
    if event_already_stored(&tx, event.event_id.as_str()).await? {
        tx.commit().await.map_err(StoreError::postgres)?;
        return Ok(0);
    }
    let head = tx
        .query_opt(
            "SELECT seq, hash, to_char(now_utc AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS recorded_at \
             FROM cfa4_audit.lock_head()",
            &[],
        )
        .await
        .map_err(map_pg)?;
    let Some(head) = head else {
        return Err(AuditWriteError::Chain { code: "AUDIT_CHAIN_BROKEN", detail: "the chain head is missing".into() });
    };
    let head_seq: i64 = head.try_get("seq").map_err(StoreError::postgres)?;
    let prev: Vec<u8> = head.try_get("hash").map_err(StoreError::postgres)?;
    let recorded_text: String = head.try_get("recorded_at").map_err(StoreError::postgres)?;
    let recorded_at = parse_timestamp(&recorded_text)?;
    let mut prev_hash = GENESIS_PREV_HASH;
    if prev.len() != 32 {
        return Err(AuditWriteError::Chain { code: "AUDIT_CHAIN_BROKEN", detail: "chain head hash is not 32 bytes".into() });
    }
    prev_hash.copy_from_slice(&prev);
    let seq = head_seq.checked_add(1).ok_or_else(|| AuditWriteError::Chain { code: "AUDIT_CHAIN_BROKEN", detail: "seq overflow".into() })?;
    let body = event.hashable(seq, recorded_at, &prev_hash)?;
    let digest = event_hash(&body)?;
    tx.execute("SELECT cfa4_audit.append($1::jsonb, $2, $3, $4)", &[&body, &digest.as_slice(), &prev_hash.as_slice(), &seq]).await.map_err(map_pg)?;
    tx.commit().await.map_err(StoreError::postgres)?;
    Ok(seq)
}

async fn event_already_stored(tx: &tokio_postgres::Transaction<'_>, event_id: &str) -> Result<bool, AuditWriteError> {
    match tx.query_opt("SELECT 1 FROM cfa4_audit.event WHERE event_id = $1::text::uuid LIMIT 1", &[&event_id]).await {
        Ok(row) => Ok(row.is_some()),
        Err(_) => Ok(false),
    }
}

fn map_pg(e: tokio_postgres::Error) -> AuditWriteError {
    if let Some(db) = e.as_db_error() {
        let code = db.code().code();
        if code == "AU003" {
            return AuditWriteError::Chain { code: "AUDIT_CHAIN_CONFLICT", detail: db.message().into() };
        }
        if code == "AU002" {
            return AuditWriteError::Chain { code: "AUDIT_CHAIN_BROKEN", detail: db.message().into() };
        }
        if code == "42501" {
            return AuditWriteError::Chain { code: "AUDIT_WRITE_DENIED", detail: db.message().into() };
        }
        if db.message().contains("cfa4_audit") && (code == "42P01" || code == "3F000") {
            return AuditWriteError::Chain { code: "AUDIT_SCHEMA_MISSING", detail: db.message().into() };
        }
    }
    AuditWriteError::Store(StoreError::postgres(e))
}

#[cfg(test)]
mod tests {
    use cfa4_audit::{
        ACTION_ADAPTER_STATE_CHANGED, ACTION_APPROVAL_GRANTED, ACTION_NETWORK_DENIED, ACTION_WORKER_STARTED, ActorKind, AuditEvent, EventFamily, Outcome,
    };
    use chrono::{TimeZone, Utc};
    use serde_json::json;

    use super::*;
    use crate::testdb::setup;

    fn temp_dir() -> std::path::PathBuf {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("cfa4-audit-outbox-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn event(action: &str, outcome: Outcome, reason: Option<&str>) -> AuditEvent {
        let at = Utc.with_ymd_and_hms(2026, 12, 22, 9, 0, 0).single().expect("time");
        let family = EventFamily::of_action(action).expect("family");
        AuditEvent::logged(
            family,
            action,
            ActorKind::System,
            "cfa4",
            "subject",
            "00000000-0000-7000-8000-000000000001",
            outcome,
            at,
            reason.map(str::to_owned),
            json!({}),
        )
        .expect("event")
    }

    #[tokio::test]
    async fn without_a_database_events_are_queued_and_survive_reopen() {
        let dir = temp_dir();
        let writer = AuditWriter::local(&dir).expect("open");
        let first = event(ACTION_ADAPTER_STATE_CHANGED, Outcome::Success, None);
        let second = event(ACTION_WORKER_STARTED, Outcome::Success, None);
        let third = event(ACTION_APPROVAL_GRANTED, Outcome::Success, None);
        let fourth = event(ACTION_NETWORK_DENIED, Outcome::Rejected, Some("NETWORK_DENIED"));
        let id1 = writer.append(first.clone()).await.expect("append");
        writer.append(second).await.expect("append");
        writer.append(third).await.expect("append");
        writer.append(fourth).await.expect("append");
        assert_eq!(id1, first.event_id);
        assert_eq!(writer.pending().expect("pending"), 4);
        assert_eq!(writer.flush().await.expect("flush"), 0);
        assert_eq!(writer.pending().expect("pending"), 4);
        drop(writer);
        let again = AuditWriter::local(&dir).expect("reopen");
        assert_eq!(again.pending().expect("pending"), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_store_without_the_audit_schema_queues_instead_of_failing() {
        let Some((_db, store)) = setup().await else { return };
        let dir = temp_dir();
        let writer = AuditWriter::with_store(store, &dir).expect("open");
        let ev = event(ACTION_ADAPTER_STATE_CHANGED, Outcome::Success, None);
        let appended = writer.append_detailed(ev).await.expect("append");
        assert!(matches!(appended, Appended::Queued { .. }));
        assert_eq!(writer.pending().expect("pending"), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
