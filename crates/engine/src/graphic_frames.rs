//! OF-3 (CFA4-OPENFILM-CAPABILITY-ADAPTATION-001): `graphics.frameSheet`, one PNG of a graphic's
//! frames at several times, and the layout checks `graphics.checkLegibility` runs at those times.
//! Neither changes the project (the check's markers are `legibility`'s, as before).

use std::path::Path;
use std::sync::atomic::Ordering;

use cfa4_project::graphic::{LayerContent, LayerSpec};
use cfa4_project::{ClipId, ItemId, Project, RollMode, Sequence, TrackItem, TrackKind};
use cfa4_render::{RenderOptions, SourceProvider};
use cfa4_time::{FrameRate, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, has_seq, str_p, u64_p};
use crate::{EngineError, Result, Session};

const CMD: &str = "graphics.frameSheet";
const MAX_FRAMES: usize = 64;
const MAX_SIDE: usize = 8192;
/// Height of the strip under each frame that carries its time.
const LABEL_H: usize = 18;

/// Media time shown by `it` at sequence time `t`.
fn media_time(it: &TrackItem, t: Tick) -> Tick {
    let speed = it.speed.abs();
    let speed = if speed.is_finite() { speed } else { 1.0 };
    Tick(it.source_in.0.saturating_add(((t.0.saturating_sub(it.start.0)) as f64 * speed) as i64))
}

fn end_of(it: &TrackItem, rate: FrameRate) -> Tick {
    Tick((it.start.0.saturating_add(it.duration.0).saturating_sub(rate.frame_duration().0)).max(it.start.0))
}

/// The responsive intro and outro of `it` in sequence time (zero when it has none).
fn intro_outro(it: &TrackItem) -> (Tick, Tick) {
    let speed = it.speed.abs().max(1e-9);
    let scaled = |t: Tick| Tick((t.0.max(0) as f64 / speed) as i64);
    match it.graphic.as_deref() {
        Some(m) if m.has_responsive_time() => (scaled(m.intro), scaled(m.outro)),
        _ => (Tick::ZERO, Tick::ZERO),
    }
}

/// The times a graphic clip is looked at: its start, the end of its intro, its middle, the start
/// of its outro and its last frame, each on a frame, in order, without repeats.
pub(crate) fn sample_times(it: &TrackItem, rate: FrameRate) -> Vec<Tick> {
    let last = end_of(it, rate);
    let (intro, outro) = intro_outro(it);
    let mut times = vec![it.start, Tick(it.start.0.saturating_add(it.duration.0 / 2)), last];
    if intro > Tick::ZERO {
        times.push(Tick(it.start.0.saturating_add(intro.0)));
    }
    if outro > Tick::ZERO {
        times.push(Tick(it.start.0.saturating_add(it.duration.0).saturating_sub(outro.0)));
    }
    let mut times: Vec<Tick> = times.into_iter().map(|t| Tick(rate.snap(t).0.clamp(it.start.0, last.0.max(it.start.0)))).collect();
    times.sort();
    times.dedup();
    times
}

/// One layout problem found by [`layout_findings`].
#[derive(Debug)]
pub(crate) struct Finding {
    pub kind: &'static str,
    pub title: String,
    pub at: Tick,
    pub layer: usize,
    pub uid: u64,
    pub name: String,
    /// The second layer of an overlap.
    pub other: Option<u64>,
}

struct Visible {
    number: usize,
    spec: LayerSpec,
    bounds: [f64; 4],
    /// Keyframed position, scale or anchor (it may slide in).
    moves: bool,
}

