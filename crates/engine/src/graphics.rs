//! Graphics commands (`graphics.*`, `fonts.list`): graphic clips with text and shape layers.
//!
//! A graphic clip's layers are the `graphic_text` / `graphic_shape` effect instances on the clip
//! (see `cfa4_project::graphic`). Commands address a clip by `clip` (default: the first
//! selected graphic clip, else the topmost graphic clip under the playhead) and a layer by
//! `layer` = index among the clip's graphic layers, 0 = back (default: the selected layer, else
//! the frontmost). `uid` (or `uids` for several) names a layer by its stable id instead, and the
//! creating commands take a `ref` name that later steps of one `plan.prepare` use as a `uid`.
//! Property values are keyframe-aware: on an animated property they set the value
//! at the playhead.

use cfa4_geom::Vec2;
use cfa4_project::graphic::{self, LayerContent, SHAPE_OPTS, eval_layer, layer_display_name, layer_indices, new_media_layer, new_shape_layer, new_text_layer};
use cfa4_project::{ClipId, EffectInstance, ItemId, ItemKind, Label, Param, ParamValue, Sequence, TrackKind};
use cfa4_render::graphic_clip::{item_layer_specs, layer_local_bounds, layer_quad, text_layout};
use cfa4_time::{Tick, TimeRange};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, f64_p, has_seq, str_p, time_p, u64_p};
use crate::{EngineError, Result, Session};

type Run = fn(&mut Session, &Value) -> Result<Value>;
const ANIM_PARAMS: &str = r#"{"clip":id?,"layer":n|name?,"uid":uid?,"duration":seconds?,"delay":seconds?}"#;
type Enabled = fn(&Session) -> std::result::Result<(), String>;

fn spec(
    id: &'static str,
    label: &'static str,
    menu: &'static [&'static str],
    shortcut: Option<&'static str>,
    params: &'static str,
    enabled: Enabled,
    run: Run,
) -> CommandSpec {
    CommandSpec { id, label, menu, shortcut, params, enabled, run, journal: true }
}
fn query(id: &'static str, label: &'static str, params: &'static str, run: Run) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false }
}

/// Whether a track item is a graphic clip.
pub fn is_graphic(s: &Session, seq: &Sequence, c: ClipId) -> bool {
    seq.find_item(c).and_then(|(_, it)| s.project.item(it.item)).is_some_and(|p| matches!(p.kind, ItemKind::Graphic { .. }))
}

/// The graphic clip a command acts on: `clip`, else the first selected graphic clip, else the
/// topmost graphic clip under the playhead.
pub fn target_clip(s: &Session, p: &Value) -> Option<ClipId> {
    let seq = s.active_sequence()?;
    if let Some(c) = u64_p(p, "clip").map(ClipId) {
        return is_graphic(s, seq, c).then_some(c);
    }
    // a `ref` given as `uid` also says which clip
    if let Some(name) = p.get("uid").and_then(Value::as_str) {
        let (c, _) = *s.layer_refs.as_ref()?.get(name)?;
        return is_graphic(s, seq, c).then_some(c);
    }
    if let Some(c) = s.state.selection.iter().copied().find(|c| is_graphic(s, seq, *c)) {
        return Some(c);
    }
    let t = s.playhead();
    seq.video_tracks.iter().rev().filter_map(|tr| tr.item_at(t)).map(|it| it.id).find(|c| is_graphic(s, seq, *c))
}

pub(crate) fn has_graphic(s: &Session) -> std::result::Result<(), String> {
    has_seq(s)?;
    target_clip(s, &Value::Null).map(|_| ()).ok_or_else(|| "select a graphic clip".into())
}

/// Effect index of graphic layer `layer` (or the selected / frontmost layer) of `clip`.
pub(crate) fn layer_effect_index(s: &Session, clip: ClipId, p: &Value) -> Result<(usize, usize)> {
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad("graphics", "no such clip"))?;
    let idx = layer_indices(&it.effects);
    if idx.is_empty() {
        return Err(bad("graphics", "the graphic has no layers"));
    }
    if let Some(v) = p.get("uid").filter(|v| !v.is_null()) {
        let l = layer_of_uid(s, &it.effects, clip, v)?;
        let e = *idx.get(l).ok_or_else(|| bad("graphics", "no such layer"))?;
        return Ok((l, e));
    }
    let l = match p.get("layer") {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as usize,
        Some(Value::String(name)) => (0..idx.len())
            .find(|&i| layer_display_name(&it.effects[idx[i]], i).eq_ignore_ascii_case(name))
            .ok_or_else(|| bad("graphics", format!("no layer named `{name}`")))?,
        _ => s.state.graphic_layers.first().copied().filter(|l| *l < idx.len()).unwrap_or(idx.len() - 1),
    };
    let e = *idx.get(l).ok_or_else(|| bad("graphics", format!("no layer {l}")))?;
    Ok((l, e))
}

/// Layer index of the layer of `clip` with id `v`: a `uid` number, or inside `plan.prepare` the
/// `ref` an earlier step gave its layer. An unknown id is an error, never another layer.
fn layer_of_uid(s: &Session, effects: &[EffectInstance], clip: ClipId, v: &Value) -> Result<usize> {
    let uid = match v {
        Value::String(name) => match s.layer_refs.as_ref().and_then(|r| r.get(name)) {
            Some((c, uid)) if *c == clip => *uid,
            Some(_) => return Err(bad("graphics", format!("`{name}` is a layer of another clip"))),
            None => return Err(bad("graphics", format!("no layer ref `{name}` (a `ref` works inside `plan.prepare`)"))),
        },
        _ => v.as_u64().ok_or_else(|| bad("graphics", "`uid` must be a number or a `ref` name"))?,
    };
    layer_indices(effects)
        .iter()
        .position(|&ei| uid != 0 && effects.get(ei).is_some_and(|e| cfa4_project::gtemplate::layer_uid(e) == uid))
        .ok_or_else(|| bad("graphics", format!("no layer with uid {uid}")))
}

/// The layer indices a command names with `uids` (ids or refs) or `layers` (positions).
fn listed_layers(s: &Session, clip: ClipId, p: &Value) -> Result<Option<Vec<usize>>> {
    if let Some(a) = p.get("uids").and_then(Value::as_array) {
        let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
        let (_, it) = seq.find_item(clip).ok_or_else(|| bad("graphics", "no such clip"))?;
        return a.iter().map(|v| layer_of_uid(s, &it.effects, clip, v)).collect::<Result<Vec<_>>>().map(Some);
    }
    Ok(p.get("layers").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect()))
}

/// The `ref` a creating command was given, checked before anything changes.
pub(crate) fn ref_p<'a>(s: &Session, cmd: &str, p: &'a Value) -> Result<Option<&'a str>> {
    let Some(v) = p.get("ref").filter(|v| !v.is_null()) else { return Ok(None) };
    let name = v.as_str().filter(|n| !n.is_empty() && n.len() <= 64).ok_or_else(|| bad(cmd, "`ref` must be 1 … 64 bytes of text"))?;
    let Some(refs) = s.layer_refs.as_ref() else { return Err(bad(cmd, "`ref` works only inside `plan.prepare`")) };
    if refs.contains_key(name) {
        return Err(bad(cmd, format!("`ref` `{name}` is already used")));
    }
    Ok(Some(name))
}

/// What a creating command returns: the clip, the layer's index and uid; records its `ref`.
pub(crate) fn created(s: &mut Session, clip: ClipId, layer: usize, name: Option<&str>) -> Value {
    let uid = s
        .active_sequence()
        .and_then(|q| q.find_item(clip))
        .and_then(|(_, it)| layer_indices(&it.effects).get(layer).and_then(|&ei| it.effects.get(ei)))
        .map_or(0, cfa4_project::gtemplate::layer_uid);
    if let (Some(name), Some(refs)) = (name, s.layer_refs.as_mut()) {
        refs.insert(name.to_string(), (clip, uid));
    }
    json!({"clip": clip.0, "layer": layer, "uid": uid})
}

pub(crate) fn vec2_p(p: &Value, k: &str) -> Option<Vec2> {
    let a = p.get(k)?.as_array()?;
    Some(Vec2::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
}

/// Find or create the graphic source item for the active sequence's frame size (source graphics
/// have their own items and are never reused here).
pub(crate) fn graphic_source(p: &mut cfa4_project::Project, w: u32, h: u32, rate: cfa4_time::FrameRate) -> ItemId {
    if let Some((id, _)) = p.items.iter().find(|(id, i)| {
        !p.source_graphics.contains_key(id) && matches!(i.kind, ItemKind::Graphic { width, height, rate: r } if width == w && height == h && r == rate)
    }) {
        return *id;
    }
    p.add_item("Graphic", Label::Rose, ItemKind::Graphic { width: w, height: h, rate }, None)
}

/// Place a new graphic clip holding `layer` at the playhead: on the first video track above the
/// topmost clip at the playhead that is free for the duration (a track is added if needed).
pub(crate) fn new_graphic_clip(s: &mut Session, cmd: &str, layer: cfa4_project::EffectInstance, name: &str, p: &Value) -> Result<ClipId> {
    let mut layer = layer;
    layer.layer.get_or_insert_with(Default::default).uid = 1;
    let seconds = f64_p(p, "seconds").unwrap_or(5.0).max(0.01);
    // Here `seconds` is duration, not the generic time parser's placement alias.
    let mut placement = p.clone();
    if let Some(params) = placement.as_object_mut() {
        params.remove("seconds");
    }
    place_video_clip(s, cmd, name, &placement, "New Graphic", vec![layer], move |pr, (w, h, rate)| {
        let src = graphic_source(pr, w, h, rate);
        (src, rate.snap_nearest(Tick::from_seconds_f64(seconds)).max(rate.frame_duration()))
    })
}

/// Place a video clip of the item `source` returns (with its duration) at the playhead (or
/// `time`), above the clips there, as one undo step; selects it. `cmd` is the command that asked,
/// for its errors.
pub(crate) fn place_video_clip(
    s: &mut Session,
    cmd: &str,
    name: &str,
    p: &Value,
    label: &str,
    extra: Vec<cfa4_project::EffectInstance>,
    source: impl FnOnce(&mut cfa4_project::Project, (u32, u32, cfa4_time::FrameRate)) -> (ItemId, Tick),
) -> Result<ClipId> {
    let seq_id = s.state.active_sequence.ok_or(EngineError::NoSequence)?;
    let t = time_p(s, p, "").unwrap_or_else(|| s.playhead());
    let want_track = u64_p(p, "track").map(|v| v as usize);
    let name = name.to_string();
    s.edit(label, |pr, st| {
        let (w, h, rate) = {
            let q = pr.sequence(seq_id).ok_or(EngineError::NoSequence)?;
            (q.settings.width, q.settings.height, q.settings.frame_rate)
        };
        let (src, dur) = source(pr, (w, h, rate));
        // an imported picture (`graphics.newFromFile`) keeps its own size: centre its anchor in it
        let src_size = pr.source_size(src).unwrap_or((w, h));
        let t = rate.snap(t);
        let dur = dur.max(rate.frame_duration());
        let mut ti = pr.make_track_item(src, TrackKind::Video, t, TimeRange::new(Tick::ZERO, dur), rate).ok_or_else(|| bad(cmd, "bad item"))?;
        ti.name = name;
        ti.effects.extend(extra);
        for e in &mut ti.effects {
            cfa4_project::resolve_auto_points(e, (w, h), src_size);
        }
        let id = ti.id;
        let track_id = cfa4_project::TrackId(pr.alloc_id());
        let q = pr.sequence_mut(seq_id).ok_or(EngineError::NoSequence)?;
        let range = TimeRange::new(t, dur);
        let free = |tr: &cfa4_project::Track| !tr.items.iter().any(|i| i.range().overlaps(&range));
        let idx = match want_track {
            Some(i) if i < q.video_tracks.len() && free(&q.video_tracks[i]) => i,
            Some(i) if i < q.video_tracks.len() => return Err(bad(cmd, format!("V{} is not free here", i + 1))),
            _ => {
                let top = q.video_tracks.iter().rposition(|tr| tr.item_at(t).is_some()).map_or(0, |k| k + 1);
                match (top..q.video_tracks.len()).find(|&i| free(&q.video_tracks[i]) && !q.video_tracks[i].locked) {
                    Some(i) => i,
                    None => {
                        let n = q.video_tracks.len() + 1;
                        q.video_tracks.push(cfa4_project::Track::new(track_id, TrackKind::Video, format!("Video {n}")).into());
                        q.video_tracks.len() - 1
                    }
                }
            }
        };
        q.video_tracks[idx].items.push(ti.into());
        q.video_tracks[idx].sort();
        q.check().map_err(EngineError::Other)?;
        st.selection = vec![id];
        st.graphic_layers = vec![0];
        Ok(id)
    })
}

/// Add a layer to an existing graphic clip; returns the new layer index.
pub(crate) fn add_layer(s: &mut Session, clip: ClipId, mut layer: cfa4_project::EffectInstance) -> Result<usize> {
    let frame = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).unwrap_or((1920, 1080));
    cfa4_project::resolve_auto_points(&mut layer, frame, frame);
    s.edit_sequence("Add Graphic Layer", |q, _, st| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        // new layers go in front: after the last graphic layer
        let pos = layer_indices(&it.effects).last().map_or(it.effects.len(), |l| l + 1);
        layer.layer.get_or_insert_with(Default::default).uid = crate::layer_ids::next_uid(&it.effects);
        it.effects.insert(pos, layer);
        let n = layer_indices(&it.effects).len() - 1;
        st.selection = vec![clip];
        st.graphic_layers = vec![n];
        Ok(n)
    })
}

