// SPDX-License-Identifier: GPL-3.0-or-later
//! Request → plan. A plan is the exact process to start; building it starts nothing.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;

use crate::Reject;
use crate::catalog::{self, Kind, Operation, Output, Param, Tracks};
use crate::paths;
use crate::request::Request;
use crate::runtime::Runtime;
use crate::tracks::TrackSel;

/// A file the run writes: under `staging` until it is committed to `final_path` (a hard link, so an
/// existing file is never replaced; plan "Részleges kimenet nem végleges").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub staging: PathBuf,
    pub final_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub operation: &'static str,
    /// The program: `python3`.
    pub program: PathBuf,
    /// Its arguments: `-B -s <script> <inputs> <flags>`. No shell is involved.
    pub args: Vec<String>,
    /// The whole environment of the child; nothing else is inherited.
    pub env: Vec<(String, String)>,
    pub work_dir: PathBuf,
    pub inputs: Vec<PathBuf>,
    pub commits: Vec<Commit>,
    pub timeout_seconds: u64,
    /// The audio tracks the request chose (plan AC-06 a); empty for an operation without a media output.
    pub tracks: TrackSel,
}

fn bad(op: &Operation, key: &str, reason: impl Into<String>) -> Reject {
    Reject::BadParam { op: op.name, key: key.into(), reason: reason.into() }
}

fn safe_chars(text: &str, allowed: impl Fn(char) -> bool) -> bool {
    !text.is_empty() && text.len() <= 64 && text.chars().all(allowed)
}

/// One parameter → its argument. `None`: nothing to pass (a `false` flag).
fn argument(op: &Operation, p: &Param, value: &Value, work_dir: &std::path::Path, run_tag: &str, commits: &mut Vec<Commit>) -> Result<Option<String>, Reject> {
    let key = p.key;
    let flag = p.flag;
    match p.kind {
        Kind::Flag => match value.as_bool() {
            Some(true) => Ok(Some(flag.to_string())),
            Some(false) => Ok(None),
            None => Err(bad(op, key, "must be true or false")),
        },
        Kind::Int { min, max } => match value.as_i64() {
            Some(v) if (min..=max).contains(&v) => Ok(Some(format!("{flag}={v}"))),
            _ => Err(bad(op, key, format!("must be an integer in {min}..={max}"))),
        },
        Kind::Num { min, max } => match value.as_f64() {
            Some(v) if v.is_finite() && v >= min && v <= max => Ok(Some(format!("{flag}={v}"))),
            _ => Err(bad(op, key, format!("must be a number in {min}..={max}"))),
        },
        Kind::Choice(list) => match value.as_str() {
            Some(v) if list.contains(&v) => Ok(Some(format!("{flag}={v}"))),
            _ => Err(bad(op, key, format!("must be one of: {}", list.join(", ")))),
        },
        Kind::Time => {
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Number(n) if n.as_f64().is_some_and(|f| f.is_finite() && f >= 0.0) => n.to_string(),
                _ => return Err(bad(op, key, "must be seconds or mm:ss / hh:mm:ss.ms")),
            };
            if safe_chars(&text, |c| c.is_ascii_digit() || c == ':' || c == '.') {
                Ok(Some(format!("{flag}={text}")))
            } else {
                Err(bad(op, key, "must be seconds or mm:ss / hh:mm:ss.ms"))
            }
        }
        Kind::Segments => match value.as_str() {
            Some(s) if s.len() <= 1024 && !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | ',' | '-')) => {
                Ok(Some(format!("{flag}={s}")))
            }
            _ => Err(bad(op, key, "must look like 0:05-0:12,1:00-1:20")),
        },
        Kind::Tiles => match value.as_str().and_then(|s| s.split_once('x')) {
            Some((c, r)) if [c, r].iter().all(|n| n.parse::<u32>().is_ok_and(|n| (1..=20).contains(&n)) && n.len() <= 2) => Ok(Some(format!("{flag}={c}x{r}"))),
            _ => Err(bad(op, key, "must be COLSxROWS, each 1..=20")),
        },
        Kind::OutFile { exts } => {
            let text = value.as_str().ok_or_else(|| bad(op, key, "must be a path"))?;
            let final_path = paths::check_output("output file", text, work_dir, exts)?;
            let staging = paths::staging_path(&final_path, run_tag);
            let arg = format!("{flag}={}", staging.display());
            commits.push(Commit { staging, final_path });
            Ok(Some(arg))
        }
    }
}

