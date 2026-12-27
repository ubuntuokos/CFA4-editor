//! External fetch execution, rate/concurrency counters, and full request logging
//! (CFA4-VIDEO-EXTERNAL-SOURCES-001 §5.5, §5.7, §7, §14 rows 18, 25, 34-36, 40; PR-D).
//!
//! Enforces the full execution chain for `external.fetch.plan`, `external.fetch.run` and
//! `external.fetch.cancel`:
//! 1. **Headless refusal (§7, §14 rows 35-36):** headless CLI/MCP sessions (`!Session::interactive_gui`)
//!    are refused immediately with `EngineError::HumanOnlyRefused` and logged—no waiting, no network.
//! 2. **Kill switches (§14 rows 18, 40):** `ExternalPrefs::check` runs before any `FetchPlan` is built
//!    or executed. When a switch is off, no `FetchPlan` is created and the refusal is logged.
//! 3. **Single-use human approval (§5.5):** `Session::take_approval` consumes the one-time grant; a
//!    second request with the same `requestId` is refused and logged.
//! 4. **Loggability gate (§5.7):** if the external request log cannot be opened for writing, the
//!    request does **not** start.
//! 5. **Session-memory counters (§5.5) with injectable monotonic clock:**
//!    - at most `MAX_CONCURRENT_FETCHES` (2) active requests at once;
//!    - at least `MIN_HOST_INTERVAL` (2 s) between requests to the same host;
//!    - **no automatic retry** on error, timeout or cancellation.
//! 6. **Full logging & record repair (§5.7, §14 row 25):** every outcome (success, error, timeout,
//!    cancellation, policy refusal) writes a `LogEntry`; successful oEmbed/download records pass
//!    through `cfa4_project::repair_external`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

use cfa4_external::{DescriptorProvider, FetchKind, FetchPlan, PlanRequest, PlannedFile, validate_descriptor};
use cfa4_fetch_client::{Kind as FetchClientKind, Reply as FetchClientReply, Request as FetchRequest};
use cfa4_project::{ExternalRecord, ItemId, Produced, Retrieval, TosRef, repair_external};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::external_fetch_plan::{FetchPlanError, build_fetch_plan, need_for, to_approval_info, to_fetch_request};
use crate::external_log::{Decision, ExternalLog, LogEntry, Purpose};
use crate::{EngineError, Result, Session};

/// Maximum number of external requests allowed to run at the same time (plan §5.5).
pub const MAX_CONCURRENT_FETCHES: usize = 2;

/// Minimum monotonic interval between two requests to the same host (plan §5.5).
pub const MIN_HOST_INTERVAL: Duration = Duration::from_secs(2);

/// Maximum number of planned requests cached in session memory awaiting execution.
pub const MAX_PLANNED_REQUESTS: usize = 32;

/// Injectable monotonic clock for deterministic rate-limit testing.
pub trait MonotonicClock: Send + Sync {
    fn now(&self) -> Duration;
}

/// Default monotonic clock backed by `web_time::Instant`.
pub struct SystemMonotonicClock {
    origin: Instant,
}

impl Default for SystemMonotonicClock {
    fn default() -> Self {
        Self { origin: Instant::now() }
    }
}

impl MonotonicClock for SystemMonotonicClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }
}

/// Metadata of one downloaded file verified by the engine after `cfa4-fetch` finishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadedFile {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

/// Successful outcome of a single external fetch execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchOutcome {
    OEmbed { fields: BTreeMap<String, String>, status: Option<u16>, bytes: Option<u64> },
    Probe { content_length: u64, content_type: String, status: Option<u16> },
    Download { files: Vec<DownloadedFile>, status: Option<u16> },
}

/// Failure outcome of a single external fetch execution (no automatic retry).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RunnerError {
    #[error("fetch timed out: {0}")]
    Timeout(String),
    #[error("fetch cancelled")]
    Cancelled,
    #[error("fetch failed: {0}")]
    Failed(String),
}

/// Injectable execution backend for external fetch requests.
///
/// Production uses [`ProcessFetchRunner`] (which invokes `cfa4-fetch` via `cfa4-fetch-client`).
/// Tests inject deterministic runners without spawning processes or touching the network.
pub trait FetchRunner: Send + Sync {
    fn execute(&self, req: &FetchRequest, cancel: &AtomicBool) -> std::result::Result<FetchOutcome, RunnerError>;
}

/// Production runner backed by `cfa4_fetch_client::run` and `cfa4_fetch_client::query`.
#[derive(Default)]
pub struct ProcessFetchRunner;

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn map_fetch_error(err: cfa4_fetch_client::FetchError) -> RunnerError {
    match err {
        cfa4_fetch_client::FetchError::Cancelled => RunnerError::Cancelled,
        cfa4_fetch_client::FetchError::Failed(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("no answer within") || lower.contains("received nothing for") || lower.contains("timed out") || lower.contains("timeout") {
                RunnerError::Timeout(msg)
            } else {
                RunnerError::Failed(msg)
            }
        }
        other => RunnerError::Failed(other.to_string()),
    }
}

