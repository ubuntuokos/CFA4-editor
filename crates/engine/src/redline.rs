//! R3D import with RED's REDline (plan CFA4-PROCODEC-002 11.2), as commands every client can call.
//!
//! - `redline.status`: whether REDline is installed, where, and its build and R3D SDK version.
//! - `redline.metadata`: the clip's metadata from `--printMeta`.
//! - `redline.import`: renders an R3D clip to an image sequence (OpenEXR or DPX) as a background
//!   job (`jobs.list`, `jobs.cancel`), or at once with `wait`.
//!
//! REDline is a separate program the user installs (`cfa4-redline`); a crash or hang of it is an
//! error of the job, never of the engine. The frames it writes import like any other sequence.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use cfa4_redline::RedlineError;
use cfa4_redline::job::{Format, ImportJob, Progress, read_meta, run};
use cfa4_redline::locate::{Redline, find};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, checked_u32_p};
use crate::{EngineError, Result, Session};

/// The output folders of the running import jobs: two jobs never write into the same folder.
static OUT_DIRS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

struct DirClaim(PathBuf);

impl DirClaim {
    fn take(cmd: &str, dir: &Path) -> Result<Self> {
        let key = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        let mut held = OUT_DIRS.lock().unwrap_or_else(PoisonError::into_inner);
        if !held.insert(key.clone()) {
            return Err(bad(cmd, format!("output: another R3D import is already writing into {}", dir.display())));
        }
        Ok(Self(key))
    }
}

impl Drop for DirClaim {
    fn drop(&mut self) {
        OUT_DIRS.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

fn locate(cmd: &str) -> Result<Redline> {
    find().map_err(|e| bad(cmd, format!("{e}; see docs/development/redline.md")))
}

fn status(_: &mut Session, _: &Value) -> Result<Value> {
    Ok(match find() {
        Ok(r) => json!({"available": true, "path": r.path.display().to_string(), "build": r.build, "r3dSdk": r.sdk, "error": null}),
        Err(e) => json!({"available": false, "path": null, "build": null, "r3dSdk": null, "error": e.to_string()}),
    })
}

fn text_p<'a>(cmd: &str, p: &'a Value, k: &str) -> Result<Option<&'a str>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(v) => Err(bad(cmd, format!("{k}: {v} is not a string"))),
    }
}

fn flag_p(cmd: &str, p: &Value, k: &str, default: bool) -> Result<bool> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(v) => Err(bad(cmd, format!("{k}: {v} is not true or false"))),
    }
}

fn u64_p(cmd: &str, p: &Value, k: &str) -> Result<Option<u64>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or_else(|| bad(cmd, format!("{k}: {v} is not a whole number"))),
    }
}

pub(crate) fn job_from_params(cmd: &str, p: &Value) -> Result<ImportJob> {
    let clip = text_p(cmd, p, "clip")?.ok_or_else(|| bad(cmd, "clip: the R3D file is required"))?;
    let out = text_p(cmd, p, "output")?.ok_or_else(|| bad(cmd, "output: the folder for the frames is required"))?;
    let mut j = ImportJob::new(clip, out);
    j.format = match text_p(cmd, p, "format")? {
        None | Some("exr") => Format::Exr,
        Some("dpx") => Format::Dpx,
        Some(f) => return Err(bad(cmd, format!("format: {f} is not exr or dpx"))),
    };
    if let Some(r) = checked_u32_p(p, "res", cmd)? {
        j.res = u8::try_from(r).map_err(|_| bad(cmd, "res: 1, 2, 3, 4 or 8"))?;
    }
    j.start = u64_p(cmd, p, "start")?.unwrap_or(0);
    j.frames = u64_p(cmd, p, "frames")?;
    j.use_look = flag_p(cmd, p, "useLook", false)?;
    j.cpu_only = flag_p(cmd, p, "cpuOnly", true)?;
    j.timeout = u64_p(cmd, p, "timeoutSecs")?.map(Duration::from_secs);
    j.args().map_err(|e| bad(cmd, e.to_string()))?; // refuse bad settings before anything starts
    Ok(j)
}

fn metadata(_: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "redline.metadata";
    let clip = text_p(CMD, p, "clip")?.ok_or_else(|| bad(CMD, "clip: the R3D file is required"))?;
    let r = locate(CMD)?;
    let m = read_meta(&r, Path::new(clip), Duration::from_secs(60)).map_err(|e| bad(CMD, e.to_string()))?;
    Ok(json!({
        "width": m.width(),
        "height": m.height(),
        "frameRate": m.frame_rate(),
        "frames": m.frame_count(),
        "timecode": m.timecode(),
        "reel": m.reel(),
        "clipName": m.clip_name(),
        "camera": m.camera(),
        "pairs": m.pairs.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
    }))
}