/// Validate `req` against the catalog and the path rules and build the plan. Nothing is started,
/// created or changed; `run_tag` makes the staging names unique (the runner passes a fresh one).
pub fn build(req: &Request, rt: &Runtime, run_tag: &str) -> Result<Plan, Reject> {
    let op = catalog::find(&req.operation).ok_or_else(|| Reject::UnknownOperation(req.operation.chars().take(64).collect()))?;
    if !safe_chars(run_tag, |c| c.is_ascii_alphanumeric()) {
        return Err(Reject::Limit("the staging tag must be 1..=64 letters or digits".into()));
    }
    let timeout = req.timeout()?;

    // directories
    let work_dir = paths::check_dir("workDir", &req.work_dir)?;
    let mut roots = vec![work_dir.clone()];
    for r in &req.read_roots {
        roots.push(paths::check_dir("readRoots", r)?);
    }

    // inputs
    if !(op.min_inputs..=op.max_inputs).contains(&req.inputs.len()) {
        return Err(Reject::Limit(format!("{}: {} input(s) given, {}..={} needed", op.name, req.inputs.len(), op.min_inputs, op.max_inputs)));
    }
    let inputs = req.inputs.iter().map(|i| paths::check_input(i, &roots)).collect::<Result<Vec<_>, _>>()?;

    // parameters: every key must be listed
    let mut flags = Vec::new();
    let mut commits = Vec::new();
    // `audioTracks` and `dropTracks` are the adapter's own keys (not skill flags): they are listed per operation
    let mut tracks = TrackSel::default();
    for (key, value) in &req.params {
        match key.as_str() {
            "dropTracks" if op.tracks != Tracks::None => tracks.drop = TrackSel::parse(op.name, key, value)?,
            "audioTracks" if op.tracks == Tracks::Select => tracks.audio = Some(TrackSel::parse(op.name, key, value)?),
            _ if op.param(key).is_some() => {}
            _ => return Err(Reject::UnknownParam { op: op.name, key: key.chars().take(64).collect() }),
        }
    }
    if let Some(audio) = &tracks.audio
        && let Some(both) = audio.iter().find(|t| tracks.drop.contains(t))
    {
        return Err(bad(op, "audioTracks", format!("track {both} is also in dropTracks")));
    }
    for p in op.params {
        if let Some(value) = req.params.get(p.key)
            && let Some(arg) = argument(op, p, value, &work_dir, run_tag, &mut commits)?
        {
            flags.push(arg);
        }
    }

    // the main output
    let measure_only = |key: &str| req.params.get(key).and_then(Value::as_bool) == Some(true);
    let needs_output = match op.output {
        Output::None => false,
        Output::Required => true,
        Output::RequiredUnless(key) => !measure_only(key),
    };
    match (&req.output, needs_output) {
        (Some(text), true) => {
            let final_path = paths::check_output("output", text, &work_dir, op.out_exts)?;
            let staging = paths::staging_path(&final_path, run_tag);
            flags.push(format!("--output={}", staging.display()));
            commits.insert(0, Commit { staging, final_path });
        }
        (None, true) => return Err(Reject::Limit(format!("{}: `output` is required", op.name))),
        (Some(_), false) => return Err(Reject::Limit(format!("{}: this call writes no main output; remove `output`", op.name))),
        (None, false) => {}
    }
    // two commits may not name one file
    for (i, a) in commits.iter().enumerate() {
        if commits.iter().skip(i + 1).any(|b| b.final_path == a.final_path) {
            return Err(Reject::Limit("two outputs name the same file".into()));
        }
    }

    // argument vector: python flags (no user site, no byte code), script, inputs, fixed, params, adapter-set
    let mut args = vec!["-B".to_string(), "-s".into(), rt.script(op.script).display().to_string()];
    args.extend(inputs.iter().map(|p| p.display().to_string()));
    args.extend(op.fixed.iter().map(|s| (*s).to_string()));
    args.extend(flags);
    args.push("--json".into());
    args.push(format!("--timeout={timeout}"));

    let home = work_dir.join(format!(".cfa4-mediaops-{run_tag}-home"));
    let env = vec![
        ("PATH".to_string(), rt.ffmpeg_bin.display().to_string()),
        ("HOME".into(), home.display().to_string()),
        ("TMPDIR".into(), home.display().to_string()),
        ("LANG".into(), "C.UTF-8".into()),
        ("LC_ALL".into(), "C.UTF-8".into()),
        ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
        ("PYTHONNOUSERSITE".into(), "1".into()),
    ];
    Ok(Plan { operation: op.name, program: rt.python.clone(), args, env, work_dir, inputs, commits, timeout_seconds: timeout, tracks })
}
