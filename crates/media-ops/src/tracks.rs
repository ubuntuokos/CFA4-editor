// SPDX-License-Identifier: GPL-3.0-or-later
//! Several audio tracks (plan AC-06 a, decision D-7).
//!
//! The skill keeps only the first audio track of its input (`cut` takes FFmpeg's default stream choice,
//! `loudness` maps `0:a:0`). So that the adapter loses no track, an operation that keeps the media of its input
//! (`cut`, `loudness`, `silence`, `export`) on an input with more than one audio track runs **per track**:
//!
//! 1. for each track, CFA4's FFmpeg copies the video and that one track into a private file (stream copy);
//! 2. the skill runs on that file, with the request's own parameters, so every track gets the same cut, and
//!    `loudness` measures and normalises each track by itself (D-7);
//! 3. CFA4's FFmpeg joins the results in the original order (stream copy), with the language and title of
//!    every track; a track the request left out of `audioTracks` is copied unchanged from the source;
//! 4. the joined file is committed with the provenance sidecar, which names what happened to each track
//!    (`audioTracks`: processed, unchanged, dropped).
//!
//! A track is dropped only when the request says so (`dropTracks`). If any step fails, nothing is committed
//! and the source is untouched (AC-03, AC-15). Every process, FFmpeg and ffprobe included, starts through
//! the same confinement as the skill. `silence` cannot do this: it decides the cuts from the sound, so each
//! track would get different cuts and fall out of sync; it must be given one track (`dropTracks`).

use std::fs;
use std::io::Read as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::Reject;
use crate::catalog::{self, Tracks};
use crate::outcome::{Exit, Kind, Outcome};
use crate::paths;
use crate::plan::{Commit, Plan};
use crate::run::{
    Fingerprint, Provenance, Report, RunOptions, default_memory_limit, finalize, fingerprint, launcher_args_for, limit_cpus, new_provenance, read_tail,
    run_plain, sha256_hex, wait,
};
use crate::runtime::Runtime;

/// The most tracks one input may have for this to work (a hostile file may claim thousands).
pub const MAX_TRACKS: usize = 64;
/// The largest ffprobe answer read back.
const MAX_PROBE_BYTES: u64 = 4 * 1024 * 1024;

/// The tracks the request chose (`audioTracks`, `dropTracks`; both are 0-based audio track numbers).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackSel {
    /// The tracks the operation runs on; `None`: all that are not dropped.
    pub audio: Option<Vec<u32>>,
    /// The tracks to leave out of the output, on request only.
    pub drop: Vec<u32>,
}

impl TrackSel {
    /// A list of distinct track numbers (at most [`MAX_TRACKS`] entries, each below it).
    pub(crate) fn parse(op: &'static str, key: &str, value: &Value) -> Result<Vec<u32>, Reject> {
        let bad = |reason: String| Reject::BadParam { op, key: key.into(), reason };
        let list = value.as_array().ok_or_else(|| bad("must be a list of audio track numbers, counted from 0".into()))?;
        if list.len() > MAX_TRACKS {
            return Err(bad(format!("at most {MAX_TRACKS} tracks")));
        }
        let mut out: Vec<u32> = Vec::new();
        for v in list {
            let n = v.as_u64().filter(|n| *n < MAX_TRACKS as u64).and_then(|n| u32::try_from(n).ok());
            let Some(n) = n else { return Err(bad(format!("track numbers are integers in 0..{MAX_TRACKS}"))) };
            if out.contains(&n) {
                return Err(bad(format!("track {n} is listed twice")));
            }
            out.push(n);
        }
        out.sort_unstable();
        Ok(out)
    }
}

/// What the sidecar says about the audio tracks of a run on an input with several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackRecord {
    /// How many audio tracks the source has.
    pub source_tracks: u32,
    /// The tracks the skill ran on.
    pub processed: Vec<u32>,
    /// The tracks copied from the source as they were.
    pub unchanged: Vec<u32>,
    /// The tracks left out because the request said so.
    pub dropped: Vec<u32>,
}