fn visible_layers(it: &TrackItem, t: Tick, canvas: (u32, u32), frame: (f64, f64)) -> Vec<Visible> {
    let (cw, ch) = (f64::from(canvas.0.max(1)), f64::from(canvas.1.max(1)));
    cfa4_render::graphic_clip::item_layer_specs(it, media_time(it, t), canvas)
        .into_iter()
        .enumerate()
        .filter_map(|(n, (ei, spec))| {
            if !spec.enabled || spec.transform.opacity <= 0.0 || matches!(spec.content, LayerContent::Group(_) | LayerContent::Camera(_) | LayerContent::Ink(_))
            {
                return None;
            }
            if matches!(&spec.content, LayerContent::Text(tp) if tp.text.trim().is_empty()) {
                return None;
            }
            let b = cfa4_render::graphic_clip::layer_bounds(&spec);
            if !b.iter().all(|v| v.is_finite()) || b[2] <= b[0] || b[3] <= b[1] {
                return None;
            }
            let bounds = [b[0] * frame.0 / cw, b[1] * frame.1 / ch, b[2] * frame.0 / cw, b[3] * frame.1 / ch];
            let moves = it
                .effects
                .get(ei)
                .is_some_and(|e| ["position", "scale", "scale_width", "anchor", "rotation"].iter().any(|k| e.params.get(*k).is_some_and(|p| p.is_animated())));
            Some(Visible { number: n + 1, spec, bounds, moves })
        })
        .collect()
}

fn media_is_missing(s: &Session, project: &Project, item: ItemId) -> bool {
    if project.item(item).is_none() {
        return true;
    }
    // opening the source records why it cannot be read
    let _ = s.media.source_for(project, item, &*s.services);
    s.media.offline_status(item).is_some()
}

fn text_missing_font(spec: &LayerSpec) -> Option<String> {
    let LayerContent::Text(t) = &spec.content else { return None };
    let (style, _) = cfa4_render::graphic_clip::text_styles(t);
    cfa4_text::resolve(&style.family, &style.style).missing.then_some(style.family)
}

/// Layout problems of one graphic clip at [`sample_times`], each reported once, at the first time
/// it shows. A layer is outside the frame only while it has settled: inside the responsive intro
/// and outro, and (without them) at the start and end of an animated layer, sliding is expected.
pub(crate) fn layout_findings(s: &Session, seq: &Sequence, it: &TrackItem, canvas: (u32, u32)) -> Result<Vec<Finding>> {
    let rate = seq.settings.frame_rate;
    let frame = (f64::from(seq.settings.width.max(1)), f64::from(seq.settings.height.max(1)));
    let (intro, outro) = intro_outro(it);
    let settled_from = it.start.0.saturating_add(intro.0);
    let settled_to = it.start.0.saturating_add(it.duration.0).saturating_sub(outro.0);
    let middle = rate.snap(Tick(it.start.0.saturating_add(it.duration.0 / 2)));
    let rolls = it.graphic.as_deref().is_some_and(|m| m.roll.mode != RollMode::Off);
    let responsive = intro > Tick::ZERO || outro > Tick::ZERO;
    let mut out: Vec<Finding> = Vec::new();
    for t in sample_times(it, rate) {
        if cfa4_media::cancel::cancelled() {
            return Err(EngineError::Other("cancelled".into()));
        }
        let layers = visible_layers(it, t, canvas, frame);
        let mut add = |kind: &'static str, title: String, l: &Visible, other: Option<u64>| {
            if !out.iter().any(|f| f.kind == kind && f.layer == l.number && f.other == other) {
                out.push(Finding { kind, title, at: t, layer: l.number, uid: l.spec.uid, name: l.spec.name.clone(), other });
            }
        };
        for (i, l) in layers.iter().enumerate() {
            let b = l.bounds;
            let outside = b[0] < -0.5 || b[1] < -0.5 || b[2] > frame.0 + 0.5 || b[3] > frame.1 + 0.5;
            let settled = if responsive { t.0 >= settled_from && t.0 <= settled_to } else { !l.moves || t == middle };
            // a shape or picture that covers the whole frame is a background with bleed
            let bleed = !matches!(l.spec.content, LayerContent::Text(_)) && b[0] <= 0.5 && b[1] <= 0.5 && b[2] >= frame.0 - 0.5 && b[3] >= frame.1 - 0.5;
            if outside && settled && !rolls && !bleed {
                add("offFrame", "Layer outside the frame".into(), l, None);
            }
            if let LayerContent::Text(tp) = &l.spec.content {
                if tp.box_width > 0.0 && !tp.vertical && cfa4_render::graphic_clip::text_layout(tp).overflow {
                    add("textOverflow", "Text does not fit its box".into(), l, None);
                }
                if let Some(font) = text_missing_font(&l.spec) {
                    add("missingFont", format!("Missing font: {font}"), l, None);
                }
                for o in layers.iter().skip(i + 1).filter(|o| matches!(o.spec.content, LayerContent::Text(_))) {
                    let x = b[2].min(o.bounds[2]) - b[0].max(o.bounds[0]);
                    let y = b[3].min(o.bounds[3]) - b[1].max(o.bounds[1]);
                    if x > 1.0 && y > 1.0 {
                        add("textOverlap", format!("Text overlaps layer {}", o.number), l, Some(o.spec.uid));
                    }
                }
            }
            if let LayerContent::Media(m) = &l.spec.content
                && let Some(item) = m.item
                && media_is_missing(s, &s.project, item)
            {
                add("missingMedia", "Missing media".into(), l, None);
            }
        }
    }
    Ok(out)
}

