//! Host side of the OpenVDB worker (plan CFA4-DNEG-TECHNOLOGY-ADAPTATION-001, N1; owner approval 2026-11-21).
//!
//! OpenVDB is C++ (MPL-2.0 up to 11.x, which includes the Ubuntu 26.04 package 10.0.1; Apache-2.0 only from 12.0.0). It runs in the separate process `cfa4-vdb-worker` (`workers/vdb/`), one command
//! per process, and this crate only starts it, bounds its time and output, and parses the JSON it prints.
//! A worker that is missing, crashes, hangs, prints garbage or reports an error becomes an [`Error`]; nothing
//! here can panic on worker output (docs/rules/never-crash.md §0). No `unsafe`, no OpenVDB linkage in any Rust crate.

pub mod volume;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Environment variable naming the worker executable.
pub const WORKER_ENV: &str = "CFA4_VDB_WORKER";
/// Environment variable naming the confining launcher (`cfa4-vdb-launch`).
pub const LAUNCHER_ENV: &str = "CFA4_VDB_LAUNCHER";
/// Where an installed CFA4 keeps the launcher.
pub const INSTALLED_LAUNCHER: &str = "/opt/cfa4/bin/cfa4-vdb-launch";
/// Where an installed CFA4 keeps the worker.
pub const INSTALLED_WORKER: &str = "/opt/cfa4/bin/cfa4-vdb-worker";
/// The most the host reads from a worker's stdout.
pub const MAX_OUTPUT: usize = 16 * 1024 * 1024;
/// Default time limit of one worker command.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

/// Why a worker command failed. Always a value, never a panic.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No worker executable (not built or not installed): the engine works as before.
    #[error("OpenVDB worker is not available")]
    Unavailable,
    /// The worker could not be started.
    #[error("cannot start the OpenVDB worker: {0}")]
    Spawn(String),
    /// The worker died (signal or crash) or exited abnormally without a message.
    #[error("the OpenVDB worker failed ({0})")]
    WorkerDied(String),
    /// The worker ran past its time limit and was killed.
    #[error("the OpenVDB worker timed out")]
    Timeout,
    /// The worker printed more than [`MAX_OUTPUT`] bytes and was killed.
    #[error("the OpenVDB worker produced too much output")]
    OutputTooLarge,
    /// The worker's answer is not the expected JSON.
    #[error("the OpenVDB worker answered with something that is not valid: {0}")]
    BadAnswer(String),
    /// The worker reported an error (bad or truncated file, missing file, ...).
    #[error("OpenVDB: {0}")]
    Reported(String),
}

/// One grid of a `.vdb` file.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GridInfo {
    /// Grid name.
    pub name: String,
    /// Value type as OpenVDB names it (`float`, `vec3s`, `bool`, `ptdataidx32`, ...).
    #[serde(rename = "type")]
    pub value_type: String,
    /// Grid class (`unknown`, `level set`, `fog volume`, `staggered`).
    pub grid_class: String,
    /// Voxel size in world units.
    pub voxel_size: [f64; 3],
    /// Number of active voxels.
    pub active_voxels: u64,
    /// Bounding box of the active voxels (index space).
    pub bbox: Bbox,
    /// Whether this is a points grid.
    pub is_points: bool,
    /// Grid metadata (`key -> text`).
    pub meta: std::collections::BTreeMap<String, String>,
}

/// An index-space bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Bbox {
    /// Lowest active voxel.
    pub min: [i64; 3],
    /// Highest active voxel.
    pub max: [i64; 3],
}

/// What `vdb.inspect` returns.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    /// The grids, in file order.
    pub grids: Vec<GridInfo>,
    /// Number of file-level metadata entries.
    pub file_meta_count: u64,
    /// The worker's peak resident memory in KiB while reading (0 if unknown).
    #[serde(default)]
    pub peak_rss_kb: u64,
}

