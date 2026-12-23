// SPDX-License-Identifier: GPL-3.0-or-later
//! The Open Image Denoise launcher (`docs/plans/CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001.md` §15, F4/1a).
//!
//! `oidnDenoise` is a **separate program** that the user provides: CFA4 ships neither it nor any weights
//! file (R4.7). This module decides what may run and starts it the way [`crate::run`] starts the ffmpeg
//! skill: closed parameters (no free command line, no shell), a clean environment with a private `HOME`,
//! its own process group, a time and memory budget, the inputs' SHA-256 before and after, and an output
//! written under a hidden staging name that is committed by hard link only when it is a valid image.
//!
//! The exchange format is PFM (the only one the program's manual names): [`check_pfm`] bounds every
//! number read from a header (R2.4). What is not tested here, because it needs the real program and a GPU,
//! is on the physical-test list (R1.15).

use std::fs;
use std::io::Read as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::Reject;
use crate::outcome::{Exit, Kind, Outcome};
use crate::paths;
use crate::run::{self, FileRecord, RunOptions};

/// The longest side of an image (pixels).
pub const MAX_SIDE: u64 = 16_384;
/// The most bytes of pixel data one PFM may claim (and be on disk).
pub const MAX_PIXEL_BYTES: u64 = 2 << 30;
/// The longest a PFM header may be.
const MAX_HEADER: usize = 64;
const MIN_TIMEOUT: u64 = 1;
const MAX_TIMEOUT: u64 = 6 * 3600;
const MAX_MEMORY_MB: u32 = 1 << 20;
const MAX_THREADS: u32 = 256;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Where the program computes. `Cuda` is allowed only with the CPU as the caller's fallback (R5.3); the
/// other devices of the program (`hip`, `sycl`, `metal`) are not on the list until a plan opens them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Device {
    Cpu,
    Cuda,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Fast,
    Balanced,
    High,
}

/// One denoising request. Every path is text that [`plan`] checks.
#[derive(Debug, Clone)]
pub struct Request {
    /// The `oidnDenoise` program: an absolute path to an executable plain file.
    pub program: String,
    pub color: String,
    pub albedo: Option<String>,
    pub normal: Option<String>,
    /// A new `.pfm` file directly in `work_dir`.
    pub output: String,
    pub work_dir: String,
    /// Folders the inputs and the weights may be in (the work directory counts as one).
    pub read_roots: Vec<String>,
    /// A `.tza` weights file the user loaded through the Model Manager.
    pub weights: Option<String>,
    /// The SHA-256 (64 hex digits) the Model Manager verified for `weights` (§16): the file is hashed
    /// again here and a difference refuses the request. `None` only for a path the user typed.
    pub weights_sha256: Option<String>,
    pub hdr: bool,
    pub device: Device,
    pub quality: Quality,
    pub threads: Option<u32>,
    pub max_memory_mb: Option<u32>,
    pub timeout_seconds: u64,
}

/// The exact process to start. Building it starts nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub work_dir: PathBuf,
    pub inputs: Vec<PathBuf>,
    pub staging: PathBuf,
    pub final_path: PathBuf,
    pub home: PathBuf,
    pub timeout_seconds: u64,
}

/// What a PFM header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pfm {
    pub width: u64,
    pub height: u64,
    pub channels: u64,
    /// Offset of the first pixel byte.
    pub data_offset: usize,
}

impl Pfm {
    /// Bytes of pixel data.
    pub fn data_len(&self) -> Option<u64> {
        self.width.checked_mul(self.height)?.checked_mul(self.channels)?.checked_mul(4)
    }
}

fn next_token(bytes: &[u8], pos: &mut usize) -> Option<String> {
    while bytes.get(*pos).is_some_and(u8::is_ascii_whitespace) {
        *pos += 1;
    }
    let start = *pos;
    while bytes.get(*pos).is_some_and(|b| !b.is_ascii_whitespace()) {
        *pos += 1;
    }
    (*pos > start).then(|| String::from_utf8_lossy(bytes.get(start..*pos).unwrap_or_default()).into_owned())
}

