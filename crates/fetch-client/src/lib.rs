//! Downloads through the `cfa4-fetch` process (CFA4-SECURITY-001, decision D5).
//!
//! The engine never opens a connection to the internet itself: a download the user asked for (an
//! AI model, the natural voices) runs in `cfa4-fetch`, a small process that confines itself with
//! the `fetch` profile of `cfa4-sandbox` before it touches the network (it may write only into the
//! download's target directory, connect out only to TCP port 443 and start no programs). This crate
//! is the engine's side of it, with no network code:
//!
//! - [`Request`] and [`FileSpec`]: what to download, every file pinned to its HTTPS address, size
//!   and SHA-256; [`Request::validate`] is the check both sides make;
//! - [`Event`]: the JSON lines `cfa4-fetch` writes to its standard output (progress, done, error);
//! - [`locate`] finds the program and [`run`] starts it, sends the request on its standard input,
//!   reports progress and stops it when the caller cancels.
//!
//! Each file streams into `<dir>/<name>.<tag>.part` (see [`part_name`]; the tag is unique to one
//! download, so a partial file belongs to one downloader run), its size and SHA-256 are checked, and only then is it renamed into place; a file already present with the right size and SHA-256 is not downloaded again.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod oembed;
pub mod policy;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// The program's file name.
pub const PROGRAM: &str = "cfa4-fetch";

/// Environment variable naming the program explicitly (tests, development builds).
pub const PROGRAM_ENV: &str = "CFA4_FETCH";

/// The largest request `cfa4-fetch` reads (bytes of JSON).
pub const MAX_REQUEST: u64 = 1 << 20;

/// The largest event line the client reads (bytes); a longer one is an error.
pub const MAX_LINE: u64 = 64 << 10;

/// Files in one request.
const MAX_FILES: usize = 256;

/// How long a model download may stay silent (no progress line) before it is stopped: a server that
/// stops sending in the middle of a file would otherwise hold the download forever. A progress line
/// comes every 256 KiB, so this fails only a link slower than about 1 KB/s (DP-3: model downloads
/// keep 300 s).
pub const STALL: Duration = Duration::from_secs(300);

/// How long an external-source download may stay silent (no progress line) before it is stopped
/// (plan §5.1 point 8; DP-3).
pub const EXTERNAL_STALL: Duration = Duration::from_secs(120);

/// How long the downloader may keep its output open after its last line (done or error).
const LINGER: Duration = Duration::from_secs(5);

/// How long a child gets to exit after `SIGINT` before its process group receives `SIGKILL`
/// (plan §5.1 point 7; DP-1).
const STOP_GRACE: Duration = Duration::from_secs(5);

/// How often a stopping child is polled during [`STOP_GRACE`].
const STOP_POLL: Duration = Duration::from_millis(50);

/// Event lines buffered between the reader thread and [`run`]; when full, the reader (and so the
/// downloader writing to the pipe) waits.
const QUEUE: usize = 64;

/// The partial file of `name` written by the download tagged `tag` (`cfa4-fetch --tag`): each run
/// has its own, so two downloads into the same directory never write or remove each other's.
pub fn part_name(name: &str, tag: &str) -> String {
    format!("{name}.{tag}.part")
}

/// A tag [`part_name`] accepts: 1 to 64 ASCII letters, digits and `-`.
pub fn valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 64 && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A tag no other download running now has: this process's id (unique among running processes),
/// the time and a counter (unique within this process). Unlike the downloader's process id, it is
/// not reused when the downloader exits, so cleaning up after it cannot touch a newer run's file.
fn unique_tag() -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    format!("{:x}-{t:x}-{n:x}", std::process::id())
}

/// One file to download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSpec {
    /// File name inside the target directory (no path separators, not `.`/`..`, no leading dot).
    pub name: String,
    /// Its `https://` address.
    pub url: String,
    /// Expected SHA-256, 64 hex digits.
    pub sha256: String,
    /// Expected size in bytes.
    pub size: u64,
}

/// The fixed `User-Agent` of every request `cfa4-fetch` makes (plan §5.2: no cookie, `Authorization`,
/// `Referer` or other custom header).
pub const USER_AGENT: &str = concat!("CFA4/", env!("CARGO_PKG_VERSION"));

