//! The Paint effect's strokes: `paint.*` commands (CFA4-IMAGE-INTELLIGENCE-001 K2, K3). Making
//! strokes follow a track is in [`follow`].
//!
//! Commands address a video clip (`clip`, default: the first selected video clip) and its Paint
//! effect (`effect`: index or `"paint"`, default: the first one; `paint.addStroke` adds the effect
//! when the clip has none). Points and clone positions are in source pixels. One command is one
//! undo step. Out-of-range input is refused, never clamped.

use std::sync::Arc;

use cfa4_project::paint::{
    CLONE_SCALE, CloneSource, CloneTime, MAX_COORD, MAX_DIAMETER, MAX_HEAL_SIDE, MAX_POINTS_PER_STROKE, MAX_STROKES, MAX_TAPER, PAINT_VERSION, PRESSURE_CURVE,
    PaintBrush, PaintData, PaintPoint, PaintRange, PaintStroke, PaintTool, RADIAL_COPIES, Symmetry, SymmetryMode,
};
use cfa4_project::{ClipId, EffectInstance, TrackItem, TrackKind};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, clip_p, has_seq, str_p, u64_p};
use crate::{EngineError, Result, Session};

mod follow;

type Run = fn(&mut Session, &Value) -> Result<Value>;

const EFFECT: &str = "paint";

fn spec(id: &'static str, label: &'static str, params: &'static str, run: Run) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: has_seq, run, journal: true }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let mut out = vec![
        spec(
            "paint.addStroke",
            "Add Paint Stroke",
            r#"{"clip":id?,"effect":index|"paint"?,"tool":"clone"|"heal"|"erase"?,"points":[[x,y,pressure?,ticks?]],"source":[x,y] (clone, heal),"anchor":[x,y]?,"size":px?,"hardness":0..1?,"opacity":0..1?,"flow":0..1?,"spacing":0.01..10?,"pressureSize":bool?,"pressureOpacity":bool?,"pressureCurve":0.1..10?,"smoothing":0..1?,"taperIn":px?,"taperOut":px?,"symmetry":"none"|"horizontal"|"vertical"|"radial"?,"center":[x,y] (symmetry),"copies":2..32 (radial)?,"scale":n?,"rotation":deg?,"mirror":bool?,"frameOffset":n?,"sourceTime":ticks?,"includeStrokes":bool?,"range":"clip"|"frame"|{"start":ticks,"end":ticks}?}"#,
            add,
        ),
        spec("paint.removeStroke", "Remove Paint Stroke", r#"{"clip":id?,"effect":index|"paint"?,"id":n}"#, remove),
        spec(
            "paint.setStroke",
            "Change Paint Stroke",
            r#"{"clip":id?,"effect":index|"paint"?,"id":n,"enabled":bool?,"size":px?,"hardness":0..1?,"opacity":0..1?,"flow":0..1?,"spacing":0.01..10?,"pressureSize":bool?,"pressureOpacity":bool?,"pressureCurve":0.1..10?,"smoothing":0..1?,"taperIn":px?,"taperOut":px?,"symmetry":"none"|"horizontal"|"vertical"|"radial"?,"center":[x,y] (symmetry),"copies":2..32 (radial)?,"range":"clip"|"frame"|{"start":ticks,"end":ticks}?}"#,
            set,
        ),
        spec("paint.clear", "Clear Paint Strokes", r#"{"clip":id?,"effect":index|"paint"?}"#, clear),
        CommandSpec {
            id: "paint.list",
            label: "List Paint Strokes",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id?,"effect":index|"paint"?}"#,
            enabled: has_seq,
            run: list,
            journal: false,
        },
    ];
    out.extend(follow::commands());
    out
}

fn target_clip(s: &Session, p: &Value, cmd: &str) -> Result<ClipId> {
    if p.get("clip").is_some() {
        return clip_p(p, "clip").ok_or_else(|| bad(cmd, "`clip` must be a clip id"));
    }
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    s.state
        .selection
        .iter()
        .copied()
        .find(|c| seq.find_item(*c).and_then(|(t, _)| seq.track(t)).is_some_and(|t| t.kind == TrackKind::Video))
        .ok_or_else(|| bad(cmd, "select a video clip (or pass `clip`)"))
}

