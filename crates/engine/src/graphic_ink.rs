//! Drawing layers: `graphics.ink.*` (CFA4-DIGITAL-DRAWING-001 D4).
//!
//! One stroke is one command and one undo step. Points are in graphic canvas pixels (the
//! sequence frame); they are stored in layer pixels, so the drawing moves with its layer.
//! Out-of-range input is refused, never clamped.

use std::sync::Arc;

use cfa4_project::graphic::{INK_LAYER, layer_indices, new_ink_layer};
use cfa4_project::ink::{InkBrush, InkData, InkPoint, InkStroke, MAX_INK_LAYER_POINTS, MAX_INK_POINTS, MAX_INK_STROKES, MAX_INK_WIDTH};
use cfa4_project::{ClipId, EffectInstance};
use cfa4_render::graphic_clip::{item_layer_specs, layer_matrix};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq, u64_p};
use crate::graphics::{is_graphic, layer_effect_index, new_graphic_clip, target_clip};
use crate::{EngineError, Result, Session};

const ADD: &str = "graphics.ink.addStroke";
const REMOVE: &str = "graphics.ink.removeStroke";
/// Canvas coordinates further out than this are refused.
const MAX_CANVAS: f64 = 100_000.0;

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: ADD,
            label: "Add Drawing Stroke",
            menu: &[],
            shortcut: None,
            params: r##"{"clip":id?,"layer":n|name?,"uid":uid?,"points":[[x,y,pressure?]],"color":[r,g,b,a]|"#rrggbb"?,"width":px?,"opacity":0..1?,"pressureWidth":bool?,"pressureOpacity":bool?,"minWidth":0..1?,"seconds":duration of a new clip?}"##,
            enabled: has_seq,
            run: add,
            journal: true,
        },
        CommandSpec {
            id: REMOVE,
            label: "Remove Drawing Stroke",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id?,"layer":n|name?,"uid":uid?,"id":n (default the last stroke)}"#,
            enabled: has_seq,
            run: remove,
            journal: true,
        },
    ]
}

fn number(p: &Value, k: &str, lo: f64, hi: f64, default: f64) -> Result<f64> {
    match p.get(k).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v.as_f64().filter(|v| (lo..=hi).contains(v)).ok_or_else(|| bad(ADD, format!("`{k}` must be {lo} … {hi}"))),
    }
}

fn flag(p: &Value, k: &str, default: bool) -> Result<bool> {
    match p.get(k).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| bad(ADD, format!("`{k}` must be true or false"))),
    }
}

fn color(p: &Value) -> Result<[f32; 4]> {
    let err = || bad(ADD, "`color` must be \"#rrggbb\" or [r,g,b,a] with 0 … 1");
    match p.get("color").filter(|v| !v.is_null()) {
        None => Ok([1.0, 0.0, 0.0, 1.0]),
        Some(Value::String(s)) => {
            let hex = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(err)?;
            let at = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map(|v| f32::from(v) / 255.0);
            Ok([at(0).ok_or_else(err)?, at(2).ok_or_else(err)?, at(4).ok_or_else(err)?, 1.0])
        }
        Some(Value::Array(a)) if a.len() == 3 || a.len() == 4 => {
            let mut c = [1.0f32; 4];
            for (slot, v) in c.iter_mut().zip(a) {
                *slot = v.as_f64().filter(|v| (0.0..=1.0).contains(v)).ok_or_else(err)? as f32;
            }
            Ok(c)
        }
        Some(_) => Err(err()),
    }
}

/// `[[x, y, pressure?], …]` in canvas pixels.
fn points(p: &Value) -> Result<Vec<(f64, f64, Option<f32>)>> {
    let a = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(ADD, "need `points`"))?;
    if a.is_empty() || a.len() > MAX_INK_POINTS {
        return Err(bad(ADD, format!("a stroke has 1 … {MAX_INK_POINTS} points")));
    }
    let err = || bad(ADD, "a point is [x, y] or [x, y, pressure 0 … 1]");
    a.iter()
        .map(|v| {
            let q = v.as_array().filter(|q| q.len() == 2 || q.len() == 3).ok_or_else(err)?;
            let coord = |i: usize| q.get(i).and_then(Value::as_f64).filter(|v| v.abs() <= MAX_CANVAS).ok_or_else(err);
            let pressure = match q.get(2).filter(|v| !v.is_null()) {
                None => None,
                Some(v) => Some(v.as_f64().filter(|v| (0.0..=1.0).contains(v)).ok_or_else(err)? as f32),
            };
            Ok((coord(0)?, coord(1)?, pressure))
        })
        .collect()
}

