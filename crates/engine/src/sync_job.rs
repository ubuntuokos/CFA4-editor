//! Audio sync analysis as a cancellable job on the engine's job list (`jobs.list`, `jobs.cancel`),
//! and the finished measurements, kept until they are applied.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock, PoisonError};

use cfa4_time::FrameRate;
use serde_json::{Value, json};

use crate::commands::bad;
use crate::sync::{Measured, SyncClip, measure};
use crate::{EngineError, Result, Session};

/// What was analysed: a result is only good for the same recordings, reference and frame rate.
#[derive(Clone, PartialEq)]
struct Of {
    clips: Vec<(u64, i64, i64)>,
    reference: usize,
    rate: FrameRate,
}

fn of(clips: &[SyncClip], reference: usize, rate: FrameRate) -> Of {
    Of { clips: clips.iter().map(|c| (c.item.0, c.range.start.0, c.range.duration.0)).collect(), reference, rate }
}

/// Only the latest few finished analyses are kept.
fn mailbox() -> &'static Mutex<BTreeMap<u64, (Of, Vec<Measured>)>> {
    static M: OnceLock<Mutex<BTreeMap<u64, (Of, Vec<Measured>)>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// Start analysing; returns `{job}`.
pub(crate) fn start(s: &mut Session, clips: Vec<SyncClip>, reference: usize, rate: FrameRate) -> Result<Value> {
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0).saturating_add(1);
    let job = crate::Job { id, label: "Synchronize".into(), progress: Default::default(), result: Default::default() };
    job.progress.total.store((clips.len() as u64).max(1), Ordering::Relaxed);
    let (prog, res) = (job.progress.clone(), job.result.clone());
    let provider = s.media.full_res_provider(s.project.clone(), s.services.clone());
    let work = move || {
        let t0 = web_time::Instant::now();
        let outcome = measure(&provider, &clips, reference, Some(rate), &prog.cancel, &prog.done).map_err(|e| e.to_string()).map(|measured| {
            let mut m = mailbox().lock().unwrap_or_else(PoisonError::into_inner);
            m.insert(id, (of(&clips, reference, rate), measured));
            while m.len() > 4 {
                m.pop_first();
            }
            cfa4_export::Report {
                path: format!("sync-analysis:{id}"),
                frames: 0,
                seconds: t0.elapsed().as_secs_f64(),
                bytes: 0,
                render_fps: 0.0,
                extra_files: Vec::new(),
            }
        });
        if let Err(e) = &outcome {
            *prog.status.lock().unwrap_or_else(PoisonError::into_inner) = e.clone();
            *prog.error.lock().unwrap_or_else(PoisonError::into_inner) = Some(e.clone());
        }
        prog.finished.store(true, Ordering::Relaxed);
        *res.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
    };
    let work = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), work);
    s.jobs.push(job);
    std::thread::Builder::new().name("cfa4-sync".into()).spawn(work).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(json!({"job": id}))
}

/// What a finished job measured, for the same recordings.
pub(crate) fn result(s: &Session, id: u64, clips: &[SyncClip], reference: usize, rate: FrameRate, cmd: &str) -> Result<Vec<Measured>> {
    let state = s.jobs.iter().find(|j| j.id == id).map(|j| j.result.lock().unwrap_or_else(PoisonError::into_inner).clone());
    match state {
        None => return Err(bad(cmd, "no such job")),
        Some(None) => return Err(bad(cmd, "the analysis is still running")),
        Some(Some(Err(e))) => return Err(bad(cmd, e)),
        Some(Some(Ok(_))) => {}
    }
    let m = mailbox().lock().unwrap_or_else(PoisonError::into_inner);
    let (was, measured) = m.get(&id).ok_or_else(|| bad(cmd, "the result is no longer available; analyse again"))?;
    if *was != of(clips, reference, rate) {
        return Err(bad(cmd, "the clips have changed since the analysis; analyse again"));
    }
    Ok(measured.clone())
}

pub(crate) fn forget(id: u64) {
    mailbox().lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
}
