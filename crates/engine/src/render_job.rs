//! The render job API v0 on the control channel (C0 v0.1 spec, section 3): the plan's job states
//! and events as a *view* of the jobs the session already runs. There is no second queue and no
//! second state machine: a [`Job`] keeps its progress and result where it always did, and these
//! commands only read them through the contract types of `cfa4-tasks` ([`RenderState`],
//! [`RenderEvent`]) so that the CLI and the Qt GUI see the same shapes.
//!
//! | Command | Does |
//! |---|---|
//! | `render.status` `{"job":id}` | state, `can_pause` and the latest event of one job |
//! | `render.list` | the same for every job |
//! | `render.cancel` `{"job":id}` | asks the job to stop (cooperative, same flag as `jobs.cancel`) |
//! | `render.pause` `{"job":id}` | holds a running job between batches; the state becomes `paused` |
//! | `render.resume` `{"job":id}` | lets a paused job go on; the output is the same as without the pause |
//!
//! Whether a job can be held is told **before** the client asks: `render.status` and `render.list`
//! carry `can_pause` ([`can_pause`]: an export written batch by batch that is still running or
//! paused), and `jobs.list` carries `pausable` for every job (`false` for one that is written in one
//! piece), so a client shows a disabled Pause with the reason instead of an error after the click
//! (N-4, CFA4-UNREAL-CAPABILITY-ADAPTATION-001).
//!
//! Pause and resume set the same flag as `export.queue.pause` / `export.queue.resume`
//! ([`cfa4_export::Progress::pause`]). Only an export written batch by batch can hold
//! ([`cfa4_export::stepped`]); any other job answers an error instead of pretending to pause.
//!
//! A render is submitted with the existing export commands (`file.exportMedia` and the others),
//! which answer the job id; `render.submit` is not a second way in.

use std::sync::atomic::Ordering;

use cfa4_export::ExportError;
use cfa4_tasks::{RenderEvent, RenderEventKind, RenderState};
use serde_json::{Value, json};

use crate::Job;
use crate::commands::{CommandSpec, always, bad, u64_p};

/// The state a client shows for `job`. A job exists from the moment it starts, so there is no
/// Queued here (the Export Queue lists what has not started).
pub fn state_of(job: &Job) -> RenderState {
    let cancel_asked = job.progress.cancel.load(Ordering::Relaxed);
    match &*job.result.lock().unwrap_or_else(|e| e.into_inner()) {
        None if cancel_asked => RenderState::Cancelling,
        None if job.progress.pause.load(Ordering::Relaxed) => RenderState::Paused,
        None => RenderState::Running,
        Some(Ok(_)) => RenderState::Completed,
        Some(Err(e)) if cancel_asked && *e == ExportError::Cancelled.to_string() => RenderState::Cancelled,
        Some(Err(_)) => RenderState::Failed,
    }
}

/// Whether `render.pause` would hold `job` now: it is written batch by batch
/// ([`cfa4_export::stepped`]) and is neither finished nor being cancelled. The check is the one
/// `set_paused` makes, so a client that greys the button out on `false` never hides a pause that
/// would have worked, and one that offers it on `true` gets no error for the same reason.
pub fn can_pause(s: &crate::Session, job: &Job) -> bool {
    s.export_pausable.contains(&job.id) && matches!(state_of(job), RenderState::Running | RenderState::Paused)
}

/// The latest report of `job`: a progress event while it runs or when it completes, a warning
/// carrying the error when it failed (a cancel is not a failure and carries no warning).
pub fn event_of(job: &Job) -> RenderEvent {
    let id = job.id.to_string();
    let done = job.progress.done.load(Ordering::Relaxed);
    let total = job.progress.total.load(Ordering::Relaxed);
    let eta_ms = job.progress.eta().map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let status = job.progress.status.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let failed = state_of(job) == RenderState::Failed;
    if failed {
        let error = job.progress.error.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
        return RenderEvent { job: id, kind: RenderEventKind::Warning, progress: None, message: error, fallback: None };
    }
    RenderEvent::progress(&id, done, total, eta_ms, &status)
}

