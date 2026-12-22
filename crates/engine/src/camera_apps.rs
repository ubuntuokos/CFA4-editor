//! `camera.ctrl.*`, `camera.track.*`, `camera.mark.*` (CFA4-CAMERA-APPS-001).
//!
//! CA5 fills the CAM-TRACK commands. CAM-CTRL and CAM-MARK stay at the CA1 skeleton.
//! Solving delegates to `cfa4-camera-apps`, which calls Camera Core F2/F3.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cfa4_camera_apps::solve::{SolveRequest, apply_outcome, solve};
use cfa4_camera_apps::track::{CalibrationPattern, MotionType, TrackJobState, TrackSolverSettings};
use cfa4_camera_apps::{CA1_NOT_IMPLEMENTED, export_csv, export_json, pgm};
use cfa4_camera_core::{CameraId, GrayImage, TrackRun};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, f64_p, str_p, u64_p};
use crate::{Result, Session};

/// Session-local CAM-TRACK job (not saved with the project).
#[derive(Clone, Default)]
pub struct TrackJobSlot {
    pub cancel: Arc<AtomicBool>,
    pub pending: Arc<Mutex<Option<std::result::Result<cfa4_camera_apps::SolveOutcome, String>>>>,
    pub running: Arc<AtomicBool>,
}

macro_rules! query {
    ($id:literal, $run:expr) => {
        CommandSpec { id: $id, label: $id, menu: &[], shortcut: None, params: "{}", enabled: always, run: $run, journal: false }
    };
}

macro_rules! later {
    ($id:literal) => {
        CommandSpec {
            id: $id,
            label: $id,
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: |_s, _p| Err(bad($id, CA1_NOT_IMPLEMENTED)),
            journal: true,
        }
    };
}

macro_rules! mutate {
    ($id:literal, $params:expr, $run:expr) => {
        CommandSpec { id: $id, label: $id, menu: &[], shortcut: None, params: $params, enabled: always, run: $run, journal: true }
    };
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        later!("camera.ctrl.track.start"),
        later!("camera.ctrl.track.stop"),
        query!("camera.ctrl.track.list", ctrl_track_list),
        later!("camera.ctrl.track.clear"),
        later!("camera.ctrl.script.run"),
        later!("camera.ctrl.script.stop"),
        later!("camera.ctrl.binding.set"),
        query!("camera.ctrl.binding.list", ctrl_binding_list),
        mutate!("camera.track.solve.start", r#"{"input":str?,"motion":str?,"calibration":str?,"wait":bool?}"#, track_start),
        query!("camera.track.solve.status", track_status),
        mutate!("camera.track.solve.stop", "{}", track_stop),
        query!("camera.track.result.get", track_result_get),
        query!("camera.track.result.list", track_result_list),
        mutate!("camera.track.export", r#"{"format":"json"|"csv","path":str?}"#, track_export),
        later!("camera.mark.plan.add"),
        later!("camera.mark.element.add"),
        later!("camera.mark.element.set"),
        later!("camera.mark.element.remove"),
        later!("camera.mark.camera.add"),
        later!("camera.mark.camera.set"),
        query!("camera.mark.viewfinder.preview", mark_viewfinder_preview),
        query!("camera.mark.shot.list", mark_shot_list),
        later!("camera.mark.shot.add"),
        later!("camera.mark.shot.set"),
        later!("camera.mark.shot.remove"),
        later!("camera.mark.checks.run"),
        later!("camera.mark.storyboard.add"),
        later!("camera.mark.export.pdf"),
        later!("camera.mark.export.csv"),
        later!("camera.mark.export.video"),
        later!("camera.mark.import.json"),
    ]
}

fn ctrl_track_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_ctrl;
    section.validate().map_err(|e| bad("camera.ctrl.track.list", e.to_string()))?;
    Ok(json!({ "tracks": section.tracks, "boxes": section.boxes, "source": section.source }))
}

