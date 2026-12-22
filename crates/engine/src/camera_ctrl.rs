//! CAM-CTRL runtime (CFA4-CAMERA-APPS-001 CA2): multi-object tracking on the existing
//! SORT tracker (`cfa4-objtrack`) and the 2D trackers (`track.rs`, `cftrack.rs`,
//! `homography.rs`, template), plus control-output bindings fired in the same frame.

use cfa4_camera_apps::ctrl::{
    CtrlBinding, CtrlBox, CtrlEvent, CtrlTrackState, SyntheticObject, TrackObservation, command_allowed, matching_bindings, validate_binding,
};
use cfa4_geom::{Rect, Vec2};
use cfa4_objtrack::sort::{Detection, Sort, SortConfig};
use cfa4_project::{ItemId, TrackMethod};
use cfa4_render::track::{Gray, Prepared};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::bad;
use crate::{Result, Session};

/// Longest synthetic or clip run (frames).
pub const MAX_CTRL_FRAMES: usize = 10_000;
const MAX_SIDE: usize = 640;

/// Session-only CAM-CTRL runtime (not stored in the project).
#[derive(Clone, Debug, Default)]
pub struct CtrlRuntime {
    pub running: bool,
    pub script_running: bool,
    pub script_source: String,
    pub frame: u64,
    pub fps: f64,
    pub state: CtrlTrackState,
    pub fired: Vec<FiredBinding>,
    pub log: Vec<String>,
}

/// One binding that ran, with the frame it fired on.
#[derive(Clone, Debug, PartialEq)]
pub struct FiredBinding {
    pub frame: u64,
    pub event: String,
    pub track: u64,
    pub command: String,
    pub ok: bool,
}

#[derive(Clone, Copy, Debug)]
enum TrackerKind {
    Points,
    Correlation,
    Template,
}

impl TrackerKind {
    fn parse(name: Option<&str>) -> Result<Self> {
        match name.unwrap_or("points") {
            "points" => Ok(Self::Points),
            "correlation" => Ok(Self::Correlation),
            "template" => Ok(Self::Template),
            other => Err(bad("camera.ctrl.track.start", format!("unknown tracker `{other}`: points, correlation or template"))),
        }
    }
}

fn corners(b: &CtrlBox) -> Vec<Vec2> {
    vec![Vec2::new(b.x, b.y), Vec2::new(b.x + b.w, b.y), Vec2::new(b.x + b.w, b.y + b.h), Vec2::new(b.x, b.y + b.h)]
}

fn bounds(pts: &[Vec2]) -> Option<CtrlBox> {
    if pts.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return None;
    }
    let x0 = pts.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let y0 = pts.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let x1 = pts.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let y1 = pts.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let b = CtrlBox { id: 0, x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    b.is_valid().then_some(b)
}

fn gray_checked(w: usize, h: usize, px: Vec<f32>) -> Option<Gray> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    let n = w.checked_mul(h)?;
    (px.len() == n).then_some(Gray { w, h, px })
}

fn hash(u: f64, v: f64, cell: f64) -> f64 {
    let (iu, iv) = ((u / cell).floor() as i64, (v / cell).floor() as i64);
    let mut x = (iu.wrapping_mul(73_856_093) ^ iv.wrapping_mul(19_349_663)) as u64;
    x ^= x >> 13;
    x = x.wrapping_mul(0x5bd1_e995);
    (x >> 40) as f64 / (1u64 << 24) as f64
}

fn synth_frame(w: usize, h: usize, boxes: &[CtrlBox]) -> Option<Gray> {
    let mut px = vec![0.0f32; w.checked_mul(h)?];
    for y in 0..h {
        for x in 0..w {
            let mut v = 0.25 + 0.1 * hash(x as f64, y as f64, 7.0);
            for b in boxes {
                if b.contains_point(x as f64 + 0.5, y as f64 + 0.5) {
                    let lx = x as f64 - b.x;
                    let ly = y as f64 - b.y;
                    let check = if ((lx as i32 / 3) + (ly as i32 / 3)) % 2 == 0 { 0.85 } else { 0.25 };
                    v = 0.5 * check + 0.5 * hash(lx + 40.0, ly + 20.0, 3.0);
                }
            }
            if let Some(slot) = px.get_mut(y * w + x) {
                *slot = v as f32;
            }
        }
    }
    gray_checked(w, h, px)
}