/// The most an oEmbed response may hold (bytes; plan §5.5).
pub const MAX_OEMBED: u64 = 1 << 20;

/// How long an oEmbed or probe request may take in all (plan §5.1 point 8).
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(60);

/// What a [`Request`] asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Download `files` (the default, and the only kind before the external sources).
    #[default]
    Download,
    /// `GET` the oEmbed address `url`; the answer is [`Event::OEmbed`].
    OEmbed,
    /// `HEAD` the address `url` (no body); the answer is [`Event::Probe`].
    Probe,
}

/// Default HTTP header name used when attaching a Secret Broker lease.
fn default_auth_header() -> String {
    "Authorization".to_string()
}

/// How `cfa4-fetch` attaches a secret leased from `cfa4-secret-broker` to an HTTPS request
/// (CFA4-ACCOUNT-001 §6, D-SB1, D-5).
///
/// Carries ONLY a broker key name and header formatting — never a secret value!
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthLease {
    /// Secret key name in `cfa4-secret-broker` (1..=128 ASCII `a-z0-9:._-/`, no empty/./.. segments).
    pub secret_key: String,
    /// HTTP header name (default `"Authorization"`; ASCII HTTP token, max 64 bytes).
    #[serde(default = "default_auth_header")]
    pub header: String,
    /// Optional prefix prepended before the leased secret (e.g. `"Bearer "`; printable ASCII, max 64 bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
}

impl AuthLease {
    /// Validate the key reference and header formatting.
    pub fn validate(&self) -> Result<(), String> {
        let s = self.secret_key.as_str();
        let key_ok = !s.is_empty()
            && s.len() <= 128
            && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b':' | b'.' | b'_' | b'-' | b'/'))
            && s.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
        if !key_ok {
            return Err("auth.secret_key: invalid secret key name".into());
        }
        let h = self.header.as_str();
        let header_ok = !h.is_empty() && h.len() <= 64 && h.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
        if !header_ok {
            return Err("auth.header: invalid HTTP header name".into());
        }
        if let Some(p) = &self.prefix
            && (p.len() > 64 || !p.bytes().all(|b| (0x20..=0x7e).contains(&b)))
        {
            return Err("auth.prefix: must be at most 64 printable ASCII bytes".into());
        }
        Ok(())
    }
}

/// What `cfa4-fetch` does: download the missing files of `files` into `dir`, or (for [`Kind::OEmbed`]
/// and [`Kind::Probe`]) make one request to `url`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// What is asked for; a request without it downloads.
    #[serde(default)]
    pub kind: Kind,
    /// The address of an oEmbed or probe request (none for a download). It needs `allowed_hosts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The target directory (absolute). It is created if needed and is the only place the
    /// downloader may write.
    pub dir: PathBuf,
    pub files: Vec<FileSpec>,
    /// The hosts a provider descriptor allows (plan §5.2). When present, `cfa4-fetch` follows
    /// [`policy::HostPolicy`] for every address, redirect and resolved IP; when absent (the model
    /// downloads of the engine), only the `https://` rule applies, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_hosts: Option<Vec<String>>,
    /// Optional Secret Broker lease reference (D-SB1, D-5; never carries a secret value).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<AuthLease>,
}

/// One line `cfa4-fetch` writes to its standard output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum Event {
    /// Bytes done of the bytes still missing when the download started, and the file in progress.
    /// The first line naming a file comes right after the downloader created that file's partial
    /// file: a stopped downloader's partial files are removed only when announced this way.
    Progress { done: u64, total: u64, file: String },
    /// The downloader is checking the size and SHA-256 of a file already present (a sign of life
    /// while it reads a large file, before any download; it announces no partial file).
    Checking { file: String },
    /// The normalised oEmbed answer ([`oembed::normalize`]): only the allowed fields, as text.
    OEmbed { fields: std::collections::BTreeMap<String, String> },
    /// The answer to a probe: the size and type the server announced.
    Probe {
        #[serde(rename = "contentLength")]
        content_length: u64,
        #[serde(rename = "contentType")]
        content_type: String,
    },
    /// Every file is in place (or the oEmbed or probe answer was sent).
    Done,
    /// The download failed; nothing half-written is left in place of a file.
    Error {
        message: String,
        /// Optional machine-readable error code (e.g. `"no_secret_store"`, `"vault_locked"`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
}

