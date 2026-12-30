//! `stabilizer.analyze` and `stabilizer.status` (CFA4-STABILIZER-001, S8): analyse a clip's Warp
//! Stabilizer motion ahead of time as a background job, so the Effect Controls can show progress
//! and a stop button instead of a frozen first frame.
//!
//! The analysis itself lives in the renderer and runs lazily on the first frame that needs it.
//! The job draws one small frame of the clip with the effect on, inside the job's cancel flag
//! (`jobs.cancel` stops it between frames); the result lands in the analysis cache, so the next
//! frame is instant. Progress is the renderer's own frame counter.

use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p};
use crate::{EngineError, Result, Session};

/// The effect this job prepares.
const EFFECT: &str = "warp_stabilizer";
/// The label of the job (one analysis at a time).
const LABEL: &str = "Analyze stabilizer motion";
/// Output scale of the frame that triggers the analysis (the analysis size does not depend on it).
const FRAME_SCALE: f32 = 0.1;

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "stabilizer.analyze",
            label: "Analyze Stabilizer Motion",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id?,"effect":n?,"wait":bool?} → {job, poll:"jobs.list", status:"stabilizer.status", cancel:"jobs.cancel"}"#,
            enabled: always,
            run: analyze,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "stabilizer.status",
            label: "Stabilizer Analysis Status",
            menu: &[],
            shortcut: None,
            params: r#"{} → {analysing, done, total, cacheFiles, cacheBytes}"#,
            enabled: always,
            run: status,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

fn analyze(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "stabilizer.analyze";
    let clip = crate::masks::target_clip(s, p)?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(CMD, "no such clip"))?;
    let at = it.start;
    let index = match p.get("effect") {
        None | Some(Value::Null) => it.effects.iter().position(|e| e.effect == EFFECT),
        Some(v) => v.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| it.effects.get(*n).is_some_and(|e| e.effect == EFFECT)),
    };
    let index = index.ok_or_else(|| bad(CMD, "the clip has no Warp Stabilizer effect (or `effect` is not one)"))?;
    if !it.effects[index].enabled {
        return Err(bad(CMD, "the Warp Stabilizer is switched off"));
    }
    let name = LABEL.to_owned();
    let seq_id = s.renderable_sequence(FRAME_SCALE)?;
    if s.jobs.iter().any(|j| j.label == name && !j.progress.finished.load(std::sync::atomic::Ordering::Relaxed)) {
        return Err(bad(CMD, "an analysis is already running"));
    }
    let t = s.sequence_rate().snap(at);
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let job = crate::Job { id, label: name, progress: Default::default(), result: Default::default() };
    let provider = s.media.provider(s.project.clone(), s.services.clone());
    let project = s.project.clone();
    let (prog, res) = (job.progress.clone(), job.result.clone());
    let run = move || {
        use std::sync::atomic::Ordering;
        let t0 = web_time::Instant::now();
        let opts = cfa4_render::RenderOptions { scale: FRAME_SCALE, ..Default::default() };
        // `jobs.cancel` sets the job's flag; the renderer polls its own shared one
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watching = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (prog, flag, watching) = (prog.clone(), flag.clone(), watching.clone());
            std::thread::spawn(move || {
                while watching.load(Ordering::Relaxed) {
                    if prog.cancel.load(Ordering::Relaxed) {
                        flag.store(true, Ordering::Relaxed);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            });
        }
        cfa4_media::cancel::with_background(true, || {
            cfa4_media::cancel::with_cancel(&flag, || {
                let _ = cfa4_render::render_sequence(&project, seq_id, t, opts, &provider);
            })
        });
        watching.store(false, Ordering::Relaxed);
        let stopped = prog.cancel.load(Ordering::Relaxed);
        let (done, total) = cfa4_render::vfx::analysis_progress();
        prog.total.store(total, Ordering::Relaxed);
        prog.done.store(done, Ordering::Relaxed);
        let secs = t0.elapsed().as_secs_f64();
        *prog.status.lock().unwrap_or_else(|e| e.into_inner()) =
            if stopped { format!("Stopped after {done} of {total} frame(s)") } else { format!("Analysed {total} frame(s) in {secs:.1}s") };
        prog.finished.store(true, Ordering::Relaxed);
        let report = cfa4_export::Report {
            path: String::new(),
            frames: done,
            seconds: secs,
            bytes: 0,
            render_fps: done as f64 / secs.max(1e-6),
            extra_files: Vec::new(),
        };
        // stopping is not an error: the frames analysed stay in the report
        *res.lock().unwrap_or_else(|e| e.into_inner()) = Some(Ok(report));
    };
    let run = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), run);
    s.jobs.push(job);
    if bool_p(p, "wait").unwrap_or(false) || cfg!(target_arch = "wasm32") {
        run();
    } else {
        crate::background::start(s, id, crate::background::Need::background(512, 1), "cfa4-stabilizer-analyze", run)?;
    }
    Ok(json!({"job": id, "poll": "jobs.list", "status": "stabilizer.status", "cancel": "jobs.cancel"}))
}

fn status(s: &mut Session, _: &Value) -> Result<Value> {
    let (done, total) = cfa4_render::vfx::analysis_progress();
    let running = s.jobs.iter().any(|j| j.label == LABEL && !j.progress.finished.load(std::sync::atomic::Ordering::Relaxed));
    let (mut files, mut bytes) = (0u64, 0u64);
    if let Some(dir) = s.media_cache_dir().map(|d| crate::settings::analysis_root(&d))
        && let Ok(rd) = std::fs::read_dir(dir)
    {
        for e in rd.flatten().take(100_000) {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".bin") && ["stabilizer-", "subspace-"].iter().any(|p| name.starts_with(p)) {
                files += 1;
                bytes = bytes.saturating_add(e.metadata().map_or(0, |m| m.len()));
            }
        }
    }
    Ok(
        json!({"analysing": running, "done": done, "total": total, "cacheFiles": files, "cacheBytes": bytes, "cameraFallback": cfa4_render::vfx::camera_fallback()}),
    )
}