/// 3×5 glyphs for the time under a frame (digits, `:` and `;`); rows top to bottom, bit 2 left.
fn glyph(c: char) -> Option<[u8; 5]> {
    Some(match c {
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [7, 1, 7, 4, 7],
        '3' => [7, 1, 7, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 1, 1, 1],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        ':' => [0, 2, 0, 2, 0],
        ';' => [0, 2, 0, 2, 4],
        _ => return None,
    })
}

/// The frame `rgba` (`w`×`h`) with a strip below it showing `label`.
fn labelled(rgba: &[u8], w: usize, h: usize, label: &str) -> Vec<u8> {
    const SCALE: usize = 2;
    let mut out = rgba.to_vec();
    out.resize(w.saturating_mul(h.saturating_add(LABEL_H)).saturating_mul(4), 0);
    for px in out.iter_mut().skip(3).step_by(4) {
        *px = 255;
    }
    for (k, c) in label.chars().enumerate() {
        let Some(rows) = glyph(c) else { continue };
        for (y, row) in rows.iter().enumerate() {
            for x in 0..3usize {
                if row & (4 >> x) == 0 {
                    continue;
                }
                for dy in 0..SCALE {
                    for dx in 0..SCALE {
                        let (px, py) = (4 + k * 4 * SCALE + x * SCALE + dx, h + 4 + y * SCALE + dy);
                        if px < w
                            && let Some(p) = out.get_mut((py * w + px) * 4..(py * w + px) * 4 + 3)
                        {
                            p.fill(235);
                        }
                    }
                }
            }
        }
    }
    out
}

/// What to draw: the times, the render scale and the grid.
struct Plan {
    seq: ItemId,
    times: Vec<Tick>,
    scale: f32,
    columns: usize,
    rate: FrameRate,
    path: String,
}

/// Render the frames of `plan` (exactly as the Program monitor renders them at that scale) and
/// write the sheet. `stop` is asked before every frame.
fn draw(
    project: &Project,
    provider: &dyn SourceProvider,
    services: &dyn crate::Services,
    plan: &Plan,
    stop: &dyn Fn() -> bool,
    done: &dyn Fn(u64),
) -> std::result::Result<(u32, u32, u64), String> {
    let _ = cfa4_media::pending::take();
    let mut tiles = Vec::with_capacity(plan.times.len());
    for (i, t) in plan.times.iter().enumerate() {
        if stop() {
            return Err("cancelled".into());
        }
        let opts = RenderOptions { scale: plan.scale, captions: true, ..Default::default() };
        let img = cfa4_render::render_sequence(project, plan.seq, *t, opts, provider);
        let frame = plan.rate.frame_at(*t).max(0);
        let label = cfa4_time::format_timecode_frames(frame, plan.rate, false);
        tiles.push((
            u64::try_from(frame).unwrap_or(0),
            Some(t.seconds() * 1000.0),
            labelled(&img.over_black_rgba8(), img.w, img.h, &label),
            img.w,
            img.h + LABEL_H,
        ));
        done(i as u64 + 1);
    }
    if cfa4_media::pending::take() {
        return Err("a frame is still loading; try again in a moment".into());
    }
    let sheet = cfa4_qc::picture::compose_columns(&tiles, plan.columns).map_err(|e| format!("frame sheet: {e}"))?;
    services.write_file(&plan.path, &sheet.png).map_err(|e| format!("{}: {e}", plan.path))?;
    Ok((sheet.width, sheet.height, sheet.png.len() as u64))
}