impl FetchRunner for ProcessFetchRunner {
    fn execute(&self, req: &FetchRequest, cancel: &AtomicBool) -> std::result::Result<FetchOutcome, RunnerError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(RunnerError::Cancelled);
        }
        let program = cfa4_fetch_client::locate().ok_or_else(|| RunnerError::Failed(cfa4_fetch_client::FetchError::NotFound.to_string()))?;
        match req.kind {
            FetchClientKind::OEmbed | FetchClientKind::Probe => {
                let reply = cfa4_fetch_client::query(&program, &[], req).map_err(map_fetch_error)?;
                if cancel.load(Ordering::Relaxed) {
                    return Err(RunnerError::Cancelled);
                }
                match reply {
                    FetchClientReply::OEmbed(fields) => {
                        let bytes = serde_json::to_vec(&fields).ok().map(|v| v.len() as u64);
                        Ok(FetchOutcome::OEmbed { fields, status: Some(200), bytes })
                    }
                    FetchClientReply::Probe { content_length, content_type } => Ok(FetchOutcome::Probe { content_length, content_type, status: Some(200) }),
                }
            }
            FetchClientKind::Download => {
                cfa4_fetch_client::run(&program, &[], req, &mut |_, _, _| !cancel.load(Ordering::Relaxed)).map_err(map_fetch_error)?;
                let mut verified = Vec::with_capacity(req.files.len());
                for f in &req.files {
                    let path = req.dir.join(&f.name);
                    let data = std::fs::read(&path).map_err(|e| RunnerError::Failed(format!("failed to read downloaded file {}: {e}", f.name)))?;
                    let actual_len = data.len() as u64;
                    if actual_len != f.size {
                        return Err(RunnerError::Failed(format!("size mismatch for {}: expected {}, got {actual_len}", f.name, f.size)));
                    }
                    let actual_sha = sha256_hex(&data);
                    if !actual_sha.eq_ignore_ascii_case(&f.sha256) {
                        return Err(RunnerError::Failed(format!("sha256 mismatch for {}: expected {}, got {actual_sha}", f.name, f.sha256)));
                    }
                    verified.push(DownloadedFile { name: f.name.clone(), path, bytes: actual_len, sha256: actual_sha });
                }
                Ok(FetchOutcome::Download { files: verified, status: Some(200) })
            }
        }
    }
}

/// Why the session-memory limiter refused a fetch.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LimitError {
    #[error("too many concurrent external requests (limit: {limit})")]
    MaxConcurrent { limit: usize },
    #[error("rate limit for host {host:?}: wait at least {retry_after_ms} ms")]
    HostRateLimited { host: String, retry_after_ms: u64 },
}

#[derive(Default)]
struct LimiterInner {
    active: usize,
    last_host_at: HashMap<String, Duration>,
    cancels: HashMap<String, Arc<AtomicBool>>,
}

/// Session-memory concurrency and per-host rate limiter (plan §5.5).
pub struct ExternalFetchLimiter {
    clock: Arc<dyn MonotonicClock>,
    inner: Mutex<LimiterInner>,
}

/// RAII guard that releases an active fetch slot on drop.
pub struct ActiveFetchGuard {
    limiter: Arc<ExternalFetchLimiter>,
    request_id: String,
}

impl Drop for ActiveFetchGuard {
    fn drop(&mut self) {
        let mut g = self.limiter.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.active = g.active.saturating_sub(1);
        g.cancels.remove(&self.request_id);
    }
}

impl ExternalFetchLimiter {
    pub fn new(clock: Arc<dyn MonotonicClock>) -> Self {
        Self { clock, inner: Mutex::new(LimiterInner::default()) }
    }

    /// Number of currently running external requests.
    pub fn active_count(&self) -> usize {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).active
    }

    /// Attempts to reserve a concurrency slot and enforce the per-host 2 s interval.
    pub fn try_acquire(self: &Arc<Self>, request_id: &str, host: &str) -> std::result::Result<(ActiveFetchGuard, Arc<AtomicBool>), LimitError> {
        let now = self.clock.now();
        let host_key = host.to_ascii_lowercase();
        let mut g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if g.active >= MAX_CONCURRENT_FETCHES {
            return Err(LimitError::MaxConcurrent { limit: MAX_CONCURRENT_FETCHES });
        }
        if let Some(&last) = g.last_host_at.get(&host_key) {
            let elapsed = now.saturating_sub(last);
            if elapsed < MIN_HOST_INTERVAL {
                let remaining = MIN_HOST_INTERVAL.saturating_sub(elapsed);
                let retry_after_ms = u64::try_from(remaining.as_millis()).unwrap_or(u64::MAX).max(1);
                return Err(LimitError::HostRateLimited { host: host_key, retry_after_ms });
            }
        }
        g.active += 1;
        g.last_host_at.insert(host_key, now);
        let cancel = Arc::new(AtomicBool::new(false));
        g.cancels.insert(request_id.to_string(), cancel.clone());
        Ok((ActiveFetchGuard { limiter: self.clone(), request_id: request_id.to_string() }, cancel))
    }

    /// Signals cancellation for an in-flight request id.
    pub fn cancel(&self, request_id: &str) -> bool {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(flag) = g.cancels.get(request_id) {
            flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Debug)]
struct PlannedEntry {
    plan: FetchPlan,
    item: Option<ItemId>,
}

/// Session-memory state for external fetch planning, counters, and injectable backends.
pub struct ExternalFetchState {
    limiter: Arc<ExternalFetchLimiter>,
    runner: Arc<dyn FetchRunner>,
    planned: HashMap<String, PlannedEntry>,
}

impl Default for ExternalFetchState {
    fn default() -> Self {
        Self {
            limiter: Arc::new(ExternalFetchLimiter::new(Arc::new(SystemMonotonicClock::default()))),
            runner: Arc::new(ProcessFetchRunner),
            planned: HashMap::new(),
        }
    }
}

impl ExternalFetchState {
    /// Replaces the monotonic clock (resets limiter counters; intended for deterministic tests).
    pub fn set_clock(&mut self, clock: Arc<dyn MonotonicClock>) {
        self.limiter = Arc::new(ExternalFetchLimiter::new(clock));
    }

    /// Replaces the fetch runner (intended for deterministic tests).
    pub fn set_runner(&mut self, runner: Arc<dyn FetchRunner>) {
        self.runner = runner;
    }

    /// Returns a shared handle to the session's rate/concurrency limiter.
    pub fn limiter(&self) -> Arc<ExternalFetchLimiter> {
        self.limiter.clone()
    }
}

fn log_of(s: &Session) -> Option<ExternalLog> {
    s.external_log_path.clone().or_else(ExternalLog::default_path).map(ExternalLog::new)
}

fn purpose_of(kind: FetchKind) -> Purpose {
    match kind {
        FetchKind::OEmbed => Purpose::Oembed,
        FetchKind::Probe => Purpose::Probe,
        FetchKind::Download => Purpose::Download,
    }
}

fn try_append_log(s: &Session, entry: &LogEntry) -> std::result::Result<(), String> {
    let Some(log) = log_of(s) else {
        return Err("there is no state directory for the request log".into());
    };
    log.append(entry)
}