fn ctrl_binding_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_ctrl;
    section.validate().map_err(|e| bad("camera.ctrl.binding.list", e.to_string()))?;
    Ok(json!({ "bindings": section.bindings }))
}

fn parse_motion(s: Option<&str>) -> MotionType {
    match s.unwrap_or("tripod") {
        "handheld" => MotionType::Handheld,
        "path" => MotionType::Path,
        "dolly" => MotionType::Path,
        _ => MotionType::Tripod,
    }
}

fn parse_pattern(s: Option<&str>) -> CalibrationPattern {
    match s.unwrap_or("none") {
        "checkerboard" => CalibrationPattern::Checkerboard,
        "charuco" => CalibrationPattern::Charuco,
        "apriltag" | "april_tag" => CalibrationPattern::AprilTag,
        _ => CalibrationPattern::None,
    }
}

fn solver_from_params(p: &Value, base: &TrackSolverSettings) -> TrackSolverSettings {
    let mut s = base.clone();
    if let Some(n) = u64_p(p, "max_features") {
        s.max_features = n.min(4096) as u32;
    }
    if let Some(n) = u64_p(p, "board_cols") {
        s.board_cols = n as u32;
    }
    if let Some(n) = u64_p(p, "board_rows") {
        s.board_rows = n as u32;
    }
    if let Some(v) = f64_p(p, "square_m") {
        s.square_m = v;
    }
    if let Some(v) = f64_p(p, "tag_size_m") {
        s.tag_size_m = v;
    }
    if let Some(v) = f64_p(p, "fx") {
        s.fx = Some(v);
    }
    if let Some(v) = f64_p(p, "fy") {
        s.fy = Some(v);
    }
    if let Some(v) = f64_p(p, "cx") {
        s.cx = Some(v);
    }
    if let Some(v) = f64_p(p, "cy") {
        s.cy = Some(v);
    }
    s
}

fn raster_to_gray(name: &str, bytes: &[u8]) -> Result<GrayImage> {
    if bytes.starts_with(b"P5") || bytes.starts_with(b"P2") {
        return pgm::decode_pgm(bytes).map_err(|e| bad("camera.track.solve.start", e.to_string()));
    }
    let raster = cfa4_media::still::decode_raster(name, bytes).map_err(|e| bad("camera.track.solve.start", format!("{name}: {e}")))?;
    let w = raster.width as usize;
    let h = raster.height as usize;
    let n = w.checked_mul(h).ok_or_else(|| bad("camera.track.solve.start", "image size overflow"))?;
    if raster.rgba.len() < n.saturating_mul(4) {
        return Err(bad("camera.track.solve.start", "truncated image"));
    }
    let mut luma = Vec::with_capacity(n);
    for i in 0..n {
        let o = i.saturating_mul(4);
        let r = raster.rgba.get(o).copied().unwrap_or(0);
        let g = raster.rgba.get(o + 1).copied().unwrap_or(0);
        let b = raster.rgba.get(o + 2).copied().unwrap_or(0);
        luma.push(((u16::from(r) * 77 + u16::from(g) * 150 + u16::from(b) * 29) / 256) as u8);
    }
    GrayImage::from_luma8(w, h, &luma).map_err(|e| bad("camera.track.solve.start", e.to_string()))
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".pgm")
        || lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".tif")
        || lower.ends_with(".tiff")
        || lower.ends_with(".bmp")
        || lower.ends_with(".webp")
}