/// Map friendly property names to parameter ids.
fn param_id(k: &str) -> &str {
    match k {
        "fontSize" => "size",
        "fontStyle" | "style" => "font_style",
        "fillColor" | "color" => "fill_color",
        "fillKind" => "fill_kind",
        "gradientStart" => "gradient_start",
        "gradientEnd" => "gradient_end",
        "gradientAngle" => "gradient_angle",
        "gradientStops" => "gradient_stops",
        "strokeColor" => "stroke_color",
        "strokeWidth" => "stroke_width",
        "backgroundColor" => "background_color",
        "shadowColor" => "shadow_color",
        "baselineShift" => "baseline_shift",
        "fauxBold" => "faux_bold",
        "fauxItalic" => "faux_italic",
        "boxWidth" => "box_width",
        "boxHeight" => "box_height",
        "anchorPoint" => "anchor",
        "cornerRadius" => "corner_radius",
        "trimStart" => "trim_start",
        "trimEnd" => "trim_end",
        "trimOffset" => "trim_offset",
        "trimWidth" => "trim_width",
        "perspTilt" | "perspectiveTilt" => "persp_tilt",
        "perspTurn" | "perspectiveTurn" => "persp_turn",
        "perspDistance" | "perspectiveDistance" => "persp_distance",
        "glowColor" => "glow_color",
        "glowOpacity" => "glow_opacity",
        "glowSize" => "glow_size",
        "glowBlur" => "glow_blur",
        "maskInvert" => "mask_invert",
        "revealProgress" => "reveal_progress",
        "revealSoftness" => "reveal_softness",
        "blendMode" => "blend",
        "mediaStart" => "media_start",
        "staggerOrder" => "stagger_order",
        "zPosition" | "camZ" => "cam_z",
        "mediaLoop" | "loop" => "media_loop",
        "charAnim" => "char_anim",
        "charOrder" => "char_order",
        "charProgress" => "char_progress",
        "charOverlap" => "char_overlap",
        "charOffset" => "char_offset",
        "charScale" => "char_scale",
        "charRotation" => "char_rotation",
        "charOpacity" => "char_opacity",
        other => other,
    }
}

/// The names of a choice parameter's options (empty when the parameter has none).
pub(crate) fn choice_opts(id: &str) -> &'static [&'static str] {
    match id {
        "align" => graphic::ALIGN_OPTS,
        "caps" => graphic::CAPS_OPTS,
        "stroke_type" | "stroke2_type" => graphic::STROKE_OPTS,
        "fill_kind" => graphic::FILL_KIND_OPTS,
        "reveal" => graphic::REVEAL_OPTS,
        "blend" => cfa4_project::effect::BLEND_MODES,
        "char_anim" => graphic::CHAR_ANIM_OPTS,
        "char_order" | "stagger_order" => graphic::CHAR_ORDER_OPTS,
        "anim" => cfa4_project::text_animator::ANIMATOR_OPTS,
        "shape" => SHAPE_OPTS,
        "fit" => graphic::FIT_OPTS,
        "start_cap" | "end_cap" => graphic::LINE_CAP_OPTS,
        "route" => graphic::LINE_ROUTE_OPTS,
        _ => &[],
    }
}

/// JSON value for a property, accepting names for choices ("center", "small caps", "ellipse"…).
pub(crate) fn to_param(template: &ParamValue, id: &str, v: &Value) -> Option<ParamValue> {
    if let (ParamValue::Choice(_), Value::String(name)) = (template, v) {
        let opts = choice_opts(id);
        let n = name.to_ascii_lowercase().replace('_', " ");
        let n = if n == "centre" { "center".to_string() } else { n };
        return opts.iter().position(|o| o.to_ascii_lowercase() == n).map(|i| ParamValue::Choice(i as u32));
    }
    crate::commands::json_to_param(template, v)
}

/// Parameter `id` of a layer, created from the layer definition when the layer was saved before
/// the parameter existed.
fn param_entry<'a>(e: &'a mut EffectInstance, id: &str) -> Option<&'a mut Param> {
    if !e.params.contains_key(id) {
        let d = cfa4_project::find_effect(&e.effect)?.param(id)?.default.clone();
        e.params.insert(id.to_string(), Param::new(d));
    }
    e.params.get_mut(id)
}

/// Set properties `props` on layer `e` (keyframe-aware at media time `mt`). Changing the text
/// keeps per-character styles on their characters.
///
/// With `keyframe`, each property gets a keyframe at `mt` (it becomes animated, the same as
/// `effects.setParam` with `keyframe: true`) instead of changing its static value when it is not
/// animated yet; the result lists each such property's keyframe count (upstream #1877).
pub(crate) fn apply_props(e: &mut EffectInstance, props: &serde_json::Map<String, Value>, mt: Tick, keyframe: bool) -> Result<Vec<(String, usize)>> {
    let mut counts = Vec::new();
    for (k, v) in props {
        if k == "enabled" {
            e.enabled = v.as_bool().unwrap_or(true);
            continue;
        }
        let id = param_id(k);
        if keyframe && cfa4_project::find_effect(&e.effect).and_then(|d| d.param(id)).is_some_and(|d| !d.animatable) {
            return Err(bad("graphics.set", format!("`{k}` cannot be animated")));
        }
        let prm = param_entry(e, id).ok_or_else(|| bad("graphics.set", format!("no property `{k}`")))?;
        let pv = to_param(&prm.value, id, v).ok_or_else(|| bad("graphics.set", format!("`{k}`: value has the wrong type")))?;
        let old = prm.value_at(mt);
        if keyframe {
            prm.put_keyframe(mt, pv.clone());
            counts.push((k.clone(), prm.keyframes.len()));
        } else {
            prm.set_at(mt, pv.clone());
        }
        if let (ParamValue::Text(a), ParamValue::Text(b), "text") = (&old, &pv, id)
            && let Some(x) = e.layer.as_mut()
        {
            x.runs = cfa4_project::graphic_design::adjust_runs(a, b, &x.runs);
        }
        // a pinned layer keeps following its target from its new place (as `move_layers`)
        if let (Some(a), Some(b), "position") = (old.as_vec2(), pv.as_vec2(), id)
            && let Some(pin) = e.layer.as_mut().and_then(|x| x.pin.as_mut())
        {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            pin.offsets[0] += dx;
            pin.offsets[2] += dx;
            pin.offsets[1] += dy;
            pin.offsets[3] += dy;
        }
    }
    Ok(counts)
}

/// A pinned layer is shown where its pins put it, not at its authored Position: a `position` in
/// `props` (where a monitor drag moved the shown layer to, `graphics.set {shown: true}`) becomes the authored Position moved by as
/// much, so [`apply_props`] shifts the pin offsets by that and the layer stays where it was put.
fn pinned_position(s: &Session, clip: ClipId, eidx: usize, props: &mut serde_json::Map<String, Value>, tl: Tick) {
    let Some(key) = props.keys().find(|k| param_id(k) == "position").cloned() else { return };
    let Some(seq) = s.active_sequence() else { return };
    let Some((_, it)) = seq.find_item(clip) else { return };
    let Some(e) = it.effects.get(eidx) else { return };
    if !e.layer.as_ref().is_some_and(|x| x.pin.as_ref().is_some_and(|p| p.any())) {
        return;
    }
    let size = match s.project.item(it.item).map(|p| &p.kind) {
        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
        _ => (seq.settings.width, seq.settings.height),
    };
    let at = tl.clamp(it.start, it.end() - Tick(1));
    // the Position is written at the media time (as `set_props`); the layer is shown, as the
    // Program overlay reports it, at the effect time (a frame hold without Hold Filters animates on)
    let (mt, et) = (it.source_time_at(at), it.effect_time_at(at));
    let Some(authored) = e.params.get("position").and_then(|p| p.value_at(mt).as_vec2()) else { return };
    let Some(shown) = item_layer_specs(it, et, size).into_iter().find(|(x, _)| *x == eidx).map(|(_, sp)| sp.transform.position) else { return };
    let (rx, ry) = cfa4_render::graphic_clip::item_roll_offset(it, et, size);
    let Some(want) = props.get(&key).and_then(Value::as_array) else { return };
    let (Some(x), Some(y)) = (want.first().and_then(Value::as_f64), want.get(1).and_then(Value::as_f64)) else { return };
    let (dx, dy) = (x - (shown.x - rx), y - (shown.y - ry));
    if dx.is_finite() && dy.is_finite() {
        props.insert(key, json!([authored.x + dx, authored.y + dy]));
    }
}

/// Set properties `props` on a layer (keyframe-aware at time `tl`). Changing the text keeps
/// per-character styles on their characters. `merge` folds consecutive calls with the same key
/// into one undo step (a drag is one undoable change, like `effects.setParam`).
pub(crate) fn set_props(
    s: &mut Session,
    clip: ClipId,
    eidx: usize,
    props: &serde_json::Map<String, Value>,
    tl: Tick,
    label: &str,
    merge: Option<&str>,
) -> Result<()> {
    set_props_on(s, &[(clip, eidx)], props, tl, label, merge, false).map(|_| ())
}