/// An audio track of the source, as ffprobe reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AudioTrack {
    language: Option<String>,
    title: Option<String>,
}

/// What [`prepare`] found out: the input needs the per-track run.
#[derive(Debug, Clone)]
pub(crate) struct Job {
    audio: Vec<AudioTrack>,
    /// Tracks in the output (all but the dropped), in source order.
    keep: Vec<u32>,
    /// Tracks the skill runs on (`keep`, or the chosen part of it).
    run: Vec<u32>,
}

/// Whether the operation keeps the media of its input, so that tracks matter.
pub(crate) fn applies(operation: &str) -> bool {
    catalog::find(operation).is_some_and(|o| o.tracks != Tracks::None)
}

/// A language or title taken from the source: printable, short, never empty.
fn clean(text: &str, max: usize, strict: bool) -> Option<String> {
    let t = text.trim();
    let ok =
        !t.is_empty() && t.chars().count() <= max && !t.chars().any(char::is_control) && (!strict || t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    ok.then(|| t.to_string())
}

/// The `-f` of the joined file, from its extension.
fn container(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mov" => Some("mov"),
        "mp4" | "m4v" => Some("mp4"),
        "mkv" | "mka" => Some("matroska"),
        "webm" => Some("webm"),
        _ => None,
    }
}

/// `<work>/.cfa4-mediaops-<tag>`: the front of every private file name of this run.
fn stem(plan: &Plan) -> Option<PathBuf> {
    let home = plan.env.iter().find(|(k, _)| k == "HOME").map(|(_, v)| v.as_str())?;
    Some(PathBuf::from(home.strip_suffix("-home")?))
}

fn tag(stem: &Path) -> String {
    stem.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix(".cfa4-mediaops-")).unwrap_or("x").to_string()
}

struct ToolOut {
    exit: Exit,
    stdout: Vec<u8>,
    tail: String,
}

/// Starts FFmpeg and ffprobe the way the skill is started: clean environment, own process group, the
/// confining launcher, bounded time and memory.
struct Tools<'a> {
    plan: &'a Plan,
    rt: &'a Runtime,
    opts: &'a RunOptions,
    deadline: Instant,
    home: PathBuf,
}

impl Tools<'_> {
    fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    fn exec(&self, tool: &str, args: &[String], reads: &[PathBuf]) -> Result<ToolOut, String> {
        let _ = fs::remove_dir_all(&self.home);
        fs::DirBuilder::new().mode(0o700).create(&self.home).map_err(|e| format!("{}: {e}", self.home.display()))?;
        let result = self.exec_in_home(tool, args, reads);
        let _ = fs::remove_dir_all(&self.home);
        result
    }

    fn exec_in_home(&self, tool: &str, args: &[String], reads: &[PathBuf]) -> Result<ToolOut, String> {
        let program = self.rt.ffmpeg_bin.join(tool);
        let (launch, launch_args): (PathBuf, Vec<String>) = match &self.opts.launcher {
            Some(l) => (l.clone(), launcher_args_for(reads, &self.plan.work_dir, &self.plan.program, &program, args, self.rt)),
            None => (program.clone(), args.to_vec()),
        };
        let out_path = self.home.join("stdout");
        let err_path = self.home.join("stderr");
        let mut env = self.plan.env.clone();
        for (k, v) in &mut env {
            if k == "HOME" || k == "TMPDIR" {
                *v = self.home.display().to_string();
            }
        }
        let mut command = Command::new(&launch);
        command.args(&launch_args).env_clear().envs(env.iter().map(|(k, v)| (k, v))).current_dir(&self.home).stdin(Stdio::null()).process_group(0);
        match (fs::File::create(&out_path), fs::File::create(&err_path)) {
            (Ok(o), Ok(e)) => {
                command.stdout(o).stderr(e);
            }
            _ => return Err("cannot create the output files in the private directory".into()),
        }
        let mut child = command.spawn().map_err(|e| format!("{} cannot be started: {e}", program.display()))?;
        limit_cpus(&child);
        let memory = self.opts.memory_limit_bytes.or_else(default_memory_limit);
        let exit = wait(&mut child, self.remaining(), self.opts, memory).map_err(|e| format!("waiting for {tool} failed: {e}"))?;
        let mut stdout = Vec::new();
        if let Ok(f) = fs::File::open(&out_path) {
            let _ = f.take(MAX_PROBE_BYTES).read_to_end(&mut stdout);
        }
        Ok(ToolOut { exit, stdout, tail: read_tail(&err_path) })
    }

    /// The audio tracks of `input`, in order.
    fn audio_tracks(&self, input: &Path) -> Result<Vec<AudioTrack>, String> {
        let args = ["-v", "error", "-print_format", "json", "-show_streams", &input.display().to_string()].map(String::from);
        let out = self.exec("ffprobe", &args, &[input.to_path_buf()])?;
        if out.exit != Exit::Code(0) {
            return Err(format!("ffprobe failed: {}", out.tail.lines().last().unwrap_or_default()));
        }
        let doc: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("ffprobe printed no readable JSON: {e}"))?;
        let streams = doc.get("streams").and_then(Value::as_array).ok_or("ffprobe listed no streams")?;
        fn tag<'v>(s: &'v Value, name: &str) -> Option<&'v str> {
            s.get("tags").and_then(Value::as_object).and_then(|t| t.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))).and_then(|(_, v)| v.as_str())
        }
        Ok(streams
            .iter()
            .filter(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"))
            .map(|s| AudioTrack { language: tag(s, "language").and_then(|l| clean(l, 12, true)), title: tag(s, "title").and_then(|t| clean(t, 256, false)) })
            .collect())
    }
}