impl Event {
    /// The event as one line of JSON (without the newline).
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| r#"{"event":"error","message":"unencodable event"}"#.to_string())
    }
}

/// Errors of [`run`].
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("invalid download request: {0}")]
    Invalid(String),
    #[error("the downloader ({PROGRAM}) was not found next to this program; set {PROGRAM_ENV} to its path")]
    NotFound,
    #[error("secret store unavailable (D-5): {0}")]
    NoSecretStore(String),
    #[error("secret vault is locked: {0}")]
    VaultLocked(String),
    #[error("download failed: {0}")]
    Failed(String),
    #[error("download cancelled")]
    Cancelled,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// A name that stays inside the target directory.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.ends_with(".part")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl Request {
    /// The checks `cfa4-fetch` makes before it downloads anything (the client makes them too, so a
    /// bad request fails without starting a process).
    pub fn validate(&self) -> Result<(), String> {
        if !self.dir.is_absolute() {
            return Err(format!("the target directory is not an absolute path: {}", self.dir.display()));
        }
        if self.dir.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return Err(format!("the target directory contains '..': {}", self.dir.display()));
        }
        if self.files.len() > MAX_FILES {
            return Err(format!("{} files in one request (at most {MAX_FILES})", self.files.len()));
        }
        if self.total_size().is_none() {
            return Err("the file sizes add up to more than 2^64 bytes".into());
        }
        if let Some(auth) = &self.auth {
            auth.validate()?;
        }
        let host_policy = match &self.allowed_hosts {
            Some(hosts) => Some(policy::HostPolicy::new(hosts).map_err(|e| format!("allowed_hosts: {e}"))?),
            None => None,
        };
        match self.kind {
            Kind::Download if self.url.is_some() => return Err("a download names its files, not a url".into()),
            Kind::Download => {}
            Kind::OEmbed | Kind::Probe => {
                let (Some(url), Some(p)) = (&self.url, &host_policy) else {
                    return Err("an oEmbed or probe request needs a url and allowed_hosts".into());
                };
                if !self.files.is_empty() {
                    return Err("an oEmbed or probe request has no files".into());
                }
                p.check_url(url).map_err(|e| format!("url: {e}"))?;
            }
        }
        let mut seen = std::collections::HashSet::new();
        for f in &self.files {
            if let Some(p) = &host_policy {
                p.check_url(&f.url).map_err(|e| format!("{}: {e}", f.name))?;
            }
            if !valid_name(&f.name) {
                return Err(format!("invalid file name: {:?}", f.name));
            }
            if !seen.insert(f.name.as_str()) {
                return Err(format!("file named twice: {}", f.name));
            }
            if !f.url.starts_with("https://") || f.url.len() > 2048 || f.url.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err(format!("{}: only https:// addresses are downloaded: {:?}", f.name, f.url));
            }
            if f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("{}: the SHA-256 is not 64 hex digits", f.name));
            }
        }
        Ok(())
    }

    /// The bytes of all files together, `None` if they overflow (a request that does is invalid).
    pub fn total_size(&self) -> Option<u64> {
        self.files.iter().try_fold(0u64, |t, f| t.checked_add(f.size))
    }

    /// True for an external-source request (oEmbed, probe, or a download pinned to `allowed_hosts`).
    /// Model downloads (`Kind::Download` with `allowed_hosts: None`) return `false`.
    pub fn is_external(&self) -> bool {
        self.kind != Kind::Download || self.allowed_hosts.is_some()
    }
}

/// Where `cfa4-fetch` is: [`PROGRAM_ENV`] when set, else next to the running program.
pub fn locate() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(PROGRAM_ENV).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join(PROGRAM);
    p.is_file().then_some(p)
}

/// Download progress: `(bytes done, bytes total, file)`; return false to cancel.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64, &str) -> bool;