/// What `read-tiles` reports (X2).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct TilesInfo {
    /// Number of float / vec3 grids written to the tile file.
    pub grids: u32,
    /// Size of the tile file in bytes.
    pub bytes: u64,
    /// Names of the grids of other types, which are not exchanged.
    #[serde(default)]
    pub skipped: Vec<String>,
}

#[derive(Deserialize)]
struct Ack {
    ok: bool,
}

/// A configured worker.
#[derive(Debug, Clone)]
pub struct Worker {
    exe: PathBuf,
    timeout: Duration,
    launcher: Option<PathBuf>,
}

impl Worker {
    /// A worker at an explicit path.
    #[must_use]
    pub fn at(exe: impl Into<PathBuf>) -> Self {
        Self { exe: exe.into(), timeout: DEFAULT_TIMEOUT, launcher: None }
    }

    /// Finds the worker: `CFA4_VDB_WORKER`, else the installed path. [`Error::Unavailable`] if neither exists.
    /// The confining launcher (`CFA4_VDB_LAUNCHER`, the installed path, or `cfa4-vdb-launch` next to the worker)
    /// is used when found: every command then runs under Landlock and seccomp (N1-8).
    ///
    /// # Errors
    /// [`Error::Unavailable`] when no worker executable is found.
    pub fn discover() -> Result<Self, Error> {
        let exe = match std::env::var_os(WORKER_ENV) {
            Some(p) => PathBuf::from(p),
            None => PathBuf::from(INSTALLED_WORKER),
        };
        if !exe.is_file() {
            return Err(Error::Unavailable);
        }
        let beside = exe.parent().map(|d| d.join("cfa4-vdb-launch"));
        let launcher = std::env::var_os(LAUNCHER_ENV)
            .map(PathBuf::from)
            .into_iter()
            .chain(std::iter::once(PathBuf::from(INSTALLED_LAUNCHER)))
            .chain(beside)
            .find(|p| p.is_file());
        Ok(Self { launcher, ..Self::at(exe) })
    }

    /// Runs every command through this confining launcher (`cfa4-vdb-launch`).
    #[must_use]
    pub fn with_launcher(mut self, launcher: impl Into<PathBuf>) -> Self {
        self.launcher = Some(launcher.into());
        self
    }

    /// Whether commands run confined.
    #[must_use]
    pub fn is_confined(&self) -> bool {
        self.launcher.is_some()
    }

    /// Sets the time limit of one command.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// `vdb.inspect`: grid list, types, voxel size, active voxel count, bounding box, metadata (N1-1).
    ///
    /// # Errors
    /// Any [`Error`]; a worker failure never panics the caller.
    pub fn inspect(&self, file: &Path) -> Result<Inspection, Error> {
        let out = self.run(&["inspect".as_ref(), file.as_os_str()], &[file], &[])?;
        serde_json::from_str(&out).map_err(|e| Error::BadAnswer(e.to_string()))
    }

    /// Reads `input` and writes it to `output` (round trip, N1-4).
    ///
    /// # Errors
    /// Any [`Error`].
    pub fn copy(&self, input: &Path, output: &Path) -> Result<(), Error> {
        let out = self.run(&["copy".as_ref(), input.as_os_str(), output.as_os_str()], &[input], &[output])?;
        match serde_json::from_str::<Ack>(&out) {
            Ok(a) if a.ok => Ok(()),
            Ok(_) => Err(Error::BadAnswer("ok is false".into())),
            Err(e) => Err(Error::BadAnswer(e.to_string())),
        }
    }

    /// `read-tiles` (X2): writes the float and vec3 grids of `vdb` as raw 8³ blocks to `tiles` (the `CFXTILE1`
    /// exchange format of [`volume::decode_grids`]). The worker refuses when the data would exceed `max_bytes`.
    ///
    /// # Errors
    /// Any [`Error`].
    pub fn read_tiles(&self, vdb: &Path, tiles: &Path, max_bytes: u64) -> Result<TilesInfo, Error> {
        let max = max_bytes.to_string();
        let out = self.run(&["read-tiles".as_ref(), vdb.as_os_str(), tiles.as_os_str(), max.as_ref()], &[vdb], &[tiles])?;
        serde_json::from_str(&out).map_err(|e| Error::BadAnswer(e.to_string()))
    }

