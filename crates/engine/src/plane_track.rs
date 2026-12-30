//! `tracking.plane` / `tracking.planeResult` (CFA4-CLASSIC-TRACKERS-001, T4): follow a flat
//! surface in a clip's picture and report where its four corners are in every frame.
//!
//! The four corners are given in clip pixels (the clip's source picture) at the playhead (or
//! `time`). A background job follows the plane frame by frame with [`cfa4_render::plane`]: feature
//! points inside the quad are tracked, a homography is fitted to them and the corners move with
//! it. The corner path stays in the session (the last few jobs) and is read with
//! `tracking.planeResult`; writing it into a corner-pin effect is T5. Tracking stops when the
//! plane is lost; what was tracked stays.

use cfa4_geom::Vec2;
use cfa4_project::ClipId;
use cfa4_time::Tick;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, time_p, u64_p};
use crate::masks::target_clip;
use crate::{EngineError, Result, Session};

/// Longest side of the frames the tracker works on (speed; the result is in clip pixels).
const TRACK_MAX_WIDTH: f64 = 960.0;
/// Frames one job follows at most.
const MAX_FRAMES: u64 = 100_000;
/// Jobs whose results the session keeps.
const KEEP_JOBS: usize = 8;

/// One corner position per tracked frame: (media time, corners in clip pixels).
type Path = Vec<(Tick, [Vec2; 4])>;

/// A plane-tracking job and its result.
pub struct PlaneJob {
    pub job: u64,
    pub clip: ClipId,
    path: Arc<Mutex<Path>>,
    progress: Arc<cfa4_export::Progress>,
}

impl PlaneJob {
    /// The corner path so far: (media time, corners in clip pixels), in the order it was found.
    pub(crate) fn moments(&self) -> Vec<(Tick, [Vec2; 4])> {
        lock(&self.path).clone()
    }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "tracking.plane",
            label: "Track Plane",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id?,"corners":[[x,y],[x,y],[x,y],[x,y]]? (default: the middle half of the picture),"time":t?,"direction":"forward"|"backward"?,"frames":n?,"wait":bool?}"#,
            enabled: always,
            run: track,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "tracking.planeResult",
            label: "Plane Track Result",
            menu: &[],
            shortcut: None,
            params: r#"{"job":n}"#,
            enabled: always,
            run: result,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The plane to follow when none is given: the middle half of the picture (clip pixels), upper
/// left, upper right, lower right, lower left.
pub(crate) fn default_corners(size: (u32, u32)) -> [Vec2; 4] {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    [Vec2::new(w * 0.25, h * 0.25), Vec2::new(w * 0.75, h * 0.25), Vec2::new(w * 0.75, h * 0.75), Vec2::new(w * 0.25, h * 0.75)]
}

fn corners_p(p: &Value, size: Option<(u32, u32)>) -> Result<[Vec2; 4]> {
    const C: &str = "tracking.plane";
    if p.get("corners").is_none_or(Value::is_null)
        && let Some(size) = size
    {
        let corners = default_corners(size);
        if !cfa4_render::plane::is_sane(&corners) {
            return Err(bad(C, "the picture is too small to follow a plane in"));
        }
        return Ok(corners);
    }
    let list = p.get("corners").and_then(Value::as_array).filter(|a| a.len() == 4).ok_or_else(|| bad(C, "`corners` is four [x, y] points"))?;
    let mut out = [Vec2::new(0.0, 0.0); 4];
    for (slot, v) in out.iter_mut().zip(list) {
        let xy = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| bad(C, "each corner is [x, y]"))?;
        let (x, y) = (xy[0].as_f64(), xy[1].as_f64());
        match (x, y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => *slot = Vec2::new(x, y),
            _ => return Err(bad(C, "corner coordinates are finite numbers")),
        }
    }
    if !cfa4_render::plane::is_sane(&out) {
        return Err(bad(C, "the corners are not a convex quadrilateral of usable size"));
    }
    Ok(out)
}