fn ticks(v: &Value) -> Option<Tick> {
    v.as_i64().filter(|t| *t >= 0).map(Tick)
}

fn plan(s: &Session, p: &Value) -> Result<Plan> {
    let seq_id = s.state.active_sequence.ok_or(EngineError::NoSequence)?;
    let q = s.project.sequence(seq_id).ok_or(EngineError::NoSequence)?;
    let rate = q.settings.frame_rate;
    let clip = match u64_p(p, "clip") {
        Some(c) => Some(q.find_item(ClipId(c)).map(|(_, it)| it).ok_or_else(|| bad(CMD, "no such clip"))?),
        None => None,
    };
    let range = match p.get("range") {
        None | Some(Value::Null) => clip.map(|it| (it.start, end_of(it, rate))),
        Some(v) => {
            let r = v.as_array().filter(|a| a.len() == 2).and_then(|a| Some((ticks(a.first()?)?, ticks(a.get(1)?)?)));
            let (a, b) = r.filter(|(a, b)| a <= b).ok_or_else(|| bad(CMD, "`range` must be [start, end] in ticks, start first"))?;
            Some((a, b))
        }
    };
    let count = match p.get("count") {
        None | Some(Value::Null) => None,
        Some(v) => {
            Some(v.as_u64().filter(|n| (1..=MAX_FRAMES as u64).contains(n)).ok_or_else(|| bad(CMD, format!("`count` must be 1 to {MAX_FRAMES}")))? as usize)
        }
    };
    let mut times: Vec<Tick> = match p.get("times") {
        None | Some(Value::Null) => {
            let (a, b) = range.ok_or_else(|| bad(CMD, "give `clip`, `range` or `times`"))?;
            match (count, clip) {
                (None, Some(it)) if p.get("range").is_none_or(Value::is_null) => sample_times(it, rate),
                (n, _) => {
                    // evenly spaced, both ends included
                    let n = n.unwrap_or(5) as i128;
                    let step = |i: i128| {
                        if n == 1 { (i128::from(a.0) + i128::from(b.0)) / 2 } else { i128::from(a.0) + (i128::from(b.0) - i128::from(a.0)) * i / (n - 1) }
                    };
                    (0..n).map(|i| Tick(i64::try_from(step(i)).unwrap_or(i64::MAX))).collect()
                }
            }
        }
        Some(v) => {
            let a = v
                .as_array()
                .filter(|a| !a.is_empty() && a.len() <= MAX_FRAMES)
                .ok_or_else(|| bad(CMD, format!("`times` must be 1 to {MAX_FRAMES} times in ticks")))?;
            a.iter().map(|t| ticks(t).ok_or_else(|| bad(CMD, "a time is a whole number of ticks, 0 or more"))).collect::<Result<_>>()?
        }
    };
    for t in &mut times {
        *t = rate.snap(*t);
    }
    times.dedup();
    let columns = match p.get("columns") {
        None | Some(Value::Null) => cfa4_qc::picture::SHEET_COLUMNS,
        Some(v) => v.as_u64().filter(|n| (1..=16).contains(n)).ok_or_else(|| bad(CMD, "`columns` must be 1 to 16"))? as usize,
    };
    let tile = match p.get("tileWidth") {
        None | Some(Value::Null) => 480,
        Some(v) => v.as_u64().filter(|n| (16..=4096).contains(n)).ok_or_else(|| bad(CMD, "`tileWidth` must be 16 to 4096 pixels"))? as usize,
    };
    let scale = (tile as f32 / q.settings.width.max(1) as f32).min(1.0);
    let (tw, th) = cfa4_render::output_size(q, scale);
    // the sheet with the gaps between frames, checked before anything is rendered
    let cols = columns.min(times.len()).max(1);
    let rows = times.len().div_ceil(cols);
    let side = |n: usize, cell: usize| n.saturating_mul(cell.saturating_add(8)).saturating_add(8);
    if side(cols, tw) > MAX_SIDE || side(rows, th + LABEL_H) > MAX_SIDE {
        return Err(bad(CMD, format!("the sheet would be larger than {MAX_SIDE}×{MAX_SIDE}; use fewer frames or a smaller `tileWidth`")));
    }
    let path = match str_p(p, "path").filter(|x| !x.trim().is_empty()) {
        Some(x) => x.to_string(),
        None => {
            let name = clip.map(|it| it.name.clone()).or_else(|| s.project.item(seq_id).map(|i| i.name.clone())).unwrap_or_default();
            crate::export_tools::default_export_dir(s).join(format!("{}.FrameSheet.png", crate::export_tools::file_safe(&name))).to_string_lossy().into_owned()
        }
    };
    if Path::new(&path).extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("png")) {
        return Err(bad(CMD, "`path` must end in .png"));
    }
    Ok(Plan { seq: seq_id, times, scale, columns, rate, path })
}

