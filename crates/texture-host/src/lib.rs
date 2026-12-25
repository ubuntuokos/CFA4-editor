//! Host side of the KTX texture worker (docs/plans/CFA4-TECH-INTEL-TSNC-001.md, chapter 14, P3a).
//!
//! The pinned `ktx` tool (KTX-Software v4.4.2, built by `workers/texture-ktx/`) encodes, transcodes and validates
//! KTX2 files. It parses hostile image files, so it never runs inside the engine: this crate starts it as a separate
//! process (under Landlock and seccomp through `cfa4-texture-launch`), lets it write only inside one staging
//! directory, bounds its time and output, hashes what it wrote and turns every failure into an [`Error`] that maps
//! to a [`BackendErrorCode`]. A worker that is missing, crashes, hangs, prints garbage or fails never panics the
//! caller. No `unsafe`, no KTX linkage in any Rust crate (R2, R5.4).

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cfa4_texture_backend::BackendErrorCode;
use sha2::{Digest, Sha256};

/// Environment variable naming the worker executable (`ktx`).
pub const WORKER_ENV: &str = "CFA4_KTX";
/// Environment variable naming the confining launcher (`cfa4-texture-launch`).
pub const LAUNCHER_ENV: &str = "CFA4_TEXTURE_LAUNCHER";
/// Where an installed CFA4 keeps the worker.
pub const INSTALLED_WORKER: &str = "/opt/cfa4/bin/ktx";
/// Where an installed CFA4 keeps the launcher.
pub const INSTALLED_LAUNCHER: &str = "/opt/cfa4/bin/cfa4-texture-launch";
/// The most the host reads from each of the worker's output streams.
pub const MAX_STREAM: usize = 1024 * 1024;
/// The largest file the worker may leave in the staging directory.
pub const MAX_ARTIFACT: u64 = 1 << 30;
/// Default time limit of one worker command.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
/// Default address-space limit of the worker (`RLIMIT_AS`, MiB). Address space, not resident memory: the encoder's
/// threads reserve stacks, so the limit is generous; P3c measures what a 4 K texture needs.
pub const DEFAULT_MEMORY_MB: u32 = 8192;
/// The lowest limit [`Worker::with_memory_limit_mb`] accepts (below this the worker cannot start at all).
pub const MIN_MEMORY_MB: u32 = 16;
/// util-linux `prlimit`, which sets the address-space limit before it executes the launcher.
const PRLIMIT: &str = "/usr/bin/prlimit";
/// The longest staging file name.
pub const MAX_NAME: usize = 128;
/// The most validation messages kept.
pub const MAX_MESSAGES: usize = 64;
/// The longest message text kept.
pub const MAX_MESSAGE_BYTES: usize = 300;

/// Why a worker command failed. Always a value, never a panic.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No worker executable (not built or not installed): the engine works as before.
    #[error("the texture worker is not available")]
    Unavailable,
    /// The caller asked for something the host refuses (bad file name, parameter out of range).
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    /// The input file is missing or not a regular file.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The staging directory or the output file is not usable.
    #[error("staging: {0}")]
    Staging(String),
    /// The worker could not be started.
    #[error("cannot start the texture worker: {0}")]
    Spawn(String),
    /// The worker died (signal or crash).
    #[error("the texture worker died ({0})")]
    WorkerDied(String),
    /// The worker (or the launcher, which could not confine it) reported a failure.
    #[error("the texture worker failed (exit {code}): {message}")]
    Failed { code: i32, message: String },
    /// The worker ran past its time limit and was killed.
    #[error("the texture worker timed out")]
    Timeout,
    /// The worker printed more than [`MAX_STREAM`] bytes on one stream and was killed.
    #[error("the texture worker produced too much output")]
    OutputTooLarge,
    /// The worker left a file larger than [`MAX_ARTIFACT`].
    #[error("the texture worker produced a file that is too large")]
    ArtifactTooLarge,
    /// The worker's answer is not what the host expects.
    #[error("the texture worker answered with something that is not valid: {0}")]
    BadAnswer(String),
}

