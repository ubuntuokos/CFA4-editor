//! Frame-by-frame drawing with the Paint effect (CFA4-IMAGE-INTELLIGENCE-001 K4).
//!
//! A *drawing* is the strokes that share one time range; strokes on the whole clip are not
//! drawings. Nothing else is stored, so a drawing exists once it has a stroke. The onion skin is
//! a setting of the Program monitor ([`OnionSkinSettings`]), not of the project's picture.

use std::sync::Arc;

use cfa4_project::paint::{MAX_STROKES, PaintData, PaintRange, PaintStroke};
use cfa4_project::{ClipId, TrackItem};
use cfa4_time::Tick;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, has_seq};
use crate::paint::{edit_clip, effect_index, target_clip};
use crate::{EngineError, Result, Session};

/// Most frames one drawing is held by a command.
pub const MAX_HOLD: u64 = 10_000;
/// Most frames of a clip searched for drawings (over 9 hours at 30 fps).
const MAX_FRAMES: i64 = 1_000_000;

/// The onion skin of the Program monitor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OnionSkinSettings {
    pub enabled: bool,
    /// Earlier and later drawings shown, 0..=5.
    pub before: u8,
    pub after: u8,
    /// Opacity of the nearest drawing, and how much fainter each further one is (0..=1).
    pub strength: f32,
    pub step: f32,
    /// Under the drawing on screen instead of over it.
    pub below: bool,
    /// sRGB.
    pub before_color: [f32; 3],
    pub after_color: [f32; 3],
}

impl Default for OnionSkinSettings {
    fn default() -> Self {
        Self { enabled: false, before: 2, after: 2, strength: 0.6, step: 0.65, below: false, before_color: [1.0, 0.25, 0.2], after_color: [0.2, 0.85, 0.3] }
    }
}

impl OnionSkinSettings {
    /// What the renderer is asked for; `None` while switched off.
    pub fn view(&self) -> Option<cfa4_render::OnionSkin> {
        let linear = |c: [f32; 3]| c.map(cfa4_color::srgb_to_linear);
        self.enabled.then(|| cfa4_render::OnionSkin {
            before: self.before,
            after: self.after,
            before_color: linear(self.before_color),
            after_color: linear(self.after_color),
            strength: self.strength,
            step: self.step,
            below: self.below,
        })
    }
}

