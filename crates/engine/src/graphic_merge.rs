//! Keeping hand-made changes when a generated graphic is generated again
//! (CFA4-OPENFILM-CAPABILITY-ADAPTATION-001, OF-2).
//!
//! A clip made by a generator (a graphics template, or an agent's scene) remembers a fingerprint
//! of every value the generator wrote ([`GraphicMeta::baseline`]). An update is a three-way merge
//! of that baseline, the clip as it is now and the new content: a value changed by hand stays; if
//! the generator changed it too, it is reported as a conflict.
//!
//! | command | does |
//! |---|---|
//! | `graphics.template.update` | brings a template graphic up to the template's current content |
//! | `graphics.regenerate.apply` | applies a new version of an agent's scene (or creates one) |
//! | `graphics.template.resetValue` | puts chosen values back to the template's |
//!
//! A *unit* is what is kept or replaced as a whole: a parameter with all its keyframes (the
//! character styles go with `text`), `enabled`, `pin`, `group`, `media` and `masks`.

use std::collections::{BTreeMap, BTreeSet};

use cfa4_geom::Vec2;
use cfa4_project::graphic::{self, layer_display_name, new_media_layer, new_shape_layer, new_text_layer};
use cfa4_project::graphic_design::{GraphicMeta, LayerBaseline, PinTarget};
use cfa4_project::gtemplate::{TemplateLink, layer_uid};
use cfa4_project::{ClipId, EffectInstance, Interpolation, ItemKind, Keyframe, Param, ParamValue, TrackItem};
use cfa4_time::Tick;
use serde_json::{Map, Value, json};

use crate::commands::{CommandSpec, always, bad, has_seq, str_p, u64_p};
use crate::graphic_templates::{find_template, register_fonts};
use crate::graphics::{graphic_source, place_video_clip, target_clip, to_param};
use crate::{EngineError, Result, Session};

/// Most layers and keyframes one proposal may carry.
const MAX_LAYERS: usize = 256;
const MAX_KEYFRAMES: usize = 4096;

// ------------------------------------------------------------------------------------------------
// Units and fingerprints
// ------------------------------------------------------------------------------------------------

/// The units of a layer.
fn units(e: &EffectInstance) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = ["enabled", "pin", "group", "media", "masks"].into_iter().map(String::from).collect();
    if let Some(def) = e.def() {
        out.extend(def.params.iter().map(|d| d.id.to_string()));
    }
    out.extend(e.params.keys().cloned());
    out
}

/// A parameter as stored, or at its definition's default.
fn effective(e: &EffectInstance, id: &str) -> Option<Param> {
    e.params.get(id).cloned().or_else(|| e.def().and_then(|d| d.param(id)).map(|d| Param::new(d.default.clone())))
}

/// The value of a unit as JSON.
fn unit_value(e: &EffectInstance, unit: &str) -> Value {
    let x = e.layer.as_deref();
    match unit {
        "enabled" => json!(e.enabled),
        "pin" => x.and_then(|x| x.pin.as_ref()).and_then(|p| serde_json::to_value(p).ok()).unwrap_or(Value::Null),
        "group" => json!(x.map_or(0, |x| x.group)),
        "media" => json!(x.and_then(|x| x.item).map(|i| i.0)),
        "masks" => serde_json::to_value(&e.masks).unwrap_or(Value::Null),
        id => {
            let p = effective(e, id).and_then(|p| serde_json::to_value(p).ok()).unwrap_or(Value::Null);
            match x.map(|x| &x.runs) {
                Some(runs) if id == "text" && !runs.is_empty() => json!({"param": p, "runs": serde_json::to_value(runs).unwrap_or_default()}),
                _ => p,
            }
        }
    }
}