fn status_json(s: &crate::Session, job: &Job) -> Value {
    let event = event_of(job);
    json!({
        "job": job.id,
        "label": job.label,
        "state": state_of(job),
        "can_pause": can_pause(s, job),
        "event": event,
    })
}

/// Pause or resume job `id` of `cmd`. Idempotent for a job that can hold; an error for an unknown,
/// finished, cancelling or not pausable job (the client never sees a `paused` that did not happen).
fn set_paused(s: &crate::Session, p: &Value, cmd: &str, paused: bool) -> crate::Result<Value> {
    let id = u64_p(p, "job").ok_or_else(|| bad(cmd, "need `job`"))?;
    let j = s.jobs.iter().find(|j| j.id == id).ok_or_else(|| bad(cmd, "no such job"))?;
    if !s.export_pausable.contains(&id) {
        return Err(bad(cmd, "this job is not written batch by batch and cannot be paused"));
    }
    match state_of(j) {
        RenderState::Completed | RenderState::Failed | RenderState::Cancelled => return Err(bad(cmd, "the job has finished")),
        RenderState::Cancelling => return Err(bad(cmd, "the job is being cancelled")),
        _ => {}
    }
    j.progress.pause.store(paused, Ordering::Relaxed);
    Ok(json!({"job": id, "state": state_of(j)}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "render.status",
            label: "Render Job Status",
            menu: &[],
            shortcut: None,
            params: r#"{"job":id}"#,
            enabled: always,
            run: |s, p| {
                let id = u64_p(p, "job").ok_or_else(|| bad("render.status", "need `job`"))?;
                let j = s.jobs.iter().find(|j| j.id == id).ok_or_else(|| bad("render.status", "no such job"))?;
                Ok(status_json(s, j))
            },
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "render.list",
            label: "List Render Jobs",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: |s, _| Ok(Value::Array(s.jobs.iter().map(|j| status_json(s, j)).collect())),
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "render.cancel",
            label: "Cancel Render Job",
            menu: &[],
            shortcut: None,
            params: r#"{"job":id}"#,
            enabled: always,
            run: |s, p| {
                let id = u64_p(p, "job").ok_or_else(|| bad("render.cancel", "need `job`"))?;
                let j = s.jobs.iter().find(|j| j.id == id).ok_or_else(|| bad("render.cancel", "no such job"))?;
                j.progress.cancel.store(true, Ordering::Relaxed);
                Ok(json!({"job": id, "state": state_of(j)}))
            },
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "render.pause",
            label: "Pause Render Job",
            menu: &[],
            shortcut: None,
            params: r#"{"job":id}"#,
            enabled: always,
            run: |s, p| set_paused(s, p, "render.pause", true),
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "render.resume",
            label: "Resume Render Job",
            menu: &[],
            shortcut: None,
            params: r#"{"job":id}"#,
            enabled: always,
            run: |s, p| set_paused(s, p, "render.resume", false),
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn job(result: Option<std::result::Result<cfa4_export::Report, String>>, cancel: bool) -> Job {
        let progress: Arc<cfa4_export::Progress> = Arc::default();
        progress.cancel.store(cancel, Ordering::Relaxed);
        Job { id: 7, label: "x".into(), progress, result: Arc::new(Mutex::new(result)) }
    }

    #[test]
    fn job_states_follow_the_plans_names() {
        assert_eq!(state_of(&job(None, false)), RenderState::Running);
        assert_eq!(state_of(&job(None, true)), RenderState::Cancelling);
        let held = job(None, false);
        held.progress.pause.store(true, Ordering::Relaxed);
        assert_eq!(state_of(&held), RenderState::Paused);
        // a cancel ends a pause, and a finished job is never shown as paused
        held.progress.cancel.store(true, Ordering::Relaxed);
        assert_eq!(state_of(&held), RenderState::Cancelling);
        let done = job(Some(Err("I/O: x".into())), false);
        done.progress.pause.store(true, Ordering::Relaxed);
        assert_eq!(state_of(&done), RenderState::Failed);
        assert_eq!(state_of(&job(Some(Err(ExportError::Cancelled.to_string())), true)), RenderState::Cancelled);
        assert_eq!(state_of(&job(Some(Err("I/O: disk full".into())), false)), RenderState::Failed);
        // a failure that arrives after a cancel was asked is still a failure
        assert_eq!(state_of(&job(Some(Err("I/O: disk full".into())), true)), RenderState::Failed);
        assert_eq!(
            state_of(&job(
                Some(Ok(cfa4_export::Report { path: String::new(), frames: 0, seconds: 0.0, bytes: 0, render_fps: 0.0, extra_files: Vec::new() })),
                false
            )),
            RenderState::Completed
        );
    }

    #[test]
    fn events_are_consistent_and_a_failure_is_a_warning() {
        let running = job(None, false);
        running.progress.total.store(10, Ordering::Relaxed);
        running.progress.done.store(4, Ordering::Relaxed);
        let e = event_of(&running);
        assert!(e.is_consistent());
        assert_eq!((e.kind, e.progress.map(|p| (p.done, p.total))), (RenderEventKind::Progress, Some((4, 10))));

        let failed = job(Some(Err("I/O: disk full".into())), false);
        *failed.progress.error.lock().unwrap() = Some("I/O: disk full".into());
        let e = event_of(&failed);
        assert!(e.is_consistent());
        assert_eq!((e.kind, e.message.as_str()), (RenderEventKind::Warning, "I/O: disk full"));

        let cancelled = job(Some(Err(ExportError::Cancelled.to_string())), true);
        assert_eq!(event_of(&cancelled).kind, RenderEventKind::Progress, "a cancel is not a warning");
    }
}

/// Through the control channel: a real export is started, followed with `render.status`, listed, and
/// a second one is cancelled; the states are the plan's names and every event is consistent.
#[cfg(test)]
mod command_tests {
    use serde_json::json;

    use crate::Session;

    fn state(s: &mut Session, job: u64) -> serde_json::Value {
        s.execute("render.status", json!({"job": job})).unwrap()
    }

    #[test]
    fn an_export_is_followed_through_render_status_to_completed() {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let dir = std::env::temp_dir().join(format!("cfa4-render-job-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = s
            .execute(
                "file.exportMedia",
                json!({"path": dir.join("a.wav").to_string_lossy(), "format": "wav", "range": "custom", "startSeconds": 0, "endSeconds": 0.25}),
            )
            .unwrap();
        let job = r["job"].as_u64().unwrap();
        let mut last = json!(null);
        for _ in 0..1200 {
            last = state(&mut s, job);
            if last["state"] == "completed" {
                break;
            }
            assert!(matches!(last["state"].as_str(), Some("running")), "{last}");
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert_eq!(last["state"], "completed", "{last}");
        assert_eq!(last["event"]["kind"], "progress", "{last}");
        let listed = s.execute("render.list", json!({})).unwrap();
        assert!(listed.as_array().unwrap().iter().any(|j| j["job"] == job && j["state"] == "completed"), "{listed}");
        assert!(s.execute("render.status", json!({"job": 99_999_u64})).is_err());
        assert!(s.execute("render.status", json!({})).is_err());
        assert!(s.execute("render.cancel", json!({"job": 99_999_u64})).is_err());
    }

    /// C0 exit condition "the renderer through the contract is bit-identical to the golden set, PTS diff 0":
    /// the golden here is the waited export (the existing synchronous path); the same export run as a job and
    /// followed through `render.status` must produce the same bytes, so the job view changes nothing in the
    /// render. Video (MJPEG in MOV) and audio (WAV) over the demo project; synthetic, own material.
    #[test]
    fn a_job_export_is_byte_identical_to_the_waited_export() {
        let dir = std::env::temp_dir().join(format!("cfa4-render-job-golden-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (format, ext) in [("mjpeg", "mov"), ("wav", "wav")] {
            let mut s = Session::default();
            s.execute("file.openDemoProject", json!({})).unwrap();
            let golden = dir.join(format!("golden.{ext}"));
            let viajob = dir.join(format!("job.{ext}"));
            let p = |path: &std::path::Path| json!({"path": path.to_string_lossy(), "format": format, "range": "custom", "startSeconds": 0, "endSeconds": 0.5});
            let mut waited = p(&golden);
            waited["wait"] = json!(true);
            s.execute("file.exportMedia", waited).unwrap();
            let job = s.execute("file.exportMedia", p(&viajob)).unwrap()["job"].as_u64().unwrap();
            let mut last = json!(null);
            for _ in 0..2400 {
                last = state(&mut s, job);
                if last["state"] != "running" {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            assert_eq!(last["state"], "completed", "{format}: {last}");
            let (a, b) = (std::fs::read(&golden).unwrap(), std::fs::read(&viajob).unwrap());
            assert!(!a.is_empty(), "{format}: empty golden");
            assert_eq!(a, b, "{format}: the job export differs from the waited export ({} vs {} bytes)", a.len(), b.len());
        }
    }

    /// D-1: `render.pause` holds a running stepped export between batches (no progress while it is paused,
    /// state `paused`), `render.resume` lets it go on, and the finished file is byte-identical to the one
    /// of an export that was never paused. A job that cannot hold, an unknown or a finished one is an error.
    #[test]
    fn a_paused_render_makes_no_progress_and_resumes_to_the_same_bytes() {
        let dir = std::env::temp_dir().join(format!("cfa4-render-pause-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let params = |name: &str| json!({"path": dir.join(name).to_string_lossy(), "format": "mjpeg", "range": "custom", "startSeconds": 0, "endSeconds": 2.0});
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let mut plain = params("plain.mov");
        plain["wait"] = json!(true);
        s.execute("file.exportMedia", plain).unwrap();

        let job = s.execute("file.exportMedia", params("paused.mov")).unwrap()["job"].as_u64().unwrap();
        let r = s.execute("render.pause", json!({"job": job})).unwrap();
        assert_eq!(r["state"], "paused", "{r}");
        // idempotent
        assert_eq!(s.execute("render.pause", json!({"job": job})).unwrap()["state"], "paused");
        // the export finishes the batch it is in, then holds: the count stops moving and stays put
        let mut last = u64::MAX;
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let now = state(&mut s, job)["event"]["progress"]["done"].as_u64().unwrap_or(0);
            if now == last {
                break;
            }
            last = now;
        }
        let stopped = state(&mut s, job);
        assert_eq!(stopped["state"], "paused", "{stopped}");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let later = state(&mut s, job);
        assert_eq!(later["state"], "paused", "{later}");
        assert_eq!(stopped["event"]["progress"], later["event"]["progress"], "a paused job must not advance");
        let listed = s.execute("render.list", json!({})).unwrap();
        assert!(listed.as_array().unwrap().iter().any(|j| j["job"] == job && j["state"] == "paused"), "{listed}");

        let r = s.execute("render.resume", json!({"job": job})).unwrap();
        assert!(matches!(r["state"].as_str(), Some("running" | "completed")), "{r}");
        let mut end = json!(null);
        for _ in 0..2400 {
            end = state(&mut s, job);
            if end["state"] != "running" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert_eq!(end["state"], "completed", "{end}");
        assert_eq!(std::fs::read(dir.join("plain.mov")).unwrap(), std::fs::read(dir.join("paused.mov")).unwrap(), "a pause must not change the output");

        // a finished job, an unknown one and a missing id are errors, not a fake `paused`
        assert!(s.execute("render.pause", json!({"job": job})).is_err());
        assert!(s.execute("render.resume", json!({"job": job})).is_err());
        assert!(s.execute("render.pause", json!({"job": 99_999_u64})).is_err());
        assert!(s.execute("render.resume", json!({})).is_err());
    }

    /// N-4: the client learns before the click whether a job can be held. A job written in one piece
    /// (WAV) says `can_pause: false` / `pausable: false` and `render.pause` is still an error for it;
    /// a stepped export (MJPEG) says `true` while it runs and while it is paused, and `false` once it
    /// has finished. `render.list` and `jobs.list` agree with `render.status`.
    #[test]
    fn the_pause_ability_is_told_before_the_click() {
        let dir = std::env::temp_dir().join(format!("cfa4-render-can-pause-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let params = |name: &str, format: &str, end: f64| json!({"path": dir.join(name).to_string_lossy(), "format": format, "range": "custom", "startSeconds": 0, "endSeconds": end});
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();

        let wav = s.execute("file.exportMedia", params("a.wav", "wav", 0.25)).unwrap()["job"].as_u64().unwrap();
        let st = state(&mut s, wav);
        assert_eq!(st["can_pause"], false, "{st}");
        let listed = s.execute("jobs.list", json!({})).unwrap();
        let entry = listed.as_array().unwrap().iter().find(|j| j["id"] == wav).unwrap();
        assert_eq!(entry["pausable"], false, "{entry}");
        assert!(s.execute("render.pause", json!({"job": wav})).is_err(), "what is announced as not pausable must also be refused");

        let mov = s.execute("file.exportMedia", params("b.mov", "mjpeg", 2.0)).unwrap()["job"].as_u64().unwrap();
        let st = state(&mut s, mov);
        assert_eq!(st["can_pause"], true, "{st}");
        assert!(s.execute("render.list", json!({})).unwrap().as_array().unwrap().iter().any(|j| j["job"] == mov && j["can_pause"] == true));
        let listed = s.execute("jobs.list", json!({})).unwrap();
        assert_eq!(listed.as_array().unwrap().iter().find(|j| j["id"] == mov).unwrap()["pausable"], true);
        assert_eq!(s.execute("render.pause", json!({"job": mov})).unwrap()["state"], "paused");
        assert_eq!(state(&mut s, mov)["can_pause"], true, "a paused job can be resumed, so the control stays");
        s.execute("render.resume", json!({"job": mov})).unwrap();
        let mut end = json!(null);
        for _ in 0..2400 {
            end = state(&mut s, mov);
            if end["state"] != "running" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert_eq!(end["state"], "completed", "{end}");
        assert_eq!(end["can_pause"], false, "a finished job cannot be held: {end}");
    }

    /// A cancel ends a pause: the job does not stay held forever.
    #[test]
    fn a_cancel_ends_a_pause() {
        let dir = std::env::temp_dir().join(format!("cfa4-render-pause-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let p = json!({"path": dir.join("c.mov").to_string_lossy(), "format": "mjpeg", "range": "custom", "startSeconds": 0, "endSeconds": 2.0});
        let job = s.execute("file.exportMedia", p).unwrap()["job"].as_u64().unwrap();
        s.execute("render.pause", json!({"job": job})).unwrap();
        s.execute("render.cancel", json!({"job": job})).unwrap();
        let mut end = json!(null);
        for _ in 0..400 {
            end = state(&mut s, job);
            if end["state"] == "cancelled" || end["state"] == "completed" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(matches!(end["state"].as_str(), Some("cancelled" | "completed")), "{end}");
    }

    /// A job that is not an export written batch by batch cannot hold, and says so.
    #[test]
    fn a_job_that_cannot_hold_is_refused() {
        let mut s = Session::default();
        s.jobs.push(crate::Job { id: 5, label: "x".into(), progress: Default::default(), result: Default::default() });
        assert!(s.execute("render.pause", json!({"job": 5_u64})).is_err());
        assert!(!s.jobs[0].progress.pause.load(std::sync::atomic::Ordering::Relaxed));
    }
}
