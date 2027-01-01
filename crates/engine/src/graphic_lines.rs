//! `graphics.newLine`, `graphics.connect` and `graphics.disconnect`: lines, arrows and
//! connectors (CFA4-EXPLAINER-VIDEO-001 EX-1). The geometry is in [`cfa4_render::line`].
//!
//! Every point given and reported here is in graphic canvas pixels; the layer stores its points
//! relative to its Position.

use cfa4_geom::Vec2;
use cfa4_project::graphic::{self, LINE_CAP_OPTS, LINE_MAX_POINTS, LINE_ROUTE_OPTS, LayerContent, LayerSpec, SHAPE_LINE, new_shape_layer};
use cfa4_project::graphic_design::{Connector, LINE_SIDE_OPTS, LineEnd};
use cfa4_project::gtemplate::layer_uid;
use cfa4_project::{ClipId, ItemKind, ParamValue, TrackItem};
use cfa4_render::graphic_clip::{item_layer_specs, layer_matrix};
use cfa4_render::line::{connectable, line_points};
use cfa4_time::Tick;
use serde_json::Value;

use crate::commands::{CommandSpec, bad, f64_p, has_seq, str_p, u64_p};
use crate::graphics::{add_layer, created, has_graphic, is_graphic, layer_effect_index, new_graphic_clip, ref_p, target_clip};
use crate::{Result, Session};

const NEW: &str = "graphics.newLine";
const CONNECT: &str = "graphics.connect";
const DISCONNECT: &str = "graphics.disconnect";
/// Canvas coordinates further out than this are refused.
const LIMIT: f64 = 1.0e6;

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: NEW,
            label: "Line",
            menu: &["Graphics and Titles", "New Layer"],
            shortcut: None,
            params: r#"{"points":[[x,y],…]? (canvas px, 2…64),"width":px=8,"startCap":"none|arrow|circle","endCap":"none|arrow|circle","route":"straight|elbow","from":uid?,"to":uid?,"fromSide":"auto|left|top|right|bottom","toSide":…,"clip":id? (add to this graphic),"ref":str?,"seconds":f64=5,"track":index?,"time":ticks?}"#,
            enabled: has_seq,
            run: new_line,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: CONNECT,
            label: "Connect Line",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id?,"layer":n?|"uid":uid? (the line),"from":uid?,"to":uid?,"fromSide":"auto|left|top|right|bottom","toSide":…}"#,
            enabled: has_graphic,
            run: connect,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: DISCONNECT,
            label: "Disconnect Line",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id?,"layer":n?|"uid":uid? (the line),"end":"start|end|both"="both","point":[x,y]? (canvas px: move that end there)}"#,
            enabled: has_graphic,
            run: disconnect,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

fn point(cmd: &str, v: &Value) -> Result<Vec2> {
    let x = v.get(0).and_then(Value::as_f64);
    let y = v.get(1).and_then(Value::as_f64);
    match (x, y) {
        (Some(x), Some(y)) if x.abs() <= LIMIT && y.abs() <= LIMIT => Ok(Vec2::new(x, y)),
        _ => Err(bad(cmd, "a point is [x, y] with finite coordinates")),
    }
}

fn choice(cmd: &str, p: &Value, key: &str, opts: &[&str]) -> Result<Option<u32>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let name = v.as_str().ok_or_else(|| bad(cmd, format!("`{key}` must be a name")))?;
    opts.iter().position(|o| o.eq_ignore_ascii_case(name)).map(|i| Some(i as u32)).ok_or_else(|| bad(cmd, format!("unknown `{key}` `{name}`")))
}

/// The tie `key` (`from` / `to`) asks for, if it names one.
fn tie(cmd: &str, p: &Value, key: &str, side_key: &str) -> Result<Option<LineEnd>> {
    let side = choice(cmd, p, side_key, LINE_SIDE_OPTS)?;
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(_) => {
            let uid = u64_p(p, key).filter(|u| *u != 0).ok_or_else(|| bad(cmd, format!("`{key}` is a layer uid")))?;
            Ok(Some(LineEnd { uid, side: side.unwrap_or(0) }))
        }
    }
}

fn canvas(s: &Session, it: &TrackItem) -> (u32, u32) {
    match s.project.item(it.item).map(|p| &p.kind) {
        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
        _ => s.active_sequence().map_or((1920, 1080), |q| (q.settings.width, q.settings.height)),
    }
}

/// The graphic clip's layers as drawn at the playhead, with the media time edits are written at.
fn shown(s: &Session, cmd: &str, clip: ClipId) -> Result<(Vec<(usize, LayerSpec)>, Tick)> {
    let seq = s.active_sequence().ok_or_else(|| bad(cmd, "no sequence"))?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(cmd, "no such clip"))?;
    let at = s.playhead().clamp(it.start, (it.end() - Tick(1)).max(it.start));
    Ok((item_layer_specs(it, it.effect_time_at(at), canvas(s, it)), it.source_time_at(at)))
}