fn dir_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir).into_iter().flatten().filter_map(std::result::Result::ok).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "redline.import";
    let ijob = job_from_params(CMD, p)?;
    let redline = locate(CMD)?;
    let wait = flag_p(CMD, p, "wait", false)?;
    let claim = DirClaim::take(CMD, &ijob.out_dir)?;
    let out_dir = std::path::absolute(&ijob.out_dir).unwrap_or_else(|_| ijob.out_dir.clone());
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let name = ijob.clip.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let job = crate::Job { id, label: format!("REDline: {name}"), progress: Default::default(), result: Default::default() };
    job.progress.total.store(ijob.frames.unwrap_or(0), Ordering::Relaxed);
    let (prog, res) = (job.progress.clone(), job.result.clone());
    let run_job = move || {
        let _claim = claim;
        let t0 = web_time::Instant::now();
        let (pc, pp) = (prog.clone(), prog.clone());
        let cancel = std::sync::atomic::AtomicBool::new(false);
        // the engine's cancel flag is polled by a small watcher so `run` sees it
        let done = std::sync::atomic::AtomicBool::new(false);
        let r = std::thread::scope(|sc| {
            sc.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    if pc.cancel.load(Ordering::Relaxed) {
                        cancel.store(true, Ordering::Relaxed);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
            let r = run(&redline, &ijob, &cancel, |Progress { done, total }| {
                pp.done.store(done, Ordering::Relaxed);
                if let Some(t) = total {
                    pp.total.store(t, Ordering::Relaxed);
                }
                *pp.status.lock().unwrap_or_else(PoisonError::into_inner) = format!("REDline: {done} frames");
            });
            done.store(true, Ordering::Relaxed);
            r
        });
        let r = match r {
            Ok(files) => {
                let n = files.len() as u64;
                prog.done.store(n, Ordering::Relaxed);
                prog.total.store(n, Ordering::Relaxed);
                *prog.status.lock().unwrap_or_else(PoisonError::into_inner) = format!("REDline: {n} frames in {}", ijob.out_dir.display());
                let secs = t0.elapsed().as_secs_f64();
                Ok(cfa4_export::Report {
                    path: ijob.out_dir.display().to_string(),
                    frames: n,
                    seconds: secs,
                    bytes: dir_bytes(&ijob.out_dir),
                    render_fps: if secs > 0.0 { n as f64 / secs } else { 0.0 },
                    extra_files: Vec::new(),
                })
            }
            Err(RedlineError::Cancelled) => Err("cancelled".to_string()),
            Err(e) => Err(e.to_string()),
        };
        if let Err(e) = &r {
            *prog.status.lock().unwrap_or_else(PoisonError::into_inner) = e.clone();
            *prog.error.lock().unwrap_or_else(PoisonError::into_inner) = Some(e.clone());
        }
        prog.finished.store(true, Ordering::Relaxed);
        *res.lock().unwrap_or_else(PoisonError::into_inner) = Some(r);
    };
    let run_job = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), run_job);
    let result = job.result.clone();
    if wait {
        s.jobs.push(job);
        run_job();
        let r = result.lock().unwrap_or_else(PoisonError::into_inner).clone();
        return match r {
            Some(Ok(rep)) => Ok(json!({"job": id, "output": rep.path, "frames": rep.frames, "bytes": rep.bytes})),
            Some(Err(e)) => Err(bad(CMD, e)),
            None => Err(bad(CMD, "the job did not finish")),
        };
    }
    std::thread::Builder::new().name("redline".into()).spawn(run_job).map_err(|e| EngineError::Other(e.to_string()))?;
    s.jobs.push(job);
    Ok(json!({"job": id, "output": out_dir.display().to_string()}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "redline.status",
            label: "REDline Status",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: status,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "redline.metadata",
            label: "Read R3D Metadata…",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":str}"#,
            enabled: always,
            run: metadata,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "redline.import",
            label: "Import R3D with REDline…",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":str,"output":str,"format":"exr|dpx"=exr,"res":1|2|3|4|8=1,"start":u64=0,"frames":u64?,"useLook":bool=false,"cpuOnly":bool=true,"timeoutSecs":u64?,"wait":bool=false}"#,
            enabled: always,
            run: import,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

#[cfg(test)]
#[path = "redline_tests.rs"]
mod tests;