impl Error {
    /// The stable backend error code this failure maps to.
    #[must_use]
    pub fn backend_code(&self) -> BackendErrorCode {
        match self {
            Error::Unavailable => BackendErrorCode::RuntimeBlocked,
            Error::InvalidRequest(_) | Error::InvalidInput(_) => BackendErrorCode::InvalidInput,
            Error::Timeout => BackendErrorCode::Timeout,
            Error::OutputTooLarge | Error::ArtifactTooLarge => BackendErrorCode::ResourceLimit,
            Error::Staging(_) | Error::Spawn(_) | Error::WorkerDied(_) | Error::Failed { .. } | Error::BadAnswer(_) => BackendErrorCode::ToolFailed,
        }
    }
}

/// Whether the source image holds colour (sRGB) or data (normals, roughness: linear).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    Srgb,
    Linear,
}

impl ColorSpace {
    fn tf(self) -> &'static str {
        match self {
            ColorSpace::Srgb => "srgb",
            ColorSpace::Linear => "linear",
        }
    }
}

/// How the pixels are encoded into the KTX2 file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// UASTC (transcodes to BCn and ASTC at load). `quality` 0..=4, optional Zstandard level 1..=22.
    Uastc { quality: u8, zstd: Option<u8> },
    /// ETC1S / Basis LZ (small, lower quality). `clevel` 0..=6, `qlevel` 1..=255.
    Etc1s { clevel: u8, qlevel: u8 },
    /// ASTC LDR. KTX-Software v4.4.2 accepts the preset names only (not the numbers its help text mentions).
    Astc { block: AstcBlock, quality: AstcQuality },
}

/// The `--astc-quality` presets of KTX-Software v4.4.2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AstcQuality {
    Fastest,
    Fast,
    Medium,
    Thorough,
    Exhaustive,
}

impl AstcQuality {
    fn arg(self) -> &'static str {
        match self {
            AstcQuality::Fastest => "fastest",
            AstcQuality::Fast => "fast",
            AstcQuality::Medium => "medium",
            AstcQuality::Thorough => "thorough",
            AstcQuality::Exhaustive => "exhaustive",
        }
    }
}

/// The ASTC block sizes of the P3 scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AstcBlock {
    B4x4,
    B6x6,
}

/// The block-compressed formats `transcode` can write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BcTarget {
    Bc1,
    Bc3,
    Bc4,
    Bc5,
    Bc7,
}

impl BcTarget {
    fn arg(self) -> &'static str {
        match self {
            BcTarget::Bc1 => "bc1",
            BcTarget::Bc3 => "bc3",
            BcTarget::Bc4 => "bc4",
            BcTarget::Bc5 => "bc5",
            BcTarget::Bc7 => "bc7",
        }
    }
}

/// One encode job: an 8-bit PNG (or other file `ktx` reads) with 1 to 4 channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodeParams {
    pub channels: u8,
    pub color_space: ColorSpace,
    pub codec: Codec,
    pub mipmaps: bool,
}

/// A file the worker wrote into the staging directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub path: PathBuf,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
    pub bytes: u64,
}

/// What `ktx validate` said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Validation {
    pub valid: bool,
    /// The first [`MAX_MESSAGES`] messages, each cut to [`MAX_MESSAGE_BYTES`].
    pub messages: Vec<String>,
}

/// The one directory the worker may write into.
#[derive(Clone, Debug)]
pub struct Staging {
    dir: PathBuf,
}

impl Staging {
    /// Uses an existing directory (created by the caller, private to this job).
    ///
    /// # Errors
    /// [`Error::Staging`] if it is not an existing directory (a symbolic link is refused).
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self, Error> {
        let dir: PathBuf = dir.into();
        let meta = std::fs::symlink_metadata(&dir).map_err(|e| Error::Staging(format!("{}: {e}", dir.display())))?;
        if !meta.is_dir() {
            return Err(Error::Staging(format!("{} is not a directory", dir.display())));
        }
        let dir = dir.canonicalize().map_err(|e| Error::Staging(e.to_string()))?;
        Ok(Self { dir })
    }