fn failed(kind: Kind, message: impl Into<String>) -> Outcome {
    Outcome { completed: false, kind: Some(kind), message: message.into(), skill_kind: None, skill_reason: None, result: None }
}

/// Look at the input and decide whether the per-track run is needed. `Ok(None)`: one audio track (or none)
/// and nothing dropped, so the plain run is right. `Err`: the request names a track the input does not have,
/// or cannot be satisfied (`silence` on several tracks).
pub(crate) fn prepare(plan: &Plan, rt: &Runtime, opts: &RunOptions) -> Result<Option<Job>, Reject> {
    let (Some(input), Some(stem)) = (plan.inputs.first(), stem(plan)) else { return Ok(None) };
    let wanted = !plan.tracks.drop.is_empty() || plan.tracks.audio.is_some();
    let tools =
        Tools { plan, rt, opts, deadline: Instant::now() + Duration::from_secs(plan.timeout_seconds), home: PathBuf::from(format!("{}-tool", stem.display())) };
    let audio = match tools.audio_tracks(input) {
        Ok(a) => a,
        // not a media file ffprobe can read: the skill will say so; a track request cannot be met
        Err(e) if wanted => return Err(Reject::Limit(format!("{}: the audio tracks of the input cannot be read: {e}", plan.operation))),
        Err(_) => return Ok(None),
    };
    let n = audio.len();
    if n > MAX_TRACKS {
        return Err(Reject::Limit(format!("{}: the input has {n} audio tracks, the limit is {MAX_TRACKS}", plan.operation)));
    }
    let op = plan.operation;
    let static_op = catalog::find(op).map_or("", |o| o.name);
    for (key, list) in [("dropTracks", Some(&plan.tracks.drop)), ("audioTracks", plan.tracks.audio.as_ref())] {
        if let Some(t) = list.and_then(|l| l.iter().find(|t| **t as usize >= n)) {
            return Err(Reject::BadParam { op: static_op, key: key.into(), reason: format!("the input has {n} audio track(s); track {t} does not exist") });
        }
    }
    if n <= 1 && plan.tracks.drop.is_empty() {
        return Ok(None);
    }
    let keep: Vec<u32> = (0..n as u32).filter(|t| !plan.tracks.drop.contains(t)).collect();
    if keep.is_empty() {
        return Err(Reject::BadParam { op: static_op, key: "dropTracks".into(), reason: "this would drop every audio track".into() });
    }
    let run = match &plan.tracks.audio {
        None => keep.clone(),
        Some(chosen) => {
            if let Some(t) = chosen.iter().find(|t| !keep.contains(t)) {
                return Err(Reject::BadParam { op: static_op, key: "audioTracks".into(), reason: format!("track {t} is dropped") });
            }
            if chosen.is_empty() {
                return Err(Reject::BadParam {
                    op: static_op,
                    key: "audioTracks".into(),
                    reason: "name at least one track, or leave the key out for all".into(),
                });
            }
            chosen.clone()
        }
    };
    if op == "silence" && keep.len() > 1 {
        return Err(Reject::Limit(format!(
            "silence: the input has {} audio tracks to keep. The cuts come from the sound, so each track would get different cuts and fall out of \
             sync. Pass `dropTracks` so that one audio track is left (the sound the cuts are decided on), or cut with `cut` after `silence --list`.",
            keep.len()
        )));
    }
    if plan.commits.first().is_some_and(|c| container(&c.final_path).is_none()) {
        return Err(Reject::Path {
            what: "output",
            reason: format!("{op}: an input with several audio tracks needs a .mov, .mp4, .mkv or .webm output to keep them all"),
        });
    }
    Ok(Some(Job { audio, keep, run }))
}