fn load_sequence(s: &Session, input: &str) -> Result<Vec<GrayImage>> {
    const C: &str = "camera.track.solve.start";
    if input.trim().is_empty() {
        return Err(bad(C, "missing input clip or sequence"));
    }
    let path = std::path::Path::new(input);
    let mut files: Vec<String> = Vec::new();
    if path.is_dir() {
        let names = s
            .services
            .list_dir(input)
            .unwrap_or_else(|| std::fs::read_dir(input).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()))
            .map_err(|e| bad(C, format!("{input}: {e}")))?;
        let mut names: Vec<String> = names.into_iter().filter(|n| is_image_name(n)).collect();
        names.sort();
        for n in names {
            files.push(path.join(n).to_string_lossy().into_owned());
        }
    } else if let Some(numbered) = cfa4_media::sequence::Numbered::parse(input) {
        let dir = if numbered.dir.is_empty() { "." } else { numbered.dir.trim_end_matches(['/', '\\']) };
        let names = s
            .services
            .list_dir(dir)
            .unwrap_or_else(|| std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()))
            .unwrap_or_default();
        for p in cfa4_media::sequence::sequence_frames(&numbered, &names).into_iter().flatten() {
            files.push(p);
        }
        if files.is_empty() {
            files.push(input.to_string());
        }
    } else {
        files.push(input.to_string());
    }
    if files.is_empty() {
        return Err(bad(C, "empty sequence"));
    }
    if files.len() > cfa4_camera_apps::solve::MAX_SOLVE_FRAMES {
        files.truncate(cfa4_camera_apps::solve::MAX_SOLVE_FRAMES);
    }
    let mut frames = Vec::new();
    for f in files {
        let bytes = s.services.read_file(&f).map_err(|e| bad(C, format!("{f}: {e}")))?;
        frames.push(raster_to_gray(&f, &bytes)?);
    }
    Ok(frames)
}

fn parse_tracks(p: &Value) -> Result<Vec<TrackRun>> {
    const C: &str = "camera.track.solve.start";
    let Some(raw) = p.get("tracks") else {
        return Ok(Vec::new());
    };
    let arr = raw.as_array().ok_or_else(|| bad(C, "tracks must be an array"))?;
    if arr.len() > 4096 {
        return Err(bad(C, "track count exceeds limit"));
    }
    let mut out = Vec::new();
    for (i, item) in arr.iter().enumerate() {
        let track_id = item.get("track_id").and_then(Value::as_u64).unwrap_or(i as u64 + 1);
        let samples_v = item.get("samples").and_then(Value::as_array).ok_or_else(|| bad(C, "track needs samples"))?;
        let mut samples = Vec::new();
        for s in samples_v {
            let frame = s.get("frame").and_then(Value::as_u64).unwrap_or(0) as usize;
            let xy = match s.get("xy") {
                Some(Value::Array(a)) if a.len() >= 2 => {
                    let x = a[0].as_f64().ok_or_else(|| bad(C, "bad track sample"))?;
                    let y = a[1].as_f64().ok_or_else(|| bad(C, "bad track sample"))?;
                    if !x.is_finite() || !y.is_finite() {
                        return Err(bad(C, "non-finite track sample"));
                    }
                    Some((x, y))
                }
                Some(Value::Null) | None => None,
                _ => return Err(bad(C, "bad track sample")),
            };
            samples.push(cfa4_camera_core::TrackSample { frame, xy, confidence: 1.0 });
        }
        out.push(TrackRun {
            track_id,
            method: "supplied".into(),
            samples,
            status: cfa4_camera_core::TrackStatus::Finished,
            confidence: 1.0,
            drift_px_per_frame: 0.0,
            survival: 1.0,
        });
    }
    Ok(out)
}

fn apply_solve(s: &mut Session, outcome: cfa4_camera_apps::SolveOutcome) -> Result<()> {
    s.edit("Camera Track Solve", |proj, _| {
        let mut entity = outcome.entity.clone();
        if entity.id.0 == 0 {
            entity.id = CameraId(proj.alloc_id());
        }
        let id = entity.id;
        proj.camera.cameras.insert(id, entity);
        if proj.camera.active_camera.is_none() {
            proj.camera.active_camera = Some(id);
        }
        let mut section = proj.camera_track.clone();
        apply_outcome(&mut section, &outcome);
        if let Some(result) = section.result.as_mut() {
            result.camera_id = Some(id.0);
        }
        section.validate().map_err(|e| bad("camera.track.solve.start", e.to_string()))?;
        proj.camera_track = section;
        Ok(())
    })
}