fn frame_sheet(s: &mut Session, p: &Value) -> Result<Value> {
    let plan = plan(s, p)?;
    let times: Vec<i64> = plan.times.iter().map(|t| t.0).collect();
    let project = s.project.clone();
    let provider = s.media.provider(project.clone(), s.services.clone());
    if !bool_p(p, "background").unwrap_or(false) {
        let (w, h, _) = draw(&project, &provider, &*s.services, &plan, &cfa4_media::cancel::cancelled, &|_| {}).map_err(EngineError::Other)?;
        return Ok(json!({"path": plan.path, "width": w, "height": h, "times": times}));
    }
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0).saturating_add(1);
    let job = crate::Job { id, label: format!("Frame sheet ({} frames)", times.len()), progress: Default::default(), result: Default::default() };
    job.progress.total.store(times.len() as u64, Ordering::Relaxed);
    let (prog, res) = (job.progress.clone(), job.result.clone());
    let services = s.services.clone();
    let path = plan.path.clone();
    let work = move || {
        let t0 = web_time::Instant::now();
        let stop = || prog.cancel.load(Ordering::Relaxed);
        let done = |n: u64| prog.done.store(n, Ordering::Relaxed);
        let r = draw(&project, &provider, &*services, &plan, &stop, &done).map(|(_, _, bytes)| cfa4_export::Report {
            path: plan.path.clone(),
            frames: plan.times.len() as u64,
            seconds: t0.elapsed().as_secs_f64(),
            bytes,
            render_fps: 0.0,
            ..Default::default()
        });
        if let Err(e) = &r {
            *prog.error.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(e.clone());
        }
        prog.finished.store(true, Ordering::Relaxed);
        *res.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r);
    };
    let work = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), work);
    s.jobs.push(job);
    std::thread::Builder::new().name("cfa4-frame-sheet".into()).spawn(work).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(json!({"job": id, "path": path, "times": times}))
}

/// The graphic clips of `q` that are shown, with their canvas.
pub(crate) fn graphic_clips<'a>(project: &'a Project, q: &'a Sequence) -> impl Iterator<Item = (&'a cfa4_project::Shared<TrackItem>, (u32, u32))> {
    q.video_tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && t.enabled)
        .flat_map(|t| t.items.iter())
        .filter(|it| it.enabled && it.duration > Tick::ZERO)
        .filter_map(|it| match project.item(it.item).map(|x| &x.kind) {
            Some(cfa4_project::ItemKind::Graphic { width, height, .. }) => Some((it, (*width, *height))),
            _ => None,
        })
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Export Frame Sheet",
        menu: &[],
        shortcut: None,
        params: r#"{"clip":id?,"range":[ticks,ticks]?,"times":[ticks]?,"count":n? (1-64),"columns":n=4 (1-16),"tileWidth":px=480,"path":str.png?,"background":bool=false}"#,
        enabled: has_seq,
        run: frame_sheet,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
#[path = "graphic_frames_tests.rs"]
mod tests;
