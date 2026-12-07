//! The helper's state file (`/var/lib/cfa4/system-helper/state.json`): what it applied and has
//! not undone yet (so it undoes only its own changes, ADR-0018 §5), and a capped log of every step.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::components::Action;
use crate::sys;

pub const STATE_FILE: &str = "/var/lib/cfa4/system-helper/state.json";
/// Largest state file read.
pub const MAX_STATE_BYTES: u64 = 1024 * 1024;
/// Most log entries kept (oldest dropped first).
pub const MAX_LOG: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub component: String,
    pub at: String,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub at: String,
    pub component: String,
    /// `apply`, `undo`, `rollback`, `refused`, `failed`.
    pub event: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateFile {
    #[serde(default)]
    pub applied: Vec<Applied>,
    #[serde(default)]
    pub log: Vec<LogEntry>,
}

pub fn path(root: &Path) -> PathBuf {
    sys::under(root, STATE_FILE)
}

/// The state, or an empty one when the file is missing, too large or not ours.
pub fn load(root: &Path) -> StateFile {
    let Ok(file) = fs::File::open(path(root)) else { return StateFile::default() };
    let mut text = String::new();
    if file.take(MAX_STATE_BYTES).read_to_string(&mut text).is_err() {
        return StateFile::default();
    }
    serde_json::from_str(&text).unwrap_or_default()
}

/// Write the state atomically (temporary file + rename), creating its directory.
pub fn save(root: &Path, state: &StateFile) -> Result<(), String> {
    let p = path(root);
    let dir = p.parent().ok_or("state file has no directory")?;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, &p).map_err(|e| format!("{}: {e}", p.display()))
}

impl StateFile {
    pub fn log(&mut self, at: &str, component: &str, event: &str, text: impl Into<String>) {
        self.log.push(LogEntry { at: at.to_string(), component: component.to_string(), event: event.to_string(), text: text.into() });
        let extra = self.log.len().saturating_sub(MAX_LOG);
        if extra > 0 {
            self.log.drain(..extra);
        }
    }

    /// The actions applied for `component` and not undone, oldest first.
    pub fn applied_for(&self, component: &str) -> Vec<Action> {
        self.applied.iter().filter(|a| a.component == component).map(|a| a.action.clone()).collect()
    }
}