fn spec(id: &'static str, label: &'static str, params: &'static str, journal: bool, run: fn(&mut Session, &Value) -> Result<Value>) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: has_seq, run, journal }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    const TARGET: &str = r#"{"clip":id?,"effect":index|"paint"?}"#;
    vec![
        spec("paint.drawings", "List Drawings", TARGET, false, list),
        spec("paint.nextDrawing", "Go to Next Drawing", TARGET, false, |s, p| go(s, p, "paint.nextDrawing", true)),
        spec("paint.previousDrawing", "Go to Previous Drawing", TARGET, false, |s, p| go(s, p, "paint.previousDrawing", false)),
        spec("paint.newDrawing", "New Drawing", TARGET, false, new),
        spec("paint.holdDrawing", "Hold Drawing", r#"{"clip":id?,"effect":index|"paint"?,"frames":1..10000}"#, true, hold),
        spec("paint.copyDrawing", "Duplicate Drawing", r#"{"clip":id?,"effect":index|"paint"?,"frames":1..10000?}"#, true, copy),
        spec("paint.deleteDrawing", "Delete Drawing", TARGET, true, delete),
        CommandSpec {
            id: "paint.onionSkin",
            label: "Onion Skin",
            menu: &[],
            shortcut: None,
            params: r#"{"enabled":bool?,"before":0..5?,"after":0..5?,"strength":0..1?,"step":0..1?,"below":bool?,"beforeColor":[r,g,b]?,"afterColor":[r,g,b]?} (none: switch on/off)"#,
            enabled: always,
            run: onion,
            journal: false,
        },
    ]
}

/// A drawing as the clip shows it.
struct Shown {
    range: PaintRange,
    /// The first sequence frame that shows it, counted from the clip's start, and how many do.
    first: i64,
    frames: i64,
}

fn ranges(data: Option<&PaintData>) -> Vec<PaintRange> {
    let mut out: Vec<PaintRange> = data.into_iter().flat_map(|d| d.strokes.iter().take(MAX_STROKES)).filter_map(|s| s.range).collect();
    out.sort_unstable_by_key(|r| (r.start, r.end));
    out.dedup();
    out
}

/// The range on screen at source time `at`: of those containing it, the one that begins last.
fn current(ranges: &[PaintRange], at: Tick) -> Option<PaintRange> {
    ranges.iter().filter(|r| r.contains(at)).max_by_key(|r| r.start).copied()
}

/// The drawings the clip's frames show, in playing order.
fn shown(it: &TrackItem, ranges: &[PaintRange], frame: Tick) -> Vec<Shown> {
    let count = if frame.0 > 0 { (it.duration.0 / frame.0).clamp(0, MAX_FRAMES) } else { 0 };
    let mut out: Vec<Shown> = Vec::new();
    if ranges.is_empty() {
        return out;
    }
    for f in 0..count {
        let at = it.effect_time_at(Tick(it.start.0.saturating_add(frame.0.saturating_mul(f))));
        let Some(range) = current(ranges, at) else { continue };
        match out.iter_mut().rev().find(|s| s.range == range) {
            Some(s) => s.frames += 1,
            None => out.push(Shown { range, first: f, frames: 1 }),
        }
    }
    out
}

/// The range a new stroke gets in drawing mode: the drawing on screen, or a new one held `hold`
/// frames (`now` is the playhead's frame) that stops where the next drawing begins.
pub(crate) fn drawing_range(data: Option<&PaintData>, now: PaintRange, hold: u64, reversed: bool) -> PaintRange {
    let ranges = ranges(data);
    if let Some(r) = current(&ranges, now.start) {
        return r;
    }
    let len = (now.end.0 - now.start.0).max(1);
    let span = len.saturating_mul(i64::try_from(hold.clamp(1, MAX_HOLD)).unwrap_or(1));
    if reversed {
        // the following frames read earlier source times
        let low = Tick(now.end.0.saturating_sub(span).max(0));
        let floor = ranges.iter().map(|r| r.end).filter(|e| *e <= now.start).max().unwrap_or(low);
        PaintRange { start: low.max(floor), end: now.end }
    } else {
        let high = Tick(now.start.0.saturating_add(span));
        let ceil = ranges.iter().map(|r| r.start).filter(|s| *s > now.start).min().unwrap_or(high);
        PaintRange { start: now.start, end: high.min(ceil) }
    }
}

/// The addressed clip, its frame duration and its drawings.
fn look<'a>(s: &'a Session, p: &Value, cmd: &str) -> Result<(ClipId, &'a TrackItem, Tick, Option<usize>, Vec<PaintRange>)> {
    let clip = target_clip(s, p, cmd)?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
    let index = effect_index(&it.effects, p, cmd)?;
    let data = index.and_then(|i| it.effects.get(i)).and_then(|e| e.paint.as_deref());
    Ok((clip, it, seq.settings.frame_rate.frame_duration(), index, ranges(data)))
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.drawings";
    let (clip, it, frame, index, ranges) = look(s, p, CMD)?;
    let data = index.and_then(|i| it.effects.get(i)).and_then(|e| e.paint.as_deref());
    let at = it.effect_time_at(s.playhead());
    let inside = s.playhead() >= it.start && s.playhead() < it.end();
    let on_screen = current(&ranges, at).filter(|_| inside);
    let here = s.playhead().0.saturating_sub(it.start.0).div_euclid(frame.0.max(1));
    let drawings = shown(it, &ranges, frame);
    let current_index = drawings.iter().position(|d| Some(d.range) == on_screen);
    let list: Vec<Value> = drawings
        .iter()
        .map(|d| {
            let strokes = data.map_or(0, |data| data.strokes.iter().filter(|s| s.range == Some(d.range)).count());
            json!({"start": d.range.start.0, "end": d.range.end.0, "time": it.start.0.saturating_add(frame.0.saturating_mul(d.first)),
                "frame": d.first, "frames": d.frames, "strokes": strokes})
        })
        .collect();
    Ok(
        json!({"clip": clip.0, "effect": index, "drawings": list, "current": current_index, "playheadFrame": here, "clipStart": it.start.0, "frameTicks": frame.0, "clipFrames": it.duration.0 / frame.0.max(1)}),
    )
}

fn go(s: &mut Session, p: &Value, cmd: &str, forward: bool) -> Result<Value> {
    let (_, it, frame, _, ranges) = look(s, p, cmd)?;
    let here = s.playhead().0.saturating_sub(it.start.0).div_euclid(frame.0.max(1));
    let drawings = shown(it, &ranges, frame);
    let found = if forward { drawings.iter().find(|d| d.first > here) } else { drawings.iter().rev().find(|d| d.first < here) };
    let Some(d) = found else { return Ok(json!({"time": s.playhead().0, "moved": false})) };
    let time = it.start.0.saturating_add(frame.0.saturating_mul(d.first));
    s.execute("playhead.set", json!({"time": time}))?;
    Ok(json!({"time": time, "moved": true}))
}

/// Move the playhead to where the next drawing is drawn: the first frame after the one on screen
/// that no longer shows it. A frame with no drawing stays.
fn new(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.newDrawing";
    let (_, it, frame, _, ranges) = look(s, p, CMD)?;
    let end = it.end();
    let mut t = s.playhead().max(it.start);
    if let Some(r) = current(&ranges, it.effect_time_at(t)) {
        let mut steps = 0;
        while t < end && current(&ranges, it.effect_time_at(t)) == Some(r) && steps < MAX_FRAMES {
            t = Tick(t.0.saturating_add(frame.0));
            steps += 1;
        }
    }
    if t >= end {
        return Err(bad(CMD, "the clip has no frame left for a new drawing"));
    }
    s.execute("playhead.set", json!({"time": t.0}))?;
    Ok(json!({"time": t.0}))
}

/// The drawing on screen, for a command that edits it.
fn drawing_of(data: &PaintData, at: Tick, cmd: &str) -> Result<PaintRange> {
    current(&ranges(Some(data)), at).ok_or_else(|| bad(cmd, "there is no drawing on this frame"))
}

/// `frames` sequence frames from where `r` begins on screen, cut where another drawing is.
fn held(ranges: &[PaintRange], r: PaintRange, len: i64, frames: u64, reversed: bool) -> PaintRange {
    let span = len.saturating_mul(i64::try_from(frames).unwrap_or(1));
    let others = ranges.iter().filter(|o| **o != r);
    if reversed {
        let low = Tick(r.end.0.saturating_sub(span).max(0));
        let floor = others.map(|o| o.end).filter(|e| *e <= r.start).max().unwrap_or(low);
        PaintRange { start: low.max(floor), end: r.end }
    } else {
        let high = Tick(r.start.0.saturating_add(span));
        let ceil = others.map(|o| o.start).filter(|s| *s >= r.end).min().unwrap_or(high);
        PaintRange { start: r.start, end: high.min(ceil) }
    }
}

fn frames_p(p: &Value, cmd: &str) -> Result<Option<u64>> {
    p.get("frames")
        .map(|v| v.as_u64().filter(|n| (1..=MAX_HOLD).contains(n)).ok_or_else(|| bad(cmd, format!("`frames` must be a whole number in 1..={MAX_HOLD}"))))
        .transpose()
}

/// Run `f` on the addressed effect's strokes as one undo step.
fn edit<R>(s: &mut Session, p: &Value, cmd: &str, label: &str, f: impl FnOnce(&TrackItem, &mut PaintData, PaintRange) -> Result<R>) -> Result<R> {
    edit_clip(s, p, cmd, label, |it, now| {
        let i = effect_index(&it.effects, p, cmd)?.ok_or_else(|| bad(cmd, "the clip has no Paint effect"))?;
        let mut data = it.effects.get(i).and_then(|e| e.paint.clone()).ok_or_else(|| bad(cmd, "the Paint effect has no strokes"))?;
        let out = f(it, Arc::make_mut(&mut data), now)?;
        if let Some(e) = it.effects.get_mut(i) {
            e.paint = Some(data);
        }
        Ok(out)
    })
}

fn retime(s: &mut PaintStroke, range: PaintRange) {
    s.range = Some(range);
}

fn hold(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.holdDrawing";
    let frames = frames_p(p, CMD)?.ok_or_else(|| bad(CMD, "need `frames`"))?;
    edit(s, p, CMD, "Hold Drawing", |it, data, now| {
        let r = drawing_of(data, now.start, CMD)?;
        let range = held(&ranges(Some(data)), r, now.end.0 - now.start.0, frames, it.reverse);
        for stroke in data.strokes.iter_mut().filter(|s| s.range == Some(r)) {
            retime(Arc::make_mut(stroke), range);
        }
        Ok(json!({"start": range.start.0, "end": range.end.0}))
    })
}

fn copy(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.copyDrawing";
    let frames = frames_p(p, CMD)?;
    let out = edit(s, p, CMD, "Duplicate Drawing", |it, data, now| {
        let r = drawing_of(data, now.start, CMD)?;
        let all = ranges(Some(data));
        let len = (now.end.0 - now.start.0).max(1);
        let span = frames.map_or(r.end.0 - r.start.0, |n| len.saturating_mul(i64::try_from(n).unwrap_or(1)));
        // right after the drawing on screen, in playing order
        let mut range = if it.reverse {
            PaintRange { start: Tick(r.start.0.saturating_sub(span).max(0)), end: r.start }
        } else {
            PaintRange { start: r.end, end: Tick(r.end.0.saturating_add(span)) }
        };
        let wanted = range;
        for o in all.iter().filter(|o| **o != r && o.start < wanted.end && o.end > wanted.start) {
            if it.reverse {
                range.start = range.start.max(o.end);
            } else {
                range.end = range.end.min(o.start);
            }
        }
        if range.end.0.saturating_sub(range.start.0) < len {
            return Err(bad(CMD, "there is no free frame after this drawing"));
        }
        let copies: Vec<Arc<PaintStroke>> = data.strokes.iter().filter(|s| s.range == Some(r)).cloned().collect();
        if data.strokes.len().saturating_add(copies.len()) > MAX_STROKES {
            return Err(bad(CMD, format!("a Paint effect has at most {MAX_STROKES} strokes")));
        }
        for mut stroke in copies {
            let s = Arc::make_mut(&mut stroke);
            s.id = data.next_id.max(1);
            data.next_id = s.id.saturating_add(1);
            retime(s, range);
            data.strokes.push(stroke);
        }
        Ok(range)
    })?;
    // show the copy, if the clip still has its frames
    let (_, it, frame, _, ranges) = look(s, p, CMD)?;
    let time = shown(it, &ranges, frame).iter().find(|d| d.range == out).map(|d| it.start.0.saturating_add(frame.0.saturating_mul(d.first)));
    if let Some(time) = time {
        s.execute("playhead.set", json!({"time": time}))?;
    }
    Ok(json!({"start": out.start.0, "end": out.end.0}))
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.deleteDrawing";
    edit(s, p, CMD, "Delete Drawing", |_, data, now| {
        let r = drawing_of(data, now.start, CMD)?;
        let before = data.strokes.len();
        data.strokes.retain(|s| s.range != Some(r));
        Ok(json!({"removed": before - data.strokes.len()}))
    })
}

fn onion(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.onionSkin";
    let mut o = s.state.onion_skin;
    let count = |k: &str, or: u8| match p.get(k) {
        None => Ok(or),
        Some(v) => v.as_u64().and_then(|n| u8::try_from(n).ok()).filter(|n| *n <= 5).ok_or_else(|| bad(CMD, format!("`{k}` must be a whole number in 0..=5"))),
    };
    let unit = |v: &Value| v.as_f64().filter(|v| (0.0..=1.0).contains(v)).map(|v| v as f32);
    let number = |k: &str, or: f32| match p.get(k) {
        None => Ok(or),
        Some(v) => unit(v).ok_or_else(|| bad(CMD, format!("`{k}` must be a number in 0..=1"))),
    };
    let flag = |k: &str, or: bool| match p.get(k) {
        None => Ok(or),
        Some(v) => v.as_bool().ok_or_else(|| bad(CMD, format!("`{k}` must be true or false"))),
    };
    let color = |k: &str, or: [f32; 3]| match p.get(k) {
        None => Ok(or),
        Some(v) => v
            .as_array()
            .filter(|a| a.len() == 3)
            .and_then(|a| Some([unit(a.first()?)?, unit(a.get(1)?)?, unit(a.get(2)?)?]))
            .ok_or_else(|| bad(CMD, format!("`{k}` must be [r, g, b], each in 0..=1"))),
    };
    let toggle = p.as_object().is_none_or(|m| m.is_empty());
    o.enabled = if toggle { !o.enabled } else { flag("enabled", o.enabled)? };
    o.before = count("before", o.before)?;
    o.after = count("after", o.after)?;
    o.strength = number("strength", o.strength)?;
    o.step = number("step", o.step)?;
    o.below = flag("below", o.below)?;
    o.before_color = color("beforeColor", o.before_color)?;
    o.after_color = color("afterColor", o.after_color)?;
    s.state.onion_skin = o;
    Ok(serde_json::to_value(o).unwrap_or_default())
}

#[cfg(test)]
#[path = "paint_drawing_tests.rs"]
mod tests;