fn track(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "tracking.plane";
    let clip = target_clip(s, p)?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(C, "no such clip"))?;
    let it = it.clone();
    if s.plane_tracks.iter().any(|j| j.clip == clip && !j.progress.finished.load(std::sync::atomic::Ordering::Relaxed)) {
        return Err(bad(C, "this clip's plane is already being tracked"));
    }
    let backward = match str_p(p, "direction").unwrap_or("forward") {
        "forward" => false,
        "backward" => true,
        d => return Err(bad(C, format!("direction `{d}`: forward or backward"))),
    };
    let rate = s.project.item(it.item).map(|i| i.frame_rate()).unwrap_or(seq.settings.frame_rate);
    let fd = rate.frame_duration();
    if fd <= Tick::ZERO {
        return Err(bad(C, "the clip has no frame rate"));
    }
    let ph = time_p(s, p, "").unwrap_or(s.playhead());
    let mt0 = it.source_time_at(ph.clamp(it.start, it.end() - Tick(1)));
    let (a, b) = (it.source_time_at(it.start), it.source_time_at(it.end() - Tick(1)));
    let (lo, hi) = (a.min(b), a.max(b));
    let room = if backward { (mt0 - lo).0 / fd.0 } else { (hi - mt0).0 / fd.0 };
    let steps = match p.get("frames") {
        Some(_) => u64_p(p, "frames").ok_or_else(|| bad(C, "`frames` is a count"))?.min(MAX_FRAMES) as i64,
        None => MAX_FRAMES as i64,
    }
    .min(room)
    .max(0) as usize;
    if steps == 0 {
        return Err(bad(C, if backward { "already at the clip's first frame" } else { "already at the clip's last frame" }));
    }
    let src = s.source(it.item).ok_or_else(|| EngineError::Other("the clip has no media to track".into()))?;
    let size = cfa4_render::source_size(&s.project, it.item).ok_or_else(|| bad(C, "the clip has no picture"))?;
    let corners = corners_p(p, Some(size))?;
    let scale = (TRACK_MAX_WIDTH / f64::from(size.0.max(1))).min(1.0) as f32;
    let jid = s.jobs.iter().map(|j| j.id).chain(s.plane_tracks.iter().map(|j| j.job)).max().unwrap_or(0) + 1;
    let label = format!("Track plane ({})", if backward { "backward" } else { "forward" });
    let job = crate::Job { id: jid, label, progress: Default::default(), result: Default::default() };
    job.progress.total.store(steps as u64, std::sync::atomic::Ordering::Relaxed);
    let path: Arc<Mutex<Path>> = Arc::default();
    let (prog, res, out) = (job.progress.clone(), job.result.clone(), path.clone());
    let run = move || {
        use std::sync::atomic::Ordering;
        let t0 = web_time::Instant::now();
        let gray = |t: Tick| -> Option<(cfa4_render::track::Prepared, f64)> {
            let f = src.video_frame(cfa4_media::FrameRequest { time: t, scale }).ok()?;
            let g = cfa4_render::track::Gray::from_rgba8(f.width as usize, f.height as usize, &f.to_rgba8());
            Some((cfa4_render::track::Prepared::new(g), f64::from(f.width) / f64::from(size.0.max(1))))
        };
        let mut err: Option<String> = None;
        let mut done = 0u64;
        match gray(mt0) {
            None => err = Some("can't decode the clip".into()),
            Some((mut prev, k0)) => {
                lock(&out).push((mt0, corners));
                // corners in the analysis frame's pixels
                let mut quad = corners.map(|q| q * k0);
                for step in 1..=steps {
                    if prog.cancel.load(Ordering::Relaxed) {
                        err = Some("stopped".into());
                        break;
                    }
                    let t = if backward { mt0 - Tick(fd.0 * step as i64) } else { mt0 + Tick(fd.0 * step as i64) };
                    let Some((next, k)) = gray(t) else {
                        err = Some(format!("can't decode frame {step}"));
                        break;
                    };
                    let Some(st) = cfa4_render::plane::track_plane(&prev, &next, &quad) else {
                        err = Some(format!("lost the plane after {} frame(s): not enough detail, or its outline is no longer a sane quadrilateral", step - 1));
                        break;
                    };
                    quad = st.corners;
                    // back to clip pixels
                    lock(&out).push((t, st.corners.map(|q| q * (1.0 / k))));
                    done += 1;
                    prog.done.store(done, Ordering::Relaxed);
                    *lock(&prog.status) = format!("Frame {step} of {steps} · {} features", st.inliers);
                    prev = next;
                }
            }
        }
        let secs = t0.elapsed().as_secs_f64();
        let r = match &err {
            Some(e) if e != "stopped" => Err(e.clone()),
            _ => Ok(cfa4_export::Report {
                path: String::new(),
                frames: done,
                seconds: secs,
                bytes: 0,
                render_fps: done as f64 / secs.max(1e-6),
                extra_files: Vec::new(),
            }),
        };
        *lock(&prog.status) = match &err {
            Some(e) => format!("{e} ({done} frame(s) tracked)"),
            None => format!("Tracked {done} frame(s) in {secs:.1}s"),
        };
        prog.finished.store(true, Ordering::Relaxed);
        *lock(&res) = Some(r);
    };
    let run = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), run);
    // keep the last few results; a running job is never dropped
    while s.plane_tracks.len() >= KEEP_JOBS {
        match s.plane_tracks.iter().position(|j| j.progress.finished.load(std::sync::atomic::Ordering::Relaxed)) {
            Some(i) => {
                s.plane_tracks.remove(i);
            }
            None => return Err(bad(C, "too many plane tracks are running")),
        }
    }
    s.plane_tracks.push(PlaneJob { job: jid, clip, path, progress: job.progress.clone() });
    s.jobs.push(job);
    if bool_p(p, "wait").unwrap_or(false) || cfg!(target_arch = "wasm32") {
        run();
    } else {
        crate::background::start(s, jid, crate::background::Need::background(512, 1), "cfa4-plane-track", run)?;
    }
    let st = s.jobs.iter().find(|j| j.id == jid).map(crate::Job::to_json).unwrap_or(Value::Null);
    Ok(json!({"job": jid, "frames": steps, "status": st}))
}

fn result(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "tracking.planeResult";
    let id = u64_p(p, "job").ok_or_else(|| bad(C, "need `job`"))?;
    let j = s.plane_tracks.iter().find(|j| j.job == id).ok_or_else(|| bad(C, format!("no plane track {id} (the session keeps the last {KEEP_JOBS})")))?;
    let frames: Vec<Value> =
        lock(&j.path).iter().map(|(t, c)| json!({"mediaTime": t.0, "corners": c.iter().map(|q| json!([q.x, q.y])).collect::<Vec<_>>()})).collect();
    Ok(json!({"job": id, "clip": j.clip.0, "finished": j.progress.finished.load(std::sync::atomic::Ordering::Relaxed), "frames": frames}))
}