/// A private (`0o700`) directory for `HOME`, `TMPDIR` and the child's working directory, removed
/// with everything inside when dropped (plan §5.1 point 3; DP-1).
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt as _;
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("cfa4-fetch-{}-{nanos}-{n}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let scratch = Self(dir);
        for sub in ["home", "tmp"] {
            std::fs::DirBuilder::new().mode(0o700).create(scratch.0.join(sub))?;
        }
        Ok(scratch)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn tmp(&self) -> PathBuf {
        self.0.join("tmp")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Refuse `--unprotected` on external requests before any process is started (DP-5).
fn check_extra_args(req: &Request, extra_args: &[&str]) -> Result<(), FetchError> {
    if req.is_external() && extra_args.contains(&"--unprotected") {
        return Err(FetchError::Invalid("--unprotected is not allowed for external requests".into()));
    }
    Ok(())
}

/// Start `program` in its own process group (`process_group(0)`), retrying transient `ETXTBSY`
/// briefly (DP-1). External requests get a cleared environment (`LANG`/`LC_ALL`, fallback
/// `LANG=C.UTF-8`) and a private `0o700` working directory / `HOME` / `TMPDIR`.
fn spawn_fetch(program: &Path, extra_args: &[&str], tag: &str, external: bool) -> Result<(std::process::Child, Option<Scratch>), FetchError> {
    use std::os::unix::process::CommandExt as _;
    let mut cmd = Command::new(program);
    let scratch = if external {
        let s = Scratch::new()?;
        cmd.env_clear();
        for key in ["LANG", "LC_ALL"] {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
        if std::env::var_os("LANG").is_none() && std::env::var_os("LC_ALL").is_none() {
            cmd.env("LANG", "C.UTF-8");
        }
        cmd.env("HOME", s.home()).env("TMPDIR", s.tmp()).current_dir(s.path());
        Some(s)
    } else {
        None
    };
    cmd.args(extra_args).args(["--tag", tag]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0);
    let mut tries = 0u32;
    loop {
        match cmd.spawn() {
            Ok(child) => return Ok((child, scratch)),
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(FetchError::NotFound),
            Err(e) => return Err(FetchError::Io(e)),
        }
    }
}

fn signal_group(child: &std::process::Child, sig: rustix::process::Signal) {
    if let Some(pid) = rustix::process::Pid::from_raw(child.id().cast_signed()) {
        let _ = rustix::process::kill_process_group(pid, sig);
    }
}

/// Stop `child` and its whole process group: `SIGINT` first, then `SIGKILL` if it has not exited
/// within `grace` (plan §5.1 point 7; DP-1).
fn stop_group(child: &mut std::process::Child, grace: Duration) -> std::io::Result<std::process::ExitStatus> {
    if let Some(status) = child.try_wait()? {
        signal_group(child, rustix::process::Signal::KILL);
        return Ok(status);
    }
    signal_group(child, rustix::process::Signal::INT);
    let until = Instant::now() + grace;
    while Instant::now() < until {
        if let Some(status) = child.try_wait()? {
            signal_group(child, rustix::process::Signal::KILL);
            return Ok(status);
        }
        std::thread::sleep(STOP_POLL);
    }
    signal_group(child, rustix::process::Signal::KILL);
    child.wait()
}

/// Default stall timeout for `req`: [`EXTERNAL_STALL`] (120 s) for external downloads, [`STALL`]
/// (300 s) for model downloads (DP-3).
pub fn default_stall(req: &Request) -> Duration {
    if req.is_external() { EXTERNAL_STALL } else { STALL }
}

/// Run `program` (normally [`locate`]'s) on `req`: send the request, report progress, and stop the
/// process when `progress` returns false. `extra_args` are passed to the program (the engine passes
/// `--unprotected` only after the user's explicit opt-in for model downloads, plan D4 and DP-5).
/// Uses [`EXTERNAL_STALL`] (120 s) for external downloads and [`STALL`] (300 s) for model downloads.
pub fn run(program: &Path, extra_args: &[&str], req: &Request, progress: Progress<'_>) -> Result<(), FetchError> {
    run_with_stall(program, extra_args, req, progress, default_stall(req))
}

/// Like [`run`], with an explicit stall timeout `stall` (DP-3).
pub fn run_with_stall(program: &Path, extra_args: &[&str], req: &Request, progress: Progress<'_>, stall: Duration) -> Result<(), FetchError> {
    run_with_grace(program, extra_args, req, progress, stall, STOP_GRACE)
}

#[cfg(test)]
fn run_with(program: &Path, extra_args: &[&str], req: &Request, progress: Progress<'_>, stall: Duration) -> Result<(), FetchError> {
    run_with_grace(program, extra_args, req, progress, stall, STOP_GRACE)
}

fn run_with_grace(program: &Path, extra_args: &[&str], req: &Request, progress: Progress<'_>, stall: Duration, stop_grace: Duration) -> Result<(), FetchError> {
    check_extra_args(req, extra_args)?;
    req.validate().map_err(FetchError::Invalid)?;
    let body = serde_json::to_vec(req).map_err(|e| FetchError::Invalid(e.to_string()))?;
    let tag = unique_tag();
    let (mut child, _scratch) = spawn_fetch(program, extra_args, &tag, req.is_external())?;
    // the request is written on its own thread: a downloader that does not read it would otherwise
    // block this call before the stall watchdog runs. The thread ends when the request is written or
    // the pipe closes (a closed pipe shows in the downloader's exit); it is not waited for.
    if let Some(mut stdin) = child.stdin.take() {
        let writer = std::thread::Builder::new().name("cfa4-fetch-request".into()).spawn(move || {
            let _ = stdin.write_all(&body);
        });
        if let Err(e) = writer {
            let _ = stop_group(&mut child, stop_grace);
            return Err(FetchError::Io(e));
        }
    }
    let Some(stdout) = child.stdout.take() else {
        let _ = stop_group(&mut child, stop_grace);
        return Err(FetchError::Failed("no output from the downloader".into()));
    };
    // lines are read on their own thread so a stalled download can still be cancelled
    let (tx, rx) = mpsc::sync_channel::<Result<Event, String>>(QUEUE);
    let spawned = std::thread::Builder::new().name("cfa4-fetch-events".into()).spawn(move || {
        let mut r = BufReader::new(stdout);
        loop {
            let mut line = Vec::new();
            match (&mut r).take(MAX_LINE).read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) if !line.ends_with(b"\n") && line.len() as u64 >= MAX_LINE => {
                    let _ = tx.send(Err("an over-long line from the downloader".into()));
                    break;
                }
                Ok(_) => {
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim();
                    if text.is_empty() {
                        continue;
                    }
                    let ev = serde_json::from_str::<Event>(text).map_err(|e| format!("unreadable line from the downloader: {e}"));
                    if tx.send(ev).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    break;
                }
            }
        }
    });
    let reader = match spawned {
        Ok(r) => r,
        Err(e) => {
            let _ = stop_group(&mut child, stop_grace);
            return Err(FetchError::Io(e));
        }
    };
    let mut last = (0u64, req.total_size().unwrap_or(u64::MAX), String::new());
    let mut outcome: Option<Result<(), FetchError>> = None;
    let mut heard = Instant::now();
    // when the last line (done or error) came; the output should close right after it
    let mut ended: Option<Instant> = None;
    // the downloader reported its own failure: it removed its partial files before saying so, and
    // a partial file left under this download's tag then is not its own (it refuses to create one
    // that exists), so the client removes nothing
    let mut reported = false;
    // the files whose partial file the downloader announced (see Event::Progress): the only ones
    // removed after it is stopped
    let mut owned = std::collections::HashSet::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Ok(Event::Progress { done, total, file })) => {
                heard = Instant::now();
                announce(req, &mut owned, &file);
                last = (done, total, file);
            }
            Ok(Ok(Event::Checking { .. } | Event::OEmbed { .. } | Event::Probe { .. })) => heard = Instant::now(),
            Ok(Ok(Event::Done)) => {
                outcome.get_or_insert(Ok(()));
                ended.get_or_insert_with(Instant::now);
            }
            Ok(Ok(Event::Error { message, code })) => {
                reported |= outcome.is_none();
                outcome.get_or_insert(Err(fetch_error_from_event(code, message)));
                ended.get_or_insert_with(Instant::now);
                // a failed downloader is stopped now, not when it closes its output
                break;
            }
            Ok(Err(e)) => {
                outcome.get_or_insert(Err(FetchError::Failed(e)));
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(t) = ended {
            if t.elapsed() > LINGER {
                break;
            }
            continue;
        }
        if heard.elapsed() > stall {
            outcome = Some(Err(FetchError::Failed(format!("the downloader received nothing for {} s", stall.as_secs()))));
            break;
        }
        if !progress(last.0, last.1, &last.2) {
            let _ = stop_group(&mut child, stop_grace);
            // announcements still in the pipe count too; the reader thread then ends when the pipe
            // closes (or, waiting on the full queue, when the queue is dropped): not waited for
            drain(req, &rx, &mut owned);
            drop(rx);
            drop(reader);
            remove_parts(req, &tag, &owned);
            return Err(FetchError::Cancelled);
        }
    }
    // the output ended, or the process is stopped now: after an error, a stall, an unreadable line,
    // or output still open after the last line
    let status = if !matches!(outcome, Some(Ok(()))) || ended.is_some_and(|t| t.elapsed() > LINGER) {
        stop_group(&mut child, stop_grace)?
    } else {
        // a downloader that closed its output but does not exit is stopped too
        finish(&mut child, LINGER, stop_grace)?
    };
    drain(req, &rx, &mut owned);
    // the reader thread is not waited for: a process the downloader left behind may still hold
    // the pipe open. It ends when the pipe closes, or at once when it waits on the full queue,
    // which is gone now.
    drop(rx);
    drop(reader);
    match outcome {
        Some(Ok(())) if status.success() => Ok(()),
        Some(Err(e)) => {
            if !reported {
                remove_parts(req, &tag, &owned);
            }
            Err(e)
        }
        _ => {
            remove_parts(req, &tag, &owned);
            Err(FetchError::Failed(format!("the downloader stopped without finishing ({status})")))
        }
    }
}

