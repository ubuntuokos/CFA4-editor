// SPDX-License-Identifier: GPL-3.0-or-later
//! Executing a [`Plan`]: plan "Fázisok" F2.
//!
//! - **AC-03** every input is hashed (SHA-256, size, mtime) before and after; a difference means no commit.
//! - **AC-10** the child gets its own process group; on cancel or timeout the whole group is stopped
//!   (SIGINT, then SIGKILL after a grace time), so no FFmpeg child survives.
//! - **AC-15** the skill writes only to hidden staging names; a failed or cancelled run leaves no final file,
//!   a completed one is committed by hard link (an existing file is never replaced) and the staging is removed.
//! - Confinement: the child is started through a confining launcher (Landlock + seccomp, `cfa4-sandbox`),
//!   or, only with [`RunOptions::allow_unconfined`] (tests, development), directly.

use std::fs;
use std::io::Read as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use crate::Reject;
use crate::outcome::{self, Exit, Kind, Outcome};
use crate::plan::{Commit, Plan};
use crate::runtime::{PINNED_COMMIT, PINNED_VERSION, Runtime};

const POLL: Duration = Duration::from_millis(50);
const GRACE: Duration = Duration::from_secs(5);
const MEMORY_CHECK: Duration = Duration::from_secs(1);
/// The largest stderr tail kept for messages.
const STDERR_TAIL: u64 = 8 * 1024;
/// The CFA4 share of the memory is left out: the child may use this fraction of the usable RAM.
const MEMORY_FRACTION_PERCENT: u64 = 75;
/// The default CPU count (the minimum hardware, plan "Erőforrás-korlát"), cut down to the machine.
const DEFAULT_CPUS: usize = 8;

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// The confining launcher (`launcher -- program args…`); it applies the `MediaOps` profile and execs.
    pub launcher: Option<PathBuf>,
    /// Run without a launcher (tests, development). Without it and without a launcher the run is refused.
    pub allow_unconfined: bool,
    /// Set to `true` to cancel the run.
    pub cancel: Option<Arc<AtomicBool>>,
    /// Override of the memory limit in bytes (default: derived from the machine).
    pub memory_limit_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRecord {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub operation: &'static str,
    pub skill_version: &'static str,
    pub skill_commit: &'static str,
    pub ffmpeg: String,
    pub ffprobe: String,
    /// The `ffmpeg` the child's `PATH` starts with (plan AC-14: a CFA4 prefix, never the system's).
    pub ffmpeg_path: String,
    /// The stable codes of every `doctor` check that did not pass when the run started (AC-14).
    pub doctor_warnings: Vec<String>,
    pub params_sha256: String,
    pub inputs: Vec<FileRecord>,
    pub outputs: Vec<FileRecord>,
    pub duration_ms: u64,
    /// Only for an input with several audio tracks (plan AC-06 a): what happened to each one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_tracks: Option<crate::tracks::TrackRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub outcome: Outcome,
    /// The files committed (empty unless the run completed).
    pub committed: Vec<String>,
    pub provenance: Provenance,
    pub stderr_tail: String,
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    size: u64,
    mtime: Option<std::time::SystemTime>,
    sha256: String,
}

pub(crate) fn fingerprint(path: &Path) -> std::io::Result<Fingerprint> {
    let mut file = fs::File::open(path)?;
    let meta = file.metadata()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
    }
    Ok(Fingerprint { size: meta.len(), mtime: meta.modified().ok(), sha256: hex(&hasher.finalize()) })
}

pub(crate) fn record(path: &Path) -> FileRecord {
    let f = fingerprint(path).ok();
    FileRecord { path: path.display().to_string(), size: f.as_ref().map_or(0, |f| f.size), sha256: f.map(|f| f.sha256).unwrap_or_default() }
}

/// The first line of `<bin> -version`, run with a clean environment.
fn tool_version(bin: &Path) -> String {
    Command::new(bin)
        .arg("-version")
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().next().map(|l| l.chars().take(200).collect()))
        .unwrap_or_default()
}