    /// `write-tiles` (X2): writes the grids of the tile file `tiles` to `vdb`. With `base`, a grid takes the
    /// transform of the base grid of the same name (else of its first grid), the file metadata is kept, and
    /// base grids that `tiles` does not hold are copied unchanged. A voxel is active when it differs bitwise
    /// from the grid's background; the active mask is not exchanged.
    ///
    /// # Errors
    /// Any [`Error`].
    pub fn write_tiles(&self, tiles: &Path, vdb: &Path, base: Option<&Path>) -> Result<(), Error> {
        let mut args: Vec<&std::ffi::OsStr> = vec!["write-tiles".as_ref(), tiles.as_os_str(), vdb.as_os_str()];
        let mut reads = vec![tiles];
        if let Some(b) = base {
            args.push(b.as_os_str());
            reads.push(b);
        }
        let out = self.run(&args, &reads, &[vdb])?;
        match serde_json::from_str::<Ack>(&out) {
            Ok(a) if a.ok => Ok(()),
            _ => Err(Error::BadAnswer(out)),
        }
    }

    /// Writes a small synthetic `.vdb` (tests; the repository holds no binary fixture).
    ///
    /// # Errors
    /// Any [`Error`].
    pub fn write_selftest(&self, output: &Path) -> Result<(), Error> {
        let out = self.run(&["selftest-write".as_ref(), output.as_os_str()], &[], &[output])?;
        match serde_json::from_str::<Ack>(&out) {
            Ok(a) if a.ok => Ok(()),
            _ => Err(Error::BadAnswer(out)),
        }
    }

    fn run(&self, args: &[&std::ffi::OsStr], reads: &[&Path], outs: &[&Path]) -> Result<String, Error> {
        if !self.exe.is_file() {
            return Err(Error::Unavailable);
        }
        let mut cmd = match &self.launcher {
            Some(l) => {
                let mut c = Command::new(l);
                for r in reads {
                    c.arg("--read").arg(r);
                }
                for o in outs {
                    c.arg("--out").arg(o);
                }
                c.arg("--").arg(&self.exe);
                c
            }
            None => Command::new(&self.exe),
        };
        cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        // `ETXTBSY` happens when another thread is still writing a freshly installed executable: retry briefly.
        let mut tries = 0;
        let mut child = loop {
            match cmd.spawn() {
                Ok(c) => break c,
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => return Err(Error::Spawn(e.to_string())),
            }
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            return Err(Error::Spawn("no stdout pipe".into()));
        };
        // Read on a thread so a silent worker cannot block the time limit.
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let r = stdout.take(MAX_OUTPUT as u64 + 1).read_to_end(&mut buf);
            let _ = tx.send((r.map(|_| buf), ()));
        });
        let deadline = Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => {}
                Err(e) => {
                    let _ = child.kill();
                    return Err(Error::WorkerDied(e.to_string()));
                }
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Timeout);
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let _ = reader.join();
        let bytes = match rx.recv_timeout(Duration::from_secs(5)) {
            Ok((Ok(b), ())) => b,
            _ => return Err(Error::WorkerDied("output unreadable".into())),
        };
        if bytes.len() > MAX_OUTPUT {
            return Err(Error::OutputTooLarge);
        }
        // The answer is the last line that starts with `{`; a library may print warnings before it.
        let all = String::from_utf8_lossy(&bytes).into_owned();
        let text = all.lines().rev().find(|l| l.starts_with('{')).map_or(all.clone(), str::to_owned);
        // A reported error is JSON `{"error": "..."}` (exit 2); anything else abnormal is a death.
        if let Some(msg) =
            serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get("error").and_then(serde_json::Value::as_str).map(str::to_owned))
        {
            return Err(Error::Reported(msg.split_whitespace().collect::<Vec<_>>().join(" ")));
        }
        if !status.success() {
            return Err(Error::WorkerDied(format!("{status}")));
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod volume_tests;