/// [`set_props`] on several layers (each a clip and the effect index of one of its layers) as one
/// undo step, each at its own clip's media time; an error on any of them changes none. With
/// `keyframe`, returns each property's keyframe count (of the last layer).
fn set_props_on(
    s: &mut Session,
    targets: &[(ClipId, usize)],
    props: &serde_json::Map<String, Value>,
    tl: Tick,
    label: &str,
    merge: Option<&str>,
    keyframe: bool,
) -> Result<Vec<(String, usize)>> {
    let props = props.clone();
    let mut counts = Vec::new();
    s.edit_sequence_as(label, merge, |q, _, _| {
        for &(clip, eidx) in targets {
            let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
            let mt = it.source_time_at(tl.clamp(it.start, it.end() - Tick(1)));
            let e = it.effects.get_mut(eidx).ok_or_else(|| bad("graphics.set", "no such layer"))?;
            counts = apply_props(e, &props, mt, keyframe)?;
        }
        Ok(())
    })?;
    Ok(counts)
}

/// The `graphics.set` result for a call with `keyframe: true`: each property's keyframe count.
fn keyframe_counts(counts: Vec<(String, usize)>) -> Value {
    json!({"keyframes": counts.into_iter().map(|(k, n)| (k, json!(n))).collect::<serde_json::Map<_, _>>()})
}

/// `graphics.set {clips}`: several selected graphic clips take a property change together
/// (upstream #4793).
fn set_on_clips(s: &mut Session, p: &Value) -> Result<Value> {
    if bool_p(p, "shown").unwrap_or(false) {
        return Err(bad("graphics.set", "`shown` positions one clip: give `clip`"));
    }
    let mut clips = crate::commands::target_clips_p(s, p, "graphics.set")?.unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    clips.retain(|c| seen.insert(*c));
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    if let Some(c) = clips.iter().find(|c| !is_graphic(s, seq, **c)) {
        return Err(bad("graphics.set", format!("clip {} is not a graphic clip", c.0)));
    }
    if clips.is_empty() {
        return Err(bad("graphics.set", "`clips` is empty"));
    }
    let targets = clips.iter().map(|&c| layer_effect_index(s, c, p).map(|(_, ei)| (c, ei))).collect::<Result<Vec<_>>>()?;
    let props = p.get("props").and_then(Value::as_object).ok_or_else(|| bad("graphics.set", "need `props`"))?.clone();
    let tl = time_p(s, p, "").unwrap_or_else(|| s.playhead());
    let key = targets.iter().map(|(c, ei)| format!("{}:{ei}", c.0)).collect::<Vec<_>>().join(",");
    let merge = bool_p(p, "merge").unwrap_or(false).then(|| format!("graphics.set:{key}"));
    if bool_p(p, "begin").unwrap_or(false) {
        s.history.merge_key = None;
    }
    let keyframe = bool_p(p, "keyframe").unwrap_or(false);
    let counts = set_props_on(s, &targets, &props, tl, "Change Graphic Property", merge.as_deref(), keyframe)?;
    Ok(if keyframe { keyframe_counts(counts) } else { Value::Null })
}

/// Turn a text layer into point text (no box; the lines the box wrapped become real lines) or
/// paragraph text (a box fitted to the text). The text stays where it is: the layer's origin
/// moves between the first baseline and the box's top-left corner, and the anchor point is
/// renumbered to stay on the same spot.
fn set_text_type(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "graphics.setTextType";
    let clip = target_clip(s, p).ok_or_else(|| bad(ID, "no graphic clip"))?;
    let (layer, ei) = layer_effect_index(s, clip, p)?;
    let to_paragraph = match str_p(p, "type").map(str::to_ascii_lowercase).as_deref() {
        Some("paragraph" | "paragraph text") => true,
        Some("point" | "point text") => false,
        _ => return Err(bad(ID, "need `type`: point or paragraph")),
    };
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(ID, "no such clip"))?;
    let size = match s.project.item(it.item).map(|p| &p.kind) {
        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
        _ => (seq.settings.width, seq.settings.height),
    };
    let ph = s.playhead();
    let mt = it.source_time_at(ph.clamp(it.start, it.end() - Tick(1)));
    // the Source Text, not what a text animator shows now: the conversion writes the text back
    let spec = it.effects.get(ei).and_then(|e| graphic::eval_layer_source(e, mt, size)).ok_or_else(|| bad(ID, "no such layer"))?;
    let LayerContent::Text(tp) = &spec.content else { return Err(bad(ID, "not a text layer")) };
    if tp.vertical {
        return Err(bad(ID, "vertical text is always point text"));
    }
    let name = |paragraph: bool| if paragraph { "paragraph" } else { "point" };
    if (tp.box_width > 0.0) == to_paragraph {
        return Ok(json!({"clip": clip.0, "layer": layer, "type": name(to_paragraph), "changed": false}));
    }
    // where point text's origin (its alignment point on the first baseline) sits in a box `w` wide
    let origin_x = |w: f32| match tp.align {
        1 => w / 2.0,
        2 => w,
        _ => 0.0,
    };
    let mut props = serde_json::Map::new();
    // what to add to the anchor so that it stays on the same spot of the picture
    let shift = if to_paragraph {
        let widest = text_layout(tp).lines.iter().map(|l| l.width).fold(0.0, f32::max);
        // a little slack, so that no line wraps
        let w = (widest.ceil() + 1.0).clamp(1.0, 100_000.0);
        let boxed = text_layout(&graphic::TextProps { box_width: w, box_height: 0.0, ..tp.clone() });
        let h = (boxed.bounds[3].ceil() + 1.0).clamp(1.0, 100_000.0);
        props.insert("box_width".into(), json!(w));
        props.insert("box_height".into(), json!(h));
        (origin_x(w), boxed.lines.first().map_or(0.0, |l| l.baseline))
    } else {
        // every line, also those the box hides
        let all = text_layout(&graphic::TextProps { box_height: 0.0, ..tp.clone() });
        let mut text = String::with_capacity(tp.text.len());
        for (i, l) in all.lines.iter().enumerate() {
            let line = tp.text.get(l.range.clone()).unwrap_or_default();
            // a wrapped line ends where the next begins: its trailing space becomes the line break
            let wrapped = all.lines.get(i + 1).is_some_and(|n| n.range.start == l.range.end);
            text.push_str(if wrapped { line.trim_end() } else { line });
            if i + 1 < all.lines.len() {
                text.push('\n');
            }
        }
        props.insert("text".into(), json!(text));
        props.insert("box_width".into(), json!(0.0));
        props.insert("box_height".into(), json!(0.0));
        (-origin_x(tp.box_width), -all.lines.first().map_or(0.0, |l| l.baseline))
    };
    s.edit_sequence("Text Layer Type", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let e = it.effects.get_mut(ei).ok_or_else(|| bad(ID, "no such layer"))?;
        apply_props(e, &props, mt, false)?;
        if let Some(a) = param_entry(e, "anchor") {
            a.map_values(|v| match v.as_vec2() {
                Some(a) => ParamValue::Vec2(Vec2::new(a.x + shift.0 as f64, a.y + shift.1 as f64)),
                None => v,
            });
        }
        Ok(())
    })?;
    Ok(json!({"clip": clip.0, "layer": layer, "type": name(to_paragraph), "changed": true}))
}

/// Layers of a graphic clip with their evaluated bounds (sequence/canvas pixels).
fn list_layers(s: &Session, clip: ClipId) -> Result<Value> {
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad("graphics.list", "no such clip"))?;
    let size = match s.project.item(it.item).map(|p| &p.kind) {
        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
        _ => (seq.settings.width, seq.settings.height),
    };
    let ph = s.playhead();
    let mt = it.source_time_at(ph.clamp(it.start, it.end() - Tick(1)));
    let shown = item_layer_specs(it, mt, size);
    let layers: Vec<Value> = layer_indices(&it.effects)
        .iter()
        .enumerate()
        .filter_map(|(i, &ei)| {
            let e = &it.effects[ei];
            let sp = shown.iter().find(|(x, _)| *x == ei).map(|(_, s)| s.clone()).or_else(|| eval_layer(e, mt, size))?;
            let q = layer_quad(&sp);
            let extra = e.layer.as_deref();
            // the index of the group layer this layer belongs to (F10-C19c)
            let gid = graphic::layer_group(e);
            let group = (gid != 0)
                .then(|| {
                    layer_indices(&it.effects)
                        .iter()
                        .position(|&gi| it.effects.get(gi).is_some_and(|g| g.effect == graphic::GROUP_LAYER && cfa4_project::gtemplate::layer_uid(g) == gid))
                })
                .flatten();
            let (kind, text) = match &sp.content {
                LayerContent::Text(t) => ("text", Some(t.text.clone())),
                LayerContent::Shape(sh) => (SHAPE_OPTS.get(sh.shape as usize).copied().unwrap_or("Shape"), None),
                LayerContent::Media(_) => ("media", None),
                LayerContent::Group(_) => ("group", None),
                LayerContent::Camera(_) => ("camera", None),
                LayerContent::Ink(_) => ("ink", None),
            };
            // point text has no box; paragraph text wraps in one and hides what does not fit
            let (text_type, text_box, overflow) = match &sp.content {
                LayerContent::Text(t) if t.box_width > 0.0 && !t.vertical => {
                    (Some("paragraph"), Some([t.box_width, t.box_height]), Some(text_layout(t).overflow))
                }
                LayerContent::Text(_) => (Some("point"), None, None),
                LayerContent::Shape(_) | LayerContent::Media(_) | LayerContent::Group(_) | LayerContent::Camera(_) | LayerContent::Ink(_) => (None, None, None),
            };
            Some(json!({
                "layer": i,
                "effectIndex": ei,
                "name": layer_display_name(e, i),
                "kind": kind,
                "text": text,
                "enabled": e.enabled,
                "textType": text_type,
                "box": text_box,
                "overflow": overflow,
                "position": [sp.transform.position.x, sp.transform.position.y],
                "anchor": [sp.transform.anchor.x, sp.transform.anchor.y],
                "scale": sp.transform.scale.y * 100.0,
                "scaleWidth": sp.transform.scale.x * 100.0,
                "uid": extra.map_or(0, |x| x.uid),
                "connect": extra.and_then(|x| x.connect.as_ref()).map(|c| serde_json::to_value(c).unwrap_or_default()),
                "group": group,
                "depth": sp.depth,
                "pin": extra.and_then(|x| x.pin.as_ref()).map(|p| serde_json::to_value(p).unwrap_or_default()),
                "styles": extra.map(|x| serde_json::to_value(&x.runs).unwrap_or_default()).unwrap_or(json!([])),
                "localBounds": layer_local_bounds(&sp),
                "quad": q.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
            }))
        })
        .collect();
    // the baseline is bookkeeping (`graphics.describe` says what was changed by hand)
    let meta = it
        .graphic
        .as_deref()
        .map(|m| serde_json::to_value(cfa4_project::graphic_design::GraphicMeta { baseline: Vec::new(), ..m.clone() }).unwrap_or_default());
    let source = s.project.source_graphics.contains_key(&it.item).then_some(it.item.0);
    Ok(
        json!({"clip": clip.0, "name": it.name, "start": it.start.0, "duration": it.duration.0, "canvas": [size.0, size.1], "layers": layers, "graphic": meta, "sourceGraphic": source}),
    )
}

fn quad_bounds(q: &[Vec2; 4]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in q {
        b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
    }
    b
}