/// Parse a PFM header from the first bytes of a file. Strict: `PF` or `Pf`, positive bounded sizes, a
/// finite non-zero scale, exactly one whitespace byte before the pixels.
pub fn parse_pfm_header(head: &[u8]) -> Result<Pfm, String> {
    let head = head.get(..head.len().min(MAX_HEADER)).unwrap_or_default();
    let mut pos = 0;
    let channels = match next_token(head, &mut pos).as_deref() {
        Some("PF") => 3,
        Some("Pf") => 1,
        _ => return Err("not a PFM file (magic must be PF or Pf)".into()),
    };
    let dim = |pos: &mut usize, what: &str| -> Result<u64, String> {
        let t = next_token(head, pos).ok_or_else(|| format!("the {what} is missing"))?;
        let v: u64 = t.parse().map_err(|_| format!("the {what} is not a number"))?;
        if v == 0 || v > MAX_SIDE { Err(format!("the {what} must be 1..={MAX_SIDE}")) } else { Ok(v) }
    };
    let width = dim(&mut pos, "width")?;
    let height = dim(&mut pos, "height")?;
    let scale: f32 = next_token(head, &mut pos).ok_or("the scale is missing")?.parse().map_err(|_| "the scale is not a number")?;
    if !scale.is_finite() || scale == 0.0 {
        return Err("the scale must be finite and not zero".into());
    }
    if !head.get(pos).is_some_and(u8::is_ascii_whitespace) {
        return Err("the header does not end in whitespace".into());
    }
    let pfm = Pfm { width, height, channels, data_offset: pos + 1 };
    match pfm.data_len() {
        Some(n) if n <= MAX_PIXEL_BYTES => Ok(pfm),
        _ => Err(format!("the pixel data would be larger than {MAX_PIXEL_BYTES} bytes")),
    }
}

/// Read the header of the file at `path` and check that its length is exactly header + pixels.
pub fn check_pfm(path: &Path) -> Result<Pfm, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut head = Vec::new();
    (&mut file).take(MAX_HEADER as u64).read_to_end(&mut head).map_err(|e| e.to_string())?;
    let pfm = parse_pfm_header(&head).map_err(|e| format!("{}: {e}", path.display()))?;
    let expected = (pfm.data_offset as u64).checked_add(pfm.data_len().unwrap_or(u64::MAX));
    if expected != Some(size) {
        return Err(format!("{}: the file size does not match its header", path.display()));
    }
    Ok(pfm)
}

fn bad(what: &'static str, reason: impl Into<String>) -> Reject {
    Reject::Path { what, reason: reason.into() }
}

fn pfm_input(text: &str, roots: &[PathBuf]) -> Result<PathBuf, Reject> {
    let path = paths::check_input(text, roots)?;
    if path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() != Some("pfm") {
        return Err(bad("input", format!("{} must be a .pfm file", path.display())));
    }
    Ok(path)
}

/// The program: an absolute, canonical, executable plain file.
fn check_program(text: &str) -> Result<PathBuf, Reject> {
    let parent = Path::new(text).parent().and_then(|p| fs::canonicalize(p).ok()).ok_or_else(|| bad("program", "its folder cannot be found"))?;
    let path = paths::check_input(text, &[parent])?;
    let mode = fs::metadata(&path).map_err(|e| bad("program", e.to_string()))?.permissions().mode();
    if mode & 0o111 == 0 {
        return Err(bad("program", format!("{} is not executable", path.display())));
    }
    Ok(path)
}