fn parse_boxes(v: Option<&Value>) -> Result<Vec<CtrlBox>> {
    let Some(v) = v else { return Ok(Vec::new()) };
    let arr = v.as_array().ok_or_else(|| bad("camera.ctrl.track.start", "`boxes` is an array"))?;
    if arr.len() > 64 {
        return Err(bad("camera.ctrl.track.start", "too many boxes"));
    }
    let mut out = Vec::new();
    for (i, item) in arr.iter().enumerate() {
        let b: CtrlBox = serde_json::from_value(item.clone()).map_err(|e| bad("camera.ctrl.track.start", e.to_string()))?;
        if !b.is_valid() {
            return Err(bad("camera.ctrl.track.start", "camera_ctrl box is empty"));
        }
        let mut b = b;
        if b.id == 0 {
            b.id = (i as u64).saturating_add(1);
        }
        out.push(b);
    }
    Ok(out)
}

fn parse_synthetic(p: &Value) -> Result<(usize, usize, Vec<SyntheticObject>)> {
    let syn = p.get("synthetic").unwrap_or(p);
    let w = syn.get("width").and_then(Value::as_u64).unwrap_or(160) as usize;
    let h = syn.get("height").and_then(Value::as_u64).unwrap_or(120) as usize;
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(bad("camera.ctrl.track.start", "synthetic frame size is out of range"));
    }
    let mut objects = Vec::new();
    if let Some(arr) = syn.get("objects").and_then(Value::as_array) {
        if arr.len() > 16 {
            return Err(bad("camera.ctrl.track.start", "too many synthetic objects"));
        }
        for o in arr {
            let x = o.get("x").and_then(Value::as_f64).unwrap_or(40.0);
            let y = o.get("y").and_then(Value::as_f64).unwrap_or(50.0);
            let bw = o.get("w").and_then(Value::as_f64).unwrap_or(24.0);
            let bh = o.get("h").and_then(Value::as_f64).unwrap_or(24.0);
            let vx = o.get("vx").and_then(Value::as_f64).unwrap_or(1.0);
            let vy = o.get("vy").and_then(Value::as_f64).unwrap_or(0.5);
            let gone_at = o.get("gone_at").and_then(Value::as_u64);
            if ![x, y, bw, bh, vx, vy].iter().all(|v| v.is_finite()) || bw <= 0.0 || bh <= 0.0 {
                return Err(bad("camera.ctrl.track.start", "synthetic object is invalid"));
            }
            objects.push(SyntheticObject { x, y, w: bw, h: bh, vx, vy, gone_at });
        }
    }
    if objects.is_empty() {
        objects.push(SyntheticObject { x: 40.0, y: 50.0, w: 24.0, h: 24.0, vx: 1.0, vy: 0.5, gone_at: Some(110) });
    }
    Ok((w, h, objects))
}

fn follow_box(
    kind: TrackerKind,
    prev: &Prepared,
    next: &Prepared,
    bbox: &CtrlBox,
    seeker: &mut Option<cfa4_render::cftrack::Seeker>,
) -> Option<(CtrlBox, f64)> {
    let pts = corners(bbox);
    match kind {
        TrackerKind::Points => {
            let step = cfa4_render::track::track_step(prev, next, &pts, TrackMethod::Position)?;
            let moved: Vec<Vec2> = pts.iter().map(|q| step.transform.apply(*q)).collect();
            // planar fit from the same corners (homography.rs); fall back to the affine box
            let dst = moved.clone();
            let boxed = if let Some(h) = cfa4_render::homography::fit_ls(&pts, &dst) {
                let mapped: Option<Vec<Vec2>> = pts.iter().map(|p| h.apply(*p)).collect();
                mapped.and_then(|m| bounds(&m)).or_else(|| bounds(&moved))
            } else {
                bounds(&moved)
            }?;
            let conf = if step.tracked == 0 { 0.0 } else { step.inliers as f64 / step.tracked as f64 };
            Some((boxed, conf.clamp(0.0, 1.0)))
        }
        TrackerKind::Correlation | TrackerKind::Template => {
            let s = seeker.as_mut()?;
            match s.step(next.base()) {
                cfa4_render::cftrack::Follow::Tracked { transform, confidence, .. } => {
                    let moved: Vec<Vec2> = pts.iter().map(|q| transform.apply(*q)).collect();
                    bounds(&moved).map(|b| (b, f64::from(confidence).clamp(0.0, 1.0)))
                }
                cfa4_render::cftrack::Follow::Coasting { .. } => Some((bbox.clone(), 0.4)),
                cfa4_render::cftrack::Follow::Lost => None,
            }
        }
    }
}