fn signal_group(child: &Child, sig: Signal) {
    if let Some(pid) = Pid::from_raw(child.id().cast_signed()) {
        let _ = kill_process_group(pid, sig);
    }
}

/// Resident memory (bytes) of all processes of group `pgid`, from `/proc`.
fn group_rss(pgid: u32) -> u64 {
    let Ok(dir) = fs::read_dir("/proc") else { return 0 };
    let page = 4096u64;
    let mut total = 0u64;
    for entry in dir.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(pid) = name.to_str().filter(|n| n.bytes().all(|b| b.is_ascii_digit())) else { continue };
        let Ok(stat) = fs::read_to_string(entry.path().join("stat")) else { continue };
        // `pid (comm) state ppid pgrp …`: comm may hold spaces and parentheses, so cut after the last `)`
        let Some(rest) = stat.rsplit_once(')').map(|(_, r)| r) else { continue };
        let mut fields = rest.split_whitespace();
        let group = fields.nth(2).and_then(|g| g.parse::<u32>().ok());
        if group != Some(pgid) {
            continue;
        }
        if let Ok(statm) = fs::read_to_string(format!("/proc/{pid}/statm"))
            && let Some(resident) = statm.split_whitespace().nth(1).and_then(|r| r.parse::<u64>().ok())
        {
            total = total.saturating_add(resident.saturating_mul(page));
        }
    }
    total
}

/// The memory the child may use: a fraction of the smaller of the physical memory and the cgroup limit.
pub fn default_memory_limit() -> Option<u64> {
    let total = fs::read_to_string("/proc/meminfo")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())?
        .saturating_mul(1024);
    let cgroup = fs::read_to_string("/sys/fs/cgroup/memory.max").ok().and_then(|v| v.trim().parse::<u64>().ok());
    Some(memory_limit_for(total, cgroup))
}

/// The budget for a machine with `total` bytes of RAM and an optional cgroup limit (plan AC-11 b):
/// [`MEMORY_FRACTION_PERCENT`] of the smaller of the two (16 GB gives 12 GB, 32 GB gives 24 GB).
pub fn memory_limit_for(total: u64, cgroup: Option<u64>) -> u64 {
    cgroup.map_or(total, |c| c.min(total)).saturating_mul(MEMORY_FRACTION_PERCENT) / 100
}

/// Pin the child to at most [`DEFAULT_CPUS`] of the CPUs it may use (inherited by FFmpeg).
pub(crate) fn limit_cpus(child: &Child) {
    use rustix::thread::{CpuSet, sched_getaffinity, sched_setaffinity};
    let Some(pid) = Pid::from_raw(child.id().cast_signed()) else { return };
    let Ok(current) = sched_getaffinity(Some(pid)) else { return };
    let mut limited = CpuSet::new();
    let mut kept = 0;
    for cpu in 0..CpuSet::MAX_CPU {
        if current.is_set(cpu) && kept < DEFAULT_CPUS {
            limited.set(cpu);
            kept += 1;
        }
    }
    if kept > 0 {
        let _ = sched_setaffinity(Some(pid), &limited);
    }
}

pub(crate) fn read_tail(path: &Path) -> String {
    let Ok(mut f) = fs::File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len > STDERR_TAIL {
        let _ = std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(len - STDERR_TAIL));
    }
    let mut buf = Vec::new();
    let _ = f.take(STDERR_TAIL).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Wait for the child; stop its whole group on cancel, timeout or memory overrun.
pub(crate) fn wait(child: &mut Child, timeout: Duration, opts: &RunOptions, memory_limit: Option<u64>) -> std::io::Result<Exit> {
    let started = Instant::now();
    let pgid = child.id();
    let mut next_memory = started + MEMORY_CHECK;
    let stop = |child: &mut Child, exit: Exit| -> std::io::Result<Exit> {
        signal_group(child, Signal::INT);
        let grace = Instant::now() + GRACE;
        while Instant::now() < grace && child.try_wait()?.is_none() {
            std::thread::sleep(POLL);
        }
        signal_group(child, Signal::KILL);
        let _ = child.wait();
        Ok(exit)
    };
    loop {
        if let Some(status) = child.try_wait()? {
            // the child is gone; its FFmpeg children must be too
            signal_group(child, Signal::KILL);
            return Ok(status.code().map_or(Exit::Signal, Exit::Code));
        }
        if opts.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            return stop(child, Exit::Cancelled);
        }
        if started.elapsed() >= timeout {
            return stop(child, Exit::TimedOut);
        }
        if let Some(limit) = memory_limit
            && Instant::now() >= next_memory
        {
            next_memory = Instant::now() + MEMORY_CHECK;
            if group_rss(pgid) > limit {
                return stop(child, Exit::OverMemory);
            }
        }
        std::thread::sleep(POLL);
    }
}