fn parse_kind(s: &str, cmd: &str) -> Result<FetchKind> {
    match s {
        "oembed" => Ok(FetchKind::OEmbed),
        "probe" => Ok(FetchKind::Probe),
        "download" => Ok(FetchKind::Download),
        other => Err(bad(cmd, format!("unknown `kind` {other:?} (expected `oembed`, `probe`, or `download`)"))),
    }
}

fn parse_files(p: &Value, cmd: &str) -> Result<Vec<PlannedFile>> {
    let Some(arr) = p.get("files") else {
        return Ok(Vec::new());
    };
    let Some(list) = arr.as_array() else {
        return Err(bad(cmd, "`files` must be an array"));
    };
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let name = entry.get("name").and_then(Value::as_str).ok_or_else(|| bad(cmd, "file entry needs string `name`"))?;
        let url = entry.get("url").and_then(Value::as_str).ok_or_else(|| bad(cmd, "file entry needs string `url`"))?;
        let sha256 = entry.get("sha256").and_then(Value::as_str).ok_or_else(|| bad(cmd, "file entry needs string `sha256`"))?;
        let size = entry.get("size").and_then(Value::as_u64).ok_or_else(|| bad(cmd, "file entry needs u64 `size`"))?;
        out.push(PlannedFile { name: name.to_string(), url: url.to_string(), sha256: sha256.to_string(), size });
    }
    Ok(out)
}

fn host_hint_from_url(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    host_port.split(':').next().unwrap_or("").to_ascii_lowercase()
}

fn build_plan_from_params(s: &Session, p: &Value, cmd: &str) -> std::result::Result<(FetchPlan, Option<ItemId>), (Option<Box<LogEntry>>, EngineError)> {
    let request_id = str_p(p, "requestId").unwrap_or("unknown").to_string();
    let kind_str = str_p(p, "kind").unwrap_or("oembed");
    let kind = match parse_kind(kind_str, cmd) {
        Ok(k) => k,
        Err(e) => return Err((None, e)),
    };
    let url = match str_p(p, "url") {
        Some(u) => u.to_string(),
        None => return Err((None, bad(cmd, "need `url`"))),
    };
    let toml = match str_p(p, "descriptorToml") {
        Some(t) => t,
        None => return Err((None, bad(cmd, "need `descriptorToml`"))),
    };
    let descriptor = match validate_descriptor(toml) {
        Ok(d) => d,
        Err(errs) => {
            let msg = errs.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
            let entry = LogEntry {
                ts_utc: String::new(),
                request_id,
                provider: "invalid".into(),
                purpose: purpose_of(kind),
                host: host_hint_from_url(&url),
                url,
                decision: Decision::RefusedByPolicy,
                status: None,
                bytes: None,
                sha256: None,
                error: Some(format!("invalid_descriptor: {msg}")),
            };
            return Err((Some(Box::new(entry)), bad(cmd, format!("invalid descriptor: {msg}"))));
        }
    };
    let provider_id = descriptor.id.clone();
    let provider = DescriptorProvider::new(descriptor);
    let files = match parse_files(p, cmd) {
        Ok(f) => f,
        Err(e) => return Err((None, e)),
    };
    let target_dir = str_p(p, "targetDir").map(PathBuf::from);
    let max_bytes = u64_p(p, "maxBytes");
    let content_length = u64_p(p, "contentLength");
    let item = u64_p(p, "item").map(ItemId);
    let plan_req = PlanRequest { kind, url: url.clone(), target_dir, files, max_bytes, content_length };
    match build_fetch_plan(&s.prefs.external, &provider, &plan_req) {
        Ok(plan) => Ok((plan, item)),
        Err(FetchPlanError::Disabled(d)) => {
            let entry = LogEntry {
                ts_utc: String::new(),
                request_id,
                provider: provider_id,
                purpose: purpose_of(kind),
                host: host_hint_from_url(&url),
                url,
                decision: Decision::RefusedByPolicy,
                status: None,
                bytes: None,
                sha256: None,
                error: Some(format!("switch_disabled: {d}")),
            };
            Err((Some(Box::new(entry)), EngineError::Disabled(cmd.to_string(), d.to_string())))
        }
        Err(e) => {
            let entry = LogEntry {
                ts_utc: String::new(),
                request_id,
                provider: provider_id,
                purpose: purpose_of(kind),
                host: host_hint_from_url(&url),
                url,
                decision: Decision::RefusedByPolicy,
                status: None,
                bytes: None,
                sha256: None,
                error: Some(format!("invalid_plan: {e}")),
            };
            Err((Some(Box::new(entry)), bad(cmd, e.to_string())))
        }
    }
}

fn default_work_dir() -> PathBuf {
    std::env::temp_dir().join("cfa4-fetch-work")
}