/// The answer to an oEmbed or probe request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    OEmbed(std::collections::BTreeMap<String, String>),
    Probe { content_length: u64, content_type: String },
}

/// Run `program` on an oEmbed or probe request and return its single answer. The process is stopped
/// when it has not answered within [`QUERY_TIMEOUT`]; `extra_args` are as for [`run`] (except
/// `--unprotected`, which is always rejected for external requests, DP-5).
pub fn query(program: &Path, extra_args: &[&str], req: &Request) -> Result<Reply, FetchError> {
    query_with_grace(program, extra_args, req, QUERY_TIMEOUT, STOP_GRACE)
}

#[cfg(test)]
fn query_with(program: &Path, extra_args: &[&str], req: &Request, timeout: Duration) -> Result<Reply, FetchError> {
    query_with_grace(program, extra_args, req, timeout, STOP_GRACE)
}

fn query_with_grace(program: &Path, extra_args: &[&str], req: &Request, timeout: Duration, stop_grace: Duration) -> Result<Reply, FetchError> {
    if req.kind == Kind::Download {
        return Err(FetchError::Invalid("not an oEmbed or probe request".into()));
    }
    check_extra_args(req, extra_args)?;
    req.validate().map_err(FetchError::Invalid)?;
    let body = serde_json::to_vec(req).map_err(|e| FetchError::Invalid(e.to_string()))?;
    let (mut child, _scratch) = spawn_fetch(program, extra_args, &unique_tag(), true)?;
    if let Some(mut stdin) = child.stdin.take() {
        let writer = std::thread::Builder::new().name("cfa4-fetch-request".into()).spawn(move || {
            let _ = stdin.write_all(&body);
        });
        if let Err(e) = writer {
            let _ = stop_group(&mut child, stop_grace);
            return Err(FetchError::Io(e));
        }
    }
    let Some(stdout) = child.stdout.take() else {
        let _ = stop_group(&mut child, stop_grace);
        return Err(FetchError::Failed("no output from the downloader".into()));
    };
    let (tx, rx) = mpsc::sync_channel::<Result<Event, String>>(QUEUE);
    let spawned = std::thread::Builder::new().name("cfa4-fetch-events".into()).spawn(move || {
        let mut r = BufReader::new(stdout);
        loop {
            let mut line = Vec::new();
            match (&mut r).take(MAX_LINE).read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) if !line.ends_with(b"\n") && line.len() as u64 >= MAX_LINE => {
                    let _ = tx.send(Err("an over-long line from the downloader".into()));
                    break;
                }
                Ok(_) => {
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim();
                    if !text.is_empty()
                        && tx.send(serde_json::from_str::<Event>(text).map_err(|e| format!("unreadable line from the downloader: {e}"))).is_err()
                    {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    break;
                }
            }
        }
    });
    if let Err(e) = spawned {
        let _ = stop_group(&mut child, stop_grace);
        return Err(FetchError::Io(e));
    }
    let until = Instant::now() + timeout;
    let mut reply: Option<Reply> = None;
    let outcome = loop {
        let Some(left) = until.checked_duration_since(Instant::now()) else {
            break Err(FetchError::Failed(format!("no answer within {} s", timeout.as_secs())));
        };
        match rx.recv_timeout(left) {
            Ok(Ok(Event::OEmbed { fields })) => reply = Some(Reply::OEmbed(fields)),
            Ok(Ok(Event::Probe { content_length, content_type })) => reply = Some(Reply::Probe { content_length, content_type }),
            Ok(Ok(Event::Done)) => break reply.take().ok_or_else(|| FetchError::Failed("the downloader sent no answer".into())),
            Ok(Ok(Event::Error { message, code })) => break Err(fetch_error_from_event(code, message)),
            Ok(Ok(Event::Progress { .. } | Event::Checking { .. })) => {}
            Ok(Err(e)) => break Err(FetchError::Failed(e)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err(FetchError::Failed("the downloader stopped without answering".into())),
        }
    };
    if outcome.is_ok() {
        let _ = finish(&mut child, LINGER, stop_grace);
    } else {
        let _ = stop_group(&mut child, stop_grace);
    }
    outcome
}