/// Write `v` so that the same value always reads the same, also after a save and reload: floats
/// to ten significant digits, object keys in order.
fn canonical(v: &Value, out: &mut String) {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(x) if n.is_f64() => out.push_str(&format!("{:.9e}", if x == 0.0 { 0.0 } else { x })),
            _ => out.push_str(&n.to_string()),
        },
        Value::Array(a) => {
            out.push('[');
            for x in a {
                canonical(x, out);
                out.push(',');
            }
            out.push(']');
        }
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            out.push('{');
            for k in keys {
                out.push_str(k);
                out.push(':');
                if let Some(x) = o.get(k) {
                    canonical(x, out);
                }
                out.push(',');
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// FNV-1a of a unit's canonical value.
fn fingerprint(e: &EffectInstance, unit: &str) -> u64 {
    let mut s = String::new();
    canonical(&unit_value(e, unit), &mut s);
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn layer_baseline(e: &EffectInstance, source: u64) -> LayerBaseline {
    LayerBaseline { uid: layer_uid(e), source, units: units(e).into_iter().map(|u| (u.clone(), fingerprint(e, &u))).collect() }
}

/// The baseline of a freshly generated clip.
pub(crate) fn baseline_of(effects: &[EffectInstance]) -> Vec<LayerBaseline> {
    effects.iter().filter(|e| graphic::is_layer(e) && layer_uid(e) != 0).map(|e| layer_baseline(e, layer_uid(e))).collect()
}

/// Take the current value of `unit` of `e` as the generated one (a generator that writes a
/// property after the clip was made).
pub(crate) fn rebaseline(base: &mut [LayerBaseline], e: &EffectInstance, unit: &str) {
    if let Some(b) = base.iter_mut().find(|b| b.uid == layer_uid(e)) {
        b.units.insert(unit.to_string(), fingerprint(e, unit));
    }
}

/// Whether `unit` of `e` was changed since it was generated.
pub(crate) fn is_manual(base: &LayerBaseline, e: &EffectInstance, unit: &str) -> bool {
    base.units.get(unit).is_some_and(|f| *f != fingerprint(e, unit))
}

/// Make `unit` of `to` the same as in `from`.
fn copy_unit(from: &EffectInstance, to: &mut EffectInstance, unit: &str) {
    let x = from.layer.as_deref();
    match unit {
        "enabled" => to.enabled = from.enabled,
        "pin" => to.layer.get_or_insert_with(Default::default).pin = x.and_then(|x| x.pin.clone()),
        "group" => to.layer.get_or_insert_with(Default::default).group = x.map_or(0, |x| x.group),
        "media" => to.layer.get_or_insert_with(Default::default).item = x.and_then(|x| x.item),
        "masks" => to.masks = from.masks.clone(),
        id => {
            match from.params.get(id) {
                Some(p) => to.params.insert(id.to_string(), p.clone()),
                None => to.params.remove(id),
            };
            if id == "text" {
                to.layer.get_or_insert_with(Default::default).runs = x.map(|x| x.runs.clone()).unwrap_or_default();
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------
// The merge
// ------------------------------------------------------------------------------------------------

/// A layer of the new content.
struct Proposed {
    /// The layer's uid in the generator's content.
    source: u64,
    layer: EffectInstance,
    /// The units the new content states; `None` = all of them.
    states: Option<BTreeSet<String>>,
}

#[derive(Debug, Default)]
struct Merged {
    effects: Vec<EffectInstance>,
    baseline: Vec<LayerBaseline>,
    changes: Vec<Value>,
    conflicts: Vec<Value>,
    added: Vec<u64>,
    removed: Vec<u64>,
    /// Uid in the generator's content → uid in the clip.
    uids: BTreeMap<u64, u64>,
}

fn layer_info(e: &EffectInstance) -> Value {
    json!({"uid": layer_uid(e), "name": layer_display_name(e, 0)})
}

/// Point the group and pin of `e` (given in the generator's ids) at the clip's ids.
fn remap(e: &mut EffectInstance, uids: &BTreeMap<u64, u64>) {
    let Some(x) = e.layer.as_mut() else { return };
    if let Some(g) = uids.get(&x.group) {
        x.group = *g;
    }
    if let Some(pin) = x.pin.as_mut()
        && let PinTarget::Layer(t) = pin.to
        && let Some(n) = uids.get(&t)
    {
        pin.to = PinTarget::Layer(*n);
    }
}

/// Three-way merge of the clip's `effects`, their `baseline` and the `proposed` content. `take`
/// names the conflicting units to overwrite, as (clip uid, unit).
fn merge(effects: &[EffectInstance], baseline: &[LayerBaseline], proposed: Vec<Proposed>, take: &BTreeSet<(u64, String)>) -> Merged {
    let mut out = Merged { effects: effects.to_vec(), ..Default::default() };
    // the clip ids of the new content's layers: known ones keep theirs, new ones must be free
    let by_source: BTreeMap<u64, u64> = baseline.iter().map(|b| (b.source, b.uid)).collect();
    let mut used: BTreeSet<u64> = effects.iter().filter(|e| graphic::is_layer(e)).map(layer_uid).chain(baseline.iter().map(|b| b.uid)).collect();
    let mut next = used.iter().next_back().copied().unwrap_or(0).saturating_add(1);
    for p in &proposed {
        let uid = match by_source.get(&p.source) {
            Some(u) => *u,
            None if p.source != 0 && !used.contains(&p.source) => p.source,
            None => {
                while used.contains(&next) {
                    next = next.saturating_add(1);
                }
                next
            }
        };
        used.insert(uid);
        out.uids.insert(p.source, uid);
    }

    let find = |effects: &[EffectInstance], uid: u64| effects.iter().position(|e| graphic::is_layer(e) && layer_uid(e) == uid);
    let in_new: BTreeSet<u64> = proposed.iter().map(|p| p.source).collect();

    // layers the new content no longer has
    for b in baseline.iter().filter(|b| !in_new.contains(&b.source)) {
        let Some(i) = find(&out.effects, b.uid) else { continue };
        let Some(cur) = out.effects.get(i) else { continue };
        if b.units.keys().any(|u| is_manual(b, cur, u)) && !take.contains(&(b.uid, "layer".to_string())) {
            let mut c = layer_info(cur);
            c["param"] = json!("layer");
            c["proposed"] = Value::Null;
            out.conflicts.push(c);
            out.baseline.push(b.clone());
        } else {
            out.removed.push(b.uid);
            out.effects.remove(i);
        }
    }

    // where the next added layer goes: above the previous layer of the new content
    let mut after: Option<u64> = None;
    for mut p in proposed {
        let uid = out.uids.get(&p.source).copied().unwrap_or(0);
        p.layer.layer.get_or_insert_with(Default::default).uid = uid;
        remap(&mut p.layer, &out.uids);
        match baseline.iter().find(|b| b.source == p.source) {
            None => {
                let at = after
                    .and_then(|u| find(&out.effects, u))
                    .map(|i| i + 1)
                    .or_else(|| out.effects.iter().position(graphic::is_layer))
                    .unwrap_or(out.effects.len());
                out.baseline.push(layer_baseline(&p.layer, p.source));
                out.added.push(uid);
                out.effects.insert(at.min(out.effects.len()), p.layer);
                after = Some(uid);
            }
            Some(b) => {
                let mut base = b.clone();
                // a layer deleted by hand stays deleted, and stays remembered
                if let Some(cur) = find(&out.effects, b.uid).and_then(|i| out.effects.get_mut(i)) {
                    let stated = p.states.clone().unwrap_or_else(|| units(&p.layer));
                    for unit in stated {
                        let (now, new) = (fingerprint(cur, &unit), fingerprint(&p.layer, &unit));
                        let was = b.units.get(&unit).copied();
                        base.units.insert(unit.clone(), new);
                        if now == new || was == Some(new) {
                            continue;
                        }
                        let taken = was != Some(now);
                        if taken && !take.contains(&(b.uid, unit.clone())) {
                            let mut c = layer_info(cur);
                            c["param"] = json!(unit);
                            c["current"] = unit_value(cur, &unit);
                            c["proposed"] = unit_value(&p.layer, &unit);
                            out.conflicts.push(c);
                            continue;
                        }
                        let mut c = layer_info(cur);
                        c["param"] = json!(unit);
                        c["from"] = unit_value(cur, &unit);
                        c["to"] = unit_value(&p.layer, &unit);
                        c["taken"] = json!(taken);
                        out.changes.push(c);
                        copy_unit(&p.layer, cur, &unit);
                    }
                    after = Some(b.uid);
                }
                out.baseline.push(base);
            }
        }
    }
    out
}

fn answer(clip: Option<ClipId>, m: &Merged, dry: bool) -> Value {
    json!({
        "clip": clip.map(|c| c.0),
        "changes": m.changes,
        "conflicts": m.conflicts,
        "added": m.added,
        "removed": m.removed,
        "dryRun": dry,
    })
}

// ------------------------------------------------------------------------------------------------
// Commands
// ------------------------------------------------------------------------------------------------

fn item(s: &Session, clip: ClipId) -> Result<TrackItem> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    q.find_item(clip).map(|(_, it)| it.clone()).ok_or_else(|| bad("graphics", "no such clip"))
}

fn canvas(s: &Session, it: &TrackItem) -> Result<((u32, u32), (u32, u32))> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let frame = (q.settings.width, q.settings.height);
    let source = match s.project.item(it.item).map(|p| &p.kind) {
        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
        _ => frame,
    };
    Ok((frame, source))
}

/// The template's layers as they would be placed on the clip, with its new template link.
fn template_content(s: &Session, cmd: &str, it: &TrackItem) -> Result<(Vec<EffectInstance>, TemplateLink)> {
    let meta = it.graphic.as_deref();
    let link = meta.and_then(|m| m.template.as_ref()).ok_or_else(|| bad(cmd, "the graphic was not made from a template"))?;
    if meta.is_none_or(|m| m.baseline.is_empty()) {
        return Err(bad(
            cmd,
            "the graphic does not record what the template wrote (it was made before that was kept), so hand-made changes cannot be told apart; apply the template again",
        ));
    }
    let t = find_template(s, &link.id)?.template;
    register_fonts(&t);
    let (frame, source) = canvas(s, it)?;
    let (mut layers, m) = t.instantiate(frame);
    for l in &mut layers {
        cfa4_project::resolve_auto_points(l, frame, source);
    }
    let link = m.template.ok_or_else(|| bad(cmd, "the template has no identity"))?;
    Ok((layers, link))
}

/// Write `m` into the clip as one undo step.
fn commit(s: &mut Session, clip: ClipId, label: &str, m: Merged, controls: Option<TemplateLink>) -> Result<()> {
    s.edit_sequence(label, move |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let mut meta: GraphicMeta = it.graphic.as_deref().cloned().unwrap_or_default();
        meta.baseline = m.baseline;
        if let Some(mut link) = controls {
            for c in &mut link.controls {
                if let Some(u) = m.uids.get(&c.layer) {
                    c.layer = *u;
                }
            }
            meta.template = Some(link);
        }
        it.effects = m.effects;
        it.graphic = (!meta.is_empty()).then(|| Box::new(meta));
        Ok(())
    })?;
    s.state.graphic_layers.clear();
    Ok(())
}

fn dry_run(p: &Value) -> bool {
    p.get("dryRun").and_then(Value::as_bool).unwrap_or(false)
}

fn update_template(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.template.update";
    let clip = target_clip(s, p).ok_or_else(|| bad(CMD, "no graphic clip"))?;
    let it = item(s, clip)?;
    let (layers, link) = template_content(s, CMD, &it)?;
    let proposed = layers.into_iter().map(|l| Proposed { source: layer_uid(&l), layer: l, states: None }).collect();
    let baseline = it.graphic.as_deref().map(|m| m.baseline.as_slice()).unwrap_or_default();
    let m = merge(&it.effects, baseline, proposed, &BTreeSet::new());
    let dry = dry_run(p);
    let out = answer(Some(clip), &m, dry);
    let changed = !m.changes.is_empty() || !m.added.is_empty() || !m.removed.is_empty();
    let same_link = it.graphic.as_deref().and_then(|g| g.template.as_ref()).is_some_and(|l| *l == link);
    if !dry && (changed || !same_link || m.baseline != baseline) {
        commit(s, clip, "Update From Template", m, Some(link))?;
    }
    Ok(out)
}

fn reset_value(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.template.resetValue";
    let clip = target_clip(s, p).ok_or_else(|| bad(CMD, "no graphic clip"))?;
    let uid = u64_p(p, "uid").ok_or_else(|| bad(CMD, "need `uid`"))?;
    let params: Vec<&str> = p.get("params").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if params.is_empty() {
        return Err(bad(CMD, "need `params`: the values to put back"));
    }
    let it = item(s, clip)?;
    let (layers, _) = template_content(s, CMD, &it)?;
    let mut baseline = it.graphic.as_deref().map(|m| m.baseline.clone()).unwrap_or_default();
    let base = baseline.iter_mut().find(|b| b.uid == uid).ok_or_else(|| bad(CMD, "the layer did not come from the template"))?;
    let mut wanted = layers.into_iter().find(|l| layer_uid(l) == base.source).ok_or_else(|| bad(CMD, "the template no longer has this layer"))?;
    let uids: BTreeMap<u64, u64> = it.graphic.as_deref().map(|m| m.baseline.iter().map(|b| (b.source, b.uid)).collect()).unwrap_or_default();
    remap(&mut wanted, &uids);
    let mut effects = it.effects.clone();
    let cur = effects.iter_mut().find(|e| graphic::is_layer(e) && layer_uid(e) == uid).ok_or_else(|| bad(CMD, "no layer with that `uid`"))?;
    let known = units(&wanted);
    for unit in &params {
        if !known.contains(*unit) {
            return Err(bad(CMD, format!("the layer has no property `{unit}`")));
        }
        copy_unit(&wanted, cur, unit);
        base.units.insert((*unit).to_string(), fingerprint(&wanted, unit));
    }
    let m = Merged { effects, baseline, ..Default::default() };
    commit(s, clip, "Reset to Template Value", m, None)?;
    Ok(json!({"clip": clip.0, "uid": uid, "reset": params}))
}

/// One keyframe of a proposal, in the form `graphics.describe` gives.
fn keyframe(cmd: &str, template: &ParamValue, id: &str, k: &Value) -> Result<Keyframe> {
    let time = k.get("time").and_then(Value::as_i64).ok_or_else(|| bad(cmd, format!("`{id}`: a keyframe needs `time` (ticks)")))?;
    let value = k.get("value").and_then(|v| to_param(template, id, v)).ok_or_else(|| bad(cmd, format!("`{id}`: a keyframe value has the wrong type")))?;
    let mut out = Keyframe::new(Tick(time), value);
    if let Some(i) = k.get("interp") {
        out.interp = serde_json::from_value::<Interpolation>(i.clone()).map_err(|_| bad(cmd, format!("`{id}`: unknown interpolation")))?;
    }
    if let Some(x) = k.get("outInfluence").and_then(Value::as_f64) {
        out.out_influence = x.clamp(0.0, 1.0);
    }
    if let Some(x) = k.get("inInfluence").and_then(Value::as_f64) {
        out.in_influence = x.clamp(0.0, 1.0);
    }
    Ok(out)
}

/// A parameter of a proposal: a value, `{"keyframes":[…]}`, or an entry of `graphics.describe`.
fn param(cmd: &str, e: &EffectInstance, id: &str, v: &Value) -> Result<Param> {
    let default = e.def().and_then(|d| d.param(id)).map(|d| d.default.clone()).ok_or_else(|| bad(cmd, format!("no property `{id}`")))?;
    let (value, frames) = match v.as_object() {
        Some(o) if o.contains_key("value") || o.contains_key("keyframes") => (o.get("value"), o.get("keyframes").and_then(Value::as_array)),
        _ => (Some(v), None),
    };
    let mut out = Param::new(default.clone());
    if let Some(value) = value {
        out.value = to_param(&default, id, value).ok_or_else(|| bad(cmd, format!("`{id}`: value has the wrong type")))?;
    }
    if let Some(frames) = frames {
        if frames.len() > MAX_KEYFRAMES {
            return Err(bad(cmd, format!("`{id}`: more than {MAX_KEYFRAMES} keyframes")));
        }
        out.keyframes = frames.iter().map(|k| keyframe(cmd, &default, id, k)).collect::<Result<_>>()?;
        out.keyframes.sort_by_key(|k| k.time);
    }
    Ok(out)
}

/// The layers of a `graphics.regenerate.apply` request.
fn proposal(s: &Session, cmd: &str, p: &Value, baseline: &[LayerBaseline], effects: &[EffectInstance], frame: (u32, u32)) -> Result<Vec<Proposed>> {
    let list = p.get("layers").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or_else(|| bad(cmd, "need `layers`: the whole new scene"))?;
    if list.len() > MAX_LAYERS {
        return Err(bad(cmd, format!("more than {MAX_LAYERS} layers")));
    }
    let center = Vec2::new(f64::from(frame.0) / 2.0, f64::from(frame.1) / 2.0);
    let mut fresh = baseline.iter().map(|b| b.source.max(b.uid)).chain(effects.iter().map(layer_uid)).max().unwrap_or(0);
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(list.len());
    for l in list {
        let known = match l.get("uid").and_then(Value::as_u64) {
            Some(uid) => {
                let b = baseline
                    .iter()
                    .find(|b| b.uid == uid)
                    .ok_or_else(|| bad(cmd, format!("layer {uid} was not generated: leave hand-made layers out, and leave `uid` out for new ones")))?;
                if !seen.insert(uid) {
                    return Err(bad(cmd, format!("layer {uid} is listed twice")));
                }
                Some(b)
            }
            None => None,
        };
        let mut states = BTreeSet::new();
        let mut layer = match known {
            // an existing layer: what the proposal does not state stays as generated
            Some(b) => effects.iter().find(|e| graphic::is_layer(e) && layer_uid(e) == b.uid).cloned().unwrap_or_else(|| new_text_layer("", center, 100.0)),
            None => match str_p(l, "kind") {
                Some("text") => new_text_layer("", center, 100.0),
                Some("shape") => new_shape_layer(0, center, Vec2::new(400.0, 200.0), Vec::new()),
                Some("media") => {
                    let id = l
                        .get("media")
                        .and_then(|m| m.get("item"))
                        .and_then(Value::as_u64)
                        .ok_or_else(|| bad(cmd, "a media layer needs `media`: {\"item\": id}"))?;
                    let id = cfa4_project::ItemId(id);
                    s.project.item(id).ok_or_else(|| bad(cmd, format!("no project item {}", id.0)))?;
                    new_media_layer(id, center, Vec2::new(400.0, 225.0))
                }
                _ => return Err(bad(cmd, "a new layer needs `kind`: text, shape or media")),
            },
        };
        if let Some(name) = str_p(l, "name")
            && layer.def().is_some_and(|d| d.param("name").is_some())
        {
            layer.params.insert("name".into(), Param::new(ParamValue::Text(name.into())));
            states.insert("name".to_string());
        }
        if let Some(on) = l.get("enabled").and_then(Value::as_bool) {
            layer.enabled = on;
            states.insert("enabled".to_string());
        }
        if let Some(params) = l.get("params") {
            let params: &Map<String, Value> = params.as_object().ok_or_else(|| bad(cmd, "`params` must be an object"))?;
            for (id, v) in params {
                let new = param(cmd, &layer, id, v)?;
                if id == "text" {
                    layer.layer.get_or_insert_with(Default::default).runs.clear();
                }
                layer.params.insert(id.clone(), new);
                states.insert(id.clone());
            }
        }
        let source = match known {
            Some(b) => b.source,
            None => {
                fresh = fresh.saturating_add(1);
                fresh
            }
        };
        out.push(Proposed { source, layer, states: Some(states) });
    }
    Ok(out)
}

fn take_list(p: &Value) -> BTreeSet<(u64, String)> {
    let mut out = BTreeSet::new();
    for t in p.get("take").and_then(Value::as_array).into_iter().flatten() {
        let Some(uid) = t.get("uid").and_then(Value::as_u64) else { continue };
        for u in t.get("params").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            out.insert((uid, u.to_string()));
        }
    }
    out
}

fn regenerate(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.regenerate.apply";
    let dry = dry_run(p);
    if p.get("clip").is_none_or(Value::is_null) {
        return create(s, CMD, p, dry);
    }
    let clip = target_clip(s, p).ok_or_else(|| bad(CMD, "no such graphic clip"))?;
    let it = item(s, clip)?;
    let baseline = it.graphic.as_deref().map(|m| m.baseline.as_slice()).unwrap_or_default();
    if baseline.is_empty() {
        return Err(bad(CMD, "the graphic does not record what was generated, so hand-made changes cannot be told apart"));
    }
    let (frame, source) = canvas(s, &it)?;
    let mut proposed = proposal(s, CMD, p, baseline, &it.effects, frame)?;
    for l in &mut proposed {
        cfa4_project::resolve_auto_points(&mut l.layer, frame, source);
    }
    let m = merge(&it.effects, baseline, proposed, &take_list(p));
    let out = answer(Some(clip), &m, dry);
    let changed = !m.changes.is_empty() || !m.added.is_empty() || !m.removed.is_empty();
    if !dry && (changed || m.baseline != baseline) {
        commit(s, clip, "Apply New Version", m, None)?;
    }
    Ok(out)
}

/// `graphics.regenerate.apply` without a clip: the first version of a scene.
fn create(s: &mut Session, cmd: &str, p: &Value, dry: bool) -> Result<Value> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let frame = (q.settings.width, q.settings.height);
    let proposed = proposal(s, cmd, p, &[], &[], frame)?;
    let layers: Vec<EffectInstance> = proposed
        .into_iter()
        .map(|x| {
            let mut l = x.layer;
            l.layer.get_or_insert_with(Default::default).uid = x.source;
            l
        })
        .collect();
    let added: Vec<u64> = layers.iter().map(layer_uid).collect();
    if dry {
        return Ok(json!({"clip": null, "changes": [], "conflicts": [], "added": added, "removed": [], "dryRun": true}));
    }
    let name = str_p(p, "name").unwrap_or("Graphic").to_string();
    let seconds = p.get("seconds").and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(5.0).clamp(0.04, 3600.0);
    let before = s.history.undo.len();
    let clip = place_video_clip(s, cmd, &name, p, "Apply New Version", layers, move |pr, (w, h, rate)| {
        let src = graphic_source(pr, w, h, rate);
        (src, rate.snap_nearest(Tick::from_seconds_f64(seconds)))
    })?;
    s.edit_sequence("Apply New Version", move |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let mut meta = it.graphic.as_deref().cloned().unwrap_or_default();
        meta.baseline = baseline_of(&it.effects);
        it.graphic = Some(Box::new(meta));
        Ok(())
    })?;
    if s.history.undo.len() > before + 1 {
        s.history.undo.truncate(before + 1);
    }
    s.state.graphic_layers.clear();
    Ok(json!({"clip": clip.0, "changes": [], "conflicts": [], "added": added, "removed": [], "dryRun": false}))
}