    /// The staging directory (absolute).
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The path of a new file in the staging directory.
    ///
    /// # Errors
    /// [`Error::InvalidRequest`] for a name that is not one plain file name (`A-Z a-z 0-9 . _ -`, no leading dot or
    /// dash, at most [`MAX_NAME`] bytes); [`Error::Staging`] if the file already exists.
    pub fn new_file(&self, name: &str) -> Result<PathBuf, Error> {
        let plain = !name.is_empty()
            && name.len() <= MAX_NAME
            && !name.starts_with(['.', '-'])
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        if !plain {
            return Err(Error::InvalidRequest(format!("not a plain file name: {name:?}")));
        }
        let path = self.dir.join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(_) => Err(Error::Staging(format!("{name} already exists"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
            Err(e) => Err(Error::Staging(e.to_string())),
        }
    }
}

/// A configured worker.
#[derive(Debug, Clone)]
pub struct Worker {
    exe: PathBuf,
    timeout: Duration,
    launcher: Option<PathBuf>,
    mem_mb: u32,
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

/// What a worker command printed and how it ended (for workers other than `ktx`, see [`Worker::run_tool`]).
#[derive(Debug, Clone)]
pub struct ToolRun {
    /// Exit code (a worker killed by a signal is an [`Error::WorkerDied`] instead).
    pub code: i32,
    /// At most [`MAX_STREAM`] bytes of standard output.
    pub stdout: String,
    /// At most [`MAX_STREAM`] bytes of standard error.
    pub stderr: String,
}

impl Worker {
    /// A worker at an explicit path, **not confined** (tests and trusted input only).
    #[must_use]
    pub fn at(exe: impl Into<PathBuf>) -> Self {
        Self { exe: exe.into(), timeout: DEFAULT_TIMEOUT, launcher: None, mem_mb: DEFAULT_MEMORY_MB }
    }

    /// Finds the worker (`CFA4_KTX`, else the installed path) and the confining launcher
    /// (`CFA4_TEXTURE_LAUNCHER`, the installed path, or `cfa4-texture-launch` beside the worker).
    /// Image files are hostile input, so a worker without a launcher is not used.
    ///
    /// # Errors
    /// [`Error::Unavailable`] when the worker or the launcher is missing.
    pub fn discover() -> Result<Self, Error> {
        Self::discover_named(WORKER_ENV, INSTALLED_WORKER)
    }

    /// Like [`Self::discover`] for another worker program: its path comes from the environment variable `env`, else
    /// from `installed` (the NNTC encoder uses `CFA4_NNTC`). The confining launcher is the same.
    ///
    /// # Errors
    /// [`Error::Unavailable`] when the worker or the launcher is missing.
    pub fn discover_named(env: &str, installed: &str) -> Result<Self, Error> {
        let exe = std::env::var_os(env).map_or_else(|| PathBuf::from(installed), PathBuf::from);
        if !exe.is_file() {
            return Err(Error::Unavailable);
        }
        let beside = exe.parent().map(|d| d.join("cfa4-texture-launch"));
        let launcher = std::env::var_os(LAUNCHER_ENV)
            .map(PathBuf::from)
            .into_iter()
            .chain(std::iter::once(PathBuf::from(INSTALLED_LAUNCHER)))
            .chain(beside)
            .find(|p| p.is_file())
            .ok_or(Error::Unavailable)?;
        Ok(Self { launcher: Some(launcher), ..Self::at(exe) })
    }

    /// Runs every command through this confining launcher.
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

    /// Caps the worker's address space (`RLIMIT_AS`, MiB, at least [`MIN_MEMORY_MB`]) instead of [`DEFAULT_MEMORY_MB`]. It is set by
    /// `prlimit --as` (util-linux) that then `exec`s the launcher, so no `unsafe` and no shell are needed and the
    /// limit is inherited by the confined worker. A file that needs more makes the worker fail, which is an [`Error`].
    #[must_use]
    pub fn with_memory_limit_mb(mut self, mb: u32) -> Self {
        self.mem_mb = mb.max(MIN_MEMORY_MB);
        self
    }

    /// `ktx create`: encodes `input` into a new KTX2 file `out_name` in the staging directory.
    ///
    /// # Errors
    /// Any [`Error`]; a worker failure never panics the caller. A partial output is removed.
    pub fn encode(&self, input: &Path, staging: &Staging, out_name: &str, params: &EncodeParams) -> Result<Artifact, Error> {
        let args = encode_args(params)?;
        self.produce(input, staging, out_name, args)
    }

    /// `ktx transcode`: turns a UASTC file in the staging directory into a block-compressed `target` file.
    ///
    /// # Errors
    /// Any [`Error`]; a partial output is removed.
    pub fn transcode(&self, input: &Path, staging: &Staging, out_name: &str, target: BcTarget) -> Result<Artifact, Error> {
        let args = vec![OsString::from("transcode"), OsString::from("--target"), OsString::from(target.arg())];
        self.produce(input, staging, out_name, args)
    }

    /// `ktx extract`: decodes level 0 of a KTX2 file in the staging directory to an 8-bit PNG `out_name` (the tool's
    /// own decoder handles UASTC, ETC1S and ASTC alike), the image the quality metrics compare with the source.
    ///
    /// # Errors
    /// Any [`Error`]; a partial output is removed.
    pub fn extract_png(&self, input: &Path, staging: &Staging, out_name: &str) -> Result<Artifact, Error> {
        self.produce(input, staging, out_name, vec![OsString::from("extract")])
    }

    /// `ktx validate`: checks a KTX2 file. An invalid file is `Ok` with `valid == false`.
    ///
    /// # Errors
    /// Any [`Error`] when the worker itself fails or answers something unreadable.
    pub fn validate(&self, file: &Path, staging: &Staging) -> Result<Validation, Error> {
        let file = regular_file(file)?;
        let args = vec![OsString::from("validate"), OsString::from("-f"), OsString::from("mini-json"), file.clone().into_os_string()];
        let run = self.run(&args, &[file.as_path()], staging)?;
        let parsed = last_json_line(&run.stdout).and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok());
        let Some(v) = parsed else {
            // no report at all: the tool itself failed
            return Err(failure(&run));
        };
        let Some(valid) = v.get("valid").and_then(serde_json::Value::as_bool) else {
            return Err(Error::BadAnswer("the validation report has no `valid` field".into()));
        };
        let messages = v
            .get("messages")
            .and_then(serde_json::Value::as_array)
            .map(|a| a.iter().take(MAX_MESSAGES).map(|m| cut(&message_text(m))).collect())
            .unwrap_or_default();
        Ok(Validation { valid, messages })
    }

    /// `ktx --version`: the tool's version line (the host's check that the pinned tool is the one installed).
    ///
    /// # Errors
    /// Any [`Error`].
    pub fn version(&self, staging: &Staging) -> Result<String, Error> {
        let run = self.run(&[OsString::from("--version")], &[], staging)?;
        if run.code != 0 {
            return Err(failure(&run));
        }
        let text = format!("{}{}", run.stdout, run.stderr);
        text.lines().map(str::trim).find(|l| !l.is_empty()).map(cut).ok_or_else(|| Error::BadAnswer("no version line".into()))
    }

    /// Runs the worker with `args` in the staging directory under the same confinement, time, output and memory limits as
    /// every `ktx` command: it reads `reads` (and its own directory) and writes only into `staging`. The caller checks the
    /// exit code and every file the worker left; nothing is trusted.
    ///
    /// # Errors
    /// Any [`Error`] except a non-zero exit code, which is reported in [`ToolRun::code`].
    pub fn run_tool(&self, args: &[OsString], reads: &[&Path], staging: &Staging) -> Result<ToolRun, Error> {
        let run = self.run(args, reads, staging)?;
        Ok(ToolRun { code: run.code, stdout: run.stdout, stderr: run.stderr })
    }

    fn produce(&self, input: &Path, staging: &Staging, out_name: &str, mut args: Vec<OsString>) -> Result<Artifact, Error> {
        let input = regular_file(input)?;
        let out = staging.new_file(out_name)?;
        args.push(input.clone().into_os_string());
        args.push(out.clone().into_os_string());
        let result = self.run(&args, &[input.as_path()], staging).and_then(|run| if run.code == 0 { Ok(()) } else { Err(failure(&run)) });
        let result = result.and_then(|()| seal(&out));
        if result.is_err() {
            let _ = std::fs::remove_file(&out);
        }
        result
    }

    fn run(&self, args: &[OsString], reads: &[&Path], staging: &Staging) -> Result<Run, Error> {
        if !self.exe.is_file() {
            return Err(Error::Unavailable);
        }
        // `prlimit --as=BYTES -- PROGRAM ARGS...` (util-linux): the limit is set before the program starts, no shell involved
        let limit_bytes = u64::from(self.mem_mb).saturating_mul(1024 * 1024);
        let wrap = |program: &Path| {
            let mut c = Command::new(PRLIMIT);
            c.arg(format!("--as={limit_bytes}")).arg("--").arg(program);
            c
        };
        let mut cmd = match &self.launcher {
            Some(l) => {
                let mut c = wrap(l);
                for r in reads.iter().copied() {
                    c.arg("--read").arg(r);
                }
                // the worker's own directory and the libraries beside it (`<prefix>/bin`, `<prefix>/lib`)
                if let Some(bin) = self.exe.parent() {
                    c.arg("--read").arg(bin);
                    let lib = bin.join("..").join("lib");
                    if lib.is_dir() {
                        c.arg("--read").arg(lib);
                    }
                }
                c.arg("--write").arg(staging.dir()).arg("--").arg(&self.exe);
                c
            }
            None => wrap(&self.exe),
        };
        // an emptied environment: no inherited `LD_PRELOAD`, `LD_LIBRARY_PATH` or locale surprises
        cmd.env_clear().args(args).current_dir(staging.dir()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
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
        let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Spawn("no output pipes".into()));
        };
        // Read on threads so a silent or endless worker cannot block the time limit.
        let over = Arc::new(AtomicBool::new(false));
        let (o1, o2) = (Arc::clone(&over), Arc::clone(&over));
        let out_reader = std::thread::spawn(move || read_bounded(stdout, &o1));
        let err_reader = std::thread::spawn(move || read_bounded(stderr, &o2));
        let deadline = Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => {}
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::WorkerDied(e.to_string()));
                }
            }
            if over.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::OutputTooLarge);
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Timeout);
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let stdout = out_reader.join().map_err(|_| Error::WorkerDied("output reader failed".into()))?;
        let stderr = err_reader.join().map_err(|_| Error::WorkerDied("output reader failed".into()))?;
        let (stdout, stderr) = (stdout.map_err(|e| Error::WorkerDied(e.to_string()))?, stderr.map_err(|e| Error::WorkerDied(e.to_string()))?);
        if stdout.len() > MAX_STREAM || stderr.len() > MAX_STREAM {
            return Err(Error::OutputTooLarge);
        }
        let Some(code) = status.code() else {
            return Err(Error::WorkerDied(format!("{status}")));
        };
        Ok(Run { code, stdout: String::from_utf8_lossy(&stdout).into_owned(), stderr: String::from_utf8_lossy(&stderr).into_owned() })
    }
}