/// The index of the addressed Paint effect, `None` when the clip has none and none was named.
fn effect_index(effects: &[EffectInstance], p: &Value, cmd: &str) -> Result<Option<usize>> {
    match p.get("effect") {
        None => Ok(effects.iter().position(|e| e.effect == EFFECT)),
        Some(Value::String(id)) if id == EFFECT => Ok(effects.iter().position(|e| e.effect == EFFECT)),
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|i| effects.get(*i).is_some_and(|e| e.effect == EFFECT))
            .map(Some)
            .ok_or_else(|| bad(cmd, "`effect` must be a Paint effect of the clip")),
    }
}

/// Run `f` on a video clip on an unlocked track, as one undo step. `f` also gets the source time
/// span of the frame at the playhead.
fn edit_clip<R>(s: &mut Session, p: &Value, cmd: &str, label: &str, f: impl FnOnce(&mut TrackItem, PaintRange) -> Result<R>) -> Result<R> {
    let clip = target_clip(s, p, cmd)?;
    let playhead = s.playhead();
    let seq_id = s.state.active_sequence.ok_or(EngineError::NoSequence)?;
    s.edit(label, move |pr, _| {
        let q = pr.sequence_mut(seq_id).ok_or(EngineError::NoSequence)?;
        let frame = q.settings.frame_rate.frame_duration();
        let track = q.find_item(clip).map(|(t, _)| t).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let track = q.track(track).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        if track.kind != TrackKind::Video {
            return Err(bad(cmd, "paint needs a video clip"));
        }
        if track.locked {
            return Err(cfa4_edit::EditError::Locked.into());
        }
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let now = frame_span(it, playhead, frame);
        f(it, now)
    })
}

/// The source time the sequence frame at `t` covers on a clip.
fn frame_span(item: &TrackItem, t: Tick, frame: Tick) -> PaintRange {
    let speed = item.speed.abs();
    let scale = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
    let len = Tick(((frame.0 as f64 * scale).round() as i64).max(1));
    let start = item.effect_time_at(t);
    // played backwards, the next frame reads earlier source times: the span still begins here
    PaintRange { start, end: Tick(start.0.saturating_add(len.0)) }
}

/// Change the strokes of the addressed Paint effect.
fn edit_strokes<R>(s: &mut Session, p: &Value, cmd: &str, label: &str, f: impl FnOnce(&mut PaintData, PaintRange) -> Result<R>) -> Result<R> {
    edit_clip(s, p, cmd, label, |it, now| {
        let i = effect_index(&it.effects, p, cmd)?.ok_or_else(|| bad(cmd, "the clip has no Paint effect"))?;
        let data = it.effects.get_mut(i).and_then(|e| e.paint.as_mut()).ok_or_else(|| bad(cmd, "the Paint effect has no strokes"))?;
        f(Arc::make_mut(data), now)
    })
}

/// A healing stroke is solved as one area, so its extent is limited.
fn heal_fits(points: &[PaintPoint], size: f32, cmd: &str) -> Result<()> {
    let Some([x0, y0, x1, y1]) = bounds(points) else { return Ok(()) };
    let side = (x1 - x0).max(y1 - y0) + size + 2.0;
    if side > MAX_HEAL_SIDE as f32 {
        return Err(bad(cmd, format!("a healing stroke covers at most {MAX_HEAL_SIDE} pixels in either direction")));
    }
    Ok(())
}

/// `[x0, y0, x1, y1]` of the points, source pixels.
fn bounds(points: &[PaintPoint]) -> Option<[f32; 4]> {
    points.iter().filter(|p| p.x.is_finite() && p.y.is_finite()).fold(None, |b, p| {
        let [x0, y0, x1, y1] = b.unwrap_or([p.x, p.y, p.x, p.y]);
        Some([x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)])
    })
}

/// A number of `p` in `lo..=hi`, or `or` when absent.
fn number(p: &Value, k: &str, (lo, hi): (f32, f32), or: f32, cmd: &str) -> Result<f32> {
    match p.get(k) {
        None => Ok(or),
        Some(v) => v
            .as_f64()
            .map(|v| v as f32)
            .filter(|v| v.is_finite() && *v >= lo && *v <= hi)
            .ok_or_else(|| bad(cmd, format!("`{k}` must be a number in {lo}..={hi}"))),
    }
}