/// The plan of one step: the skill on the one-track input `derived`, writing `staging`/`final_path`.
fn step_plan(plan: &Plan, derived: &Path, main: Option<(&Path, Commit)>, remaining: u64) -> Plan {
    let original = plan.inputs.first().map(|p| p.display().to_string()).unwrap_or_default();
    let old_main = plan.commits.first().map(|c| c.staging.display().to_string());
    let mut sub = plan.clone();
    sub.inputs = vec![derived.to_path_buf()];
    sub.timeout_seconds = remaining.max(1);
    sub.args = plan
        .args
        .iter()
        .map(|a| {
            if *a == original {
                derived.display().to_string()
            } else if let Some(c) = main.as_ref().map(|(_, c)| c).filter(|_| old_main.as_ref().is_some_and(|m| *a == format!("--output={m}"))) {
                format!("--output={}", c.staging.display())
            } else if a.starts_with("--timeout=") {
                format!("--timeout={}", sub_timeout(remaining))
            } else {
                a.clone()
            }
        })
        .collect();
    sub.commits = main.map(|(_, c)| vec![c]).unwrap_or_default();
    sub.tracks = TrackSel::default();
    sub
}

fn sub_timeout(remaining: u64) -> u64 {
    remaining.max(1)
}

fn remove_quietly(path: &Path) {
    let _ = fs::remove_file(path);
}

/// The ffmpeg arguments that join the step outputs (and unchanged source tracks) into `staging`.
fn join_args(job: &Job, source: &Path, outs: &[(u32, PathBuf)], staging: &Path, format: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-n"].map(String::from).to_vec();
    for (_, p) in outs {
        a.extend(["-i".to_string(), p.display().to_string()]);
    }
    let source_index = outs.len();
    if job.keep.iter().any(|t| !job.run.contains(t)) {
        a.extend(["-i".to_string(), source.display().to_string()]);
    }
    // the picture comes from the first step: every step carries the same video
    a.extend(["-map".to_string(), "0:v?".to_string()]);
    for t in &job.keep {
        match outs.iter().position(|(o, _)| o == t) {
            Some(i) => a.extend(["-map".to_string(), format!("{i}:a:0")]),
            None => a.extend(["-map".to_string(), format!("{source_index}:a:{t}")]),
        }
    }
    a.extend(["-map_metadata", "0", "-c", "copy"].map(String::from));
    for (k, t) in job.keep.iter().enumerate() {
        let Some(track) = job.audio.get(*t as usize) else { continue };
        if let Some(l) = &track.language {
            a.extend([format!("-metadata:s:a:{k}"), format!("language={l}")]);
        }
        if let Some(title) = &track.title {
            a.extend([format!("-metadata:s:a:{k}"), format!("title={title}")]);
        }
    }
    a.extend(["-f".to_string(), format.to_string(), staging.display().to_string()]);
    a
}