/// Apply a finished background solve, if any.
pub fn poll(s: &mut Session) {
    if !s.camera_track_job.running.load(Ordering::Relaxed) {
        return;
    }
    let taken = s.camera_track_job.pending.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(done) = taken else {
        return;
    };
    s.camera_track_job.running.store(false, Ordering::Relaxed);
    match done {
        Ok(outcome) => {
            if apply_solve(s, outcome).is_err() {
                let _ = s.edit("Camera Track Solve", |proj, _| {
                    proj.camera_track.job_state = TrackJobState::Failed;
                    proj.camera_track.job_error = "failed to apply solve".into();
                    Ok(())
                });
            }
        }
        Err(e) => {
            let stopped = e.contains("solve stopped");
            let _ = s.edit("Camera Track Solve", |proj, _| {
                proj.camera_track.job_state = if stopped { TrackJobState::Stopped } else { TrackJobState::Failed };
                proj.camera_track.job_error = e;
                Ok(())
            });
        }
    }
}

fn track_start(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.track.solve.start";
    poll(s);
    if s.camera_track_job.running.load(Ordering::Relaxed) {
        return Err(bad(C, "a solve is already running"));
    }
    let input = str_p(p, "input").unwrap_or(s.project.camera_track.input.as_str()).to_string();
    let motion = parse_motion(str_p(p, "motion"));
    let calibration = parse_pattern(str_p(p, "calibration"));
    let solver = solver_from_params(p, &s.project.camera_track.solver);
    if solver.square_m <= 0.0 || !solver.square_m.is_finite() || solver.tag_size_m <= 0.0 || !solver.tag_size_m.is_finite() {
        return Err(bad(C, "bad calibration parameters"));
    }
    let tracks = parse_tracks(p)?;
    let frames = if tracks.is_empty() { load_sequence(s, &input)? } else { Vec::new() };

    s.edit(C, |proj, _| {
        proj.camera_track.input = input.clone();
        proj.camera_track.motion = motion;
        proj.camera_track.calibration = calibration;
        proj.camera_track.solver = solver.clone();
        proj.camera_track.job_state = TrackJobState::Running;
        proj.camera_track.job_error.clear();
        proj.camera_track.validate().map_err(|e| bad(C, e.to_string()))?;
        Ok(())
    })?;

    let req = SolveRequest { input: input.clone(), motion, calibration, solver, frames, tracks, camera_id: CameraId(0) };
    s.camera_track_job.cancel.store(false, Ordering::Relaxed);
    let wait = bool_p(p, "wait").unwrap_or(true);
    if wait {
        match solve(&req, Some(&s.camera_track_job.cancel)) {
            Ok(outcome) => {
                apply_solve(s, outcome)?;
                Ok(json!({ "state": "done", "result": s.project.camera_track.result_ref }))
            }
            Err(e) => {
                let msg = e.to_string();
                let _ = s.edit(C, |proj, _| {
                    proj.camera_track.job_state = TrackJobState::Failed;
                    proj.camera_track.job_error = msg.clone();
                    Ok(())
                });
                Err(bad(C, msg))
            }
        }
    } else {
        s.camera_track_job.running.store(true, Ordering::Relaxed);
        *s.camera_track_job.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let cancel = s.camera_track_job.cancel.clone();
        let pending = s.camera_track_job.pending.clone();
        let running_flag = s.camera_track_job.running.clone();
        let spawned = std::thread::Builder::new().name("cfa4-cam-track".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| solve(&req, Some(&cancel)).map_err(|e| e.to_string())));
            let stored = match result {
                Ok(v) => v,
                Err(_) => Err("camera track solve panicked".into()),
            };
            *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(stored);
            running_flag.store(true, Ordering::Relaxed);
        });
        if spawned.is_err() {
            s.camera_track_job.running.store(false, Ordering::Relaxed);
            return Err(bad(C, "could not start solve thread"));
        }
        Ok(json!({ "state": "running" }))
    }
}

