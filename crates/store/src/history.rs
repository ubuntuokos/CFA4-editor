//! Reading the session rows back (CFA4-TASK-CONTROL-CENTER-001 T2): the [`TaskHistory`] the
//! application injects into the engine. A thread of its own holds the database connection; a call
//! waits at most [`CALL_TIMEOUT`], so a slow or stopped database is an error, never a hang.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use cfa4_tasks::{HistoryCursor, HistoryEntry, HistoryPage, MAX_HISTORY, TaskHistory};
use serde::Deserialize;

use crate::{Store, StoreConfig, StoreError};

/// A call that gets no answer in this time fails.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(3);
/// Calls waiting for the worker; more are refused at once.
const QUEUE: usize = 8;
/// States of an ended task.
const ENDED: [&str; 4] = ["succeeded", "failed", "cancelled", "interrupted"];

/// What the history reads of a stored document.
#[derive(Deserialize)]
struct Doc {
    id: String,
    label: Option<String>,
    error: Option<String>,
}

impl Store {
    /// Up to `limit` ended tasks older than `before`, newest first.
    pub async fn task_history(&self, limit: usize, before: Option<&HistoryCursor>) -> Result<HistoryPage, StoreError> {
        let client = self.client().await?;
        let limit = limit.min(MAX_HISTORY);
        let ended: Vec<String> = ENDED.iter().map(|s| (*s).to_owned()).collect();
        let (us, session, id) = before.map_or((i64::MAX, "", ""), |c| (c.updated_us, c.session.as_str(), c.id.as_str()));
        let sql_limit = i64::try_from(limit).unwrap_or(0);
        let rows = client
            .query(
                "SELECT session, id, state, doc, (extract(epoch from updated_at) * 1000000)::bigint AS us FROM tasks.session_task WHERE state = ANY($1) AND ((extract(epoch from updated_at) * 1000000)::bigint, session, id) < ($2::bigint, $3::text, $4::text) ORDER BY us DESC, session DESC, id DESC LIMIT $5",
                &[&ended, &us, &session, &id, &sql_limit],
            )
            .await
            .map_err(StoreError::query)?;
        let mut page = HistoryPage::default();
        let full = limit > 0 && rows.len() == limit;
        for r in rows {
            let session: String = r.try_get("session").map_err(StoreError::query)?;
            let id: String = r.try_get("id").map_err(StoreError::query)?;
            let us: i64 = r.try_get("us").map_err(StoreError::query)?;
            if full {
                page.next = Some(HistoryCursor { updated_us: us, session: session.clone(), id: id.clone() });
            }
            let doc = r.try_get::<_, serde_json::Value>("doc").ok().and_then(|v| Doc::deserialize(v).ok()).filter(|d| d.id == id);
            let Some(doc) = doc else {
                page.skipped = page.skipped.saturating_add(1);
                continue;
            };
            page.entries.push(HistoryEntry {
                id,
                session,
                state: r.try_get("state").map_err(StoreError::query)?,
                name: doc.label,
                error: doc.error,
                updated_at: u64::try_from(us / 1000).unwrap_or(0),
            });
        }
        Ok(page)
    }
}

type Request = (usize, Option<HistoryCursor>, SyncSender<Result<HistoryPage, StoreError>>);

pub struct StoreHistory {
    tx: SyncSender<Request>,
}

impl StoreHistory {
    /// Connect and start the reader thread; waits at most `startup`. The schema is brought up to
    /// date by the writer ([`crate::mirror::SessionMirror`]) or here, whichever comes first.
    pub fn start(config: StoreConfig, startup: Duration) -> Result<StoreHistory, StoreError> {
        let (tx, rx) = sync_channel::<Request>(QUEUE);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), StoreError>>();
        std::thread::Builder::new()
            .name("cfa4-task-history".into())
            .spawn(move || {
                // the reader must never take the process down
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(config, rx, ready_tx)));
            })
            .map_err(StoreError::unavailable)?;
        match ready_rx.recv_timeout(startup) {
            Ok(Ok(())) => Ok(StoreHistory { tx }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(StoreError::unavailable(std::io::Error::new(std::io::ErrorKind::TimedOut, "the task history did not start"))),
        }
    }
}

impl TaskHistory for StoreHistory {
    fn history(&self, limit: usize, before: Option<&HistoryCursor>) -> Result<HistoryPage, String> {
        let (reply_tx, reply_rx) = sync_channel(1);
        self.tx.try_send((limit, before.cloned(), reply_tx)).map_err(|_| "the task history is busy or stopped".to_owned())?;
        match reply_rx.recv_timeout(CALL_TIMEOUT) {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(RecvTimeoutError::Timeout) => Err("the task history did not answer in time".into()),
            Err(RecvTimeoutError::Disconnected) => Err("the task history stopped".into()),
        }
    }
}

fn run(config: StoreConfig, rx: Receiver<Request>, ready: std::sync::mpsc::Sender<Result<(), StoreError>>) {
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
    while let Ok((limit, before, reply)) = rx.recv() {
        let _ = reply.send(rt.block_on(store.task_history(limit, before.as_ref())));
    }
}