/// Layer bounds of `layers` (layer indices) of `clip` at the playhead: (effect index, position, bounds).
fn layer_boxes(s: &Session, clip: ClipId, layers: &[usize]) -> Result<(Vec<(usize, Vec2, [f64; 4])>, (u32, u32))> {
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad("graphics.align", "no such clip"))?;
    let size = match s.project.item(it.item).map(|p| &p.kind) {
        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
        _ => (seq.settings.width, seq.settings.height),
    };
    let mt = it.source_time_at(s.playhead().clamp(it.start, it.end() - Tick(1)));
    let idx = layer_indices(&it.effects);
    let shown = item_layer_specs(it, mt, size);
    let mut out = Vec::new();
    for &l in layers {
        let ei = *idx.get(l).ok_or_else(|| bad("graphics.align", format!("no layer {l}")))?;
        let sp = shown.iter().find(|(x, _)| *x == ei).map(|(_, s)| s.clone()).ok_or_else(|| bad("graphics.align", "bad layer"))?;
        // the position stored in the layer (what moving it changes)
        let own = eval_layer(&it.effects[ei], mt, size).map_or(sp.transform.position, |o| o.transform.position);
        // bounds where it is shown (after pins / roll); moving `own` by d moves those by d
        out.push((ei, own, quad_bounds(&layer_quad(&sp))));
    }
    Ok((out, size))
}

fn layers_p(s: &Session, clip: ClipId, p: &Value) -> Result<Vec<usize>> {
    if let Some(listed) = listed_layers(s, clip, p)? {
        return Ok(listed);
    }
    if !s.state.graphic_layers.is_empty() {
        return Ok(s.state.graphic_layers.clone());
    }
    let (l, _) = layer_effect_index(s, clip, p)?;
    Ok(vec![l])
}

pub(crate) fn move_layers(s: &mut Session, clip: ClipId, moves: Vec<(usize, Vec2)>, label: &str) -> Result<()> {
    let tl = s.playhead();
    s.edit_sequence(label, |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let mt = it.source_time_at(tl.clamp(it.start, it.end() - Tick(1)));
        // the layers moving now, by uid: one pinned to one of them moves with it already
        // how far each moving layer goes, by uid, before anything changes
        let deltas: Vec<(u64, f64, f64)> = moves
            .iter()
            .filter_map(|(ei, pos)| {
                let e = it.effects.get(*ei)?;
                let uid = e.layer.as_ref().map(|x| x.uid).filter(|&u| u != 0)?;
                let old = e.params.get("position")?.value_at(mt).as_vec2()?;
                Some((uid, pos.x - old.x, pos.y - old.y))
            })
            .collect();
        for (ei, pos) in &moves {
            let Some(e) = it.effects.get_mut(*ei) else { continue };
            let Some(prm) = e.params.get_mut("position") else { continue };
            let old = prm.value_at(mt).as_vec2().unwrap_or(*pos);
            prm.set_at(mt, ParamValue::Vec2(*pos));
            // a pinned layer keeps following its target from its new place: its offsets change
            // by how much further it moved than its target (#2363 review: when both move, by
            // the same delta (a drag) nothing changes; by different ones (Align, Distribute),
            // the difference)
            if let Some(pin) = e.layer.as_mut().and_then(|x| x.pin.as_mut()) {
                let (tx, ty) = match pin.to {
                    cfa4_project::graphic_design::PinTarget::Layer(u) => deltas.iter().find(|d| d.0 == u).map_or((0.0, 0.0), |d| (d.1, d.2)),
                    cfa4_project::graphic_design::PinTarget::Frame => (0.0, 0.0),
                };
                let (dx, dy) = (pos.x - old.x - tx, pos.y - old.y - ty);
                pin.offsets[0] += dx;
                pin.offsets[2] += dx;
                pin.offsets[1] += dy;
                pin.offsets[3] += dy;
            }
        }
        Ok(())
    })
}

#[derive(Clone, Copy, PartialEq)]
enum AlignTo {
    /// Each layer to the video frame.
    Frame,
    /// The layers' union to the video frame (they keep their relative positions).
    FrameGroup,
    /// Each layer to the union of the selection.
    Selection,
}

fn align_delta(how: &str, r: [f64; 4], b: [f64; 4]) -> Result<(f64, f64)> {
    Ok(match how {
        "left" => (r[0] - b[0], 0.0),
        "right" => (r[2] - b[2], 0.0),
        "hcenter" | "center" => ((r[0] + r[2]) / 2.0 - (b[0] + b[2]) / 2.0, 0.0),
        "top" => (0.0, r[1] - b[1]),
        "bottom" => (0.0, r[3] - b[3]),
        "vcenter" | "middle" => (0.0, (r[1] + r[3]) / 2.0 - (b[1] + b[3]) / 2.0),
        o => return Err(bad("graphics.align", format!("unknown alignment `{o}`"))),
    })
}

fn union_box(boxes: &[(usize, Vec2, [f64; 4])]) -> [f64; 4] {
    boxes.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, b| [a[0].min(b.2[0]), a[1].min(b.2[1]), a[2].max(b.2[2]), a[3].max(b.2[3])])
}

/// Video clips (not graphics) the align commands move by their Motion ▸ Position (#1081): `clip`,
/// else the selected ones. Empty when a graphic clip is named or selected: its layers align.
fn align_target_clips(s: &Session, p: &Value) -> Vec<ClipId> {
    let Some(seq) = s.active_sequence() else { return Vec::new() };
    let video = |c: &ClipId| seq.find_item(*c).is_some_and(|(t, _)| seq.track(t).is_some_and(|t| t.kind == TrackKind::Video)) && !is_graphic(s, seq, *c);
    match u64_p(p, "clip").map(ClipId) {
        Some(c) => [c].into_iter().filter(video).collect(),
        None if s.state.selection.iter().any(|c| is_graphic(s, seq, *c)) => Vec::new(),
        None => s.state.selection.iter().copied().filter(video).collect(),
    }
}

fn has_graphic_or_clip(s: &Session) -> std::result::Result<(), String> {
    has_seq(s)?;
    if align_target_clips(s, &Value::Null).is_empty() { has_graphic(s).map_err(|_| "select a graphic or video clip".into()) } else { Ok(()) }
}

/// Align video clips to the frame (each, as a group, or to their union) by moving Motion ▸
/// Position only, from the clip's scaled and rotated bounds at the playhead. Position gets a
/// keyframe there only when it is already animated, as typing a value would.
fn align_clips(s: &mut Session, clips: &[ClipId], how: &str, mode: AlignTo) -> Result<Value> {
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let t = s.playhead();
    let at = |it: &cfa4_project::TrackItem| it.source_time_at(t.min(it.end() - Tick(1)).max(it.start));
    let frame = [0.0, 0.0, seq.settings.width as f64, seq.settings.height as f64];
    let mut boxes = Vec::new();
    for (i, &c) in clips.iter().enumerate() {
        let Some((_, it)) = seq.find_item(c) else { continue };
        let Some(src) = s.project.source_size(it.item) else { continue };
        let Some(motion) = it.effect("motion") else { continue };
        let mt = at(it);
        let m = cfa4_render::placement_matrix(&s.project, seq, it, src, s.project.source_par(it.item), t, mt);
        let (w, h) = (src.0 as f64, src.1 as f64);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| m.apply(Vec2::new(x, y)));
        let b = corners.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)]);
        let pos = motion.vec2_at("position", mt);
        let pos = if pos.x.is_nan() { Vec2::new(frame[2] / 2.0, frame[3] / 2.0) } else { pos };
        boxes.push((i, pos, b));
    }
    if boxes.is_empty() {
        return Err(bad("graphics.align", "the selected clips have no picture to align"));
    }
    let union = union_box(&boxes);
    let group = align_delta(how, frame, union)?;
    let mut moves = Vec::new();
    for (i, pos, b) in &boxes {
        let (dx, dy) = match mode {
            AlignTo::Frame => align_delta(how, frame, *b)?,
            AlignTo::FrameGroup => group,
            AlignTo::Selection => align_delta(how, union, *b)?,
        };
        moves.extend(clips.get(*i).map(|c| (*c, Vec2::new(pos.x + dx, pos.y + dy))));
    }
    s.edit_sequence("Align Clips", |q, _, _| {
        for (c, pos) in &moves {
            let Some((_, it)) = q.find_item_mut(*c) else { continue };
            let mt = at(it);
            if let Some(prm) = it.effects.iter_mut().find(|e| e.effect == "motion").and_then(|e| e.params.get_mut("position")) {
                prm.set_at(mt, ParamValue::Vec2(*pos));
            }
        }
        Ok(())
    })?;
    Ok(json!({"clips": moves.iter().map(|(c, _)| c.0).collect::<Vec<_>>()}))
}

/// Graphics ▸ Align to Video Frame / Align to Video Frame as Group / Align to Selection. With video
/// clips selected instead of a graphic, the clips align (#1081).
fn align_layers(s: &mut Session, p: &Value, how: &str, mode: AlignTo) -> Result<Value> {
    let clips = align_target_clips(s, p);
    if !clips.is_empty() {
        return align_clips(s, &clips, how, mode);
    }
    let clip = target_clip(s, p).ok_or_else(|| bad("graphics.align", "no graphic clip"))?;
    let layers = layers_p(s, clip, p)?;
    let (boxes, size) = layer_boxes(s, clip, &layers)?;
    let frame = [0.0, 0.0, size.0 as f64, size.1 as f64];
    let mode = if mode == AlignTo::Selection && boxes.len() < 2 { AlignTo::Frame } else { mode };
    let union = union_box(&boxes);
    let group = align_delta(how, frame, union)?;
    let mut moves = Vec::new();
    for (ei, pos, b) in &boxes {
        let (dx, dy) = match mode {
            AlignTo::Frame => align_delta(how, frame, *b)?,
            AlignTo::FrameGroup => group,
            AlignTo::Selection => align_delta(how, union, *b)?,
        };
        moves.push((*ei, Vec2::new(pos.x + dx, pos.y + dy)));
    }
    move_layers(s, clip, moves, "Align Layers")?;
    Ok(json!({"clip": clip.0, "layers": layers}))
}

/// Graphics ▸ Distribute: equal centre spacing, or (`space`) equal gaps between the layers.
fn distribute_layers(s: &mut Session, p: &Value, vertical: bool, space: bool) -> Result<Value> {
    let clip = target_clip(s, p).ok_or_else(|| bad("graphics.distribute", "no graphic clip"))?;
    let layers = layers_p(s, clip, p)?;
    let (mut boxes, _) = layer_boxes(s, clip, &layers)?;
    if boxes.len() < 3 {
        return Err(bad("graphics.distribute", "select three or more layers"));
    }
    let (lo, hi) = if vertical { (1, 3) } else { (0, 2) };
    let c = |b: &[f64; 4]| (b[lo] + b[hi]) / 2.0;
    boxes.sort_by(|a, b| c(&a.2).total_cmp(&c(&b.2)));
    let n = boxes.len() - 1;
    let deltas: Vec<f64> = if space {
        let span = boxes[n].2[hi] - boxes[0].2[lo];
        let total: f64 = boxes.iter().map(|b| b.2[hi] - b.2[lo]).sum();
        let gap = (span - total) / n as f64;
        let mut at = boxes[0].2[lo];
        boxes
            .iter()
            .map(|b| {
                let d = at - b.2[lo];
                at += b.2[hi] - b.2[lo] + gap;
                d
            })
            .collect()
    } else {
        let (first, last) = (c(&boxes[0].2), c(&boxes[n].2));
        boxes.iter().enumerate().map(|(i, b)| first + (last - first) * i as f64 / n as f64 - c(&b.2)).collect()
    };
    let moves =
        boxes.iter().zip(deltas).map(|((ei, pos, _), d)| (*ei, if vertical { Vec2::new(pos.x, pos.y + d) } else { Vec2::new(pos.x + d, pos.y) })).collect();
    move_layers(s, clip, moves, "Distribute Layers")?;
    Ok(json!({"clip": clip.0, "layers": layers}))
}

