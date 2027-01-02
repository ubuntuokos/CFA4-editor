// SPDX-License-Identifier: GPL-3.0-or-later
//! Request → plan. A plan is the exact process to start; building it starts nothing.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;

use crate::Reject;
use crate::catalog::{self, Kind, Operation, Output, Param};
use crate::paths;
use crate::request::Request;
use crate::runtime::Runtime;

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
}

fn bad(op: &Operation, key: &str, reason: impl Into<String>) -> Reject {
    Reject::BadParam { op: op.name, key: key.into(), reason: reason.into() }
}

fn safe_chars(text: &str, allowed: impl Fn(char) -> bool) -> bool {
    !text.is_empty() && text.len() <= 64 && text.chars().all(allowed)
}

/// What a parameter may need besides its value: where files may be, and the lists it adds to.
struct Ctx<'a> {
    work_dir: &'a std::path::Path,
    roots: &'a [PathBuf],
    run_tag: &'a str,
    commits: Vec<Commit>,
    /// Files the skill reads that are not media inputs (`Kind::InFile`): hashed and sandbox-readable like inputs.
    extra_inputs: Vec<PathBuf>,
}

/// One parameter → its argument. `None`: nothing to pass (a `false` flag).
fn argument(op: &Operation, p: &Param, value: &Value, cx: &mut Ctx<'_>) -> Result<Option<String>, Reject> {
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
        Kind::Text { max_bytes } => match value.as_str() {
            // Any Unicode is kept as it is (plan L8); only control characters are refused (no line breaks, no escapes).
            Some(s) if s.len() <= max_bytes && !s.chars().any(char::is_control) => Ok(Some(format!("{flag}={s}"))),
            _ => Err(bad(op, key, format!("must be text of at most {max_bytes} bytes without control characters"))),
        },
        Kind::InFile => {
            let text = value.as_str().ok_or_else(|| bad(op, key, "must be a path"))?;
            let path = paths::check_input(text, cx.roots)?;
            let arg = format!("{flag}={}", path.display());
            cx.extra_inputs.push(path);
            Ok(Some(arg))
        }
        Kind::OutFile { exts } => {
            let text = value.as_str().ok_or_else(|| bad(op, key, "must be a path"))?;
            let final_path = paths::check_output("output file", text, cx.work_dir, exts)?;
            let staging = paths::staging_path(&final_path, cx.run_tag);
            let arg = format!("{flag}={}", staging.display());
            cx.commits.push(Commit { staging, final_path });
            Ok(Some(arg))
        }
    }
}

/// Parameter combinations the skill would refuse anyway; refused here first so that nothing starts (AC-02).
fn check_combination(op: &Operation, params: &serde_json::Map<String, Value>) -> Result<(), Reject> {
    if op.name != "metadata" {
        return Ok(());
    }
    let given = |key: &str| params.get(key).is_some_and(|v| v.as_bool() != Some(false));
    if given("chapters") && given("clearChapters") {
        return Err(bad(op, "clearChapters", "cannot be used together with `chapters`"));
    }
    if !op.params.iter().any(|p| given(p.key)) {
        return Err(bad(op, "chapters", "nothing to write: give `chapters`, `clearChapters` or at least one tag"));
    }
    Ok(())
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
    for key in req.params.keys() {
        if op.param(key).is_none() {
            return Err(Reject::UnknownParam { op: op.name, key: key.chars().take(64).collect() });
        }
    }
    let mut cx = Ctx { work_dir: &work_dir, roots: &roots, run_tag, commits: Vec::new(), extra_inputs: Vec::new() };
    for p in op.params {
        if let Some(value) = req.params.get(p.key)
            && let Some(arg) = argument(op, p, value, &mut cx)?
        {
            flags.push(arg);
        }
    }
    check_combination(op, &req.params)?;
    let Ctx { mut commits, extra_inputs, .. } = cx;
    // the positional arguments are the media inputs only; the files the skill reads besides them are hashed and
    // readable in the sandbox like inputs
    let media_inputs = inputs.clone();
    let mut inputs = inputs;
    inputs.extend(extra_inputs);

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
    args.extend(media_inputs.iter().map(|p| p.display().to_string()));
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
    Ok(Plan { operation: op.name, program: rt.python.clone(), args, env, work_dir, inputs, commits, timeout_seconds: timeout })
}
