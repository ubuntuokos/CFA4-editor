//! Host side of an external 3D render backend (CFA4-VFX-001 section 12a, slice VFX-8.2).
//!
//! The backend (first Blender) is a separate program started without a shell, with an emptied
//! environment and no stdin beyond the request line. It answers with one JSON [`JobEvent`] per
//! line. This crate bounds the time and the output, follows the events with a [`JobTracker`],
//! checks every reported EXR (size, header, data window against the request) and turns every
//! failure, including a backend that lies, into a [`JobError`]. No `unsafe`; nothing here can
//! panic on backend output (docs/rules/never-crash.md).
//!
//! Not done here: the script the backend runs, the memory cap (a confining launcher's job) and
//! the binding to the render graph (VFX-8.3).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod exr;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cfa4_render_contracts::PathPolicy;
use cfa4_scene_job::{Accepted, BackendReport, JobError, JobEvent, JobRequest, JobTracker};

/// The longest event line read.
pub const MAX_LINE: usize = 64 * 1024;
/// The most event lines accepted from one job (frames + a report + a finish, with slack).
pub const MAX_LINES: u64 = cfa4_scene_job::MAX_FRAMES + 16;
/// The largest EXR file accepted per frame.
pub const MAX_EXR_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// A configured backend: the program, its fixed arguments, and an optional confining launcher
/// (`--read`/`--out` before `--`, the protocol of `cfa4-usd-probe-launch`).
#[derive(Clone, Debug)]
pub struct Backend {
    exe: PathBuf,
    args: Vec<String>,
    launcher: Option<PathBuf>,
}

/// The result of a completed job: the checked frame files and the backend identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobResult {
    pub report: BackendReport,
    pub frames: Vec<PathBuf>,
}

impl Backend {
    pub fn new(exe: impl Into<PathBuf>, args: Vec<String>) -> Self {
        Backend { exe: exe.into(), args, launcher: None }
    }

    /// Run every job through this confining launcher.
    #[must_use]
    pub fn with_launcher(mut self, launcher: impl Into<PathBuf>) -> Self {
        self.launcher = Some(launcher.into());
        self
    }

    #[must_use]
    pub fn is_confined(&self) -> bool {
        self.launcher.is_some()
    }

    /// Run `req`: validate it, start the backend, follow its events, check every frame.
    pub fn run(&self, req: &JobRequest, paths: &PathPolicy) -> Result<JobResult, JobError> {
        req.validate(paths)?;
        if !self.exe.is_file() {
            return Err(JobError::Unavailable);
        }
        let mut cmd = match &self.launcher {
            Some(l) => {
                let mut c = Command::new(l);
                c.arg("--read").arg(&req.scene);
                if let Some(dir) = Path::new(&req.scene).parent() {
                    c.arg("--read").arg(dir);
                }
                c.arg("--out").arg(&req.output_dir).arg("--").arg(&self.exe);
                c
            }
            None => Command::new(&self.exe),
        };
        cmd.args(&self.args)
            .env_clear()
            .env("OMP_NUM_THREADS", req.limits.max_threads.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { JobError::Unavailable } else { JobError::Backend(format!("cannot start: {e}")) })?;
        let line = serde_json::to_string(req).map_err(|_| JobError::Protocol)?;
        if let Some(mut stdin) = child.stdin.take() {
            // A backend that closes its input early is handled by the events that follow.
            let _ = writeln!(stdin, "{line}");
        }
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            return Err(JobError::Protocol);
        };
        let (tx, rx) = mpsc::channel::<Result<String, JobError>>();
        std::thread::spawn(move || read_lines(stdout, &tx));
        let out = self.follow(req, &rx);
        let _ = child.kill();
        let _ = child.wait();
        out
    }

    fn follow(&self, req: &JobRequest, rx: &mpsc::Receiver<Result<String, JobError>>) -> Result<JobResult, JobError> {
        let deadline = Instant::now() + Duration::from_millis(req.limits.timeout_ms);
        let mut tracker = JobTracker::new(req);
        let mut report = None;
        let mut frames = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = match rx.recv_timeout(left) {
                Ok(l) => l?,
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(JobError::Timeout),
                // the backend closed its output without finishing
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(JobError::Protocol),
            };
            let ev: JobEvent = serde_json::from_str(&line).map_err(|_| JobError::Protocol)?;
            match tracker.feed(&ev)? {
                Accepted::Report => {
                    if let JobEvent::Report(r) = ev {
                        report = Some(r);
                    }
                }
                Accepted::Frame(_, path) => {
                    check_frame(Path::new(&path), req)?;
                    frames.push(PathBuf::from(path));
                }
                Accepted::Complete => {
                    let report = report.ok_or(JobError::Protocol)?;
                    return Ok(JobResult { report, frames });
                }
            }
        }
    }
}

fn read_lines(stdout: impl Read, tx: &mpsc::Sender<Result<String, JobError>>) {
    let mut reader = BufReader::new(stdout);
    let mut count = 0u64;
    loop {
        let mut buf = Vec::new();
        // read at most MAX_LINE + 1 bytes of one line
        let n = match reader.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf) {
            Ok(n) => n,
            Err(_) => return,
        };
        if n == 0 {
            return;
        }
        count += 1;
        if buf.len() > MAX_LINE || count > MAX_LINES {
            let _ = tx.send(Err(JobError::Protocol));
            return;
        }
        let text = String::from_utf8_lossy(&buf).trim().to_owned();
        // A program may print other text; only JSON objects are events.
        if text.starts_with('{') && tx.send(Ok(text)).is_err() {
            return;
        }
    }
}

/// Check one reported frame file: a regular file, not too large, with an EXR header whose data
/// window is exactly the requested size.
pub fn check_frame(path: &Path, req: &JobRequest) -> Result<(), JobError> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| JobError::Protocol)?;
    if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > MAX_EXR_BYTES {
        return Err(JobError::Protocol);
    }
    let mut head = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(exr::MAX_HEADER as u64).read_to_end(&mut head)).map_err(|_| JobError::Protocol)?;
    let info = exr::probe(&head).map_err(|_| JobError::Protocol)?;
    if info.width != req.width || info.height != req.height {
        return Err(JobError::Size { width: info.width, height: info.height });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