/// Refuse a tie to a layer that is not there, has no box, or is a line.
fn check_targets(cmd: &str, specs: &[(usize, LayerSpec)], ties: &Connector) -> Result<()> {
    for end in [ties.from, ties.to].into_iter().flatten() {
        if !specs.iter().any(|(_, s)| s.uid == end.uid && connectable(s)) {
            return Err(bad(cmd, format!("uid {} is not a text, shape or media layer of this graphic", end.uid)));
        }
    }
    Ok(())
}

fn new_line(s: &mut Session, p: &Value) -> Result<Value> {
    let (w, h) = s.active_sequence().map(|q| (f64::from(q.settings.width), f64::from(q.settings.height))).unwrap_or((1920.0, 1080.0));
    let pts: Vec<Vec2> = match p.get("points").filter(|v| !v.is_null()) {
        None => vec![Vec2::new(w / 2.0 - w / 6.0, h / 2.0), Vec2::new(w / 2.0 + w / 6.0, h / 2.0)],
        Some(v) => {
            let a = v.as_array().filter(|a| (2..=LINE_MAX_POINTS).contains(&a.len()));
            let a = a.ok_or_else(|| bad(NEW, format!("`points` takes 2 to {LINE_MAX_POINTS} points")))?;
            a.iter().map(|q| point(NEW, q)).collect::<Result<_>>()?
        }
    };
    let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for q in &pts {
        lo = Vec2::new(lo.x.min(q.x), lo.y.min(q.y));
        hi = Vec2::new(hi.x.max(q.x), hi.y.max(q.y));
    }
    let centre = Vec2::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let local = pts.iter().map(|q| [(q.x - centre.x) as f32, (q.y - centre.y) as f32]).collect();
    let mut layer = new_shape_layer(SHAPE_LINE, centre, Vec2::new(hi.x - lo.x, hi.y - lo.y), local);
    layer.params.insert("fill_color".into(), cfa4_project::Param::new(ParamValue::Color([1.0; 4])));
    if let Some(width) = f64_p(p, "width") {
        if !(0.0..=1000.0).contains(&width) {
            return Err(bad(NEW, "`width` is 0 to 1000"));
        }
        layer.params.insert("line_width".into(), cfa4_project::Param::new(ParamValue::Float(width)));
    }
    for (key, id, opts) in [("startCap", "start_cap", LINE_CAP_OPTS), ("endCap", "end_cap", LINE_CAP_OPTS), ("route", "route", LINE_ROUTE_OPTS)] {
        if let Some(c) = choice(NEW, p, key, opts)? {
            layer.params.insert(id.into(), cfa4_project::Param::new(ParamValue::Choice(c)));
        }
    }
    let ties = Connector { from: tie(NEW, p, "from", "fromSide")?, to: tie(NEW, p, "to", "toSide")? };
    let into = u64_p(p, "clip").map(ClipId).filter(|c| s.active_sequence().is_some_and(|q| is_graphic(s, q, *c)));
    if ties.any() {
        let clip = into.ok_or_else(|| bad(NEW, "`from` / `to` need the `clip` whose layers they name"))?;
        check_targets(NEW, &shown(s, NEW, clip)?.0, &ties)?;
        layer.layer.get_or_insert_with(Default::default).connect = Some(ties);
    }
    let layer_ref = ref_p(s, NEW, p)?;
    let (clip, layer_i) = match into {
        Some(c) => (c, add_layer(s, c, layer)?),
        None => (new_graphic_clip(s, NEW, layer, "Line", p)?, 0),
    };
    Ok(created(s, clip, layer_i, layer_ref))
}

/// The clip and effect index of the line a command names.
fn line_of(s: &Session, cmd: &str, p: &Value) -> Result<(ClipId, usize)> {
    let clip = target_clip(s, p).ok_or_else(|| bad(cmd, "no graphic clip"))?;
    let (_, ei) = layer_effect_index(s, clip, p)?;
    let is_line = s
        .active_sequence()
        .and_then(|q| q.find_item(clip))
        .and_then(|(_, it)| it.effects.get(ei))
        .and_then(|e| graphic::eval_layer(e, Tick(0), (1, 1)))
        .is_some_and(|sp| matches!(sp.content, LayerContent::Shape(sh) if sh.shape == SHAPE_LINE));
    if is_line { Ok((clip, ei)) } else { Err(bad(cmd, "the layer is not a line")) }
}

fn connect(s: &mut Session, p: &Value) -> Result<Value> {
    let (clip, ei) = line_of(s, CONNECT, p)?;
    let from = tie(CONNECT, p, "from", "fromSide")?;
    let to = tie(CONNECT, p, "to", "toSide")?;
    if from.is_none() && to.is_none() {
        return Err(bad(CONNECT, "need `from` or `to`"));
    }
    check_targets(CONNECT, &shown(s, CONNECT, clip)?.0, &Connector { from, to })?;
    s.edit_sequence("Connect Line", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let e = it.effects.get_mut(ei).ok_or_else(|| bad(CONNECT, "no such layer"))?;
        let c = e.layer.get_or_insert_with(Default::default).connect.get_or_insert_with(Default::default);
        c.from = from.or(c.from);
        c.to = to.or(c.to);
        Ok(())
    })?;
    Ok(Value::Null)
}