/// Run the operation per audio track and join the results (see the module docs).
pub(crate) fn run_multi(plan: &Plan, rt: &Runtime, opts: &RunOptions, job: &Job) -> Report {
    let started = Instant::now();
    let source = plan.inputs.first().cloned().unwrap_or_default();
    let before: Result<Fingerprint, String> = fingerprint(&source).map_err(|e| format!("{}: {e}", source.display()));
    let mut provenance = new_provenance(plan, rt, true);
    provenance.params_sha256 = sha256_hex(format!("{}\0{}", plan.args.join("\0"), json!(plan.tracks)).as_bytes());
    let dropped: Vec<u32> = (0..job.audio.len() as u32).filter(|t| !job.keep.contains(t)).collect();
    provenance.audio_tracks = Some(TrackRecord {
        source_tracks: job.audio.len() as u32,
        processed: job.run.clone(),
        unchanged: job.keep.iter().copied().filter(|t| !job.run.contains(t)).collect(),
        dropped,
    });
    let report = |outcome: Outcome, committed: Vec<String>, mut provenance: Provenance| {
        provenance.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Report { outcome, committed, provenance, stderr_tail: String::new() }
    };
    if let Err(e) = &before {
        return report(failed(Kind::Failed, format!("an input cannot be read: {e}")), Vec::new(), provenance);
    }
    let Some(stem) = stem(plan) else { return report(failed(Kind::Failed, "the plan has no HOME"), Vec::new(), provenance) };
    let tools =
        Tools { plan, rt, opts, deadline: started + Duration::from_secs(plan.timeout_seconds), home: PathBuf::from(format!("{}-tool", stem.display())) };
    let run_tag = tag(&stem);

    let mut temps: Vec<PathBuf> = Vec::new();
    let mut result = steps(plan, rt, opts, job, &tools, &stem, &run_tag, &source, &mut temps);

    // AC-03: the source must be what it was
    if let Ok(b) = &before
        && fingerprint(&source).as_ref().ok() != Some(b)
    {
        result = Err(failed(Kind::SourceChanged, "an input file changed during the run; nothing is committed"));
    }

    let mut committed = Vec::new();
    let mut sidecar_staging = None;
    let outcome = match result {
        Ok(doc) => {
            let mut outcome = Outcome { completed: true, kind: None, message: String::new(), skill_kind: None, skill_reason: None, result: Some(doc) };
            let (done, side) = finalize(&plan.commits, &mut outcome, &mut provenance, started, true);
            committed = done;
            sidecar_staging = side;
            outcome
        }
        Err(outcome) => outcome,
    };
    for t in &temps {
        remove_quietly(t);
    }
    for c in &plan.commits {
        remove_quietly(&c.staging);
    }
    if let Some(s) = sidecar_staging {
        remove_quietly(&s);
    }
    let _ = fs::remove_dir_all(&tools.home);
    report(outcome, committed, provenance)
}

