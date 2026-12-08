//! The PostgreSQL implementation of the engine's [`MediaIndex`] (CFA4-MEDIA-INTELLIGENCE-001 F1).
//!
//! The engine calls the index with blocking calls and must never wait long or stop editing, so
//! [`StoreIndex`] owns one worker thread with its own small runtime and the database connection;
//! a call sends a request over a bounded channel and waits at most [`CALL_TIMEOUT`] for the
//! answer. A database that is down, slow or full is an [`MiError::Unavailable`] value, never a
//! panic and never a hang (R2.1, R2.5).
//!
//! `request_index` registers the file (`pending_hash`, or the known asset of that path) and
//! reports its state; the index task itself is queued by the worker slice that follows.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use cfa4_mi::{AssetStatus, IndexPriority, MediaIndex, MiError, SearchHit, TextQuery};

use crate::{Store, StoreConfig, StoreError};

/// A call that gets no answer in this time fails with `Unavailable`.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// Calls waiting for the worker; more are refused at once.
const QUEUE: usize = 64;

type Reply<T> = SyncSender<Result<T, StoreError>>;

enum Request {
    Status(Option<String>, Reply<Vec<AssetStatus>>),
    Search(TextQuery, Reply<Vec<SearchHit>>),
    Register(String, Reply<AssetStatus>),
}

pub struct StoreIndex {
    tx: Mutex<Option<SyncSender<Request>>>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

fn unavailable(e: impl std::fmt::Display) -> MiError {
    MiError::Unavailable(e.to_string())
}

impl StoreIndex {
    /// Connect, bring the schema up to date and start the worker; waits at most `startup`.
    pub fn start(config: StoreConfig, startup: Duration) -> Result<StoreIndex, StoreError> {
        let (tx, rx) = sync_channel::<Request>(QUEUE);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), StoreError>>();
        let worker = std::thread::Builder::new()
            .name("cfa4-mi-index".into())
            .spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(config, rx, ready_tx)));
            })
            .map_err(StoreError::unavailable)?;
        match ready_rx.recv_timeout(startup) {
            Ok(Ok(())) => Ok(StoreIndex { tx: Mutex::new(Some(tx)), worker: Mutex::new(Some(worker)) }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(StoreError::unavailable(std::io::Error::new(std::io::ErrorKind::TimedOut, "the media index did not start"))),
        }
    }

    fn call<T>(&self, make: impl FnOnce(Reply<T>) -> Request) -> Result<T, MiError> {
        let (reply_tx, reply_rx) = sync_channel(1);
        let sender = self.tx.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or_else(|| unavailable("the media index is closed"))?;
        sender.try_send(make(reply_tx)).map_err(|_| unavailable("the media index is busy or stopped"))?;
        match reply_rx.recv_timeout(CALL_TIMEOUT) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(unavailable(e)),
            Err(RecvTimeoutError::Timeout) => Err(unavailable("the media index did not answer in time")),
            Err(RecvTimeoutError::Disconnected) => Err(unavailable("the media index stopped")),
        }
    }
}

impl MediaIndex for StoreIndex {
    fn request_index(&self, path: &str, _priority: IndexPriority) -> Result<AssetStatus, MiError> {
        check_path(path)?;
        self.call(|r| Request::Register(path.to_owned(), r))
    }

    fn status(&self, path: Option<&str>) -> Result<Vec<AssetStatus>, MiError> {
        if let Some(p) = path {
            check_path(p)?;
        }
        self.call(|r| Request::Status(path.map(str::to_owned), r))
    }

    fn search(&self, query: &TextQuery) -> Result<Vec<SearchHit>, MiError> {
        query.words()?; // the same checks as the in-memory index
        self.call(|r| Request::Search(query.clone(), r))
    }
}

fn check_path(path: &str) -> Result<(), MiError> {
    if path.is_empty() || path.chars().count() > 4096 || path.contains('\0') {
        return Err(MiError::InvalidRequest("a path is 1..=4096 characters without NUL".into()));
    }
    Ok(())
}

impl Drop for StoreIndex {
    fn drop(&mut self) {
        drop(self.tx.lock().unwrap_or_else(PoisonError::into_inner).take());
        if let Some(h) = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let start = std::time::Instant::now();
            while !h.is_finished() && start.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(20));
            }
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
    // ends when every sender is dropped
    while let Ok(request) = rx.recv() {
        match request {
            Request::Status(path, reply) => {
                let _ = reply.send(rt.block_on(store.mi().statuses(path.as_deref())));
            }
            Request::Search(query, reply) => {
                let _ = reply.send(rt.block_on(search(&store, &query)));
            }
            Request::Register(path, reply) => {
                let _ = reply.send(rt.block_on(store.mi().register_path(&path)));
            }
        }
    }
}

async fn search(store: &Store, query: &TextQuery) -> Result<Vec<SearchHit>, StoreError> {
    let hits = crate::mi_text::MiText::new(store.clone()).search(&query.text, query.limit, query.path.as_deref()).await?;
    Ok(hits
        .into_iter()
        .map(|h| SearchHit { asset_id: h.asset_id, path: h.path.unwrap_or_default(), anchor: h.anchor, text: h.text, provenance: h.provenance })
        .collect())
}

#[cfg(test)]
mod tests;