/// The drawing layer a new stroke goes to: the one `layer` / `uid` names, else the selected
/// layer when it is a drawing, else the frontmost drawing (`None` = there is none yet).
fn ink_effect(s: &Session, clip: ClipId, p: &Value, cmd: &str) -> Result<Option<usize>> {
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(cmd, "no such clip"))?;
    let is_ink = |i: usize| it.effects.get(i).is_some_and(|e| e.effect == INK_LAYER);
    let named = ["layer", "uid"].iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null()));
    if named {
        let (_, e) = layer_effect_index(s, clip, p)?;
        return is_ink(e).then_some(Some(e)).ok_or_else(|| bad(cmd, "not a drawing layer"));
    }
    let idx = layer_indices(&it.effects);
    let selected = s.state.graphic_layers.first().and_then(|&l| idx.get(l)).copied().filter(|&e| is_ink(e));
    Ok(selected.or_else(|| idx.iter().rev().copied().find(|&e| is_ink(e))))
}

/// The canvas → layer map of the layer at `effect` of `clip` at the playhead, with the factor a
/// canvas length is scaled by.
fn to_layer(s: &Session, clip: ClipId, effect: usize) -> Result<(cfa4_geom::Affine, f64, Tick)> {
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(ADD, "no such clip"))?;
    let t = s.playhead();
    let canvas = (seq.settings.width, seq.settings.height);
    let spec = item_layer_specs(it, it.effect_time_at(t), canvas)
        .into_iter()
        .find(|(i, _)| *i == effect)
        .map(|(_, s)| s)
        .ok_or_else(|| bad(ADD, "the drawing layer cannot be shown here"))?;
    let inv = layer_matrix(&spec).inverse().ok_or_else(|| bad(ADD, "the drawing layer has no size (scale 0)"))?;
    let scale = (inv.a * inv.d - inv.b * inv.c).abs().sqrt();
    Ok((inv, scale, Tick(t.0.saturating_sub(it.start.0).max(0))))
}

fn push(data: &mut InkData, mut stroke: InkStroke) -> Result<u64> {
    let total: usize = data.strokes.iter().map(|s| s.points.len()).sum();
    if data.strokes.len() >= MAX_INK_STROKES || total.saturating_add(stroke.points.len()) > MAX_INK_LAYER_POINTS {
        return Err(bad(ADD, "this drawing layer is full: start a new one"));
    }
    stroke.id = data.next_id.max(1);
    data.next_id = stroke.id.saturating_add(1);
    let id = stroke.id;
    data.strokes.push(stroke);
    Ok(id)
}