/// Builds an `ExternalRecord` from a successful fetch outcome and passes it through
/// `cfa4_project::repair_external` (plan §14 row 25).
fn build_and_repair_record(
    s: &Session,
    item: ItemId,
    request_id: &str,
    plan: &FetchPlan,
    outcome: &FetchOutcome,
) -> std::result::Result<Option<ExternalRecord>, String> {
    let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let revision =
        s.project.external.get(&item).map_or(1, |v| v.iter().filter(|r| r.provider == plan.provider).map(|r| r.revision).max().unwrap_or(0).saturating_add(1));
    let tos = Some(TosRef { source: plan.tos_source.clone(), date: plan.tos_date.clone() });
    let record = match outcome {
        FetchOutcome::OEmbed { fields, .. } => {
            let canonical = serde_json::to_vec(fields).map_err(|e| e.to_string())?;
            let keys: Vec<String> = fields.keys().cloned().collect();
            ExternalRecord {
                provider: plan.provider.clone(),
                external_id: None,
                url: Some(plan.url.clone()),
                api_version: fields.get("version").cloned(),
                retrieval: Retrieval::OEmbed { request_id: request_id.to_string(), approved_at_utc_ms: now_ms },
                content_sha256: sha256_hex(&canonical),
                licence: plan.licence_note.clone(),
                tos,
                fields: fields.clone(),
                produced: vec![Produced::Metadata { keys }],
                revision,
            }
        }
        FetchOutcome::Download { files, .. } => {
            let total_bytes: u64 = files.iter().map(|f| f.bytes).sum();
            let sha = files.first().map(|f| f.sha256.clone()).unwrap_or_else(|| sha256_hex(b""));
            let mut fields = BTreeMap::new();
            if let Some(first) = files.first() {
                fields.insert("file_name".into(), first.name.clone());
            }
            ExternalRecord {
                provider: plan.provider.clone(),
                external_id: None,
                url: Some(plan.url.clone()),
                api_version: None,
                retrieval: Retrieval::Download { request_id: request_id.to_string(), approved_at_utc_ms: now_ms, bytes: total_bytes },
                content_sha256: sha,
                licence: plan.licence_note.clone(),
                tos,
                fields,
                produced: vec![Produced::MediaFile],
                revision,
            }
        }
        FetchOutcome::Probe { .. } => return Ok(None),
    };
    let mut one = BTreeMap::from([(item, vec![record])]);
    repair_external(&mut one, &s.project.items);
    Ok(one.remove(&item).and_then(|mut v| v.pop()))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        c(
            "external.fetch.plan",
            "Plan External Fetch",
            r#"{"requestId":str,"descriptorToml":str,"kind":"oembed"|"probe"|"download","url":str,"targetDir":str?,"files":[{"name":str,"url":str,"sha256":str,"size":u64}]?,"maxBytes":u64?,"contentLength":u64?,"item":u64?}"#,
            plan_cmd,
        ),
        c(
            "external.fetch.run",
            "Run External Fetch",
            r#"{"requestId":str,"item":u64?,"workDir":str?,"descriptorToml":str?,"kind":"oembed"|"probe"|"download"?,"url":str?,"targetDir":str?,"files":[]?,"maxBytes":u64?,"contentLength":u64?}"#,
            run_cmd,
        ),
        c("external.fetch.cancel", "Cancel External Fetch", r#"{"requestId":str}"#, cancel_cmd),
    ]
}

fn plan_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "external.fetch.plan";
    let request_id = str_p(p, "requestId").ok_or_else(|| bad(CMD, "need `requestId`"))?.to_string();
    if !s.interactive_gui {
        let entry = LogEntry {
            ts_utc: String::new(),
            request_id: request_id.clone(),
            provider: str_p(p, "provider").unwrap_or("unknown").to_string(),
            purpose: str_p(p, "kind").and_then(|k| parse_kind(k, CMD).ok()).map_or(Purpose::Oembed, purpose_of),
            host: str_p(p, "url").map_or_else(String::new, host_hint_from_url),
            url: str_p(p, "url").unwrap_or("").to_string(),
            decision: Decision::RefusedByPolicy,
            status: None,
            bytes: None,
            sha256: None,
            error: Some("headless_refused: external.fetch.plan requires an interactive GUI session".into()),
        };
        let _ = try_append_log(s, &entry);
        return Err(EngineError::HumanOnlyRefused(format!("{CMD} is refused in headless mode (requires GUI approval)")));
    }
    let (plan, item) = match build_plan_from_params(s, p, CMD) {
        Ok(v) => v,
        Err((entry, err)) => {
            if let Some(e) = entry {
                let _ = try_append_log(s, &e);
            }
            return Err(err);
        }
    };
    if s.external_fetch.planned.len() >= MAX_PLANNED_REQUESTS && !s.external_fetch.planned.contains_key(&request_id) {
        return Err(EngineError::Other(format!("{CMD}: at most {MAX_PLANNED_REQUESTS} planned requests may wait")));
    }
    let info = to_approval_info(&plan, &request_id).map_err(|e| bad(CMD, e.to_string()))?;
    s.enqueue_approval(info.clone()).map_err(|e| EngineError::Other(format!("{CMD}: {e}")))?;
    s.external_fetch.planned.insert(request_id.clone(), PlannedEntry { plan, item });
    Ok(json!({"requestId": request_id, "status": "pending_approval", "approval": info}))
}