/// Reads at most [`MAX_STREAM`] bytes; past that it raises `over` (the caller kills the worker) and stops reading.
fn read_bounded(r: impl Read, over: &AtomicBool) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    r.take(MAX_STREAM as u64 + 1).read_to_end(&mut buf)?;
    if buf.len() > MAX_STREAM {
        over.store(true, Ordering::Relaxed);
    }
    Ok(buf)
}

fn encode_args(p: &EncodeParams) -> Result<Vec<OsString>, Error> {
    let bad = |m: &str| Err(Error::InvalidRequest(m.to_string()));
    if !(1..=4).contains(&p.channels) {
        return bad("channels must be 1 to 4");
    }
    let mut a: Vec<String> = vec!["create".into()];
    let layout = match p.channels {
        1 => "R8",
        2 => "R8G8",
        3 => "R8G8B8",
        _ => "R8G8B8A8",
    };
    let space = match p.color_space {
        ColorSpace::Srgb => "SRGB",
        ColorSpace::Linear => "UNORM",
    };
    a.extend(["--assign-tf".into(), p.color_space.tf().into()]);
    match p.codec {
        Codec::Uastc { quality, zstd } => {
            if quality > 4 {
                return bad("UASTC quality must be 0 to 4");
            }
            a.extend(["--format".into(), format!("{layout}_{space}"), "--encode".into(), "uastc".into(), "--uastc-quality".into(), quality.to_string()]);
            if let Some(z) = zstd {
                if !(1..=22).contains(&z) {
                    return bad("Zstandard level must be 1 to 22");
                }
                a.extend(["--zstd".into(), z.to_string()]);
            }
        }
        Codec::Etc1s { clevel, qlevel } => {
            if clevel > 6 || qlevel == 0 {
                return bad("ETC1S clevel must be 0 to 6 and qlevel 1 to 255");
            }
            a.extend([
                "--format".into(),
                format!("{layout}_{space}"),
                "--encode".into(),
                "basis-lz".into(),
                "--clevel".into(),
                clevel.to_string(),
                "--qlevel".into(),
                qlevel.to_string(),
            ]);
        }
        Codec::Astc { block, quality } => {
            let size = match block {
                AstcBlock::B4x4 => "4x4",
                AstcBlock::B6x6 => "6x6",
            };
            a.extend(["--format".into(), format!("ASTC_{size}_{space}_BLOCK"), "--astc-quality".into(), quality.arg().into()]);
        }
    }
    if p.mipmaps {
        a.push("--generate-mipmap".into());
    }
    Ok(a.into_iter().map(OsString::from).collect())
}