/// Wait at most `linger` for `child` to exit on its own, then stop its process group.
fn finish(child: &mut std::process::Child, linger: Duration, stop_grace: Duration) -> std::io::Result<std::process::ExitStatus> {
    let until = Instant::now() + linger;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= until {
            return stop_group(child, stop_grace);
        }
        std::thread::sleep(STOP_POLL);
    }
}

/// Note that the downloader created the partial file of `file`, if it is one of the request's (so
/// the set holds at most the request's names, whatever the downloader sends).
fn announce(req: &Request, owned: &mut std::collections::HashSet<String>, file: &str) {
    if !owned.contains(file) && req.files.iter().any(|f| f.name == file) {
        owned.insert(file.to_string());
    }
}

/// Collect the files announced in lines still queued from a stopped downloader, waiting at most a
/// second for its output to end.
fn drain(req: &Request, rx: &mpsc::Receiver<Result<Event, String>>, owned: &mut std::collections::HashSet<String>) {
    let until = Instant::now() + Duration::from_secs(1);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(Ok(Event::Progress { file, .. })) => announce(req, owned, &file),
            Ok(_) => {}
            Err(_) => break,
        }
    }
}

/// Remove the partial files the stopped download `tag` left: only those of the files it announced
/// (another run's file under the same tag is never touched).
fn remove_parts(req: &Request, tag: &str, owned: &std::collections::HashSet<String>) {
    for f in &req.files {
        if valid_name(&f.name) && owned.contains(&f.name) {
            let _ = std::fs::remove_file(req.dir.join(part_name(&f.name, tag)));
        }
    }
}

#[cfg(test)]
mod tests;

fn fetch_error_from_event(code: Option<String>, message: String) -> FetchError {
    match code.as_deref() {
        Some("no_secret_store") => FetchError::NoSecretStore(message),
        Some("vault_locked") => FetchError::VaultLocked(message),
        Some(c) => FetchError::Failed(format!("{c}: {message}")),
        None => FetchError::Failed(message),
    }
}
