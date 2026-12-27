//! The request log of the external video sources (CFA4-VIDEO-EXTERNAL-SOURCES-001 §5.7, F3.4).
//!
//! Every request to the internet, approved or refused, is one line of JSON appended to
//! `${XDG_STATE_HOME:-~/.local/state}/cfa4/external-requests.log` on this computer. After 10 MiB the
//! file is rotated and 3 files are kept (`.log`, `.log.1`, `.log.2`). The log holds no response body,
//! no secret and no header value: [`LogEntry`] has no field for them, and the text fields are
//! cleaned and clipped before they are written. The file and its folder are private to the user
//! (0600, 0700): it can hold personal data (an author's name, the addresses the user was interested
//! in).
//!
//! The log is evidence, not a requirement: a write that fails never stops the work (the caller is
//! told, nothing panics). `external.log` reads the newest entries; clearing the log belongs to the
//! Settings page that shows it, never to agents.
//!
//! Reading is the GUI's alone (DP-15, Horváth István, 2026-12-13 20:42): `external.log` is a
//! `human_only` command, so the shared entry point (control channel, MCP, CLI, automation) refuses
//! it with `HUMAN_ONLY_REFUSED` and only the GUI's own path (`Session::execute_human`) reads it.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Session;

/// The size after which the log is rotated (bytes).
pub const MAX_LOG_BYTES: u64 = 10 << 20;

/// Files kept: the log and two older ones.
pub const KEPT_FILES: usize = 3;

/// The most entries `external.log` returns.
pub const MAX_READ: usize = 1000;

/// What a request was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Oembed,
    Probe,
    Download,
}

/// What became of the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// The user approved it (and it was made).
    Approved,
    /// The user cancelled it, or cancelled it while it ran.
    Cancelled,
    /// A switch, the validator or the host list refused it; no connection was made.
    RefusedByPolicy,
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// UTC time, RFC 3339 (filled in by [`ExternalLog::append`] when empty).
    #[serde(default)]
    pub ts_utc: String,
    /// The `request_id` of the `ExternalRecord` that points back to this line.
    pub request_id: String,
    pub provider: String,
    pub purpose: Purpose,
    pub host: String,
    pub url: String,
    pub decision: Decision,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

impl LogEntry {
    /// The entry as it is written: control characters removed, every text clipped, a `sha256` that
    /// is not 64 hex digits dropped, the query and fragment of the address kept (the user asked
    /// for them) but never user information.
    pub fn sanitized(&self) -> LogEntry {
        let url = clean(&self.url, 2048);
        let url = match url.split_once("://") {
            Some((scheme, rest)) => {
                let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
                let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
                format!("{scheme}://{authority}{tail}")
            }
            None => url,
        };
        LogEntry {
            ts_utc: clean(&self.ts_utc, 40),
            request_id: clean(&self.request_id, 64),
            provider: clean(&self.provider, 64),
            purpose: self.purpose,
            host: clean(&self.host, 253),
            url,
            decision: self.decision,
            status: self.status,
            bytes: self.bytes,
            sha256: self.sha256.as_ref().filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).map(|h| h.to_ascii_lowercase()),
            error: self.error.as_ref().map(|e| clean(e, 500)),
        }
    }
}