/// The steps; `Ok` is the skill's result document (the first track's, with every track's under `cfa4Tracks`),
/// `Err` the outcome of the step that failed. Files created are listed in `temps` for the caller to remove.
#[allow(clippy::too_many_arguments)]
fn steps(
    plan: &Plan,
    _rt: &Runtime,
    opts: &RunOptions,
    job: &Job,
    tools: &Tools<'_>,
    stem: &Path,
    run_tag: &str,
    source: &Path,
    temps: &mut Vec<PathBuf>,
) -> Result<Value, Outcome> {
    let cancelled = || opts.cancel.as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed));
    let ext = plan.commits.first().and_then(|c| c.final_path.extension()).and_then(|e| e.to_str()).unwrap_or("mov").to_string();
    let mut outs: Vec<(u32, PathBuf)> = Vec::new();
    let mut results: Vec<Value> = Vec::new();
    for &t in &job.run {
        if cancelled() {
            return Err(failed(Kind::Cancelled, "cancelled; no further track was started"));
        }
        if tools.remaining().is_zero() {
            return Err(failed(Kind::Timeout, "the time limit was reached before every audio track was done"));
        }
        let derived = PathBuf::from(format!("{}-t{t}-in.mkv", stem.display()));
        temps.push(derived.clone());
        let args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-n", "-i"]
            .map(String::from)
            .into_iter()
            .chain([
                source.display().to_string(),
                "-map".into(),
                "0:v:0?".into(),
                "-map".into(),
                format!("0:a:{t}"),
                "-c".into(),
                "copy".into(),
                "-f".into(),
                "matroska".into(),
                derived.display().to_string(),
            ])
            .collect();
        let copied =
            tools.exec("ffmpeg", &args, &[source.to_path_buf(), derived.clone()]).map_err(|e| failed(Kind::Failed, format!("audio track {t}: {e}")))?;
        match copied.exit {
            Exit::Code(0) => {}
            Exit::Code(_) | Exit::Signal => {
                return Err(failed(Kind::Failed, format!("audio track {t} cannot be separated: {}", copied.tail.lines().last().unwrap_or_default())));
            }
            Exit::TimedOut => return Err(failed(Kind::Timeout, "the time limit was reached")),
            Exit::Cancelled => return Err(failed(Kind::Cancelled, "cancelled; the process group was stopped")),
            Exit::OverMemory => return Err(failed(Kind::ResourceLimit, "the memory budget was exceeded and the process group was stopped")),
        }
        let main = plan.commits.first().map(|c| {
            let final_path = PathBuf::from(format!("{}-t{t}-out.{ext}", stem.display()));
            temps.push(final_path.clone());
            let staging = paths::staging_path(&final_path, &format!("{run_tag}t{t}"));
            (c.final_path.as_path(), Commit { staging, final_path })
        });
        let out_final = main.as_ref().map(|(_, c)| c.final_path.clone());
        let sub = step_plan(plan, &derived, main, tools.remaining().as_secs());
        let rep = run_plain(&sub, tools.rt, opts, false);
        remove_quietly(&derived);
        if !rep.outcome.completed {
            let mut o = rep.outcome;
            o.message = format!("audio track {t}: {}", o.message);
            return Err(o);
        }
        if let Some(p) = out_final {
            outs.push((t, p));
        }
        results.push(json!({"track": t, "result": rep.outcome.result}));
    }
    let primary = results.first().and_then(|r| r.get("result")).cloned().unwrap_or(Value::Null);
    let mut doc = match primary {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    doc.insert("status".into(), json!("completed"));
    doc.insert("cfa4Tracks".into(), Value::Array(results));

    // a measure-only run has no output to join
    let Some(main_commit) = plan.commits.first() else { return Ok(Value::Object(doc)) };
    let Some(format) = container(&main_commit.final_path) else { return Err(failed(Kind::Failed, "the output container is not supported")) };
    let args = join_args(job, source, &outs, &main_commit.staging, format);
    let mut reads: Vec<PathBuf> = outs.iter().map(|(_, p)| p.clone()).collect();
    reads.push(source.to_path_buf());
    let joined = tools.exec("ffmpeg", &args, &reads).map_err(|e| failed(Kind::Failed, format!("joining the tracks: {e}")))?;
    match joined.exit {
        Exit::Code(0) => {}
        Exit::Code(_) | Exit::Signal => {
            return Err(failed(Kind::Failed, format!("joining the tracks failed: {}", joined.tail.lines().last().unwrap_or_default())));
        }
        Exit::TimedOut => return Err(failed(Kind::Timeout, "the time limit was reached")),
        Exit::Cancelled => return Err(failed(Kind::Cancelled, "cancelled; the process group was stopped")),
        Exit::OverMemory => return Err(failed(Kind::ResourceLimit, "the memory budget was exceeded and the process group was stopped")),
    }
    // the joined file must hold every track that was to be kept
    let found = tools.audio_tracks(&main_commit.staging).map_err(|e| failed(Kind::MalformedOutput, format!("the joined file cannot be checked: {e}")))?;
    if found.len() != job.keep.len() {
        return Err(failed(
            Kind::MalformedOutput,
            format!("the joined file has {} audio track(s), {} were expected; nothing is committed", found.len(), job.keep.len()),
        ));
    }
    Ok(Value::Object(doc))
}