fn make_seeker(kind: TrackerKind, frame: &Gray, bbox: &CtrlBox) -> Option<cfa4_render::cftrack::Seeker> {
    let region = corners(bbox);
    match kind {
        TrackerKind::Points => None,
        TrackerKind::Correlation => cfa4_render::cftrack::CorrTracker::new(frame, &region, false).map(|c| cfa4_render::cftrack::Seeker::correlation(c, 2)),
        TrackerKind::Template => cfa4_render::template::TemplateTracker::new(frame, &region).map(cfa4_render::cftrack::Seeker::template),
    }
}

fn fire_bindings(s: &mut Session, events: &[CtrlEvent]) -> Result<()> {
    let bindings = s.project.camera_ctrl.bindings.clone();
    for event in events {
        for binding in matching_bindings(&bindings, event) {
            let ok = run_bound_command(s, binding).is_ok();
            s.camera_ctrl.fired.push(FiredBinding { frame: event.frame, event: event.kind.clone(), track: event.track, command: binding.command.clone(), ok });
            s.camera_ctrl.log.push(format!("frame {} {} -> {} ({})", event.frame, event.kind, binding.command, if ok { "ok" } else { "error" }));
        }
    }
    Ok(())
}

fn run_bound_command(s: &mut Session, binding: &CtrlBinding) -> Result<Value> {
    if !command_allowed(&binding.command) {
        return Err(bad("camera.ctrl.binding.set", "command is not allowed"));
    }
    // GUI playback ids are recorded; the engine runs playhead / markers / CAM-CTRL queries.
    if binding.command.starts_with("playback.") {
        return Ok(json!({ "queued": binding.command }));
    }
    let params = if binding.params.0.is_empty() { json!({}) } else { json!(binding.params.0) };
    s.execute(&binding.command, params)
}

fn persist_tracks(s: &mut Session, source: String, boxes: Vec<CtrlBox>, tracks: Vec<cfa4_camera_apps::ctrl::CtrlTrack>) -> Result<()> {
    s.edit("CAM-CTRL track", |proj, _| {
        proj.camera_ctrl.source = source;
        proj.camera_ctrl.boxes = boxes;
        proj.camera_ctrl.tracks = tracks;
        proj.camera_ctrl.validate().map_err(|e| bad("camera.ctrl.track.start", e.to_string()))?;
        Ok(())
    })
}

fn observations_from_sort(sort_out: &[cfa4_objtrack::sort::TrackedBox]) -> Vec<TrackObservation> {
    sort_out
        .iter()
        .map(|t| TrackObservation {
            id: t.id,
            bbox: CtrlBox { id: t.id, x: t.bbox.x, y: t.bbox.y, w: t.bbox.w, h: t.bbox.h },
            confidence: f64::from(t.score).clamp(0.0, 1.0),
        })
        .collect()
}

fn detections_from_boxes(boxes: &[(CtrlBox, f64)]) -> Vec<Detection> {
    boxes.iter().filter(|(b, _)| b.is_valid()).map(|(b, c)| Detection { bbox: Rect::new(b.x, b.y, b.w, b.h), score: (*c as f32).clamp(0.0, 1.0) }).collect()
}

/// Start tracking. Synthetic streams run to completion in this call (deterministic, ≤ 1 frame binding latency).
pub fn track_start(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.ctrl.track.start";
    if s.camera_ctrl.running {
        return Err(bad(C, "tracking is already running"));
    }
    s.project.camera_ctrl.validate().map_err(|e| bad(C, e.to_string()))?;

    let source = p.get("source").and_then(Value::as_str).map(str::to_string).filter(|s| !s.is_empty()).unwrap_or_else(|| s.project.camera_ctrl.source.clone());
    if source.is_empty() {
        return Err(bad(C, "missing clip"));
    }

    let mut boxes = parse_boxes(p.get("boxes"))?;
    if boxes.is_empty() {
        boxes = s.project.camera_ctrl.boxes.clone();
    }
    for b in &boxes {
        if !b.is_valid() {
            return Err(bad(C, "camera_ctrl box is empty"));
        }
    }

    let frames = p.get("frames").and_then(Value::as_u64).unwrap_or(120).min(MAX_CTRL_FRAMES as u64) as usize;
    if frames == 0 {
        return Err(bad(C, "`frames` is a count"));
    }
    let fps = p.get("fps").and_then(Value::as_f64).unwrap_or(30.0);
    if !fps.is_finite() || fps <= 0.0 || fps > 240.0 {
        return Err(bad(C, "`fps` is out of range"));
    }
    let tracker = TrackerKind::parse(p.get("tracker").and_then(Value::as_str))?;
    let use_detections = p.get("detections").and_then(Value::as_bool).unwrap_or(false);

    s.camera_ctrl = CtrlRuntime { running: true, fps, ..CtrlRuntime::default() };

    let result = if source == "synthetic" { run_synthetic(s, p, boxes, frames, tracker, use_detections) } else { run_clip(s, &source, boxes, frames, tracker) };

    s.camera_ctrl.running = false;
    result
}