/// Untie ends of the line at effect `ei` and leave them where `specs` shows them (or at `moved`,
/// canvas px): the stored points take the new place.
fn untie(it: &mut TrackItem, specs: &[(usize, LayerSpec)], ei: usize, mt: Tick, ends: [bool; 2], moved: Option<Vec2>) -> Option<()> {
    let spec = specs.iter().find(|(x, _)| *x == ei).map(|(_, s)| s)?;
    let LayerContent::Shape(drawn) = &spec.content else { return None };
    let e = it.effects.get_mut(ei)?;
    let LayerContent::Shape(mut stored) = graphic::eval_layer(e, mt, (1, 1))?.content else { return None };
    stored.line.elbow = false;
    let mut pts = line_points(&stored);
    let seen = line_points(drawn);
    let to_local = moved.and_then(|m| layer_matrix(spec).inverse().map(|inv| inv.apply(m)));
    let place = |tied: bool, drawn_at: Option<&[f32; 2]>, own: &mut [f32; 2]| match (to_local, drawn_at) {
        (Some(q), _) => *own = [q.x as f32, q.y as f32],
        (None, Some(d)) if tied => *own = *d,
        _ => {}
    };
    let tied = e.layer.as_ref().and_then(|x| x.connect.clone()).unwrap_or_default();
    if ends[0]
        && let Some(own) = pts.first_mut()
    {
        place(tied.from.is_some(), seen.first(), own);
    }
    if ends[1]
        && let Some(own) = pts.last_mut()
    {
        place(tied.to.is_some(), seen.last(), own);
    }
    e.params.insert("points".into(), cfa4_project::Param::new(ParamValue::Curve(pts)));
    if let Some(x) = e.layer.as_mut()
        && let Some(c) = x.connect.as_mut()
    {
        if ends[0] {
            c.from = None;
        }
        if ends[1] {
            c.to = None;
        }
        if !c.any() {
            x.connect = None;
        }
    }
    Some(())
}

fn disconnect(s: &mut Session, p: &Value) -> Result<Value> {
    let (clip, ei) = line_of(s, DISCONNECT, p)?;
    let ends = match str_p(p, "end").unwrap_or("both") {
        "start" => [true, false],
        "end" => [false, true],
        "both" => [true, true],
        o => return Err(bad(DISCONNECT, format!("unknown `end` `{o}`"))),
    };
    let moved = p.get("point").filter(|v| !v.is_null()).map(|v| point(DISCONNECT, v)).transpose()?;
    if moved.is_some() && ends == [true, true] {
        return Err(bad(DISCONNECT, "`point` moves one end: give `end`"));
    }
    let (specs, mt) = shown(s, DISCONNECT, clip)?;
    s.edit_sequence("Disconnect Line", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        untie(it, &specs, ei, mt, ends, moved).ok_or_else(|| bad(DISCONNECT, "the line is not drawn here"))?;
        Ok(())
    })?;
    Ok(Value::Null)
}

/// Before the layer at effect `gone` is removed: line ends tied to it stay where they are.
/// `canvas` is the graphic's size and `at` the timeline time the positions are taken at.
pub(crate) fn release_ties_to(it: &mut TrackItem, gone: usize, canvas: (u32, u32), at: Tick) {
    let Some(uid) = it.effects.get(gone).filter(|e| graphic::is_layer(e)).map(layer_uid).filter(|u| *u != 0) else { return };
    let tied: Vec<(usize, [bool; 2])> = it
        .effects
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let c = e.layer.as_ref()?.connect.as_ref()?;
            let ends = [c.from.is_some_and(|x| x.uid == uid), c.to.is_some_and(|x| x.uid == uid)];
            (i != gone && (ends[0] || ends[1])).then_some((i, ends))
        })
        .collect();
    if tied.is_empty() {
        return;
    }
    let at = at.clamp(it.start, (it.end() - Tick(1)).max(it.start));
    let specs = item_layer_specs(it, it.effect_time_at(at), canvas);
    let mt = it.source_time_at(at);
    for (ei, ends) in tied {
        let _ = untie(it, &specs, ei, mt, ends, None);
    }
}

/// The canvas size of the graphic clip `clip`.
pub(crate) fn canvas_of(s: &Session, clip: ClipId) -> (u32, u32) {
    s.active_sequence().and_then(|q| q.find_item(clip)).map_or((1920, 1080), |(_, it)| canvas(s, it))
}

#[cfg(test)]
#[path = "graphic_lines_tests.rs"]
mod tests;