fn ink_of(e: &mut EffectInstance) -> &mut InkData {
    Arc::make_mut(e.layer.get_or_insert_with(Default::default).ink.get_or_insert_with(Default::default))
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    let canvas_points = points(p)?;
    let color = color(p)?;
    let width = number(p, "width", 0.5, f64::from(MAX_INK_WIDTH), 8.0)?;
    let opacity = number(p, "opacity", 0.0, 1.0, 1.0)? as f32;
    let min_width = number(p, "minWidth", 0.0, 1.0, 0.2)? as f32;
    let pressure_width = flag(p, "pressureWidth", true)?;
    let pressure_opacity = flag(p, "pressureOpacity", false)?;
    let (w, h) = {
        let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
        (f64::from(q.settings.width), f64::from(q.settings.height))
    };
    let stroke = |points: Vec<InkPoint>, width: f64, start: Tick| InkStroke {
        id: 0,
        brush: InkBrush::Round,
        color,
        width: (width as f32).clamp(0.1, MAX_INK_WIDTH),
        opacity,
        pressure_width,
        pressure_opacity,
        min_width,
        start,
        points,
    };
    // only a graphic clip under the playhead can be drawn on; a named one must be there
    let playhead = s.playhead();
    let named_clip = u64_p(p, "clip").is_some();
    // without `clip`, the selected graphic clip: its Motion is what `canvasTarget` of
    // `program.overlay` maps the pointer through
    let wanted =
        if named_clip { target_clip(s, p) } else { s.state.selection.iter().copied().find(|c| s.active_sequence().is_some_and(|q| is_graphic(s, q, *c))) };
    let clip = wanted.filter(|c| s.active_sequence().and_then(|q| q.find_item(*c)).is_some_and(|(_, it)| it.range().contains(playhead)));
    let Some(clip) = clip else {
        if named_clip {
            return Err(bad(ADD, "no graphic clip with that id under the playhead"));
        }
        let centre = cfa4_geom::Vec2::new(w / 2.0, h / 2.0);
        let mut layer = new_ink_layer(centre);
        let pts = canvas_points.iter().map(|&(x, y, pr)| InkPoint { x: (x - centre.x) as f32, y: (y - centre.y) as f32, p: pr }).collect();
        let id = push(ink_of(&mut layer), stroke(pts, width, Tick::ZERO))?;
        let clip = new_graphic_clip(s, ADD, layer, "Drawing", p)?;
        return Ok(json!({"clip": clip.0, "layer": 0, "id": id}));
    };
    let target = ink_effect(s, clip, p, ADD)?;
    let centre = cfa4_geom::Vec2::new(w / 2.0, h / 2.0);
    // a new layer sits at the canvas centre, so its layer pixels are canvas pixels about it
    let (inv, scale, start) = match target {
        Some(e) => to_layer(s, clip, e)?,
        None => {
            let t = s.active_sequence().and_then(|q| q.find_item(clip)).map_or(0, |(_, it)| playhead.0.saturating_sub(it.start.0).max(0));
            (cfa4_geom::Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: -centre.x, f: -centre.y }, 1.0, Tick(t))
        }
    };
    let pts = canvas_points
        .iter()
        .map(|&(x, y, pr)| {
            let q = inv.apply(cfa4_geom::Vec2::new(x, y));
            InkPoint { x: q.x as f32, y: q.y as f32, p: pr }
        })
        .collect();
    let new_stroke = stroke(pts, width * scale, start);
    s.edit_sequence("Add Drawing Stroke", |q, _, st| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let e = match target {
            Some(e) => e,
            None => {
                let mut layer = new_ink_layer(centre);
                let pos = layer_indices(&it.effects).last().map_or(it.effects.len(), |l| l + 1);
                layer.layer.get_or_insert_with(Default::default).uid = crate::layer_ids::next_uid(&it.effects);
                it.effects.insert(pos, layer);
                pos
            }
        };
        let effect = it.effects.get_mut(e).ok_or_else(|| bad(ADD, "no such layer"))?;
        let id = push(ink_of(effect), new_stroke)?;
        let layer = layer_indices(&it.effects).iter().position(|&i| i == e).unwrap_or(0);
        st.selection = vec![clip];
        st.graphic_layers = vec![layer];
        Ok(json!({"clip": clip.0, "layer": layer, "id": id}))
    })
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    let clip = target_clip(s, p).ok_or_else(|| bad(REMOVE, "no graphic clip"))?;
    let e = ink_effect(s, clip, p, REMOVE)?.ok_or_else(|| bad(REMOVE, "the graphic has no drawing"))?;
    let id = match p.get("id").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_u64().ok_or_else(|| bad(REMOVE, "`id` must be a stroke number"))?),
    };
    s.edit_sequence("Remove Drawing Stroke", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let effect = it.effects.get_mut(e).ok_or_else(|| bad(REMOVE, "no such layer"))?;
        let data = ink_of(effect);
        let at = match id {
            Some(id) => data.strokes.iter().position(|s| s.id == id),
            None => data.strokes.len().checked_sub(1),
        }
        .ok_or_else(|| bad(REMOVE, "no such stroke"))?;
        let gone = data.strokes.remove(at).id;
        Ok(json!({"clip": clip.0, "id": gone}))
    })
}