fn remove_quietly(path: &Path) {
    let _ = fs::remove_file(path);
}

/// Hard-link every staging file to its final name; on any failure remove what was linked.
fn commit(commits: &[Commit]) -> Result<Vec<PathBuf>, String> {
    for c in commits {
        let meta = fs::symlink_metadata(&c.staging).map_err(|e| format!("{}: {e}", c.staging.display()))?;
        if !meta.is_file() || meta.len() == 0 {
            return Err(format!("{} was not written (missing or empty)", c.staging.display()));
        }
    }
    let mut linked: Vec<PathBuf> = Vec::new();
    for c in commits {
        if let Err(e) = fs::hard_link(&c.staging, &c.final_path) {
            for done in &linked {
                remove_quietly(done);
            }
            return Err(format!("{}: {e} (nothing is overwritten)", c.final_path.display()));
        }
        linked.push(c.final_path.clone());
    }
    Ok(linked)
}

/// The arguments of the confining launcher (`cfa4-media-ops-launch`): what the `MediaOps` profile may read
/// (the inputs, the skill, the directory of CFA4's FFmpeg and what sits beside it), the one directory it
/// may write (the work directory) and the three programs it may start; then `-- program args…`.
pub fn launcher_args(plan: &Plan, rt: &Runtime) -> Vec<String> {
    launcher_args_for(&plan.inputs, &plan.work_dir, &plan.program, &plan.program, &plan.args, rt)
}

/// [`launcher_args`] for any program of the allowed three: `python` is the one the profile lets start besides
/// FFmpeg and ffprobe.
pub(crate) fn launcher_args_for(reads: &[PathBuf], work_dir: &Path, python: &Path, program: &Path, args: &[String], rt: &Runtime) -> Vec<String> {
    let text = |p: &Path| p.display().to_string();
    let mut out: Vec<String> = Vec::new();
    let mut read: Vec<&Path> = reads.iter().map(PathBuf::as_path).collect();
    read.push(&rt.skill_dir);
    read.push(&rt.ffmpeg_bin);
    if let Some(parent) = rt.ffmpeg_bin.parent() {
        read.push(parent);
    }
    for p in read {
        out.extend(["--read".to_string(), text(p)]);
    }
    out.extend(["--write".to_string(), text(work_dir)]);
    for p in [python.to_path_buf(), rt.ffmpeg_bin.join("ffmpeg"), rt.ffmpeg_bin.join("ffprobe")] {
        out.extend(["--exec".to_string(), text(&p)]);
    }
    out.push("--".to_string());
    out.push(text(program));
    out.extend(args.iter().cloned());
    out
}

fn not_completed(kind: Kind, message: String) -> Outcome {
    Outcome { completed: false, kind: Some(kind), message, skill_kind: None, skill_reason: None, result: None }
}

/// The two refusals before anything starts: no confinement, or an FFmpeg that is the system's.
pub(crate) fn guard(rt: &Runtime, opts: &RunOptions) -> Result<(), Reject> {
    if opts.launcher.is_none() && !opts.allow_unconfined {
        return Err(Reject::Limit("no confining launcher (Landlock + seccomp): the adapter does not start unconfined (plan D4)".into()));
    }
    if rt.ffmpeg_is_system() {
        return Err(Reject::Limit(format!(
            "ffmpeg_is_system: {} is a system directory; the adapter starts only with CFA4's own FFmpeg (plan AC-12)",
            rt.ffmpeg_bin.display()
        )));
    }
    Ok(())
}