fn track_status(s: &mut Session, _p: &Value) -> Result<Value> {
    poll(s);
    let section = &s.project.camera_track;
    section.validate().map_err(|e| bad("camera.track.solve.status", e.to_string()))?;
    let state = match section.job_state {
        TrackJobState::Idle => "idle",
        TrackJobState::Running => "running",
        TrackJobState::Done => "done",
        TrackJobState::Failed => "failed",
        TrackJobState::Stopped => "stopped",
    };
    Ok(json!({
        "state": state,
        "input": section.input,
        "motion": section.motion,
        "calibration": section.calibration,
        "error": section.job_error,
        "metrics": section.metrics,
        "result": section.result_ref,
    }))
}

fn track_stop(s: &mut Session, _p: &Value) -> Result<Value> {
    s.camera_track_job.cancel.store(true, Ordering::Relaxed);
    poll(s);
    if s.project.camera_track.job_state == TrackJobState::Running {
        s.edit("camera.track.solve.stop", |proj, _| {
            proj.camera_track.job_state = TrackJobState::Stopped;
            proj.camera_track.job_error = "solve stopped".into();
            Ok(())
        })?;
        s.camera_track_job.running.store(false, Ordering::Relaxed);
    }
    Ok(json!({ "state": "stopped" }))
}

fn track_result_get(s: &mut Session, p: &Value) -> Result<Value> {
    poll(s);
    let section = &s.project.camera_track;
    section.validate().map_err(|e| bad("camera.track.result.get", e.to_string()))?;
    if let Some(want) = str_p(p, "ref")
        && !want.is_empty()
        && want != section.result_ref
    {
        return Ok(json!({ "result": null }));
    }
    match &section.result {
        Some(result) => Ok(json!({ "result": result })),
        None if section.result_ref.is_empty() => Ok(json!({ "result": null })),
        None => Ok(json!({
            "result": {
                "ref": section.result_ref,
                "reprojection_rms": section.reprojection_rms,
                "provenance": section.provenance,
            }
        })),
    }
}

fn track_result_list(s: &mut Session, _p: &Value) -> Result<Value> {
    poll(s);
    let section = &s.project.camera_track;
    section.validate().map_err(|e| bad("camera.track.result.list", e.to_string()))?;
    if section.result_ref.is_empty() {
        return Ok(json!({ "results": [] }));
    }
    Ok(json!({ "results": [{ "ref": section.result_ref, "metrics": section.metrics }] }))
}

fn track_export(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.track.export";
    poll(s);
    let section = &s.project.camera_track;
    section.validate().map_err(|e| bad(C, e.to_string()))?;
    let result = section.result.as_ref().ok_or_else(|| bad(C, "no solve result to export"))?;
    let format = str_p(p, "format").unwrap_or("json");
    let body = match format {
        "csv" => export_csv(result).map_err(|e| bad(C, e.to_string()))?,
        "json" => export_json(result).map_err(|e| bad(C, e.to_string()))?,
        other => return Err(bad(C, format!("unsupported export format {other}; use json or csv"))),
    };
    if let Some(path) = str_p(p, "path")
        && !path.is_empty()
    {
        s.services.write_file(path, body.as_bytes()).map_err(|e| bad(C, e.to_string()))?;
    }
    Ok(json!({ "format": format, "bytes": body.len(), "body": body }))
}

fn mark_shot_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_mark;
    section.validate().map_err(|e| bad("camera.mark.shot.list", e.to_string()))?;
    Ok(json!({ "shots": section.shots, "display_unit": section.display_unit }))
}

fn mark_viewfinder_preview(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_mark;
    section.validate().map_err(|e| bad("camera.mark.viewfinder.preview", e.to_string()))?;
    Ok(json!({ "preview": null, "cameras": section.cameras.len() }))
}