/// Move a graphic layer in the paint order (`to`: front / back / forward / backward / index).
fn arrange_layer(s: &mut Session, p: &Value, to: Value) -> Result<Value> {
    let clip = target_clip(s, p).ok_or_else(|| bad("graphics.arrangeLayer", "no graphic clip"))?;
    let (l, _) = layer_effect_index(s, clip, p)?;
    let dest = s.edit_sequence("Arrange Graphic Layer", |q, _, st| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let idx = layer_indices(&it.effects);
        let last = idx.len() - 1;
        let dest = match &to {
            Value::Number(v) => (v.as_u64().unwrap_or(0) as usize).min(last),
            Value::String(w) => match w.as_str() {
                "front" => last,
                "back" => 0,
                "forward" => (l + 1).min(last),
                "backward" => l.saturating_sub(1),
                o => return Err(bad("graphics.arrangeLayer", format!("unknown `to` `{o}`"))),
            },
            _ => last,
        };
        let e = it.effects.remove(idx[l]);
        let mut idx2 = layer_indices(&it.effects);
        let insert_at = if dest >= idx2.len() { idx2.pop().map_or(idx[0], |x| x + 1) } else { idx2[dest] };
        it.effects.insert(insert_at, e);
        st.selection = vec![clip];
        st.graphic_layers = vec![dest];
        Ok(dest)
    })?;
    Ok(json!({"clip": clip.0, "layer": dest}))
}

/// Graphic clips of the active sequence in timeline order (start, then track bottom → top).
fn graphic_clips(s: &Session) -> Vec<(Tick, usize, ClipId)> {
    let Some(q) = s.active_sequence() else { return Vec::new() };
    let mut v: Vec<(Tick, usize, ClipId)> = q
        .video_tracks
        .iter()
        .enumerate()
        .flat_map(|(ti, tr)| tr.items.iter().map(move |it| (it.start, ti, it.id)))
        .filter(|(_, _, c)| is_graphic(s, q, *c))
        .collect();
    v.sort();
    v
}

/// Graphics ▸ Select ▸ Select Next / Previous Graphic.
fn select_graphic(s: &mut Session, forward: bool) -> Result<Value> {
    let all = graphic_clips(s);
    let cur = s.state.selection.iter().find_map(|c| all.iter().position(|g| g.2 == *c));
    let ph = s.playhead();
    let pick = match (cur, forward) {
        (Some(i), true) => all.get(i + 1),
        (Some(i), false) => i.checked_sub(1).and_then(|j| all.get(j)),
        (None, true) => all.iter().find(|g| g.0 >= ph).or(all.first()),
        (None, false) => all.iter().rev().find(|g| g.0 < ph).or(all.last()),
    };
    let (start, _, clip) = *pick.ok_or_else(|| bad("graphics.select", if forward { "no next graphic" } else { "no previous graphic" }))?;
    let dur = s.active_sequence().and_then(|q| q.find_item(clip)).map_or(Tick::ZERO, |(_, it)| it.duration);
    s.state.selection = vec![clip];
    s.state.graphic_layers.clear();
    if !(ph >= start && ph < start + dur) {
        s.set_playhead(start);
    }
    Ok(json!({"clip": clip.0}))
}