/// The provenance of a run. `full`: every field (tool versions, `doctor` codes, input hashes); a step of a
/// multi-track run needs none of that, only the top-level record is written.
pub(crate) fn new_provenance(plan: &Plan, rt: &Runtime, full: bool) -> Provenance {
    Provenance {
        operation: plan.operation,
        skill_version: PINNED_VERSION,
        skill_commit: PINNED_COMMIT,
        ffmpeg: if full { tool_version(&rt.ffmpeg_bin.join("ffmpeg")) } else { String::new() },
        ffprobe: if full { tool_version(&rt.ffmpeg_bin.join("ffprobe")) } else { String::new() },
        ffmpeg_path: rt.ffmpeg_bin.join("ffmpeg").display().to_string(),
        doctor_warnings: if full { crate::runtime::doctor(rt).checks.iter().filter_map(|c| c.code.map(str::to_string)).collect() } else { Vec::new() },
        params_sha256: sha256_hex(plan.args.join("\0").as_bytes()),
        inputs: if full { plan.inputs.iter().map(|p| record(p)).collect() } else { Vec::new() },
        outputs: Vec::new(),
        duration_ms: 0,
        audio_tracks: None,
    }
}

/// Link the staging files to their final names and, with `sidecar`, the provenance file next to the first
/// one, in the same step (plan AC-14, D-5): if the sidecar cannot be written or linked, nothing is committed.
/// Returns the committed output paths and the sidecar's staging path (the caller removes it).
pub(crate) fn finalize(
    commits: &[Commit],
    result: &mut Outcome,
    provenance: &mut Provenance,
    started: Instant,
    sidecar: bool,
) -> (Vec<String>, Option<PathBuf>) {
    let mut committed = Vec::new();
    let mut sidecar_staging: Option<PathBuf> = None;
    if !result.completed {
        return (committed, None);
    }
    let mut all: Vec<Commit> = commits.to_vec();
    provenance.outputs = commits.iter().map(|c| FileRecord { path: c.final_path.display().to_string(), ..record(&c.staging) }).collect();
    provenance.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if sidecar && let Some(first) = commits.first() {
        let staging = PathBuf::from(format!("{}.provenance-staging", first.staging.display()));
        let final_path = PathBuf::from(format!("{}.provenance.json", first.final_path.display()));
        match serde_json::to_vec_pretty(&*provenance)
            .map_err(|e| e.to_string())
            .and_then(|json| fs::write(&staging, json).map_err(|e| format!("{}: {e}", staging.display())))
        {
            Ok(()) => {
                all.push(Commit { staging: staging.clone(), final_path });
                sidecar_staging = Some(staging);
            }
            Err(e) => *result = not_completed(Kind::Failed, format!("the provenance file cannot be written: {e}")),
        }
    }
    if result.completed {
        match commit(&all) {
            // `committed` lists the outputs; the sidecar sits next to the first one
            Ok(done) => committed = done.iter().take(commits.len()).map(|p| p.display().to_string()).collect(),
            // a sidecar that cannot be linked (one already exists) is a failed run, like one that cannot be written
            Err(e) if e.contains(".provenance.json") => *result = not_completed(Kind::Failed, format!("the provenance file cannot be committed: {e}")),
            Err(e) => *result = not_completed(Kind::MalformedOutput, e),
        }
    }
    if !result.completed {
        provenance.outputs = Vec::new();
    }
    (committed, sidecar_staging)
}

/// Run `plan`. `Err` only when the run is refused before anything starts (no confinement, or a track
/// selection the input cannot satisfy).
///
/// An operation that keeps the media of its input (`cut`, `loudness`, `silence`, `export`) on an input with
/// several audio tracks runs per track, see [`crate::tracks`]; everything else is one process.
pub fn run(plan: &Plan, rt: &Runtime, opts: &RunOptions) -> Result<Report, Reject> {
    guard(rt, opts)?;
    if crate::tracks::applies(plan.operation)
        && let Some(job) = crate::tracks::prepare(plan, rt, opts)?
    {
        return Ok(crate::tracks::run_multi(plan, rt, opts, &job));
    }
    Ok(run_plain(plan, rt, opts, true))
}

