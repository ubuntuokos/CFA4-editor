//! `adapters.registry` and `adapters.event` (CFA4-ADAPTER-REGISTRY-001 §5.4, AR-5): the durable
//! record of the Adapter Registry's state changes. The event chain is append-only (a trigger) and
//! hashed by the `cfa4-audit` rules. Write only: the editor's switches live in its preferences.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use serde_json::{Value, json};

use crate::{Store, StoreConfig, StoreError, role};

/// A call that gets no answer in this time fails.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(3);
const QUEUE: usize = 16;
const ZERO_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// One state change of one adapter, with the row it leaves behind.
#[derive(Clone, Debug)]
pub struct AdapterChange {
    pub adapter_id: String,
    pub from_state: String,
    pub to_state: String,
    /// `ADAPTER_OK` or another `ADAPTER_*` code.
    pub reason_code: String,
    pub reason_detail: String,
    /// `compatible`, `pending_review` or `incompatible`.
    pub gpl3_compat: String,
    pub descriptor: Value,
}

impl Store {
    /// Writes the row of the adapter and appends the event to the chain, in one transaction.
    pub async fn adapter_record(&self, change: &AdapterChange) -> Result<(), StoreError> {
        let fail = |e: tokio_postgres::Error| StoreError::Query { detail: crate::postgres_detail(&e) };
        let mut client = self.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        role::assume(&tx, "cfa4_app_adapters").await?;
        // one writer of the chain at a time
        tx.execute("SELECT pg_advisory_xact_lock(hashtext('cfa4.adapters.event'))", &[]).await.map_err(fail)?;
        tx.execute(
            "INSERT INTO adapters.registry (adapter_id, state, gpl3_compat, descriptor, reason_code, reason_detail) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (adapter_id) DO UPDATE SET state = EXCLUDED.state, \
             gpl3_compat = EXCLUDED.gpl3_compat, descriptor = EXCLUDED.descriptor, reason_code = EXCLUDED.reason_code, \
             reason_detail = EXCLUDED.reason_detail, updated_at = now()",
            &[&change.adapter_id, &change.to_state, &change.gpl3_compat, &change.descriptor, &change.reason_code, &change.reason_detail],
        )
        .await
        .map_err(fail)?;
        let last = tx.query_opt("SELECT seq, hash FROM adapters.event ORDER BY seq DESC LIMIT 1", &[]).await.map_err(fail)?;
        let (seq, prev) = match last {
            Some(row) => (row.try_get::<_, i64>(0).map_err(fail)?, row.try_get::<_, String>(1).map_err(fail)?),
            None => (0, ZERO_HASH.to_owned()),
        };
        let seq = seq.checked_add(1).ok_or_else(|| StoreError::Query { detail: "adapter event sequence is full".into() })?;
        let event = json!({
            "schema_ver": 1,
            "type": "adapter.state_changed",
            "adapter_id": change.adapter_id,
            "from_state": change.from_state,
            "to_state": change.to_state,
            "reason_code": change.reason_code,
            "actor_kind": "os_user",
            "seq": seq,
            "prev_hash": prev,
        });
        let hash = cfa4_audit::to_hex(&cfa4_audit::event_hash(&event).map_err(|e| StoreError::Query { detail: e.to_string() })?);
        tx.execute(
            "INSERT INTO adapters.event (seq, adapter_id, from_state, to_state, reason_code, event, prev_hash, hash) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[&seq, &change.adapter_id, &change.from_state, &change.to_state, &change.reason_code, &event, &prev, &hash],
        )
        .await
        .map_err(fail)?;
        tx.commit().await.map_err(fail)
    }
}

type Call = (AdapterChange, SyncSender<Result<(), StoreError>>);

/// A thread of its own holds the database connection; a call waits at most [`CALL_TIMEOUT`].
pub struct StoreAdapters {
    tx: SyncSender<Call>,
}

impl StoreAdapters {
    /// Connect and start the writer thread; waits at most `startup`.
    pub fn start(config: StoreConfig, startup: Duration) -> Result<StoreAdapters, StoreError> {
        let (tx, rx) = sync_channel::<Call>(QUEUE);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), StoreError>>();
        std::thread::Builder::new()
            .name("cfa4-adapters".into())
            .spawn(move || {
                // the writer must never take the process down
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(config, rx, ready_tx)));
            })
            .map_err(StoreError::unavailable)?;
        match ready_rx.recv_timeout(startup) {
            Ok(Ok(())) => Ok(StoreAdapters { tx }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(StoreError::unavailable(std::io::Error::new(std::io::ErrorKind::TimedOut, "the adapter writer did not start"))),
        }
    }

    pub fn record(&self, change: AdapterChange) -> Result<(), String> {
        let (reply_tx, reply_rx) = sync_channel(1);
        self.tx.try_send((change, reply_tx)).map_err(|_| "the adapter writer is busy or stopped".to_owned())?;
        match reply_rx.recv_timeout(CALL_TIMEOUT) {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(RecvTimeoutError::Timeout) => Err("the database did not answer in time".into()),
            Err(RecvTimeoutError::Disconnected) => Err("the adapter writer stopped".into()),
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
    while let Ok((change, reply)) = rx.recv() {
        let _ = reply.send(rt.block_on(store.adapter_record(&change)));
    }
}

#[cfg(test)]
mod tests;
