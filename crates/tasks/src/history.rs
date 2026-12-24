//! The ended tasks of this and earlier sessions, as the journal kept them
//! (CFA4-TASK-CONTROL-CENTER-001 T2). Read only: nothing here starts a task again.

use serde::{Deserialize, Serialize};

use crate::queue::UtcMs;

/// Most entries one call returns.
pub const MAX_HISTORY: usize = 500;

/// One ended task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub session: String,
    /// `succeeded`, `failed`, `cancelled` or `interrupted` (its process ended while it was open).
    pub state: String,
    /// `None` in records written before names were kept.
    pub name: Option<String>,
    pub error: Option<String>,
    pub updated_at: UtcMs,
}

/// Where a page ended; hand it back to get the older entries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCursor {
    pub updated_us: i64,
    pub session: String,
    pub id: String,
}

/// Newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub entries: Vec<HistoryEntry>,
    /// Records that could not be read and were left out.
    pub skipped: u32,
    /// Set when there may be older entries.
    pub next: Option<HistoryCursor>,
}

/// The stored history; the application injects it (the engine never reaches the database).
pub trait TaskHistory: Send + Sync {
    /// Up to `limit` ([`MAX_HISTORY`] at most) ended tasks older than `before`. Returns in bounded
    /// time; an unreachable store is an error.
    fn history(&self, limit: usize, before: Option<&HistoryCursor>) -> Result<HistoryPage, String>;
}