/// One skill process for `plan`. `sidecar`: the top-level run, which writes the provenance file; a step of a
/// multi-track run passes `false`.
pub(crate) fn run_plain(plan: &Plan, rt: &Runtime, opts: &RunOptions, sidecar: bool) -> Report {
    let started = Instant::now();
    let before: Vec<Result<Fingerprint, String>> = plan.inputs.iter().map(|p| fingerprint(p).map_err(|e| format!("{}: {e}", p.display()))).collect();
    let mut provenance = new_provenance(plan, rt, sidecar);
    let finish = |outcome: Outcome, committed: Vec<String>, mut provenance: Provenance, tail: String| {
        provenance.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Report { outcome, committed, provenance, stderr_tail: tail }
    };
    let bad = not_completed;

    if let Some(Err(e)) = before.iter().find(|b| b.is_err()) {
        return finish(bad(Kind::Failed, format!("an input cannot be read: {e}")), Vec::new(), provenance, String::new());
    }

    // the private HOME/TMPDIR, also the place of stdout and stderr (no pipe can fill up)
    let home = plan.env.iter().find(|(k, _)| k == "HOME").map(|(_, v)| PathBuf::from(v));
    let Some(home) = home else { return finish(bad(Kind::Failed, "the plan has no HOME".into()), Vec::new(), provenance, String::new()) };
    if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&home) {
        return finish(bad(Kind::Failed, format!("{}: {e}", home.display())), Vec::new(), provenance, String::new());
    }
    let out_path = home.join("stdout.json");
    let err_path = home.join("stderr.txt");
    let cleanup = |plan: &Plan| {
        for c in &plan.commits {
            remove_quietly(&c.staging);
        }
        let _ = fs::remove_dir_all(&home);
    };

    let (program, args): (PathBuf, Vec<String>) = match &opts.launcher {
        Some(l) => (l.clone(), launcher_args(plan, rt)),
        None => (plan.program.clone(), plan.args.clone()),
    };
    let mut command = Command::new(&program);
    command.args(&args).env_clear().envs(plan.env.iter().map(|(k, v)| (k, v))).current_dir(&home).stdin(Stdio::null()).process_group(0);
    match (fs::File::create(&out_path), fs::File::create(&err_path)) {
        (Ok(o), Ok(e)) => {
            command.stdout(o).stderr(e);
        }
        _ => {
            cleanup(plan);
            return finish(bad(Kind::Failed, "cannot create the output files in the private directory".into()), Vec::new(), provenance, String::new());
        }
    }
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            cleanup(plan);
            return finish(bad(Kind::MissingTool, format!("{} cannot be started: {e}", program.display())), Vec::new(), provenance, String::new());
        }
    };
    limit_cpus(&child);
    let memory_limit = opts.memory_limit_bytes.or_else(default_memory_limit);
    let exit = wait(&mut child, Duration::from_secs(plan.timeout_seconds), opts, memory_limit);
    let tail = read_tail(&err_path);
    let stdout = fs::File::open(&out_path).map(|f| {
        let mut buf = Vec::new();
        let _ = f.take(outcome::MAX_STDOUT_BYTES as u64 + 1).read_to_end(&mut buf);
        buf
    });
    let mut result = match exit {
        Ok(exit) => outcome::classify(exit, stdout.as_deref().unwrap_or_default(), plan.operation == "probe"),
        Err(e) => bad(Kind::Failed, format!("waiting for the process failed: {e}")),
    };

    // AC-03: the sources must be what they were
    let after: Vec<Result<Fingerprint, String>> = plan.inputs.iter().map(|p| fingerprint(p).map_err(|e| format!("{}: {e}", p.display()))).collect();
    if before != after {
        result = bad(Kind::SourceChanged, "an input file changed during the run; nothing is committed".into());
    }

    let (committed, sidecar_staging) = finalize(&plan.commits, &mut result, &mut provenance, started, sidecar);
    cleanup(plan);
    if let Some(staging) = &sidecar_staging {
        remove_quietly(staging);
    }
    finish(result, committed, provenance, tail)
}