fn run_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "external.fetch.run";
    let request_id = str_p(p, "requestId").ok_or_else(|| bad(CMD, "need `requestId`"))?.to_string();

    // 1. Headless refusal (§7, §14 rows 35-36): immediate error + log, no wait, no network.
    if !s.interactive_gui {
        let entry = LogEntry {
            ts_utc: String::new(),
            request_id: request_id.clone(),
            provider: str_p(p, "provider").unwrap_or("unknown").to_string(),
            purpose: str_p(p, "kind").and_then(|k| parse_kind(k, CMD).ok()).map_or(Purpose::Oembed, purpose_of),
            host: str_p(p, "url").map_or_else(String::new, host_hint_from_url),
            url: str_p(p, "url").unwrap_or("").to_string(),
            decision: Decision::RefusedByPolicy,
            status: None,
            bytes: None,
            sha256: None,
            error: Some("headless_refused: external.fetch.run requires an interactive GUI session".into()),
        };
        let _ = try_append_log(s, &entry);
        return Err(EngineError::HumanOnlyRefused(format!("{CMD} is refused in headless mode (requires GUI approval)")));
    }

    // 2. Resolve or build FetchPlan, enforcing kill switches BEFORE any plan is built or used (§14 rows 18, 40).
    let (plan, planned_item) = if p.get("descriptorToml").is_some() {
        match build_plan_from_params(s, p, CMD) {
            Ok(v) => v,
            Err((entry, err)) => {
                if let Some(e) = entry {
                    let _ = try_append_log(s, &e);
                }
                return Err(err);
            }
        }
    } else if let Some(planned) = s.external_fetch.planned.get(&request_id).cloned() {
        if let Err(d) = s.prefs.external.check(need_for(planned.plan.kind), &planned.plan.provider) {
            let entry = LogEntry {
                ts_utc: String::new(),
                request_id: request_id.clone(),
                provider: planned.plan.provider.clone(),
                purpose: purpose_of(planned.plan.kind),
                host: planned.plan.host.clone(),
                url: planned.plan.url.clone(),
                decision: Decision::RefusedByPolicy,
                status: None,
                bytes: None,
                sha256: None,
                error: Some(format!("switch_disabled: {d}")),
            };
            let _ = try_append_log(s, &entry);
            return Err(EngineError::Disabled(CMD.to_string(), d.to_string()));
        }
        (planned.plan, planned.item)
    } else {
        let entry = LogEntry {
            ts_utc: String::new(),
            request_id: request_id.clone(),
            provider: "unknown".into(),
            purpose: Purpose::Oembed,
            host: String::new(),
            url: String::new(),
            decision: Decision::RefusedByPolicy,
            status: None,
            bytes: None,
            sha256: None,
            error: Some("unknown_plan: no planned request found for requestId".into()),
        };
        let _ = try_append_log(s, &entry);
        return Err(bad(CMD, format!("no planned request for requestId {request_id:?}")));
    };

    let item = u64_p(p, "item").map(ItemId).or(planned_item);
    let purpose = purpose_of(plan.kind);
    let make_log = |decision, status, bytes, sha256, error| LogEntry {
        ts_utc: String::new(),
        request_id: request_id.clone(),
        provider: plan.provider.clone(),
        purpose,
        host: plan.host.clone(),
        url: plan.url.clone(),
        decision,
        status,
        bytes,
        sha256,
        error,
    };

    // 3. Single-use human approval check (1 request / approval, §5.5).
    if !s.take_approval(&request_id) {
        let _ = try_append_log(s, &make_log(Decision::RefusedByPolicy, None, None, None, Some("approval_missing_or_used".into())));
        return Err(EngineError::HumanOnlyRefused(format!("{CMD}: missing or already-used human approval for requestId {request_id:?}")));
    }

    // 4. Build and validate the fetch-client Request.
    let work_dir = str_p(p, "workDir").map_or_else(default_work_dir, PathBuf::from);
    let fetch_req = match to_fetch_request(&plan, Path::new(&work_dir)) {
        Ok(r) => r,
        Err(e) => {
            let _ = try_append_log(s, &make_log(Decision::RefusedByPolicy, None, None, None, Some(format!("invalid_request: {e}"))));
            return Err(bad(CMD, e.to_string()));
        }
    };

    // 5. Loggability gate (§5.7): if the log cannot be written, the request MUST NOT start.
    let Some(log) = log_of(s) else {
        return Err(EngineError::Other(format!("{CMD}: request not started because there is no state directory for the request log")));
    };
    if let Err(why) = log.check_writable() {
        return Err(EngineError::Other(format!("{CMD}: request not started because the request log is not writable ({why})")));
    }

    // 6. Session-memory concurrency (max 2) and per-host (>= 2 s) limiter (§5.5).
    let (guard, cancel) = match s.external_fetch.limiter.try_acquire(&request_id, &plan.host) {
        Ok(v) => v,
        Err(e @ LimitError::MaxConcurrent { .. }) => {
            let _ = log.append(&make_log(Decision::RefusedByPolicy, None, None, None, Some(format!("max_concurrent_fetches: {e}"))));
            return Err(EngineError::Other(format!("{CMD}: {e}")));
        }
        Err(e @ LimitError::HostRateLimited { .. }) => {
            let _ = log.append(&make_log(Decision::RefusedByPolicy, None, None, None, Some(format!("host_rate_limit: {e}"))));
            return Err(EngineError::Other(format!("{CMD}: {e}")));
        }
    };

    // 7. Execute once (no automatic retry, §5.5).
    let runner = s.external_fetch.runner.clone();
    let run_result = runner.execute(&fetch_req, &cancel);
    drop(guard);
    s.external_fetch.planned.remove(&request_id);

    // 8. Handle outcome, log every branch, and repair_external on success (§5.7, §14 row 25).
    match run_result {
        Ok(outcome) => {
            let (status, bytes, sha256, payload) = match &outcome {
                FetchOutcome::OEmbed { fields, status, bytes } => (*status, *bytes, None, json!({"oembed": fields})),
                FetchOutcome::Probe { content_length, content_type, status } => {
                    (*status, Some(*content_length), None, json!({"probe": {"contentLength": content_length, "contentType": content_type}}))
                }
                FetchOutcome::Download { files, status } => {
                    let total: u64 = files.iter().map(|f| f.bytes).sum();
                    let sha = files.first().map(|f| f.sha256.clone());
                    let list: Vec<Value> =
                        files.iter().map(|f| json!({"name": f.name, "path": f.path.to_string_lossy(), "bytes": f.bytes, "sha256": f.sha256})).collect();
                    (*status, Some(total), sha, json!({"files": list}))
                }
            };

            let mut recorded_revision: Option<u32> = None;
            let mut repaired_fields: Option<BTreeMap<String, String>> = None;
            if let Some(target_item) = item {
                if s.project.item(target_item).is_none() {
                    let _ = log.append(&make_log(Decision::Approved, status, bytes, sha256, Some("target_item_not_found".into())));
                    return Err(bad(CMD, "no such project item"));
                }
                match build_and_repair_record(s, target_item, &request_id, &plan, &outcome) {
                    Ok(Some(rec)) => {
                        recorded_revision = Some(rec.revision);
                        repaired_fields = Some(rec.fields.clone());
                        s.edit("Record External Fetch", move |pr, _| {
                            pr.external.entry(target_item).or_default().push(rec);
                            Ok(())
                        })?;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let _ = log.append(&make_log(Decision::Approved, status, bytes, sha256, Some(format!("record_repair_failed: {e}"))));
                        return Err(EngineError::Other(format!("{CMD}: {e}")));
                    }
                }
            }

            let logged = log.append(&make_log(Decision::Approved, status, bytes, sha256, None)).is_ok();
            let mut out = json!({
                "requestId": request_id,
                "provider": plan.provider,
                "kind": plan.kind,
                "status": status,
                "logged": logged,
            });
            if let Some(obj) = out.as_object_mut() {
                if let Some(p_obj) = payload.as_object() {
                    for (k, v) in p_obj {
                        obj.insert(k.clone(), v.clone());
                    }
                }
                if let Some(rev) = recorded_revision {
                    obj.insert("revision".into(), json!(rev));
                }
                if let Some(rf) = repaired_fields {
                    obj.insert("repairedFields".into(), json!(rf));
                }
            }
            Ok(out)
        }
        Err(RunnerError::Cancelled) => {
            let _ = log.append(&make_log(Decision::Cancelled, None, None, None, Some("cancelled".into())));
            Err(EngineError::Other(format!("{CMD}: cancelled")))
        }
        Err(RunnerError::Timeout(msg)) => {
            let _ = log.append(&make_log(Decision::Approved, None, None, None, Some(format!("timeout: {msg}"))));
            Err(EngineError::Other(format!("{CMD}: timeout: {msg}")))
        }
        Err(RunnerError::Failed(msg)) => {
            let _ = log.append(&make_log(Decision::Approved, None, None, None, Some(format!("failed: {msg}"))));
            Err(EngineError::Other(format!("{CMD}: failed: {msg}")))
        }
    }
}