fn flag(p: &Value, k: &str, or: bool, cmd: &str) -> Result<bool> {
    match p.get(k) {
        None => Ok(or),
        Some(_) => bool_p(p, k).ok_or_else(|| bad(cmd, format!("`{k}` must be true or false"))),
    }
}

fn brush_of(p: &Value, b: PaintBrush, cmd: &str) -> Result<PaintBrush> {
    Ok(PaintBrush {
        size: number(p, "size", (0.1, MAX_DIAMETER), b.size, cmd)?,
        hardness: number(p, "hardness", (0.0, 1.0), b.hardness, cmd)?,
        opacity: number(p, "opacity", (0.0, 1.0), b.opacity, cmd)?,
        flow: number(p, "flow", (0.0, 1.0), b.flow, cmd)?,
        spacing: number(p, "spacing", (0.01, 10.0), b.spacing, cmd)?,
        pressure_size: flag(p, "pressureSize", b.pressure_size, cmd)?,
        pressure_opacity: flag(p, "pressureOpacity", b.pressure_opacity, cmd)?,
        pressure_curve: number(p, "pressureCurve", PRESSURE_CURVE, b.pressure_curve, cmd)?,
        smoothing: number(p, "smoothing", (0.0, 1.0), b.smoothing, cmd)?,
        taper_in: number(p, "taperIn", (0.0, MAX_TAPER), b.taper_in, cmd)?,
        taper_out: number(p, "taperOut", (0.0, MAX_TAPER), b.taper_out, cmd)?,
    })
}

/// The symmetry after `p`: `or` when `p` does not speak of it. A change of `center` or `copies`
/// alone keeps the mode.
fn symmetry_of(p: &Value, or: Option<Symmetry>, cmd: &str) -> Result<Option<Symmetry>> {
    let copies = match p.get("copies") {
        None => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| (RADIAL_COPIES.0..=RADIAL_COPIES.1).contains(n))
                .ok_or_else(|| bad(cmd, format!("`copies` must be a whole number in {}..={}", RADIAL_COPIES.0, RADIAL_COPIES.1)))?,
        ),
    };
    let center = p.get("center").map(|v| position(v).ok_or_else(|| bad(cmd, "`center` must be [x, y]"))).transpose()?;
    let radial = |copies: Option<u32>| {
        let keep = match or.map(|s| s.mode) {
            Some(SymmetryMode::Radial(n)) => n,
            _ => 6,
        };
        SymmetryMode::Radial(copies.unwrap_or(keep))
    };
    let mode = match p.get("symmetry").map(|v| v.as_str()) {
        None => match or {
            None if center.is_none() && copies.is_none() => return Ok(None),
            None => return Err(bad(cmd, "`center` and `copies` need `symmetry`")),
            Some(Symmetry { mode: SymmetryMode::Radial(_), .. }) => radial(copies),
            Some(s) => s.mode,
        },
        Some(Some("none")) => return Ok(None),
        Some(Some("horizontal")) => SymmetryMode::Horizontal,
        Some(Some("vertical")) => SymmetryMode::Vertical,
        Some(Some("radial")) => radial(copies),
        _ => return Err(bad(cmd, "`symmetry` must be \"none\", \"horizontal\", \"vertical\" or \"radial\"")),
    };
    if copies.is_some() && !matches!(mode, SymmetryMode::Radial(_)) {
        return Err(bad(cmd, "`copies` is for radial symmetry"));
    }
    let center = center.or(or.map(|s| s.center)).ok_or_else(|| bad(cmd, "symmetry needs `center`: [x, y]"))?;
    Ok(Some(Symmetry { center, mode }))
}

fn coord(v: Option<&Value>) -> Option<f32> {
    v?.as_f64().map(|v| v as f32).filter(|v| v.is_finite() && v.abs() <= MAX_COORD)
}

fn position(v: &Value) -> Option<[f32; 2]> {
    let a = v.as_array().filter(|a| a.len() == 2)?;
    Some([coord(a.first())?, coord(a.get(1))?])
}