/// The units of a generated layer that were changed by hand.
pub(crate) fn manual_units(base: &LayerBaseline, e: &EffectInstance) -> Vec<String> {
    base.units.keys().filter(|u| is_manual(base, e, u)).cloned().collect()
}

/// The units of layer `uid` of a graphic `item` that were changed by hand since a generator
/// wrote them; empty for a layer that no generator wrote.
pub fn manual_of(item: &TrackItem, uid: u64) -> Vec<String> {
    let base = item.graphic.as_deref().and_then(|m| m.baseline.iter().find(|b| b.uid == uid));
    let layer = item.effects.iter().find(|e| graphic::is_layer(e) && layer_uid(e) == uid);
    base.zip(layer).map(|(b, e)| manual_units(b, e)).unwrap_or_default()
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, enabled, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled, run, journal: true };
    vec![
        spec(
            "graphics.template.update",
            "Update From Template",
            r#"{"clip":id?,"dryRun":bool?} (the template's current content; values changed by hand stay)"#,
            has_seq as fn(&Session) -> std::result::Result<(), String>,
            update_template as fn(&mut Session, &Value) -> Result<Value>,
        ),
        spec("graphics.template.resetValue", "Reset to Template Value", r#"{"clip":id?,"uid":n,"params":[id]}"#, has_seq, reset_value),
        spec(
            "graphics.regenerate.apply",
            "Apply New Version",
            r#"{"clip":id?,"layers":[{"uid":n?,"kind":"text|shape|media"?,"name":str?,"enabled":bool?,"params":{id: value or {"keyframes":[…]}}?,"media":{"item":id}?}] (the whole scene),"take":[{"uid":n,"params":[id]}]? (conflicts to overwrite; "layer" removes a changed layer),"dryRun":bool?,"name":str?,"seconds":f64?,"time":ticks?,"track":index? (without clip: create)}"#,
            always,
            regenerate,
        ),
    ]
}

#[cfg(test)]
#[path = "graphic_merge_tests.rs"]
mod tests;
