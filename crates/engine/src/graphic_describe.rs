//! `graphics.describe`: a graphic clip's whole scene as JSON, each layer under its stable uid
//! (CFA4-OPENFILM-CAPABILITY-ADAPTATION-001, OF-1). Reading only; the scene is changed with the
//! ordinary `graphics.*` commands.

use cfa4_project::graphic::{self, layer_display_name, layer_indices};
use cfa4_project::{ClipId, EffectInstance, ItemId, ItemKind, Param, ParamValue};
use serde_json::{Map, Value, json};

use crate::commands::{bad, param_value_to_json};
use crate::graphics::choice_opts;
use crate::{EngineError, Result, Session};

/// Largest answer. A bigger scene is refused rather than cut short, so a reader never takes a
/// partial scene for the whole.
const MAX_BYTES: usize = 4 * 1024 * 1024;

fn type_name(v: &ParamValue) -> &'static str {
    match v {
        ParamValue::Float(_) => "float",
        ParamValue::Vec2(_) => "vec2",
        ParamValue::Color(_) => "color",
        ParamValue::Bool(_) => "bool",
        ParamValue::Choice(_) => "choice",
        ParamValue::Text(_) => "text",
        ParamValue::Curve(_) => "curve",
        ParamValue::Gradient(_) => "gradient",
        ParamValue::Path(_) => "path",
    }
}

fn param_json(id: &str, current: &Param, default: Option<&ParamValue>, animatable: bool) -> Value {
    let mut out = json!({
        "type": type_name(&current.value),
        "value": param_value_to_json(&current.value),
        "animatable": animatable,
    });
    if let Some(d) = default {
        out["default"] = param_value_to_json(d);
    }
    if matches!(current.value, ParamValue::Choice(_)) && !choice_opts(id).is_empty() {
        out["options"] = json!(choice_opts(id));
    }
    if current.is_animated() {
        out["keyframes"] = current
            .keyframes
            .iter()
            .map(|k| {
                json!({
                    "time": k.time.0,
                    "value": param_value_to_json(&k.value),
                    "interp": serde_json::to_value(k.interp).unwrap_or_default(),
                    "outInfluence": k.out_influence,
                    "inInfluence": k.in_influence,
                })
            })
            .collect();
    }
    out
}

/// Every parameter of the layer's definition (stored or at its default) and any other it stores.
fn params_json(e: &EffectInstance) -> Value {
    let mut out = Map::new();
    if let Some(def) = e.def() {
        for d in &def.params {
            let fresh;
            let current = match e.params.get(d.id) {
                Some(p) => p,
                None => {
                    fresh = Param::new(d.default.clone());
                    &fresh
                }
            };
            out.insert(d.id.to_string(), param_json(d.id, current, Some(&d.default), d.animatable));
        }
    }
    for (id, p) in &e.params {
        if !out.contains_key(id) {
            out.insert(id.clone(), param_json(id, p, None, false));
        }
    }
    Value::Object(out)
}

fn kind(e: &EffectInstance) -> &'static str {
    match e.effect.as_str() {
        graphic::TEXT_LAYER => "text",
        graphic::SHAPE_LAYER => "shape",
        graphic::MEDIA_LAYER => "media",
        graphic::GROUP_LAYER => "group",
        _ => "camera",
    }
}

pub(crate) fn describe(s: &Session, clip: ClipId) -> Result<Value> {
    const CMD: &str = "graphics.describe";
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(CMD, "no such clip"))?;
    let (w, h) = match s.project.item(it.item).map(|p| &p.kind) {
        Some(ItemKind::Graphic { width, height, .. }) => (*width, *height),
        _ => (seq.settings.width, seq.settings.height),
    };
    let layers: Vec<Value> = layer_indices(&it.effects)
        .iter()
        .enumerate()
        .filter_map(|(i, &ei)| Some((i, ei, it.effects.get(ei)?)))
        .map(|(i, ei, e)| {
            let x = e.layer.as_deref();
            let media = x.and_then(|x| x.item).map(|id: ItemId| {
                let name = s.project.item(id).map(|p| p.name.clone());
                json!({"item": id.0, "name": name, "missing": name.is_none()})
            });
            let base = it.graphic.as_deref().and_then(|m| m.baseline.iter().find(|b| Some(b.uid) == x.map(|x| x.uid)));
            json!({
                "generated": base.is_some(),
                "manual": base.map(|b| crate::graphic_merge::manual_units(b, e)).unwrap_or_default(),
                "uid": x.map_or(0, |x| x.uid),
                "layer": i,
                "effectIndex": ei,
                "kind": kind(e),
                "name": layer_display_name(e, i),
                "enabled": e.enabled,
                "group": x.map(|x| x.group).filter(|g| *g != 0),
                "pin": x.and_then(|x| x.pin.as_ref()).map(|p| serde_json::to_value(p).unwrap_or_default()),
                "styles": x.map(|x| serde_json::to_value(&x.runs).unwrap_or_default()).unwrap_or(json!([])),
                "media": media,
                "params": params_json(e),
            })
        })
        .collect();
    let out = json!({
        "clip": clip.0,
        "name": it.name,
        "start": it.start.0,
        "duration": it.duration.0,
        "canvas": [w, h],
        "layers": layers,
        // the baseline is bookkeeping; each layer says what was changed by hand
        "graphic": it.graphic.as_deref().map(|m| serde_json::to_value(cfa4_project::graphic_design::GraphicMeta { baseline: Vec::new(), ..m.clone() }).unwrap_or_default()),
    });
    let size = serde_json::to_vec(&out).map_or(usize::MAX, |b| b.len());
    if size > MAX_BYTES {
        return Err(bad(CMD, format!("the scene is too large to describe ({size} bytes, at most {MAX_BYTES})")));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "graphic_describe_tests.rs"]
mod tests;