/// Graphics ▸ Select ▸ Select Next / Previous Layer (cycles through the clip's layers).
fn select_layer_step(s: &mut Session, forward: bool) -> Result<Value> {
    let clip = target_clip(s, &Value::Null).ok_or_else(|| bad("graphics.selectLayer", "no graphic clip"))?;
    let n = s.active_sequence().and_then(|q| q.find_item(clip)).map_or(0, |(_, it)| layer_indices(&it.effects).len());
    if n == 0 {
        return Err(bad("graphics.selectLayer", "the graphic has no layers"));
    }
    let l = match (s.state.graphic_layers.first().copied().filter(|l| *l < n), forward) {
        (Some(l), true) => (l + 1) % n,
        (Some(l), false) => (l + n - 1) % n,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    s.state.selection = vec![clip];
    s.state.graphic_layers = vec![l];
    Ok(json!({"clip": clip.0, "layer": l}))
}

fn has_two_layers(s: &Session) -> std::result::Result<(), String> {
    has_graphic(s)?;
    if s.state.graphic_layers.len() < 2 { Err("select two or more graphic layers".into()) } else { Ok(()) }
}

fn has_three_layers(s: &Session) -> std::result::Result<(), String> {
    has_graphic(s)?;
    if s.state.graphic_layers.len() < 3 { Err("select three or more graphic layers".into()) } else { Ok(()) }
}

fn has_graphics_in_seq(s: &Session) -> std::result::Result<(), String> {
    has_seq(s)?;
    if graphic_clips(s).is_empty() { Err("the sequence has no graphics".into()) } else { Ok(()) }
}

const ALIGN_PARAMS: &str = r#"{"clip":id?,"layers":[n]|"uids":[uid]? (default: the selected layers; selected video clips move by Motion Position)}"#;

macro_rules! align_cmd {
    ($id:literal, $label:literal, $menu:expr, $how:literal, $mode:expr, $en:expr) => {
        spec($id, $label, &["Graphics", $menu], None, ALIGN_PARAMS, $en, |s, p| align_layers(s, p, $how, $mode))
    };
}

macro_rules! arrange_cmd {
    ($id:literal, $label:literal, $sc:literal, $to:literal) => {
        spec($id, $label, &["Graphics", "Arrange"], Some($sc), r#"{"clip":id?,"layer":n?,"uid":uid?}"#, has_graphic, |s, p| arrange_layer(s, p, json!($to)))
    };
}

fn new_shape_cmd(s: &mut Session, p: &Value, shape: &str) -> Result<Value> {
    let mut q = p.clone();
    q["shape"] = json!(shape);
    (find_spec("graphics.newShape")?.run)(s, &q)
}

fn find_spec(id: &str) -> Result<CommandSpec> {
    commands().into_iter().find(|c| c.id == id).ok_or_else(|| EngineError::UnknownCommand(id.to_string()))
}

/// Graphics menu commands (New Layer shapes, Align/Distribute/Arrange/Select submenus, resets).
fn menu_commands() -> Vec<CommandSpec> {
    const F: &str = "Align to Video Frame";
    const G: &str = "Align to Video Frame as Group";
    const S: &str = "Align to Selection";
    const D: &[&str] = &["Graphics", "Distribute"];
    const SEL: &[&str] = &["Graphics", "Select"];
    vec![
        spec(
            "graphics.newVerticalText",
            "Vertical Text",
            &["Graphics", "New Layer"],
            None,
            r#"{"text":str="New Text","position":[x,y]?,"clip":id?,"size":px=100,"seconds":f64=5,"time":ticks?}"#,
            has_seq,
            |s, p| {
                let mut p = if p.is_object() { p.clone() } else { json!({}) };
                p["vertical"] = json!(true);
                (find_spec("graphics.newText")?.run)(s, &p)
            },
        ),
        spec(
            "graphics.newRectangle",
            "Rectangle",
            &["Graphics", "New Layer"],
            Some("Cmd+Alt+R"),
            r#"{"position":[x,y]?,"size":[w,h]=[400,200],"clip":id?,"seconds":f64=5,"track":index?,"time":ticks?}"#,
            has_seq,
            |s, p| new_shape_cmd(s, p, "rectangle"),
        ),
        spec(
            "graphics.newEllipse",
            "Ellipse",
            &["Graphics", "New Layer"],
            Some("Cmd+Alt+E"),
            r#"{"position":[x,y]?,"size":[w,h]=[400,200],"clip":id?,"seconds":f64=5,"track":index?,"time":ticks?}"#,
            has_seq,
            |s, p| new_shape_cmd(s, p, "ellipse"),
        ),
        spec(
            "graphics.newPolygon",
            "Polygon",
            &["Graphics", "New Layer"],
            None,
            r#"{"position":[x,y]?,"size":[w,h]=[300,300],"sides":n=6,"clip":id?,"seconds":f64=5,"track":index?,"time":ticks?}"#,
            has_seq,
            |s, p| {
                let mut q = if p.is_object() { p.clone() } else { json!({}) };
                if q.get("size").is_none() {
                    q["size"] = json!([300, 300]);
                }
                let r = new_shape_cmd(s, &q, "polygon")?;
                if let Some(n) = f64_p(p, "sides") {
                    // fold the side count into the same undo step
                    let clip = ClipId(r["clip"].as_u64().unwrap_or(0));
                    let (_, ei) = layer_effect_index(s, clip, &json!({"layer": r["layer"]}))?;
                    let mut props = serde_json::Map::new();
                    props.insert("sides".into(), json!(n));
                    let ph = s.playhead();
                    let before = s.history.undo.len();
                    set_props(s, clip, ei, &props, ph, "Change Graphic Property", None)?;
                    if s.history.undo.len() > before {
                        s.history.undo.pop();
                    }
                }
                Ok(r)
            },
        ),
        spec(
            "graphics.newFromFile",
            "From file…",
            &["Graphics", "New Layer"],
            None,
            r#"{"path":str,"time":ticks?,"track":index?} (imports the image or video and places it above the clips at the playhead)"#,
            has_seq,
            |s, p| {
                let path = str_p(p, "path").ok_or_else(|| bad("graphics.newFromFile", "need `path`"))?.to_string();
                let r = s.execute("file.import", json!({"paths": [path]}))?;
                let item = r["items"].as_array().and_then(|a| a.first()).and_then(Value::as_u64).map(ItemId).ok_or_else(|| {
                    bad(
                        "graphics.newFromFile",
                        r["errors"].as_array().and_then(|e| e.first()).and_then(Value::as_str).unwrap_or("nothing imported").to_string(),
                    )
                })?;
                let pi = s.project.item(item).ok_or_else(|| bad("graphics.newFromFile", "no such item"))?;
                if matches!(&pi.kind, ItemKind::Media(m) if m.info.video.is_none()) {
                    return Err(bad("graphics.newFromFile", "the file has no picture"));
                }
                let (name, dur) = (pi.name.clone(), pi.duration());
                let clip = place_video_clip(s, "graphics.newFromFile", &name, p, "New Layer from File", Vec::new(), move |_, _| (item, dur))?;
                s.state.graphic_layers.clear();
                Ok(json!({"clip": clip.0, "item": item.0}))
            },
        ),
        align_cmd!("graphics.alignFrame.left", "Left", F, "left", AlignTo::Frame, has_graphic_or_clip),
        align_cmd!("graphics.alignFrame.hcenter", "Center Horizontally", F, "hcenter", AlignTo::Frame, has_graphic_or_clip),
        align_cmd!("graphics.alignFrame.right", "Right", F, "right", AlignTo::Frame, has_graphic_or_clip),
        align_cmd!("graphics.alignFrame.top", "Top", F, "top", AlignTo::Frame, has_graphic_or_clip),
        align_cmd!("graphics.alignFrame.vcenter", "Center Vertically", F, "vcenter", AlignTo::Frame, has_graphic_or_clip),
        align_cmd!("graphics.alignFrame.bottom", "Bottom", F, "bottom", AlignTo::Frame, has_graphic_or_clip),
        align_cmd!("graphics.alignGroup.left", "Left", G, "left", AlignTo::FrameGroup, has_two_layers),
        align_cmd!("graphics.alignGroup.hcenter", "Center Horizontally", G, "hcenter", AlignTo::FrameGroup, has_two_layers),
        align_cmd!("graphics.alignGroup.right", "Right", G, "right", AlignTo::FrameGroup, has_two_layers),
        align_cmd!("graphics.alignGroup.top", "Top", G, "top", AlignTo::FrameGroup, has_two_layers),
        align_cmd!("graphics.alignGroup.vcenter", "Center Vertically", G, "vcenter", AlignTo::FrameGroup, has_two_layers),
        align_cmd!("graphics.alignGroup.bottom", "Bottom", G, "bottom", AlignTo::FrameGroup, has_two_layers),
        align_cmd!("graphics.alignSelection.left", "Left", S, "left", AlignTo::Selection, has_two_layers),
        align_cmd!("graphics.alignSelection.hcenter", "Center Horizontally", S, "hcenter", AlignTo::Selection, has_two_layers),
        align_cmd!("graphics.alignSelection.right", "Right", S, "right", AlignTo::Selection, has_two_layers),
        align_cmd!("graphics.alignSelection.top", "Top", S, "top", AlignTo::Selection, has_two_layers),
        align_cmd!("graphics.alignSelection.vcenter", "Center Vertically", S, "vcenter", AlignTo::Selection, has_two_layers),
        align_cmd!("graphics.alignSelection.bottom", "Bottom", S, "bottom", AlignTo::Selection, has_two_layers),
        spec("graphics.distributeVertically", "Distribute Vertically", D, None, ALIGN_PARAMS, has_three_layers, |s, p| distribute_layers(s, p, true, false)),
        spec("graphics.distributeSpaceVertically", "Distribute Space Vertically", D, None, ALIGN_PARAMS, has_three_layers, |s, p| {
            distribute_layers(s, p, true, true)
        }),
        spec("graphics.distributeHorizontally", "Distribute Horizontally", D, None, ALIGN_PARAMS, has_three_layers, |s, p| {
            distribute_layers(s, p, false, false)
        }),
        spec("graphics.distributeSpaceHorizontally", "Distribute Space Horizontally", D, None, ALIGN_PARAMS, has_three_layers, |s, p| {
            distribute_layers(s, p, false, true)
        }),
        arrange_cmd!("graphics.bringToFront", "Bring to Front", "Cmd+Shift+]", "front"),
        arrange_cmd!("graphics.bringForward", "Bring Forward", "Cmd+]", "forward"),
        arrange_cmd!("graphics.sendBackward", "Send Backward", "Cmd+[", "backward"),
        arrange_cmd!("graphics.sendToBack", "Send to Back", "Cmd+Shift+[", "back"),
        spec("graphics.selectNextGraphic", "Select Next Graphic", SEL, None, "{}", has_graphics_in_seq, |s, _| select_graphic(s, true)),
        spec("graphics.selectPreviousGraphic", "Select Previous Graphic", SEL, None, "{}", has_graphics_in_seq, |s, _| select_graphic(s, false)),
        spec("graphics.selectNextLayer", "Select Next Layer", SEL, Some("Cmd+Alt+]"), "{}", has_graphic, |s, _| select_layer_step(s, true)),
        spec("graphics.selectPreviousLayer", "Select Previous Layer", SEL, Some("Cmd+Alt+["), "{}", has_graphic, |s, _| select_layer_step(s, false)),
        spec(
            "graphics.resetAllParameters",
            "Reset All Parameters",
            &["Graphics"],
            None,
            r#"{"clip":id?,"layers":[n]|"uids":[uid]? (default: the selected layers, else all)}"#,
            has_graphic,
            |s, p| {
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.resetAllParameters", "no graphic clip"))?;
                let frame = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).unwrap_or((1920, 1080));
                let want = listed_layers(s, clip, p)?.unwrap_or_else(|| s.state.graphic_layers.clone());
                let n = s.edit_sequence("Reset All Parameters", |q, _, _| {
                    let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let mut n = 0;
                    for (l, ei) in layer_indices(&it.effects).into_iter().enumerate() {
                        if want.is_empty() || want.contains(&l) {
                            graphic::reset_layer_params(&mut it.effects[ei]);
                            cfa4_project::resolve_auto_points(&mut it.effects[ei], frame, frame);
                            n += 1;
                        }
                    }
                    Ok(n)
                })?;
                Ok(json!({"clip": clip.0, "reset": n}))
            },
        ),
        spec(
            "graphics.resetDuration",
            "Reset Duration",
            &["Graphics"],
            None,
            r#"{"clip":id?,"seconds":f64=5 (the default graphic duration; limited by the next clip on the track)}"#,
            has_graphic,
            |s, p| {
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.resetDuration", "no graphic clip"))?;
                let seconds = f64_p(p, "seconds").unwrap_or(5.0).max(0.01);
                let d = s.edit_sequence("Reset Duration", |q, _, _| {
                    let rate = q.settings.frame_rate;
                    let want = rate.snap_nearest(Tick::from_seconds_f64(seconds)).max(rate.frame_duration());
                    let tr = q.video_tracks.iter_mut().find(|tr| tr.items.iter().any(|i| i.id == clip)).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let i = tr.items.iter().position(|i| i.id == clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let start = tr.items[i].start;
                    let limit = tr.items.get(i + 1).map_or(want, |n| n.start - start);
                    let d = want.min(limit).max(rate.frame_duration());
                    tr.items[i].duration = d;
                    Ok(d)
                })?;
                Ok(json!({"clip": clip.0, "duration": d.0}))
            },
        ),
    ]
}

/// Graphics ▸ Text Animator ▸ …: set the animator of the selected (or `layer`) text
/// layer; `duration` / `delay` (seconds) optional. See [`cfa4_project::text_animator`].
fn set_text_animator(s: &mut Session, p: &Value, kind: u32) -> Result<Value> {
    const CMD: &str = "graphics.textAnimator";
    let clip = target_clip(s, p).ok_or_else(|| bad(CMD, "select a graphic clip"))?;
    let (layer, ei) = layer_effect_index(s, clip, p)?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(CMD, "no such clip"))?;
    if it.effects.get(ei).is_none_or(|e| e.effect != graphic::TEXT_LAYER) {
        return Err(bad(CMD, "the selected layer is not a text layer"));
    }
    let mut props = serde_json::Map::new();
    props.insert("anim".into(), json!(kind));
    for (k, id) in [("duration", "anim_duration"), ("delay", "anim_delay")] {
        if let Some(v) = crate::commands::f64_p(p, k) {
            if !(0.0..=600.0).contains(&v) {
                return Err(bad(CMD, format!("`{k}` must be 0 … 600 seconds")));
            }
            props.insert(id.into(), json!(v));
        }
    }
    let t = s.playhead();
    let label = format!("Text Animator: {}", cfa4_project::text_animator::ANIMATOR_OPTS.get(kind as usize).copied().unwrap_or("None"));
    set_props(s, clip, ei, &props, t, &label, None)?;
    Ok(json!({"clip": clip.0, "layer": layer, "animator": cfa4_project::text_animator::ANIMATOR_OPTS.get(kind as usize)}))
}

fn has_text_layer(s: &Session) -> std::result::Result<(), String> {
    has_seq(s)?;
    let clip = target_clip(s, &Value::Null).ok_or("select a graphic clip with a text layer")?;
    let (_, ei) = layer_effect_index(s, clip, &Value::Null).map_err(|e| e.to_string())?;
    let seq = s.active_sequence().ok_or("no sequence is open")?;
    let ok = seq.find_item(clip).and_then(|(_, it)| it.effects.get(ei)).is_some_and(|e| e.effect == graphic::TEXT_LAYER);
    if ok { Ok(()) } else { Err("select a text layer".into()) }
}

pub fn commands() -> Vec<CommandSpec> {
    let mut v = vec![
        spec("graphics.textAnimator.none", "None", &["Graphics", "Text Animator"], None, ANIM_PARAMS, has_text_layer, |s, p| set_text_animator(s, p, 0)),
        spec("graphics.textAnimator.counter", "Counter", &["Graphics", "Text Animator"], None, ANIM_PARAMS, has_text_layer, |s, p| set_text_animator(s, p, 1)),
        spec("graphics.textAnimator.typewriter", "Typewriter", &["Graphics", "Text Animator"], None, ANIM_PARAMS, has_text_layer, |s, p| {
            set_text_animator(s, p, 2)
        }),
        spec("graphics.textAnimator.wordByWord", "Word by Word", &["Graphics", "Text Animator"], None, ANIM_PARAMS, has_text_layer, |s, p| {
            set_text_animator(s, p, 3)
        }),
        spec("graphics.textAnimator.scramble", "Scramble", &["Graphics", "Text Animator"], None, ANIM_PARAMS, has_text_layer, |s, p| {
            set_text_animator(s, p, 4)
        }),
        spec("graphics.textAnimator.glitchPop", "Glitch Pop", &["Graphics", "Text Animator"], None, ANIM_PARAMS, has_text_layer, |s, p| {
            set_text_animator(s, p, cfa4_project::text_animator::GLITCH_POP)
        }),
        spec(
            "graphics.newText",
            "Text",
            &["Graphics", "New Layer"],
            Some("Cmd+T"),
            r#"{"text":str="New Text","position":[x,y]? (point text: its alignment point on the first baseline; with `box`: the box's top-left corner),"box":[w,h]? (paragraph text wrapped in a box this size),"clip":id?,"newClip":bool?,"ref":str?,"vertical":bool=false,"size":px=100,"font":str?,"fontStyle":str?,"seconds":f64=5,"track":index?,"time":ticks?}"#,
            has_seq,
            |s, p| {
                let text = str_p(p, "text").unwrap_or("New Text").to_string();
                // Settings ▸ Graphics ▸ Text: smart quotes, ligatures, default font
                let gp = s.prefs.graphics.clone();
                let text = if gp.smart_quotes { crate::settings::smart_quotes(&text) } else { text };
                let (w, h) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).unwrap_or((1920, 1080));
                let pos = vec2_p(p, "position").unwrap_or(Vec2::new(w as f64 / 2.0, h as f64 / 2.0));
                let size = f64_p(p, "size").unwrap_or(100.0);
                let vertical = p.get("vertical").and_then(Value::as_bool) == Some(true);
                let mut layer = if vertical { graphic::new_vertical_text_layer(&text, pos, size) } else { new_text_layer(&text, pos, size) };
                if let Some(b) = vec2_p(p, "box").filter(|_| !vertical) {
                    for (id, v) in [("box_width", b.x), ("box_height", b.y)] {
                        layer.params.insert(id.into(), Param::new(ParamValue::Float(v.clamp(1.0, 100_000.0))));
                    }
                }
                layer.params.insert("ligatures".into(), Param::new(ParamValue::Bool(gp.ligatures)));
                if !gp.default_font.trim().is_empty() {
                    layer.params.insert("font".into(), Param::new(ParamValue::Text(gp.default_font.trim().into())));
                }
                for (k, id) in [("font", "font"), ("fontStyle", "font_style")] {
                    if let Some(v) = str_p(p, k) {
                        layer.params.insert(id.into(), Param::new(ParamValue::Text(v.into())));
                    }
                }
                let layer_ref = ref_p(s, "graphics.newText", p)?;
                let into = if p.get("newClip").and_then(Value::as_bool) == Some(true) { None } else { u64_p(p, "clip").map(ClipId) };
                let into = into.filter(|c| s.active_sequence().is_some_and(|q| is_graphic(s, q, *c)));
                let (clip, layer_i) = match into {
                    Some(c) => (c, add_layer(s, c, layer)?),
                    None => {
                        let name = text.lines().next().filter(|l| !l.trim().is_empty()).unwrap_or("Graphic").to_string();
                        (new_graphic_clip(s, "graphics.newText", layer, &name, p)?, 0)
                    }
                };
                Ok(created(s, clip, layer_i, layer_ref))
            },
        ),
        spec(
            "graphics.newShape",
            "Shape",
            &[],
            None,
            r#"{"shape":"rectangle|ellipse|polygon|path|line" (arrows and connectors: graphics.newLine),"position":[x,y]? (the shape's centre),"size":[w,h]=[400,200],"points":[[x,y],…]?,"clip":id? (add the shape to this graphic),"ref":str?,"seconds":f64=5,"track":index?,"time":ticks?}"#,
            has_seq,
            |s, p| {
                let shape = str_p(p, "shape").unwrap_or("rectangle").to_ascii_lowercase();
                let k = SHAPE_OPTS
                    .iter()
                    .position(|o| o.to_ascii_lowercase() == shape)
                    .ok_or_else(|| bad("graphics.newShape", format!("unknown shape `{shape}`")))? as u32;
                let (w, h) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).unwrap_or((1920, 1080));
                let pos = vec2_p(p, "position").unwrap_or(Vec2::new(w as f64 / 2.0, h as f64 / 2.0));
                let size = vec2_p(p, "size").unwrap_or(Vec2::new(400.0, 200.0));
                let points: Vec<[f32; 2]> = p
                    .get("points")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|q| Some([q.get(0)?.as_f64()? as f32, q.get(1)?.as_f64()? as f32])).collect())
                    .unwrap_or_default();
                if k == 3 && points.len() < 3 {
                    return Err(bad("graphics.newShape", "a path needs at least 3 points"));
                }
                if k == graphic::SHAPE_LINE && !points.is_empty() && !(2..=graphic::LINE_MAX_POINTS).contains(&points.len()) {
                    return Err(bad("graphics.newShape", "a line takes 2 to 64 points"));
                }
                let layer = new_shape_layer(k, pos, size, points);
                let layer_ref = ref_p(s, "graphics.newShape", p)?;
                let into = u64_p(p, "clip").map(ClipId).filter(|c| s.active_sequence().is_some_and(|q| is_graphic(s, q, *c)));
                let (clip, layer_i) = match into {
                    Some(c) => (c, add_layer(s, c, layer)?),
                    None => (new_graphic_clip(s, "graphics.newShape", layer, "Shape", p)?, 0),
                };
                Ok(created(s, clip, layer_i, layer_ref))
            },
        ),
        spec(
            "graphics.newMedia",
            "Media Layer",
            &[],
            None,
            r#"{"item":id? (a picture or video project item; default: the one selected in the Project panel),"position":[x,y]? (the layer's centre),"size":[w,h]? (default: the item's frame, fitted in the sequence frame),"clip":id? (add the layer to this graphic),"ref":str?,"seconds":f64=5,"track":index?,"time":ticks?}"#,
            has_seq,
            |s, p| {
                let item = u64_p(p, "item")
                    .map(ItemId)
                    .or_else(|| s.state.project_selection.first().copied())
                    .ok_or_else(|| bad("graphics.newMedia", "select a picture or video in the Project panel"))?;
                let pi = s.project.item(item).ok_or_else(|| bad("graphics.newMedia", "no such item"))?;
                // only pictures and videos: a graphic or a sequence inside a graphic could contain itself
                match &pi.kind {
                    ItemKind::Media(m) if m.info.video.is_some() => {}
                    ItemKind::Subclip { .. } => {}
                    _ => return Err(bad("graphics.newMedia", "the item has no picture")),
                }
                let name = pi.name.clone();
                let (w, h) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).unwrap_or((1920, 1080));
                let (fw, fh) = (f64::from(w.max(1)), f64::from(h.max(1)));
                let pos = vec2_p(p, "position").unwrap_or(Vec2::new(fw / 2.0, fh / 2.0));
                let size = vec2_p(p, "size").unwrap_or_else(|| {
                    let (iw, ih) = s.project.source_size(item).map_or((fw, fh), |(a, b)| (f64::from(a.max(1)), f64::from(b.max(1))));
                    let k = (fw / iw).min(fh / ih).min(1.0);
                    Vec2::new(iw * k, ih * k)
                });
                if !(size.x.is_finite() && size.y.is_finite() && size.x > 0.0 && size.y > 0.0) {
                    return Err(bad("graphics.newMedia", "`size` must be positive"));
                }
                let layer = new_media_layer(item, pos, size);
                let layer_ref = ref_p(s, "graphics.newMedia", p)?;
                let into = u64_p(p, "clip").map(ClipId).filter(|c| s.active_sequence().is_some_and(|q| is_graphic(s, q, *c)));
                let (clip, layer_i) = match into {
                    Some(c) => (c, add_layer(s, c, layer)?),
                    None => (new_graphic_clip(s, "graphics.newMedia", layer, &name, p)?, 0),
                };
                Ok(created(s, clip, layer_i, layer_ref))
            },
        ),
        spec(
            "graphics.setText",
            "Edit Text",
            &[],
            None,
            r#"{"clip":id?,"layer":n|name?,"uid":uid?,"text":str,"merge":bool? (coalesce with the previous Edit Text undo step)}"#,
            has_graphic,
            |s, p| {
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.setText", "no graphic clip"))?;
                let (_, ei) = layer_effect_index(s, clip, p)?;
                let text = str_p(p, "text").ok_or_else(|| bad("graphics.setText", "need `text`"))?.to_string();
                let merge = p.get("merge").and_then(Value::as_bool).unwrap_or(false) && s.history.undo.last().is_some_and(|h| h.0 == "Edit Text");
                let mut props = serde_json::Map::new();
                props.insert("text".into(), Value::String(text));
                let ph = s.playhead();
                set_props(s, clip, ei, &props, ph, "Edit Text", None)?;
                if merge && s.history.undo.len() >= 2 {
                    // keep the snapshot from before the typing session
                    s.history.undo.pop();
                }
                Ok(Value::Null)
            },
        ),
        spec(
            "graphics.set",
            "Set Graphic Properties",
            &[],
            None,
            r##"{"clip":id?,"clips":[id]? (instead of `clip`: the same props on that layer of each listed graphic clip, as one undo step),"layer":n|name?,"uid":uid?,"props":{"font":"Inter","font_style":"Bold","size":120,"align":"center","tracking":50,"leading":0,"fill_color":"#ffcc00","stroke":true,"stroke_width":6,"background":true,"shadow":true,"position":[x,y],"scale":100,"rotation":0,"opacity":100,…},"time":ticks?,"merge":bool|key?,"begin":bool?,"shown":bool? (true: `position` is where the layer is shown, after its pins: a monitor drag)}"##,
            has_graphic,
            |s, p| {
                if p.get("clips").is_some() {
                    return set_on_clips(s, p);
                }
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.set", "no graphic clip"))?;
                let (_, ei) = layer_effect_index(s, clip, p)?;
                let mut props = p.get("props").and_then(Value::as_object).ok_or_else(|| bad("graphics.set", "need `props`"))?.clone();
                let tl = time_p(s, p, "").unwrap_or_else(|| s.playhead());
                // a monitor drag says where the layer is shown; panels edit the authored Position
                if bool_p(p, "shown").unwrap_or(false) {
                    pinned_position(s, clip, ei, &mut props, tl);
                }
                // `merge`: a drag of a property is one undo step; `begin` starts a new one (#201)
                let merge = s.merge_from(p, || format!("graphics.set:{}:{ei}", clip.0));
                let keyframe = bool_p(p, "keyframe").unwrap_or(false);
                let counts = set_props_on(s, &[(clip, ei)], &props, tl, "Change Graphic Property", merge.as_deref(), keyframe)?;
                // unchanged for a call without `keyframe`: nothing to report
                Ok(if keyframe { keyframe_counts(counts) } else { Value::Null })
            },
        ),
        spec(
            "graphics.setTextType",
            "Text Layer Type",
            &[],
            None,
            r#"{"clip":id?,"layer":n|name?,"uid":uid?,"type":"point|paragraph" (point: no box, handles scale the text; paragraph: the text wraps in a box that handles resize)}"#,
            has_graphic,
            set_text_type,
        ),
        spec(
            "graphics.moveLayers",
            "Move Graphic Layers",
            &[],
            None,
            r#"{"clip":id?,"layers":[n]? (default: the selected layers),"delta":[dx,dy] (graphic pixels)}"#,
            has_graphic,
            |s, p| {
                // #2186: several selected layers dragged together on the Program monitor move as one
                // undo step, each keeping its place relative to the others (pinned layers keep
                // following their targets from the new place, as with Align)
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.moveLayers", "no graphic clip"))?;
                let mut layers = layers_p(s, clip, p)?;
                layers.sort_unstable();
                layers.dedup();
                let d =
                    vec2_p(p, "delta").filter(|d| d.x.is_finite() && d.y.is_finite()).ok_or_else(|| bad("graphics.moveLayers", "need `delta`: [dx, dy]"))?;
                let (boxes, _) = layer_boxes(s, clip, &layers)?;
                let moves = boxes.into_iter().map(|(ei, own, _)| (ei, Vec2::new(own.x + d.x, own.y + d.y))).collect();
                move_layers(s, clip, moves, "Move Graphic Layers")?;
                Ok(json!({"clip": clip.0, "layers": layers}))
            },
        ),
        spec("graphics.selectLayer", "Select Graphic Layer", &[], None, r#"{"clip":id?,"layers":[n]|"uids":[uid]}"#, has_graphic, |s, p| {
            let clip = target_clip(s, p).ok_or_else(|| bad("graphics.selectLayer", "no graphic clip"))?;
            let layers = listed_layers(s, clip, p)?.unwrap_or_default();
            s.state.selection = vec![clip];
            s.state.graphic_layers = layers;
            Ok(Value::Null)
        }),
        spec("graphics.deleteLayer", "Delete Graphic Layer", &[], None, r#"{"clip":id?,"layer":n?,"uid":uid?}"#, has_graphic, |s, p| {
            let clip = target_clip(s, p).ok_or_else(|| bad("graphics.deleteLayer", "no graphic clip"))?;
            let (_, ei) = layer_effect_index(s, clip, p)?;
            let (size, at) = (crate::graphic_lines::canvas_of(s, clip), s.playhead());
            s.edit_sequence("Delete Graphic Layer", |q, _, st| {
                let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                crate::graphic_lines::release_ties_to(it, ei, size, at);
                it.effects.remove(ei);
                st.graphic_layers.clear();
                Ok(())
            })?;
            Ok(Value::Null)
        }),
        spec(
            "graphics.group",
            "Group",
            &[],
            None,
            r#"{"clip":id?,"layers":[n]|"uids":[uid]? (default: the selected layers)} (puts the layers in a new group layer that moves, turns, scales, fades and staggers them together; returns the group's layer index)"#,
            has_graphic,
            |s, p| {
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.group", "no graphic clip"))?;
                let want = layers_p(s, clip, p)?;
                let (centre, members) = {
                    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
                    let (_, it) = seq.find_item(clip).ok_or_else(|| bad("graphics.group", "no such clip"))?;
                    let size = match s.project.item(it.item).map(|p| &p.kind) {
                        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
                        _ => (seq.settings.width, seq.settings.height),
                    };
                    let idx = layer_indices(&it.effects);
                    // a group is never put in a group
                    let members: Vec<usize> = want
                        .iter()
                        .filter_map(|l| idx.get(*l).copied())
                        .filter(|&ei| it.effects.get(ei).is_some_and(|e| e.effect != graphic::GROUP_LAYER))
                        .collect();
                    let mt = it.source_time_at(s.playhead().clamp(it.start, it.end() - Tick(1)));
                    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                    for (ei, sp) in item_layer_specs(it, mt, size) {
                        if members.contains(&ei) {
                            let q = quad_bounds(&layer_quad(&sp));
                            b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[2]), b[3].max(q[3])];
                        }
                    }
                    let c = if b[0] <= b[2] && b.iter().all(|v| v.is_finite()) {
                        Vec2::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
                    } else {
                        Vec2::new(f64::from(size.0) / 2.0, f64::from(size.1) / 2.0)
                    };
                    (c, members)
                };
                if members.is_empty() {
                    return Err(bad("graphics.group", "select the layers to group (a group cannot go in a group)"));
                }
                let layer_ref = ref_p(s, "graphics.group", p)?;
                let n = s.edit_sequence("Group Layers", |q, _, st| {
                    let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let idx = layer_indices(&it.effects);
                    let mut next = idx.iter().filter_map(|&ei| it.effects.get(ei)).map(cfa4_project::gtemplate::layer_uid).max().unwrap_or(0).saturating_add(1);
                    let gid = next;
                    next = next.saturating_add(1);
                    for &ei in &members {
                        let Some(x) = it.effects.get_mut(ei) else { continue };
                        let extra = x.layer.get_or_insert_with(Default::default);
                        if extra.uid == 0 {
                            extra.uid = next;
                            next = next.saturating_add(1);
                        }
                        extra.group = gid;
                    }
                    let mut g = graphic::new_group_layer(centre);
                    g.layer.get_or_insert_with(Default::default).uid = gid;
                    // just in front of its front-most member
                    let at = members.iter().max().map_or(it.effects.len(), |m| m + 1).min(it.effects.len());
                    it.effects.insert(at, g);
                    let n = layer_indices(&it.effects).iter().position(|&ei| ei == at).unwrap_or(0);
                    st.selection = vec![clip];
                    st.graphic_layers = vec![n];
                    Ok(n)
                })?;
                Ok(created(s, clip, n, layer_ref))
            },
        ),
        spec(
            "graphics.newCamera",
            "Camera",
            &[],
            None,
            r#"{"clip":id?} (adds the graphic's 2.5D camera, in front of its layers, or selects the one it has; returns its layer index)"#,
            has_graphic,
            |s, p| {
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.newCamera", "no graphic clip"))?;
                let (size, existing) = {
                    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
                    let (_, it) = seq.find_item(clip).ok_or_else(|| bad("graphics.newCamera", "no such clip"))?;
                    let size = match s.project.item(it.item).map(|p| &p.kind) {
                        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
                        _ => (seq.settings.width, seq.settings.height),
                    };
                    let idx = layer_indices(&it.effects);
                    (size, idx.iter().position(|&ei| it.effects.get(ei).is_some_and(|e| e.effect == graphic::CAMERA_LAYER)))
                };
                // one camera per graphic
                if let Some(n) = existing {
                    s.state.selection = vec![clip];
                    s.state.graphic_layers = vec![n];
                    let layer_ref = ref_p(s, "graphics.newCamera", p)?;
                    return Ok(created(s, clip, n, layer_ref));
                }
                let cam = graphic::new_camera_layer(Vec2::new(f64::from(size.0) / 2.0, f64::from(size.1) / 2.0));
                let layer_ref = ref_p(s, "graphics.newCamera", p)?;
                let n = add_layer(s, clip, cam)?;
                Ok(created(s, clip, n, layer_ref))
            },
        ),
        spec(
            "graphics.addInkStroke",
            "Add Ink Stroke",
            &[],
            None,
            r##"{"clip":id?,"uid":uid?|"layer":n? (an Ink layer; default: the front-most Ink layer of the graphic, or a new one),"stroke":{"color":"#rrggbb","width":px,"opacity":0..1,"brush":"pen"|"eraser"?,"start":ticks?,"points":[{"x":px,"y":px,"pressure":0..1?,"tilt":[deg,deg]?}]}} (one pen stroke in image coordinates: one command, one undo step; bad points are dropped, a layer holds at most 5000 strokes and a stroke 20000 points; returns the clip, layer, uid and the stroke's id)"##,
            has_graphic,
            |s, p| {
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.addInkStroke", "no graphic clip"))?;
                let stroke: cfa4_project::graphic_ink::InkStroke = serde_json::from_value(p.get("stroke").cloned().unwrap_or(Value::Null))
                    .map_err(|e| bad("graphics.addInkStroke", format!("`stroke` is not a valid stroke: {e}")))?;
                // refuse a bad stroke before anything is changed
                stroke.sanitize().map_err(|e| bad("graphics.addInkStroke", e.to_string()))?;
                let wanted = if p.get("uid").is_some_and(|v| !v.is_null()) || p.get("layer").is_some_and(|v| !v.is_null()) {
                    let (_, ei) = layer_effect_index(s, clip, p)?;
                    Some(ei)
                } else {
                    None
                };
                let (n, id) = s.edit_sequence("Draw Stroke", |q, _, st| {
                    let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let ei = match wanted {
                        Some(ei) => {
                            if it.effects.get(ei).is_none_or(|e| e.effect != graphic::INK_LAYER) {
                                return Err(bad("graphics.addInkStroke", "the layer is not an Ink layer"));
                            }
                            ei
                        }
                        None => match it.effects.iter().rposition(|e| e.effect == graphic::INK_LAYER) {
                            Some(ei) => ei,
                            None => {
                                // the first stroke makes the layer, in front, in the same undo step
                                let mut layer = graphic::new_ink_layer();
                                let pos = layer_indices(&it.effects).last().map_or(it.effects.len(), |l| l + 1);
                                layer.layer.get_or_insert_with(Default::default).uid = crate::layer_ids::next_uid(&it.effects);
                                it.effects.insert(pos, layer);
                                pos
                            }
                        },
                    };
                    let e = it.effects.get_mut(ei).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let strokes = &mut e.layer.get_or_insert_with(Default::default).ink;
                    let id = cfa4_project::graphic_ink::push_stroke(strokes, &stroke).map_err(|e| bad("graphics.addInkStroke", e.to_string()))?;
                    let n = layer_indices(&it.effects).iter().position(|&x| x == ei).unwrap_or(0);
                    st.selection = vec![clip];
                    st.graphic_layers = vec![n];
                    Ok((n, id))
                })?;
                let mut out = created(s, clip, n, None);
                out["stroke"] = json!(id);
                Ok(out)
            },
        ),
        spec(
            "graphics.ungroup",
            "Ungroup",
            &[],
            None,
            r#"{"clip":id?,"layer":n?,"uid":uid? (the group, or one of its layers; default: the selected layer)} (removes the group layer; its layers stay where their own transforms put them)"#,
            has_graphic,
            |s, p| {
                let clip = target_clip(s, p).ok_or_else(|| bad("graphics.ungroup", "no graphic clip"))?;
                let (_, ei) = layer_effect_index(s, clip, p)?;
                s.edit_sequence("Ungroup Layers", |q, _, st| {
                    let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let e = it.effects.get(ei).ok_or(cfa4_edit::EditError::NoItem(clip))?;
                    let gid = if e.effect == graphic::GROUP_LAYER { cfa4_project::gtemplate::layer_uid(e) } else { graphic::layer_group(e) };
                    let gi = it.effects.iter().position(|g| g.effect == graphic::GROUP_LAYER && gid != 0 && cfa4_project::gtemplate::layer_uid(g) == gid);
                    let Some(gi) = gi else { return Err(bad("graphics.ungroup", "the layer is not in a group")) };
                    it.effects.remove(gi);
                    let mut freed = Vec::new();
                    for (l, ei) in layer_indices(&it.effects).into_iter().enumerate() {
                        if let Some(x) = it.effects.get_mut(ei).and_then(|e| e.layer.as_mut()).filter(|x| x.group == gid) {
                            x.group = 0;
                            freed.push(l);
                        }
                    }
                    st.graphic_layers = freed;
                    Ok(())
                })?;
                Ok(Value::Null)
            },
        ),
        spec(
            "graphics.arrangeLayer",
            "Arrange Graphic Layer",
            &[],
            None,
            r#"{"clip":id?,"layer":n?,"uid":uid?,"to":"front|back|forward|backward"|index}"#,
            has_graphic,
            |s, p| {
                let to = p.get("to").cloned().unwrap_or(json!("front"));
                arrange_layer(s, p, to)
            },
        ),
        spec(
            "graphics.align",
            "Align Layers",
            &[],
            None,
            r#"{"clip":id?,"layers":[n]|"uids":[uid]?,"align":"left|hcenter|right|top|vcenter|bottom","to":"frame|group|selection"="frame" (frame: each layer; group: the layers' union; one layer always aligns to the frame)}"#,
            has_graphic,
            |s, p| {
                let how = str_p(p, "align").ok_or_else(|| bad("graphics.align", "need `align`"))?.to_string();
                let mode = match str_p(p, "to") {
                    Some("selection") => AlignTo::Selection,
                    Some("group") => AlignTo::FrameGroup,
                    _ => AlignTo::Frame,
                };
                align_layers(s, p, &how, mode)
            },
        ),
        spec(
            "graphics.distribute",
            "Distribute Layers",
            &[],
            None,
            r#"{"clip":id?,"layers":[n]|"uids":[uid] (3 or more)?,"axis":"horizontal|vertical","space":bool=false (equal gaps instead of equal centre spacing)}"#,
            has_graphic,
            |s, p| {
                let vertical = str_p(p, "axis") == Some("vertical");
                let space = p.get("space").and_then(Value::as_bool).unwrap_or(false);
                distribute_layers(s, p, vertical, space)
            },
        ),
        query("graphics.list", "List Graphic Layers", r#"{"clip":id?}"#, |s, p| {
            let clip = target_clip(s, p).ok_or_else(|| bad("graphics.list", "no graphic clip"))?;
            list_layers(s, clip)
        }),
        query("graphics.describe", "Describe Graphic", r#"{"clip":id?} (every layer with its uid, parameters and keyframes)"#, |s, p| {
            let clip = target_clip(s, p).ok_or_else(|| bad("graphics.describe", "no graphic clip"))?;
            crate::graphic_describe::describe(s, clip)
        }),
        query("fonts.list", "List Fonts", r#"{"system":bool=true (scan the system font folders)}"#, |_, p| {
            if p.get("system").and_then(Value::as_bool).unwrap_or(true) {
                cfa4_text::fonts::scan_system();
            }
            Ok(json!(cfa4_text::families().into_iter().map(|(f, st)| json!({"family": f, "styles": st})).collect::<Vec<_>>()))
        }),
    ];
    v.extend(menu_commands());
    v
}

#[cfg(test)]
#[path = "graphics_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "graphic_ink_tests.rs"]
mod ink_tests;