/// An existing regular file, as an absolute path (so it can never be read as an option).
fn regular_file(path: &Path) -> Result<PathBuf, Error> {
    let abs = path.canonicalize().map_err(|e| Error::InvalidInput(format!("{}: {e}", path.display())))?;
    let meta = std::fs::metadata(&abs).map_err(|e| Error::InvalidInput(e.to_string()))?;
    if meta.is_file() { Ok(abs) } else { Err(Error::InvalidInput(format!("{} is not a regular file", abs.display()))) }
}

/// Checks the file the worker left (a regular file, not too large, not empty) and hashes it.
fn seal(path: &Path) -> Result<Artifact, Error> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| Error::BadAnswer(format!("the worker wrote no output file: {e}")))?;
    if !meta.is_file() {
        return Err(Error::BadAnswer("the output is not a regular file".into()));
    }
    if meta.len() == 0 {
        return Err(Error::BadAnswer("the output file is empty".into()));
    }
    if meta.len() > MAX_ARTIFACT {
        return Err(Error::ArtifactTooLarge);
    }
    let mut file = File::open(path).map_err(|e| Error::Staging(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| Error::Staging(e.to_string()))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > MAX_ARTIFACT {
            return Err(Error::ArtifactTooLarge);
        }
        hasher.update(buf.get(..n).unwrap_or_default());
    }
    let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(Artifact { path: path.to_path_buf(), sha256, bytes: total })
}