fn run_synthetic(s: &mut Session, p: &Value, mut boxes: Vec<CtrlBox>, frames: usize, tracker: TrackerKind, detections_only: bool) -> Result<Value> {
    const C: &str = "camera.ctrl.track.start";
    let (w, h, objects) = parse_synthetic(p)?;
    if boxes.is_empty() {
        for (i, o) in objects.iter().enumerate() {
            if let Some(b) = o.at_frame(0) {
                boxes.push(CtrlBox { id: (i as u64).saturating_add(1), ..b });
            }
        }
    }
    if boxes.is_empty() {
        return Err(bad(C, "camera_ctrl box is empty"));
    }

    let mut sort = Sort::new(SortConfig { max_age: 2, min_hits: 1, iou_threshold: 0.3 });
    let mut origins: Vec<(u64, (f64, f64))> = Vec::new();
    let mut locked = 0u64;
    let mut present = 0u64;
    let mut errors = Vec::new();
    let mut lost_signaled = false;

    let first_boxes: Vec<CtrlBox> = objects.iter().filter_map(|o| o.at_frame(0)).collect();
    let mut prev_gray = synth_frame(w, h, &first_boxes).ok_or_else(|| bad(C, "can't build the synthetic frame"))?;
    let mut prev = Prepared::new(prev_gray.clone());
    let mut live_boxes = boxes.clone();
    let mut seekers: Vec<Option<cfa4_render::cftrack::Seeker>> = live_boxes.iter().map(|b| make_seeker(tracker, prev.base(), b)).collect();

    for frame in 0..frames {
        let gt: Vec<CtrlBox> = objects.iter().filter_map(|o| o.at_frame(frame as u64)).collect();
        present = present.saturating_add(gt.len() as u64);

        let mut measured: Vec<(CtrlBox, f64)> = Vec::new();
        if frame == 0 || detections_only {
            for b in &gt {
                measured.push((b.clone(), 0.99));
            }
        } else {
            let next_gray = synth_frame(w, h, &gt).ok_or_else(|| bad(C, "can't build the synthetic frame"))?;
            let next = Prepared::new(next_gray.clone());
            for (i, b) in live_boxes.iter().enumerate() {
                if let Some((nb, conf)) = follow_box(tracker, &prev, &next, b, seekers.get_mut(i).unwrap_or(&mut None)) {
                    measured.push((nb, conf));
                }
            }
            prev_gray = next_gray;
            prev = next;
            live_boxes = measured.iter().map(|(b, _)| b.clone()).collect();
        }

        let dets = detections_from_boxes(&measured);
        let tracked = sort.update(&dets);
        let observations = observations_from_sort(&tracked);
        if frame == 0 {
            for o in &observations {
                origins.push((o.id, o.bbox.centre()));
            }
        }
        let zones: Vec<CtrlBox> = s.project.camera_ctrl.bindings.iter().filter_map(|b| b.zone.clone()).collect();
        let mut events = s.camera_ctrl.state.apply_frame(&observations, &zones);
        for (id, origin) in &origins {
            if let Some(ev) = s.camera_ctrl.state.mark_drift(*id, *origin) {
                events.push(ev);
            }
        }
        if events.iter().any(|e| e.kind == "loss") {
            lost_signaled = true;
        }
        s.camera_ctrl.frame = frame as u64;
        fire_bindings(s, &events)?;

        if let (Some(g), Some(t)) = (gt.first(), observations.first()) {
            let (gx, gy) = g.centre();
            let (tx, ty) = t.bbox.centre();
            errors.push(((tx - gx).powi(2) + (ty - gy).powi(2)).sqrt());
            if !t.bbox.is_valid() {
                // counted as unlocked
            } else {
                locked = locked.saturating_add(1);
            }
        }
        let _ = prev_gray;
    }

    persist_tracks(s, "synthetic".into(), boxes, s.camera_ctrl.state.tracks.clone())?;
    let survival = cfa4_camera_apps::ctrl::track_survival(locked, present.max(1));
    let drift = cfa4_camera_apps::ctrl::mean_drift(&errors);
    Ok(json!({
        "source": "synthetic",
        "frames": frames,
        "fps": s.camera_ctrl.fps,
        "tracks": s.camera_ctrl.state.tracks,
        "survival": survival,
        "drift": drift,
        "lost": lost_signaled,
        "fired": fired_json(&s.camera_ctrl.fired),
    }))
}