fn cancel_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "external.fetch.cancel";
    let request_id = str_p(p, "requestId").ok_or_else(|| bad(CMD, "need `requestId`"))?;
    let active_cancelled = s.external_fetch.limiter.cancel(request_id);
    let planned_removed = s.external_fetch.planned.remove(request_id).is_some();
    Ok(json!({"requestId": request_id, "cancelled": active_cancelled || planned_removed}))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::external_log::ExternalLog;

    const OEMBED_TOML: &str = r#"
schema = 1
id = "oembed:pelda"
name = "Pelda oEmbed"
kinds = ["oembed"]
allowed_hosts = ["oembed.example.org"]
endpoint = "https://oembed.example.org/oembed"
tos_source = "https://oembed.example.org/terms"
tos_date = "2026-12-10"
tos_permits = ["oembed"]
tos_quote = "Public oEmbed endpoint is permitted."
legal_gate = "F2-001"
licence_note = "Metadata only"
"#;

    const DOWNLOAD_TOML: &str = r#"
schema = 1
id = "download:archivum"
name = "Archivum Download"
kinds = ["download"]
allowed_hosts = ["files.example.org"]
endpoint = "https://files.example.org/files"
tos_source = "https://files.example.org/terms"
tos_date = "2026-12-10"
tos_permits = ["download"]
tos_quote = "Open file downloads are permitted."
legal_gate = "F2-002"
licence_note = "Public Domain"
"#;

    struct ManualClock(Mutex<Duration>);
    impl ManualClock {
        fn new(start_secs: u64) -> Arc<Self> {
            Arc::new(Self(Mutex::new(Duration::from_secs(start_secs))))
        }
        fn advance(&self, d: Duration) {
            let mut g = self.0.lock().unwrap();
            *g += d;
        }
    }
    impl MonotonicClock for ManualClock {
        fn now(&self) -> Duration {
            *self.0.lock().unwrap()
        }
    }

    struct StubRunner {
        calls: AtomicUsize,
        mode: Mutex<StubMode>,
    }
    #[derive(Clone)]
    enum StubMode {
        OEmbed(BTreeMap<String, String>),
        Probe { content_length: u64, content_type: String },
        Download(Vec<DownloadedFile>),
        Error(RunnerError),
    }
    impl StubRunner {
        fn new(mode: StubMode) -> Arc<Self> {
            Arc::new(Self { calls: AtomicUsize::new(0), mode: Mutex::new(mode) })
        }
        fn set_mode(&self, mode: StubMode) {
            *self.mode.lock().unwrap() = mode;
        }
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }
    impl FetchRunner for StubRunner {
        fn execute(&self, _req: &FetchRequest, _cancel: &AtomicBool) -> std::result::Result<FetchOutcome, RunnerError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match self.mode.lock().unwrap().clone() {
                StubMode::OEmbed(fields) => Ok(FetchOutcome::OEmbed { fields, status: Some(200), bytes: Some(128) }),
                StubMode::Probe { content_length, content_type } => Ok(FetchOutcome::Probe { content_length, content_type, status: Some(200) }),
                StubMode::Download(files) => Ok(FetchOutcome::Download { files, status: Some(200) }),
                StubMode::Error(e) => Err(e),
            }
        }
    }

    fn temp_log(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cfa4-ext-fetch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("external-requests.log")
    }

    fn enable_switch(s: &mut Session, key: &str) {
        s.prefs.set(key, json!(true)).unwrap();
    }

    fn approve_request(s: &mut Session, req_id: &str) {
        let p = json!({"requestId": req_id, "decision": "approve"});
        let ch = s.issue_human_challenge("external.approval.decide", &p).unwrap();
        s.execute_human("external.approval.decide", p, &ch.challenge).unwrap();
    }

    fn gui_session(name: &str) -> (Session, PathBuf, Arc<ManualClock>, Arc<StubRunner>) {
        let log_path = temp_log(name);
        let clock = ManualClock::new(100);
        let mut fields = BTreeMap::new();
        fields.insert("type".into(), "video".into());
        fields.insert("version".into(), "1.0".into());
        fields.insert("title".into(), "Demo".into());
        fields.insert("html".into(), "<script>evil()</script>".into());
        fields.insert("author_url".into(), "http://insecure.example.org".into());
        let runner = StubRunner::new(StubMode::OEmbed(fields));
        let mut s = Session { interactive_gui: true, external_log_path: Some(log_path.clone()), ..Session::default() };
        s.external_fetch.set_clock(clock.clone());
        s.external_fetch.set_runner(runner.clone());
        (s, log_path, clock, runner)
    }

    fn plan_oembed(s: &mut Session, req_id: &str, item: Option<u64>) -> Result<Value> {
        let mut p = json!({
            "requestId": req_id,
            "descriptorToml": OEMBED_TOML,
            "kind": "oembed",
            "url": "https://oembed.example.org/oembed?url=https%3A%2F%2Fexample.org%2Fv%2F1",
        });
        if let Some(it) = item {
            p["item"] = json!(it);
        }
        s.execute("external.fetch.plan", p)
    }

    #[test]
    fn headless_session_refuses_and_logs_without_starting_runner() {
        let log_path = temp_log("headless");
        let runner = StubRunner::new(StubMode::OEmbed(BTreeMap::new()));
        let mut s = Session { interactive_gui: false, external_log_path: Some(log_path.clone()), ..Session::default() };
        s.external_fetch.set_runner(runner.clone());

        let err = s
            .execute(
                "external.fetch.run",
                json!({
                    "requestId": "req-headless-1",
                    "descriptorToml": OEMBED_TOML,
                    "kind": "oembed",
                    "url": "https://oembed.example.org/oembed?url=x",
                }),
            )
            .unwrap_err();
        assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "got {err:?}");
        assert_eq!(runner.calls(), 0);

        let entries = ExternalLog::new(log_path).read_last(10);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].request_id, "req-headless-1");
        assert_eq!(entries[0].decision, Decision::RefusedByPolicy);
        assert!(entries[0].error.as_deref().unwrap_or("").contains("headless_refused"));
    }

    #[test]
    fn disabled_switches_prevent_plan_and_log_refusal() {
        let (mut s, log_path, _clock, runner) = gui_session("disabled");
        let err = plan_oembed(&mut s, "req-off-1", None).unwrap_err();
        assert!(matches!(err, EngineError::Disabled(_, _)), "got {err:?}");
        assert!(s.external_approvals.pending().is_empty());
        assert_eq!(runner.calls(), 0);

        let entries = ExternalLog::new(log_path).read_last(10);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].decision, Decision::RefusedByPolicy);
        assert!(entries[0].error.as_deref().unwrap_or("").contains("switch_disabled"));
    }

    #[test]
    fn single_use_approval_allows_once_and_refuses_second_run() {
        let (mut s, log_path, clock, runner) = gui_session("single-use");
        enable_switch(&mut s, "external.network.enabled");
        enable_switch(&mut s, "external.providers.oembed:pelda.enabled");

        plan_oembed(&mut s, "req-once-1", None).unwrap();
        approve_request(&mut s, "req-once-1");

        let ok = s.execute("external.fetch.run", json!({"requestId": "req-once-1"})).unwrap();
        assert_eq!(ok["logged"], true);
        assert_eq!(runner.calls(), 1);

        clock.advance(Duration::from_secs(5));
        let err = s
            .execute(
                "external.fetch.run",
                json!({
                    "requestId": "req-once-1",
                    "descriptorToml": OEMBED_TOML,
                    "kind": "oembed",
                    "url": "https://oembed.example.org/oembed?url=x",
                }),
            )
            .unwrap_err();
        assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "got {err:?}");
        assert_eq!(runner.calls(), 1);

        let entries = ExternalLog::new(log_path).read_last(10);
        assert!(entries.iter().any(|e| e.decision == Decision::RefusedByPolicy && e.error.as_deref() == Some("approval_missing_or_used")));
    }

    #[test]
    fn max_two_concurrent_fetches_refuses_third_and_logs() {
        let (mut s, log_path, _clock, runner) = gui_session("concurrent");
        enable_switch(&mut s, "external.network.enabled");
        enable_switch(&mut s, "external.providers.oembed:pelda.enabled");

        let limiter = s.external_fetch.limiter();
        let (_g1, _) = limiter.try_acquire("active-1", "a.example.org").unwrap();
        let (_g2, _) = limiter.try_acquire("active-2", "b.example.org").unwrap();
        assert_eq!(limiter.active_count(), 2);

        plan_oembed(&mut s, "req-3rd", None).unwrap();
        approve_request(&mut s, "req-3rd");

        let err = s.execute("external.fetch.run", json!({"requestId": "req-3rd"})).unwrap_err();
        assert!(err.to_string().contains("too many concurrent external requests"), "got {err}");
        assert_eq!(runner.calls(), 0);

        let entries = ExternalLog::new(log_path).read_last(10);
        assert!(entries.iter().any(|e| e.request_id == "req-3rd"
            && e.decision == Decision::RefusedByPolicy
            && e.error.as_deref().unwrap_or("").contains("max_concurrent_fetches")));
    }

    #[test]
    fn host_rate_limit_refuses_under_2s_and_allows_at_2s() {
        let (mut s, log_path, clock, runner) = gui_session("host-rate");
        enable_switch(&mut s, "external.network.enabled");
        enable_switch(&mut s, "external.providers.oembed:pelda.enabled");

        plan_oembed(&mut s, "req-h1", None).unwrap();
        approve_request(&mut s, "req-h1");
        s.execute("external.fetch.run", json!({"requestId": "req-h1"})).unwrap();
        assert_eq!(runner.calls(), 1);

        clock.advance(Duration::from_millis(1500));
        plan_oembed(&mut s, "req-h2", None).unwrap();
        approve_request(&mut s, "req-h2");
        let err = s.execute("external.fetch.run", json!({"requestId": "req-h2"})).unwrap_err();
        assert!(err.to_string().contains("rate limit for host"), "got {err}");
        assert_eq!(runner.calls(), 1);

        clock.advance(Duration::from_millis(500));
        plan_oembed(&mut s, "req-h3", None).unwrap();
        approve_request(&mut s, "req-h3");
        s.execute("external.fetch.run", json!({"requestId": "req-h3"})).unwrap();
        assert_eq!(runner.calls(), 2);

        let entries = ExternalLog::new(log_path).read_last(20);
        assert!(
            entries
                .iter()
                .any(|e| e.request_id == "req-h2" && e.decision == Decision::RefusedByPolicy && e.error.as_deref().unwrap_or("").contains("host_rate_limit"))
        );
    }

    #[test]
    fn unwritable_log_prevents_fetch_from_starting() {
        let (mut s, _log_path, _clock, runner) = gui_session("unwritable");
        enable_switch(&mut s, "external.network.enabled");
        enable_switch(&mut s, "external.providers.oembed:pelda.enabled");

        plan_oembed(&mut s, "req-nolog", None).unwrap();
        approve_request(&mut s, "req-nolog");

        let bad_log_dir = std::env::temp_dir().join(format!("cfa4-ext-fetch-badlog-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&bad_log_dir);
        s.external_log_path = Some(bad_log_dir);

        let err = s.execute("external.fetch.run", json!({"requestId": "req-nolog"})).unwrap_err();
        assert!(err.to_string().contains("request log is not writable"), "got {err}");
        assert_eq!(runner.calls(), 0, "runner must never start when log is unwritable");
    }

    #[test]
    fn outcomes_log_all_branches_no_retry_and_repair_external_on_success() {
        let (mut s, log_path, clock, runner) = gui_session("outcomes");
        s.execute("file.openDemoProject", json!({})).unwrap();
        let item_id = s.project.items.keys().next().copied().expect("demo item").0;

        enable_switch(&mut s, "external.network.enabled");
        enable_switch(&mut s, "external.providers.oembed:pelda.enabled");

        // 1. Success -> repair_external strips disallowed `html` and non-https `author_url`.
        plan_oembed(&mut s, "req-ok", Some(item_id)).unwrap();
        approve_request(&mut s, "req-ok");
        let res = s.execute("external.fetch.run", json!({"requestId": "req-ok"})).unwrap();
        assert_eq!(res["logged"], true);
        assert_eq!(res["revision"], 1);
        assert_eq!(runner.calls(), 1);
        let records = s.project.external.get(&ItemId(item_id)).expect("external record attached");
        assert_eq!(records.len(), 1);
        assert!(!records[0].fields.contains_key("html"), "repair_external must strip html");
        assert!(!records[0].fields.contains_key("author_url"), "repair_external must strip http:// url");
        assert_eq!(records[0].fields.get("title").map(String::as_str), Some("Demo"));

        // 2. Error -> logged, no retry.
        clock.advance(Duration::from_secs(3));
        runner.set_mode(StubMode::Error(RunnerError::Failed("tls handshake failed".into())));
        plan_oembed(&mut s, "req-err", None).unwrap();
        approve_request(&mut s, "req-err");
        let err = s.execute("external.fetch.run", json!({"requestId": "req-err"})).unwrap_err();
        assert!(err.to_string().contains("failed: tls handshake failed"));
        assert_eq!(runner.calls(), 2);

        // 3. Timeout -> logged, no retry.
        clock.advance(Duration::from_secs(3));
        runner.set_mode(StubMode::Error(RunnerError::Timeout("no answer within 60 s".into())));
        plan_oembed(&mut s, "req-to", None).unwrap();
        approve_request(&mut s, "req-to");
        let err = s.execute("external.fetch.run", json!({"requestId": "req-to"})).unwrap_err();
        assert!(err.to_string().contains("timeout:"));
        assert_eq!(runner.calls(), 3);

        // 4. Cancelled -> logged as Decision::Cancelled, no retry.
        clock.advance(Duration::from_secs(3));
        runner.set_mode(StubMode::Error(RunnerError::Cancelled));
        plan_oembed(&mut s, "req-can", None).unwrap();
        approve_request(&mut s, "req-can");
        let err = s.execute("external.fetch.run", json!({"requestId": "req-can"})).unwrap_err();
        assert!(err.to_string().contains("cancelled"));
        assert_eq!(runner.calls(), 4);

        // 5. Probe + Download branches also work and log.
        clock.advance(Duration::from_secs(3));
        runner.set_mode(StubMode::Probe { content_length: 4096, content_type: "video/mp4".into() });
        enable_switch(&mut s, "external.download.enabled");
        enable_switch(&mut s, "external.providers.download:archivum.enabled");
        s.execute(
            "external.fetch.plan",
            json!({
                "requestId": "req-probe",
                "descriptorToml": DOWNLOAD_TOML,
                "kind": "probe",
                "url": "https://files.example.org/clip.mp4",
            }),
        )
        .unwrap();
        approve_request(&mut s, "req-probe");
        let probe_res = s.execute("external.fetch.run", json!({"requestId": "req-probe"})).unwrap();
        assert_eq!(probe_res["probe"]["contentLength"], 4096);

        // 6. Download branch logs sha256 & bytes and repairs ExternalRecord.
        clock.advance(Duration::from_secs(3));
        let dl_sha = "a".repeat(64);
        runner.set_mode(StubMode::Download(vec![DownloadedFile {
            name: "clip.mp4".into(),
            path: PathBuf::from("/tmp/cfa4-dl/clip.mp4"),
            bytes: 2048,
            sha256: dl_sha.clone(),
        }]));
        s.execute(
            "external.fetch.plan",
            json!({
                "requestId": "req-dl",
                "descriptorToml": DOWNLOAD_TOML,
                "kind": "download",
                "url": "https://files.example.org/clip.mp4",
                "targetDir": "/tmp/cfa4-dl",
                "files": [{"name": "clip.mp4", "url": "https://files.example.org/clip.mp4", "sha256": dl_sha, "size": 2048}],
                "item": item_id,
            }),
        )
        .unwrap();
        approve_request(&mut s, "req-dl");
        let dl_res = s.execute("external.fetch.run", json!({"requestId": "req-dl"})).unwrap();
        assert_eq!(dl_res["logged"], true);
        assert_eq!(dl_res["files"][0]["bytes"], 2048);
        assert_eq!(s.project.external.get(&ItemId(item_id)).unwrap().len(), 2);

        let entries = ExternalLog::new(log_path).read_last(30);
        assert!(entries.iter().any(|e| e.request_id == "req-ok" && e.decision == Decision::Approved && e.status == Some(200) && e.error.is_none()));
        assert!(entries.iter().any(|e| e.request_id == "req-err" && e.error.as_deref().unwrap_or("").contains("failed: tls")));
        assert!(entries.iter().any(|e| e.request_id == "req-to" && e.error.as_deref().unwrap_or("").contains("timeout:")));
        assert!(entries.iter().any(|e| e.request_id == "req-can" && e.decision == Decision::Cancelled));
        assert!(entries.iter().any(|e| e.request_id == "req-probe" && e.purpose == Purpose::Probe && e.bytes == Some(4096)));
    }

    #[test]
    fn command_list_marks_external_fetch_run_with_open_world_hint() {
        let mut s = Session::default();
        let list = s.execute("command.list", json!({})).unwrap();
        let arr = list.as_array().unwrap();
        let run_cmd = arr.iter().find(|c| c["id"] == "external.fetch.run").expect("external.fetch.run listed");
        assert_eq!(run_cmd["openWorldHint"], true);
        let status_cmd = arr.iter().find(|c| c["id"] == "external.status").expect("external.status listed");
        assert_eq!(status_cmd["openWorldHint"], false);
    }
}