fn points_of(p: &Value, cmd: &str) -> Result<Vec<PaintPoint>> {
    let a = p.get("points").and_then(Value::as_array).filter(|a| !a.is_empty()).ok_or_else(|| bad(cmd, "`points` must be a non-empty array"))?;
    if a.len() > MAX_POINTS_PER_STROKE {
        return Err(bad(cmd, format!("a stroke has at most {MAX_POINTS_PER_STROKE} points")));
    }
    let point = |v: &Value| {
        let a = v.as_array().filter(|a| (2..=4).contains(&a.len()))?;
        let pressure = match a.get(2) {
            None => 1.0,
            Some(v) => v.as_f64().filter(|v| (0.0..=1.0).contains(v))? as f32,
        };
        let time = match a.get(3) {
            None => Tick::ZERO,
            Some(v) => Tick(v.as_i64().filter(|t| *t >= 0)?),
        };
        Some(PaintPoint { x: coord(a.first())?, y: coord(a.get(1))?, pressure, time })
    };
    a.iter().enumerate().map(|(i, v)| point(v).ok_or_else(|| bad(cmd, format!("bad point {i}: [x, y, pressure?, ticks?]")))).collect()
}

fn range_of(p: &Value, now: PaintRange, or: Option<PaintRange>, cmd: &str) -> Result<Option<PaintRange>> {
    match p.get("range") {
        None => Ok(or),
        Some(Value::String(s)) if s == "clip" => Ok(None),
        Some(Value::String(s)) if s == "frame" => Ok(Some(now)),
        Some(v) => {
            let t = |k: &str| v.get(k).and_then(Value::as_i64).map(Tick);
            match (t("start"), t("end")) {
                (Some(start), Some(end)) if start < end => Ok(Some(PaintRange { start, end })),
                _ => Err(bad(cmd, "`range` must be \"clip\", \"frame\" or {\"start\",\"end\"} with start < end")),
            }
        }
    }
}

fn clone_of(p: &Value, first: PaintPoint, cmd: &str) -> Result<CloneSource> {
    let source = p.get("source").and_then(position).ok_or_else(|| bad(cmd, "a clone stroke needs `source`: [x, y]"))?;
    let anchor = match p.get("anchor") {
        None => [first.x, first.y],
        Some(v) => position(v).ok_or_else(|| bad(cmd, "`anchor` must be [x, y]"))?,
    };
    let time = match (p.get("frameOffset"), p.get("sourceTime")) {
        (None, None) => CloneTime::Same,
        (Some(v), None) => match v.as_i64().and_then(|n| i32::try_from(n).ok()) {
            Some(0) => CloneTime::Same,
            Some(n) => CloneTime::Offset(n),
            None => return Err(bad(cmd, "`frameOffset` must be a whole number of frames")),
        },
        (None, Some(v)) => CloneTime::Frame(Tick(v.as_i64().filter(|t| *t >= 0).ok_or_else(|| bad(cmd, "`sourceTime` must be ticks"))?)),
        _ => return Err(bad(cmd, "give `frameOffset` or `sourceTime`, not both")),
    };
    Ok(CloneSource {
        anchor,
        source,
        scale: number(p, "scale", CLONE_SCALE, 1.0, cmd)?,
        rotation: number(p, "rotation", (-360.0, 360.0), 0.0, cmd)?,
        mirror: flag(p, "mirror", false, cmd)?,
        time,
        include_strokes: flag(p, "includeStrokes", false, cmd)?,
    })
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.addStroke";
    let tool = match p.get("tool").map(|_| str_p(p, "tool")) {
        None | Some(Some("clone")) => PaintTool::Clone,
        Some(Some("erase")) => PaintTool::Erase,
        Some(Some("heal")) => PaintTool::Heal,
        _ => return Err(bad(CMD, "`tool` must be \"clone\", \"heal\" or \"erase\"")),
    };
    let points = points_of(p, CMD)?;
    let first = *points.first().ok_or_else(|| bad(CMD, "`points` is empty"))?;
    let clone = match tool {
        PaintTool::Clone | PaintTool::Heal => Some(clone_of(p, first, CMD)?),
        PaintTool::Erase => None,
    };
    let brush = brush_of(p, PaintBrush::default(), CMD)?;
    let symmetry = symmetry_of(p, None, CMD)?;
    if tool == PaintTool::Heal {
        heal_fits(&points, brush.size, CMD)?;
    }
    let (index, id) = edit_clip(s, p, CMD, "Add Paint Stroke", |it, now| {
        let range = range_of(p, now, None, CMD)?;
        let index = match effect_index(&it.effects, p, CMD)? {
            Some(i) => i,
            None => {
                let def = cfa4_project::find_effect(EFFECT).ok_or_else(|| bad(CMD, "no Paint effect"))?;
                it.effects.push(def.instance());
                it.effects.len() - 1
            }
        };
        let e = it.effects.get_mut(index).ok_or_else(|| bad(CMD, "no such effect"))?;
        let data =
            Arc::make_mut(e.paint.get_or_insert_with(|| Arc::new(PaintData { version: PAINT_VERSION, next_id: 1, strokes: Vec::new(), tracks: Vec::new() })));
        if data.strokes.len() >= MAX_STROKES {
            return Err(bad(CMD, format!("a Paint effect has at most {MAX_STROKES} strokes")));
        }
        let id = data.next_id.max(1);
        data.next_id = id.saturating_add(1);
        data.strokes.push(Arc::new(PaintStroke { id, tool, brush, points, range, clone, enabled: true, symmetry, follow: None }));
        Ok((index, id))
    })?;
    Ok(json!({"effect": index, "id": id}))
}