fn run_clip(s: &mut Session, source: &str, boxes: Vec<CtrlBox>, frames: usize, tracker: TrackerKind) -> Result<Value> {
    const C: &str = "camera.ctrl.track.start";
    if boxes.is_empty() {
        return Err(bad(C, "camera_ctrl box is empty"));
    }
    let item = source.parse::<u64>().map(ItemId).map_err(|_| bad(C, "missing clip"))?;
    let pitem = s.project.item(item).ok_or_else(|| bad(C, "missing clip"))?;
    let fd = pitem.frame_rate().frame_duration();
    if fd <= Tick::ZERO {
        return Err(bad(C, "the item has no frame rate"));
    }
    let src = s.source(item).ok_or_else(|| bad(C, "missing clip"))?;
    let size = cfa4_render::source_size(&s.project, item).ok_or_else(|| bad(C, "the item has no picture"))?;
    let scale = (MAX_SIDE as f64 / f64::from(size.0.max(1))).min(1.0) as f32;

    let gray_at = |t: Tick| -> Option<Gray> {
        let f = src.video_frame(cfa4_media::FrameRequest { time: t, scale }).ok()?;
        let g = Gray::from_rgba8(f.width as usize, f.height as usize, &f.to_rgba8());
        Some(g)
    };

    let mut t = Tick::ZERO;
    let mut prev_g = gray_at(t).ok_or_else(|| bad(C, "can't decode the media"))?;
    let mut prev = Prepared::new(prev_g.clone());
    let mut live = boxes.clone();
    let mut seekers: Vec<Option<cfa4_render::cftrack::Seeker>> = live.iter().map(|b| make_seeker(tracker, prev.base(), b)).collect();
    let mut sort = Sort::new(SortConfig { max_age: 2, min_hits: 1, iou_threshold: 0.3 });
    let mut origins: Vec<(u64, (f64, f64))> = Vec::new();

    // frame 0: seed SORT with the user's boxes
    let seed: Vec<(CtrlBox, f64)> = live.iter().cloned().map(|b| (b, 1.0)).collect();
    let tracked = sort.update(&detections_from_boxes(&seed));
    let observations = observations_from_sort(&tracked);
    for o in &observations {
        origins.push((o.id, o.bbox.centre()));
    }
    let events = s.camera_ctrl.state.apply_frame(&observations, &[]);
    fire_bindings(s, &events)?;

    let steps = frames.saturating_sub(1).min(MAX_CTRL_FRAMES);
    for step in 1..=steps {
        t = Tick(fd.0.saturating_mul(step as i64));
        let Some(next_g) = gray_at(t) else { break };
        let next = Prepared::new(next_g.clone());
        let mut measured = Vec::new();
        for (i, b) in live.iter().enumerate() {
            if let Some(pair) = follow_box(tracker, &prev, &next, b, seekers.get_mut(i).unwrap_or(&mut None)) {
                measured.push(pair);
            }
        }
        live = measured.iter().map(|(b, _)| b.clone()).collect();
        let tracked = sort.update(&detections_from_boxes(&measured));
        let observations = observations_from_sort(&tracked);
        let mut events = s.camera_ctrl.state.apply_frame(&observations, &[]);
        for (id, origin) in &origins {
            if let Some(ev) = s.camera_ctrl.state.mark_drift(*id, *origin) {
                events.push(ev);
            }
        }
        s.camera_ctrl.frame = step as u64;
        fire_bindings(s, &events)?;
        prev_g = next_g;
        prev = next;
        let _ = &prev_g;
    }

    persist_tracks(s, source.to_string(), boxes, s.camera_ctrl.state.tracks.clone())?;
    Ok(json!({
        "source": source,
        "frames": s.camera_ctrl.frame.saturating_add(1),
        "tracks": s.camera_ctrl.state.tracks,
        "fired": fired_json(&s.camera_ctrl.fired),
    }))
}