/// Request → plan. Starts nothing.
pub fn plan(req: &Request) -> Result<Plan, Reject> {
    if !(MIN_TIMEOUT..=MAX_TIMEOUT).contains(&req.timeout_seconds) {
        return Err(Reject::Limit(format!("timeoutSeconds must be {MIN_TIMEOUT}..={MAX_TIMEOUT}")));
    }
    let work_dir = paths::check_dir("workDir", &req.work_dir)?;
    let mut roots = vec![work_dir.clone()];
    for r in req.read_roots.iter().take(32) {
        roots.push(paths::check_dir("readRoots", r)?);
    }
    let program = check_program(&req.program)?;
    let color = pfm_input(&req.color, &roots)?;
    let albedo = req.albedo.as_deref().map(|p| pfm_input(p, &roots)).transpose()?;
    let normal = req.normal.as_deref().map(|p| pfm_input(p, &roots)).transpose()?;
    if normal.is_some() && albedo.is_none() {
        return Err(Reject::Limit("a normal image needs an albedo image (the program's rule)".into()));
    }
    let weights = match req.weights.as_deref() {
        Some(w) => {
            let p = paths::check_input(w, &roots)?;
            if p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() != Some("tza") {
                return Err(bad("input", format!("{} must be a .tza weights file", p.display())));
            }
            Some(p)
        }
        None => None,
    };
    match (&weights, req.weights_sha256.as_deref()) {
        (Some(w), Some(expected)) => {
            if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Reject::Limit("weightsSha256 must be 64 hex digits".into()));
            }
            let actual = run::fingerprint(w).map_err(|e| bad("input", format!("{}: {e}", w.display())))?.sha256;
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(bad("input", format!("{} does not match the SHA-256 the Model Manager verified", w.display())));
            }
        }
        (None, Some(_)) => return Err(Reject::Limit("weightsSha256 without a weights file".into())),
        _ => {}
    }
    // every image the program reads must be a valid PFM of the same size
    let reference = check_pfm(&color).map_err(|e| bad("input", e))?;
    for aux in [albedo.as_ref(), normal.as_ref()].into_iter().flatten() {
        let p = check_pfm(aux).map_err(|e| bad("input", e))?;
        if (p.width, p.height) != (reference.width, reference.height) {
            return Err(bad("input", format!("{} has another size than the color image", aux.display())));
        }
    }
    if let Some(t) = req.threads
        && !(1..=MAX_THREADS).contains(&t)
    {
        return Err(Reject::Limit(format!("threads must be 1..={MAX_THREADS}")));
    }
    if let Some(m) = req.max_memory_mb
        && !(1..=MAX_MEMORY_MB).contains(&m)
    {
        return Err(Reject::Limit(format!("maxMemoryMb must be 1..={MAX_MEMORY_MB}")));
    }
    let final_path = paths::check_output("output", &req.output, &work_dir, &["pfm"])?;
    let tag = format!("{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
    let staging = paths::staging_path(&final_path, &tag);
    let home = work_dir.join(format!(".cfa4-denoise-{tag}-home"));

    let text = |p: &Path| p.display().to_string();
    let mut args: Vec<String> = vec!["-v".into(), "0".into(), "-d".into(), if req.device == Device::Cuda { "cuda" } else { "cpu" }.into()];
    args.extend([
        "-q".into(),
        match req.quality {
            Quality::Fast => "fast",
            Quality::Balanced => "balanced",
            Quality::High => "high",
        }
        .into(),
    ]);
    args.extend([if req.hdr { "--hdr" } else { "--ldr" }.into(), text(&color)]);
    let mut inputs = vec![color];
    if let Some(a) = albedo {
        args.extend(["--alb".into(), text(&a)]);
        inputs.push(a);
    }
    if let Some(n) = normal {
        args.extend(["--nrm".into(), text(&n)]);
        inputs.push(n);
    }
    if let Some(w) = weights {
        args.extend(["-w".into(), text(&w)]);
        inputs.push(w);
    }
    if let Some(t) = req.threads {
        args.extend(["--threads".into(), t.to_string()]);
    }
    if let Some(m) = req.max_memory_mb {
        args.extend(["--maxmem".into(), m.to_string()]);
    }
    args.extend(["-o".into(), text(&staging)]);
    let env = vec![
        ("HOME".to_string(), text(&home)),
        ("TMPDIR".to_string(), text(&home)),
        ("LC_ALL".to_string(), "C".to_string()),
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
    ];
    Ok(Plan { program, args, env, work_dir, inputs, staging, final_path, home, timeout_seconds: req.timeout_seconds })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub outcome: Outcome,
    /// The committed output (`None` unless the run completed).
    pub committed: Option<String>,
    pub inputs: Vec<FileRecord>,
    pub output: Option<FileRecord>,
    pub duration_ms: u64,
    pub stderr_tail: String,
}

fn failed(kind: Kind, message: impl Into<String>) -> Outcome {
    Outcome { completed: false, kind: Some(kind), message: message.into(), skill_kind: None, skill_reason: None, result: None }
}

/// The arguments of the confining launcher for a denoise run: it reads the inputs and the program's
/// folder, writes the work directory and starts the program only. Whether the program can use a GPU
/// inside this profile is a physical test (§15.2), so the CPU device is the verified one.
pub fn launcher_args(plan: &Plan) -> Vec<String> {
    let text = |p: &Path| p.display().to_string();
    let mut args: Vec<String> = Vec::new();
    let mut read: Vec<&Path> = plan.inputs.iter().map(PathBuf::as_path).collect();
    if let Some(parent) = plan.program.parent() {
        read.push(parent);
        if let Some(grand) = parent.parent() {
            read.push(grand);
        }
    }
    for p in read {
        args.extend(["--read".to_string(), text(p)]);
    }
    args.extend(["--write".to_string(), text(&plan.work_dir)]);
    args.extend(["--exec".to_string(), text(&plan.program), "--".to_string(), text(&plan.program)]);
    args.extend(plan.args.iter().cloned());
    args
}