fn last_json_line(text: &str) -> Option<&str> {
    text.lines().rev().map(str::trim).find(|l| l.starts_with('{'))
}

/// The error of a command that exited non-zero: the launcher's `{"error": ...}` or the tool's last message line.
fn failure(run: &Run) -> Error {
    let reported = last_json_line(&run.stdout)
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .and_then(|v| v.get("error").and_then(serde_json::Value::as_str).map(str::to_owned));
    let message =
        reported.unwrap_or_else(|| run.stderr.lines().chain(run.stdout.lines()).map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("no message").to_string());
    Error::Failed { code: run.code, message: cut(&message) }
}

fn message_text(m: &serde_json::Value) -> String {
    let field = |k: &str| m.get(k).and_then(serde_json::Value::as_str).map(str::to_owned);
    match (field("text"), field("details")) {
        (Some(t), Some(d)) => format!("{t}: {d}"),
        (Some(t), None) => t,
        (None, Some(d)) => d,
        (None, None) => m.as_str().map_or_else(|| m.to_string(), str::to_owned),
    }
}

/// One line, at most [`MAX_MESSAGE_BYTES`] bytes (cut at a character boundary).
fn cut(s: &str) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.len() <= MAX_MESSAGE_BYTES {
        return one;
    }
    let end = (0..=MAX_MESSAGE_BYTES).rev().find(|i| one.is_char_boundary(*i)).unwrap_or(0);
    one.get(..end).unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests;