fn fired_json(fired: &[FiredBinding]) -> Value {
    json!(fired.iter().map(|f| json!({"frame": f.frame, "event": f.event, "track": f.track, "command": f.command, "ok": f.ok})).collect::<Vec<_>>())
}

pub fn track_stop(s: &mut Session, _p: &Value) -> Result<Value> {
    s.camera_ctrl.running = false;
    Ok(json!({ "running": false, "tracks": s.camera_ctrl.state.tracks }))
}

pub fn track_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_ctrl;
    section.validate().map_err(|e| bad("camera.ctrl.track.list", e.to_string()))?;
    let tracks = if s.camera_ctrl.state.tracks.is_empty() { section.tracks.clone() } else { s.camera_ctrl.state.tracks.clone() };
    Ok(json!({
        "tracks": tracks,
        "boxes": section.boxes,
        "source": section.source,
        "running": s.camera_ctrl.running,
        "script": section.script,
        "log": s.camera_ctrl.log,
    }))
}

pub fn track_clear(s: &mut Session, _p: &Value) -> Result<Value> {
    s.camera_ctrl.state = CtrlTrackState::default();
    s.camera_ctrl.fired.clear();
    s.edit("CAM-CTRL clear", |proj, _| {
        proj.camera_ctrl.tracks.clear();
        Ok(())
    })?;
    Ok(json!({ "tracks": [] }))
}

pub fn script_run(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.ctrl.script.run";
    if s.camera_ctrl.script_running {
        return Err(bad(C, "a script is already running"));
    }
    let source = p.get("source").and_then(Value::as_str).unwrap_or("").to_string();
    let path = p.get("path").and_then(Value::as_str).unwrap_or("").to_string();
    if source.is_empty() && path.is_empty() && s.project.camera_ctrl.script.is_empty() {
        return Err(bad(C, "need `source` or a script path"));
    }
    if source.len() > 1_000_000 {
        return Err(bad(C, "script is too large"));
    }
    if !path.is_empty() {
        s.edit("CAM-CTRL script", |proj, _| {
            proj.camera_ctrl.script = path.clone();
            Ok(())
        })?;
    }
    s.camera_ctrl.script_running = true;
    s.camera_ctrl.script_source = source;
    Ok(json!({
        "running": true,
        "sandbox": "qt",
        "allowlist": cfa4_camera_apps::ctrl::CTRL_ALLOWED_COMMANDS,
        "path": s.project.camera_ctrl.script,
    }))
}

pub fn script_stop(s: &mut Session, _p: &Value) -> Result<Value> {
    s.camera_ctrl.script_running = false;
    Ok(json!({ "running": false }))
}

pub fn binding_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.ctrl.binding.set";
    let mut binding: CtrlBinding = serde_json::from_value(p.clone()).map_err(|e| bad(C, e.to_string()))?;
    if binding.event.is_empty() {
        binding.event = p.get("event").and_then(Value::as_str).unwrap_or("").to_string();
    }
    if binding.command.is_empty() {
        binding.command = p.get("command").and_then(Value::as_str).unwrap_or("").to_string();
    }
    validate_binding(&binding).map_err(|e| bad(C, e.to_string()))?;
    let id = s.edit("CAM-CTRL binding", |proj, _| {
        if binding.id == 0 {
            binding.id = proj.alloc_id();
        }
        if let Some(existing) = proj.camera_ctrl.bindings.iter_mut().find(|b| b.id == binding.id) {
            *existing = binding.clone();
        } else {
            proj.camera_ctrl.bindings.push(binding.clone());
        }
        proj.camera_ctrl.validate().map_err(|e| bad(C, e.to_string()))?;
        Ok(binding.id)
    })?;
    Ok(json!({ "id": id, "bindings": s.project.camera_ctrl.bindings }))
}

pub fn binding_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_ctrl;
    section.validate().map_err(|e| bad("camera.ctrl.binding.list", e.to_string()))?;
    Ok(json!({ "bindings": section.bindings }))
}