/// The current time as RFC 3339 UTC (seconds); empty if the clock is before 1970.
fn now_utc() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    i64::try_from(secs)
        .ok()
        .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map_or_else(String::new, |t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

/// The log file.
pub struct ExternalLog {
    path: PathBuf,
    lock: Mutex<()>,
}

impl ExternalLog {
    pub fn new(path: PathBuf) -> Self {
        Self { path, lock: Mutex::new(()) }
    }

    /// `${XDG_STATE_HOME:-~/.local/state}/cfa4/external-requests.log`, `None` when neither
    /// `XDG_STATE_HOME` nor `HOME` is an absolute path.
    pub fn default_path() -> Option<PathBuf> {
        let abs = |v: Option<std::ffi::OsString>| v.map(PathBuf::from).filter(|p| p.is_absolute());
        let base = abs(std::env::var_os("XDG_STATE_HOME")).or_else(|| abs(std::env::var_os("HOME")).map(|h| h.join(".local").join("state")))?;
        Some(base.join("cfa4").join("external-requests.log"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file `n` generations old (`0` is the log itself).
    fn generation(&self, n: usize) -> PathBuf {
        if n == 0 {
            return self.path.clone();
        }
        let mut name = self.path.as_os_str().to_owned();
        name.push(format!(".{n}"));
        PathBuf::from(name)
    }

    /// Verifies that the log directory can be created and the log file opened for append,
    /// without writing any bytes (plan §5.7: unloggable requests must not start).
    pub fn check_writable(&self) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(dir) = self.path.parent() {
            create_private_dir(dir)?;
        }
        let _file = open_private(&self.path)?;
        Ok(())
    }

    /// Appends one line, rotating first when it would not fit in [`MAX_LOG_BYTES`].
    pub fn append(&self, entry: &LogEntry) -> Result<(), String> {
        let mut entry = entry.sanitized();
        if entry.ts_utc.is_empty() {
            entry.ts_utc = now_utc();
        }
        let mut line = serde_json::to_vec(&entry).map_err(|e| e.to_string())?;
        line.push(b'\n');
        let _guard = self.lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(dir) = self.path.parent() {
            create_private_dir(dir)?;
        }
        let size = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        if size > 0 && size + line.len() as u64 > MAX_LOG_BYTES {
            self.rotate()?;
        }
        let mut file = open_private(&self.path)?;
        file.write_all(&line).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn rotate(&self) -> Result<(), String> {
        let last = KEPT_FILES - 1;
        // the oldest goes; each other file moves one generation on
        let _ = std::fs::remove_file(self.generation(last));
        for n in (0..last).rev() {
            let from = self.generation(n);
            if from.exists() {
                std::fs::rename(&from, self.generation(n + 1)).map_err(|e| format!("{}: {e}", from.display()))?;
            }
        }
        Ok(())
    }

    /// The newest `limit` entries (at most [`MAX_READ`]), oldest first. A line that is not an entry
    /// is skipped.
    pub fn read_last(&self, limit: usize) -> Vec<LogEntry> {
        let limit = limit.clamp(1, MAX_READ);
        let _guard = self.lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut newest_first: Vec<LogEntry> = Vec::new();
        for n in 0..KEPT_FILES {
            if newest_first.len() >= limit {
                break;
            }
            let Ok(file) = std::fs::File::open(self.generation(n)) else { continue };
            use std::io::Read;
            let mut lines: Vec<LogEntry> = Vec::new();
            // bounded: a log is at most MAX_LOG_BYTES, a longer file is read only up to that
            for line in std::io::BufReader::new(file.take(MAX_LOG_BYTES)).split(b'\n').map_while(Result::ok) {
                if let Ok(e) = serde_json::from_slice::<LogEntry>(&line) {
                    lines.push(e);
                }
            }
            newest_first.extend(lines.into_iter().rev().take(limit - newest_first.len()));
        }
        newest_first.reverse();
        newest_first
    }

    /// Removes the active log file and all rotated generations if they exist, returning how many
    /// files were removed.
    pub fn clear(&self) -> Result<usize, String> {
        let _guard = self.lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut removed = 0usize;
        for n in 0..KEPT_FILES {
            let p = self.generation(n);
            match std::fs::remove_file(&p) {
                Ok(()) => removed += 1,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", p.display())),
            }
        }
        Ok(removed)
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

#[cfg(unix)]
fn open_private(path: &Path) -> Result<std::fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// `external.log {limit?}`: the newest entries of the request log.
pub fn read(s: &Session, params: &Value) -> Value {
    let limit = params.get("limit").and_then(Value::as_u64).map_or(100, |n| n.min(MAX_READ as u64) as usize);
    let path = s.external_log_path.clone().or_else(ExternalLog::default_path);
    let Some(path) = path else {
        return json!({"path": null, "entries": [], "note": "no state directory (neither XDG_STATE_HOME nor HOME is set)"});
    };
    let log = ExternalLog::new(path.clone());
    json!({"path": path.display().to_string(), "entries": log.read_last(limit)})
}

/// `external.log.clear {}`: removes the active request log and its rotated files (`human_only`).
pub fn clear(s: &Session) -> crate::Result<Value> {
    let path = s.external_log_path.clone().or_else(ExternalLog::default_path);
    let Some(path) = path else {
        return Ok(json!({
            "path": null,
            "cleared": false,
            "removedFiles": 0,
            "note": "no state directory (neither XDG_STATE_HOME nor HOME is set)",
        }));
    };
    let log = ExternalLog::new(path.clone());
    let removed = log.clear().map_err(crate::EngineError::Other)?;
    Ok(json!({
        "path": path.display().to_string(),
        "cleared": true,
        "removedFiles": removed,
    }))
}

#[cfg(test)]
mod tests;