/// Run `plan`. `Err` only when the run is refused before anything starts (no confinement).
pub fn run(plan: &Plan, opts: &RunOptions) -> Result<Report, Reject> {
    if opts.launcher.is_none() && !opts.allow_unconfined {
        return Err(Reject::Limit("no confining launcher (Landlock + seccomp): the denoiser does not start unconfined".into()));
    }
    let started = Instant::now();
    let before: Vec<_> = plan.inputs.iter().map(|p| run::fingerprint(p).map_err(|e| format!("{}: {e}", p.display()))).collect();
    let inputs: Vec<FileRecord> = plan.inputs.iter().map(|p| run::record(p)).collect();
    let finish = |outcome: Outcome, committed: Option<String>, output: Option<FileRecord>, tail: String| Report {
        outcome,
        committed,
        inputs: inputs.clone(),
        output,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        stderr_tail: tail,
    };
    if let Some(Err(e)) = before.iter().find(|b| b.is_err()) {
        return Ok(finish(failed(Kind::Failed, format!("an input cannot be read: {e}")), None, None, String::new()));
    }
    if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&plan.home) {
        return Ok(finish(failed(Kind::Failed, format!("{}: {e}", plan.home.display())), None, None, String::new()));
    }
    let err_path = plan.home.join("stderr.txt");
    let cleanup = || {
        let _ = fs::remove_file(&plan.staging);
        let _ = fs::remove_dir_all(&plan.home);
    };
    let (program, args): (PathBuf, Vec<String>) = match &opts.launcher {
        Some(l) => (l.clone(), launcher_args(plan)),
        None => (plan.program.clone(), plan.args.clone()),
    };
    let mut command = Command::new(&program);
    command
        .args(&args)
        .env_clear()
        .envs(plan.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&plan.home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .process_group(0);
    match fs::File::create(&err_path) {
        Ok(e) => {
            command.stderr(e);
        }
        Err(e) => {
            cleanup();
            return Ok(finish(failed(Kind::Failed, format!("cannot create the log file: {e}")), None, None, String::new()));
        }
    }
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            cleanup();
            return Ok(finish(failed(Kind::MissingTool, format!("{} cannot be started: {e}", program.display())), None, None, String::new()));
        }
    };
    run::limit_cpus(&child);
    let memory_limit = opts.memory_limit_bytes.or_else(run::default_memory_limit);
    let exit = run::wait(&mut child, Duration::from_secs(plan.timeout_seconds), opts, memory_limit);
    let tail = run::read_tail(&err_path);
    let mut outcome = match exit {
        Ok(Exit::Code(0)) => Outcome { completed: true, kind: None, message: String::new(), skill_kind: None, skill_reason: None, result: None },
        Ok(Exit::Code(code)) => failed(Kind::Failed, format!("the denoiser failed with exit code {code}")),
        Ok(Exit::TimedOut) => failed(Kind::Timeout, "the time limit was reached and the process group was stopped"),
        Ok(Exit::Cancelled) => failed(Kind::Cancelled, "cancelled; the process group was stopped"),
        Ok(Exit::OverMemory) => failed(Kind::ResourceLimit, "the memory budget was exceeded and the process group was stopped"),
        Ok(Exit::Signal) => failed(Kind::Failed, "the denoiser was ended by a signal"),
        Err(e) => failed(Kind::Failed, format!("waiting for the process failed: {e}")),
    };
    let after: Vec<_> = plan.inputs.iter().map(|p| run::fingerprint(p).map_err(|e| format!("{}: {e}", p.display()))).collect();
    if before != after {
        outcome = failed(Kind::SourceChanged, "an input file changed during the run; nothing is committed");
    }
    // the output must be a valid PFM of the color image's size before it is committed
    if outcome.completed {
        let expected = plan.inputs.first().and_then(|p| check_pfm(p).ok());
        match (check_pfm(&plan.staging), expected) {
            (Ok(o), Some(e)) if (o.width, o.height, o.channels) == (e.width, e.height, e.channels) => {}
            (Ok(_), _) => outcome = failed(Kind::MalformedOutput, "the output image does not match the input image"),
            (Err(e), _) => outcome = failed(Kind::MalformedOutput, e),
        }
    }
    let (mut committed, mut output) = (None, None);
    if outcome.completed {
        match fs::hard_link(&plan.staging, &plan.final_path) {
            Ok(()) => {
                committed = Some(plan.final_path.display().to_string());
                output = Some(run::record(&plan.final_path));
            }
            Err(e) => outcome = failed(Kind::MalformedOutput, format!("{}: {e} (nothing is overwritten)", plan.final_path.display())),
        }
    }
    cleanup();
    Ok(finish(outcome, committed, output, tail))
}