fn stroke_index(data: &PaintData, p: &Value, cmd: &str) -> Result<usize> {
    let id = u64_p(p, "id").ok_or_else(|| bad(cmd, "need the stroke `id`"))?;
    data.strokes.iter().position(|s| s.id == id).ok_or_else(|| bad(cmd, format!("no stroke {id}")))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.removeStroke";
    edit_strokes(s, p, CMD, "Remove Paint Stroke", |data, _| {
        let i = stroke_index(data, p, CMD)?;
        data.strokes.remove(i);
        follow::drop_unused(data);
        Ok(json!({"strokes": data.strokes.len()}))
    })
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.setStroke";
    edit_strokes(s, p, CMD, "Change Paint Stroke", |data, now| {
        let i = stroke_index(data, p, CMD)?;
        let stroke = data.strokes.get_mut(i).ok_or_else(|| bad(CMD, "no such stroke"))?;
        let brush = brush_of(p, stroke.brush, CMD)?;
        let range = range_of(p, now, stroke.range, CMD)?;
        let enabled = flag(p, "enabled", stroke.enabled, CMD)?;
        let symmetry = symmetry_of(p, stroke.symmetry, CMD)?;
        if stroke.tool == PaintTool::Heal {
            heal_fits(&stroke.points, brush.size, CMD)?;
        }
        let stroke = Arc::make_mut(stroke);
        (stroke.brush, stroke.range, stroke.enabled, stroke.symmetry) = (brush, range, enabled, symmetry);
        Ok(json!({"id": stroke.id}))
    })
}

fn clear(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.clear";
    edit_strokes(s, p, CMD, "Clear Paint Strokes", |data, _| {
        let n = data.strokes.len();
        data.strokes.clear();
        data.tracks.clear();
        Ok(json!({"removed": n}))
    })
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.list";
    let clip = target_clip(s, p, CMD)?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
    let tracks = follow::status(seq, it, p, CMD)?;
    let index = effect_index(&it.effects, p, CMD)?;
    let data = index.and_then(|i| it.effects.get(i)).and_then(|e| e.paint.as_deref());
    let strokes: Vec<Value> = data
        .into_iter()
        .flat_map(|d| &d.strokes)
        .map(|s| json!({"id": s.id, "tool": s.tool, "enabled": s.enabled, "points": s.points.len(), "brush": s.brush, "range": s.range, "clone": s.clone, "symmetry": s.symmetry, "follow": s.follow, "bounds": bounds(&s.points)}))
        .collect();
    Ok(json!({"clip": clip.0, "effect": index, "strokes": strokes, "tracks": tracks}))
}

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;
