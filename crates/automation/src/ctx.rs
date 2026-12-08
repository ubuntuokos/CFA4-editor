//! The output budget of the MCP server (CFA4-APP-CONTEXT-MODE-001 C1): the state behind `--budget`.
//! The logic is in `cfa4-ctx`; this holds the handle store of the process and applies it fail-open.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, PoisonError};

use cfa4_ctx::{Applied, Budget, CtxError, HandleStore, MAX_PAGE, ParsedUri};
use serde_json::{Value, json};

/// The kept outputs of one MCP process, in bytes (least recently used go first).
const STORE_BYTES: usize = 64 << 20;
const DEFAULT_PAGE: usize = 16 << 10;

pub(crate) struct CtxState {
    budget: Budget,
    store: Mutex<HandleStore>,
}

impl CtxState {
    pub(crate) fn new(bytes: usize) -> Result<Self, CtxError> {
        let budget = Budget::new(bytes)?;
        // A per-run tag (not a security value, only a mismatch guard): a reference from an earlier run never resolves to this run's output.
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let run_tag = nanos ^ (u64::from(std::process::id()) << 32);
        Ok(Self { budget, store: Mutex::new(HandleStore::new(run_tag, STORE_BYTES)) })
    }

    /// The summary text for `text` when it is over the budget; `None` = send it unchanged. Any
    /// failure (store too small, a panic in the summariser) is `None` too: fail-open.
    pub(crate) fn shape_text(&self, text: &str) -> Option<String> {
        let applied = catch_unwind(AssertUnwindSafe(|| {
            let mut s = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            self.budget.apply(&mut s, text)
        }));
        match applied {
            Ok(Ok(Applied::Cut(e))) => Some(e.to_text()),
            _ => None,
        }
    }

    pub(crate) fn read(&self, reference: &str, offset: Option<usize>, limit: Option<usize>) -> Result<Value, CtxError> {
        let uri = ParsedUri::parse(reference)?;
        let mut s = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let p = s.read(&uri.id, offset.or(uri.offset).unwrap_or(0), limit.or(uri.limit).unwrap_or(DEFAULT_PAGE).min(MAX_PAGE))?;
        Ok(json!({
            "ref": format!("ctx://{}", uri.id),
            "offset": p.offset,
            "end": p.end,
            "total_bytes": p.total,
            "next_offset": p.next_offset,
            "content": p.content,
        }))
    }

    /// `resources/read` of `ctx://<id>?offset=&limit=`.
    pub(crate) fn read_uri(&self, uri: &str) -> Result<Value, CtxError> {
        self.read(uri, None, None)
    }
}
