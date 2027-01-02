//! Recipe commands (phase F5): `recipe.loadDir`, `recipe.search`, `recipe.get`, `recipe.curves` and
//! `recipe.apply`. The registry is `cfa4-recipe` (F1); here a recipe is turned into native
//! keyframes of the clip's Motion, Scale, Opacity and Gaussian Blur parameters, by the mapping
//! documented in `crates/motion/README.md` (recipe → native parameters).
//!
//! * Everything is validated before anything changes: a refused apply leaves the project as it was.
//! * `recipe.apply` is one undo step, whatever number of clips and properties it touches.
//! * The preview (`recipe.curves`) is computed with the same native `Param` evaluation as the
//!   render uses, so what the panel draws is what the clip will do.
//! * Nothing here reads a clock, a random source or a file other than the folder the user names.

use std::collections::BTreeMap;
use std::path::Path;

use cfa4_geom::Vec2;
use cfa4_project::{ClipId, Interpolation, Keyframe, Param, ParamValue};
use cfa4_recipe::schema::{Category, Easing, ParamKind, PathEase as RPathEase, Property, Step, Value as RValue};
use cfa4_recipe::{ApprovalStatus, Recipe, RecipeUse, Registry};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, clips_p, has_seq, str_p, time_p, u64_p};
use crate::{Result, Session};

/// The most sample points one curve preview returns.
pub const MAX_SAMPLES: usize = 480;
/// The most clips one apply binds.
const MAX_CLIPS: usize = 64;

fn refuse(cmd: &str, e: &cfa4_recipe::RecipeError) -> crate::EngineError {
    bad(cmd, e.to_string())
}

// ---------- pure core: recipe → native key lists ----------

/// What a recipe step sequence becomes for one property of one slot: native value, native easing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PropTrack {
    pub slot: String,
    pub property: Property,
    /// Timeline times (origin + step start + key time), sorted, one per time.
    pub keys: Vec<(Tick, f64, Interpolation)>,
    /// Custom ease handles (J-4) of the segment arriving at the key at this time: how far the
    /// previous key's outgoing handle and this key's incoming handle reach.
    pub influence: BTreeMap<Tick, [f64; 2]>,
}

/// The native value of a recipe value (unit conversion of the mapping table).
fn native(property: Property, v: f64) -> f64 {
    match property {
        Property::ScaleX | Property::ScaleY | Property::Opacity | Property::MaskOpacity => v * 100.0,
        _ => v,
    }
}

/// Resolves the user's parameter values: each missing one takes its default, each given one must
/// be of the right kind and inside its range. Unknown names are refused.
pub(crate) fn resolve_params(cmd: &str, r: &Recipe, given: &Value) -> Result<BTreeMap<String, f64>> {
    let obj = match given {
        Value::Null => None,
        Value::Object(o) => Some(o),
        _ => return Err(bad(cmd, "`params` must be an object")),
    };
    if let Some(o) = obj {
        for k in o.keys() {
            if !r.parameters.iter().any(|p| &p.name == k) {
                return Err(bad(cmd, format!("the recipe has no parameter `{k}`")));
            }
        }
    }
    let mut out = BTreeMap::new();
    for p in &r.parameters {
        let v = obj.and_then(|o| o.get(&p.name));
        match &p.kind {
            ParamKind::Number { min, max, default } => {
                let x = match v {
                    None | Some(Value::Null) => *default,
                    Some(j) => j.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(cmd, format!("`{}` must be a number", p.name)))?,
                };
                if !(*min..=*max).contains(&x) {
                    return Err(bad(cmd, format!("`{}` must be between {min} and {max}, got {x}", p.name)));
                }
                out.insert(p.name.clone(), x);
            }
            ParamKind::Duration { min, max, default } => {
                let t = match v {
                    None | Some(Value::Null) => *default,
                    Some(j) => Tick(j.as_i64().ok_or_else(|| bad(cmd, format!("`{}` must be a time in ticks", p.name)))?),
                };
                if t < *min || t > *max {
                    return Err(bad(cmd, format!("`{}` must be between {} and {} ticks, got {}", p.name, min.0, max.0, t.0)));
                }
                out.insert(p.name.clone(), t.0 as f64);
            }
            ParamKind::Toggle { default } => {
                let b = match v {
                    None | Some(Value::Null) => *default,
                    Some(j) => j.as_bool().ok_or_else(|| bad(cmd, format!("`{}` must be true or false", p.name)))?,
                };
                out.insert(p.name.clone(), if b { 1.0 } else { 0.0 });
            }
            ParamKind::Choice { options, default } => {
                let c = match v {
                    None | Some(Value::Null) => default.as_str(),
                    Some(j) => j.as_str().ok_or_else(|| bad(cmd, format!("`{}` must be one of {options:?}", p.name)))?,
                };
                let i = options.iter().position(|o| o == c).ok_or_else(|| bad(cmd, format!("`{}` must be one of {options:?}", p.name)))?;
                out.insert(p.name.clone(), i as f64);
            }
        }
    }
    Ok(out)
}

fn resolve_value(v: &RValue, params: &BTreeMap<String, f64>) -> Option<f64> {
    match v {
        RValue::Literal(x) => Some(*x),
        RValue::Param { param } => params.get(param).copied(),
    }
}

/// The slots of a recipe in order of first use.
pub(crate) fn slots(r: &Recipe) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in &r.steps {
        if !out.contains(&s.target) {
            out.push(s.target.clone());
        }
    }
    out
}

/// A key before the easing is mapped: time, native value, the easing arriving at it and its custom handles.
/// (time, native value, easing, influence handles, value handles `[y1, y2]` of a free cubic Bezier)
type RawKey = (Tick, f64, Easing, Option<[f64; 2]>, Option<[f64; 2]>);

/// The largest distance (pixels) a baked path may stray from the curve between two keys.
const PATH_TOLERANCE_PX: f64 = 0.5;

/// The keys one step writes, per property. A normal step writes its own property; a `position_path`
/// step is baked into position x and y keys that follow the curve (`cfa4-motion`).
fn step_keys(cmd: &str, s: &Step, params: &BTreeMap<String, f64>, origin: Tick) -> Result<Vec<(Property, Vec<RawKey>)>> {
    let slot = &s.target;
    if s.property == Property::PositionPath {
        let spec = s.path.as_ref().ok_or_else(|| bad(cmd, format!("`{slot}`: a position_path step has no path")))?;
        let pts: Vec<cfa4_motion::path::Waypoint> = spec
            .points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut w = cfa4_motion::path::Waypoint::new(p[0], p[1]);
                if let Some(h) = spec.handles.as_ref().and_then(|h| h.get(i)).copied().flatten() {
                    w.handle_in = Some(cfa4_geom::Vec2::new(h[0], h[1]));
                    w.handle_out = Some(cfa4_geom::Vec2::new(h[2], h[3]));
                }
                w
            })
            .collect();
        let path = cfa4_motion::path::MotionPath::new(&pts).map_err(|e| bad(cmd, format!("`{slot}`: {e}")))?;
        let ease = match spec.ease {
            RPathEase::Linear => cfa4_motion::path::PathEase::Linear,
            RPathEase::EaseIn => cfa4_motion::path::PathEase::EaseIn,
            RPathEase::EaseOut => cfa4_motion::path::PathEase::EaseOut,
            RPathEase::EaseInOut => cfa4_motion::path::PathEase::EaseInOut,
        };
        let start = Tick(origin.0.saturating_add(s.start.0));
        let baked = path.bake_within(start, s.duration, ease, PATH_TOLERANCE_PX).map_err(|e| bad(cmd, format!("`{slot}`: {e}")))?;
        let xs = baked.iter().map(|k| (k.time, k.value.x, Easing::Linear, None, None)).collect();
        let ys = baked.iter().map(|k| (k.time, k.value.y, Easing::Linear, None, None)).collect();
        return Ok(vec![(Property::PositionX, xs), (Property::PositionY, ys)]);
    }
    if s.property == Property::MaskShape {
        // drawn once at apply time (`write_slot`), nothing to animate
        return Ok(Vec::new());
    }
    let (lo, hi) = s.property.range();
    let mut keys = Vec::with_capacity(s.keys.len());
    for k in &s.keys {
        let t = Tick(origin.0.saturating_add(s.start.0).saturating_add(k.at.0));
        let v = resolve_value(&k.value, params)
            .filter(|v| v.is_finite())
            .ok_or_else(|| bad(cmd, format!("`{slot}` {}: a key has no value", s.property.as_str())))?;
        if !(lo..=hi).contains(&v) {
            return Err(bad(cmd, format!("`{slot}` {}: value {v} is outside {lo}..{hi}", s.property.as_str())));
        }
        let nv = native(s.property, v);
        if matches!(s.property, Property::ScaleX | Property::ScaleY) && nv < 0.0 {
            return Err(bad(cmd, format!("`{slot}` {}: a negative scale cannot be applied (the clip scale starts at 0 %)", s.property.as_str())));
        }
        // a free cubic Bezier is the key's `curve` [x1, y1, x2, y2]: x1 and x2 become the handle influences
        let (influence, ys) = match k.curve {
            Some(c) if k.easing == Easing::CubicBezier => (Some([c[0].clamp(0.01, 1.0), (1.0 - c[2]).clamp(0.01, 1.0)]), Some([c[1], c[3]])),
            _ => (k.influence, None),
        };
        keys.push((t, nv, k.easing, influence, ys));
    }
    Ok(vec![(s.property, keys)])
}

/// The native interpolation of a preset easing (schema 2): it shapes the whole segment, so it sits
/// on the key the segment leaves.
fn preset(e: Easing) -> Option<Interpolation> {
    match e {
        Easing::Sine => Some(Interpolation::Sine),
        Easing::Expo => Some(Interpolation::Expo),
        Easing::Circ => Some(Interpolation::Circ),
        Easing::Back => Some(Interpolation::Overshoot),
        Easing::Elastic => Some(Interpolation::Elastic),
        Easing::Bounce => Some(Interpolation::Bounce),
        _ => None,
    }
}

/// Turns the steps into one key list per (slot, property). Key easing is mapped onto the native
/// interpolation of the key that leaves the segment, following the table in `crates/motion/README.md`:
/// `ease_in` is a slow start (the key leaves with `EaseOut`), `ease_out` a slow end (the arriving key
/// gets `EaseIn`), `ease_in_out` both, `hold` keeps the value, and the schema-2 presets (`sine`,
/// `expo`, `circ`, `back`, `elastic`, `bounce`) are the native preset of the leaving key. A key that
/// has to ease out of one segment and ease into the previous one becomes `Bezier`; `influence`
/// sets how far its handles reach.
pub(crate) fn build_tracks(cmd: &str, r: &Recipe, params: &BTreeMap<String, f64>, origin: Tick) -> Result<Vec<PropTrack>> {
    // (slot, property) in order of first use, with every step's keys
    let mut order: Vec<(String, Property)> = Vec::new();
    let mut per: BTreeMap<(String, Property), Vec<RawKey>> = BTreeMap::new();
    for s in &r.steps {
        for (property, keys) in step_keys(cmd, s, params, origin)? {
            let k = (s.target.clone(), property);
            if !order.contains(&k) {
                order.push(k.clone());
            }
            // later steps win at the same time
            let list = per.entry(k).or_default();
            for key in keys {
                match list.iter_mut().find(|e| e.0 == key.0) {
                    Some(e) => *e = key,
                    None => list.push(key),
                }
            }
        }
    }
    let mut tracks = Vec::new();
    for (slot, property) in order {
        let mut raw = per.remove(&(slot.clone(), property)).unwrap_or_default();
        raw.sort_by_key(|e| e.0);
        let n = raw.len();
        let (mut out_ease, mut in_ease, mut hold) = (vec![false; n], vec![false; n], vec![false; n]);
        let mut shaped: Vec<Option<Interpolation>> = vec![None; n];
        let mut influence = BTreeMap::new();
        for i in 1..n {
            match raw[i].2 {
                Easing::Linear => {}
                Easing::EaseIn => out_ease[i - 1] = true,
                Easing::EaseOut => in_ease[i] = true,
                Easing::EaseInOut => {
                    out_ease[i - 1] = true;
                    in_ease[i] = true;
                    if let Some(inf) = raw[i].3 {
                        influence.insert(raw[i].0, inf);
                    }
                }
                Easing::Hold => hold[i - 1] = true,
                Easing::CubicBezier => {
                    if let (Some(inf), Some(y)) = (raw[i].3, raw[i].4) {
                        influence.insert(raw[i].0, inf);
                        let milli = |v: f64| (v * 1000.0).round().clamp(-2000.0, 3000.0) as i16;
                        shaped[i - 1] = Some(Interpolation::Curve { y1: milli(y[0]), y2: milli(y[1]) });
                    }
                }
                other => shaped[i - 1] = preset(other),
            }
        }
        let keys = raw
            .iter()
            .enumerate()
            .map(|(i, (t, v, _, _, _))| {
                let interp = if hold[i] {
                    Interpolation::Hold
                } else if let Some(p) = shaped[i] {
                    p
                } else {
                    match (out_ease[i], in_ease[i]) {
                        (false, false) => Interpolation::Linear,
                        (true, false) => Interpolation::EaseOut,
                        (false, true) => Interpolation::EaseIn,
                        (true, true) => Interpolation::Bezier,
                    }
                };
                (*t, *v, interp)
            })
            .collect();
        tracks.push(PropTrack { slot, property, keys, influence });
    }
    Ok(tracks)
}

/// Sets the custom handles of the segments that arrive at a key with `influence` (J-4).
fn set_influence(keys: &mut [Keyframe], influence: &BTreeMap<Tick, [f64; 2]>, time_of: &dyn Fn(Tick) -> Tick) {
    for (at, inf) in influence {
        let at = time_of(*at);
        if let Some(i) = keys.iter().position(|k| k.time == at)
            && i > 0
        {
            keys[i - 1].out_influence = inf[0];
            keys[i].in_influence = inf[1];
        }
    }
}

/// A native float parameter holding a track, keys at `time_of(timeline time)`.
fn float_param(track: &PropTrack, time_of: impl Fn(Tick) -> Tick) -> Param {
    let mut p = Param::new(ParamValue::Float(track.keys.first().map(|k| k.1).unwrap_or(0.0)));
    p.keyframes = track
        .keys
        .iter()
        .map(|(t, v, i)| {
            let mut k = Keyframe::new(time_of(*t), ParamValue::Float(*v));
            k.interp = *i;
            k
        })
        .collect();
    set_influence(&mut p.keyframes, &track.influence, &time_of);
    p
}

fn unit(property: Property) -> &'static str {
    match property {
        Property::PositionX | Property::PositionY | Property::PositionPath | Property::AnchorX | Property::AnchorY | Property::Blur | Property::Distance => {
            "px"
        }
        Property::ScaleX | Property::ScaleY | Property::Opacity | Property::MaskOpacity => "%",
        Property::MaskFeather | Property::MaskExpansion => "px",
        Property::MaskShape => "",
        Property::Rotation | Property::ShutterAngle | Property::Swivel | Property::Tilt => "°",
    }
}

// ---------- the apply plan (one clip) ----------

/// Writes the recipe's keyframes into the parameter `id` (J-1: protected keyframes). The keyframes
/// the parameter already has *outside* the recipe's time span stay. A keyframe *inside* the span
/// would be overwritten, so that needs `replace`; without it the whole apply is refused and nothing
/// changes. Returns the keyframe count written.
fn put_param(e: &mut cfa4_project::EffectInstance, id: &str, static_value: ParamValue, keys: Vec<Keyframe>, replace: bool) -> Result<usize> {
    match e.params.get_mut(id) {
        Some(p) => put_keys(p, id, static_value, keys, replace),
        None => {
            let n = keys.len();
            let mut p = Param::new(static_value);
            p.keyframes = keys;
            e.params.insert(id.to_string(), p);
            Ok(n)
        }
    }
}

/// [`put_param`] on a parameter that exists (an effect's, or a mask's own).
fn put_keys(p: &mut Param, id: &str, static_value: ParamValue, keys: Vec<Keyframe>, replace: bool) -> Result<usize> {
    let n = keys.len();
    let span = keys.first().zip(keys.last()).map(|(a, b)| (a.time, b.time));
    let kept: Vec<Keyframe> = match span {
        Some((lo, hi)) => {
            let inside = p.keyframes.iter().filter(|k| k.time >= lo && k.time <= hi).count();
            if inside > 0 && !replace {
                return Err(bad(
                    "recipe.apply",
                    format!(
                        "`{id}` already has {inside} keyframe(s) inside the recipe's time range; give `replace: true` to overwrite them (keyframes outside the range always stay)"
                    ),
                ));
            }
            p.keyframes.iter().filter(|k| k.time < lo || k.time > hi).cloned().collect()
        }
        None => Vec::new(),
    };
    if kept.is_empty() {
        p.value = static_value;
    }
    let mut all = kept;
    all.extend(keys);
    all.sort_by_key(|k| k.time);
    p.keyframes = all;
    Ok(n)
}

fn effect_mut<'a>(it: &'a mut cfa4_project::TrackItem, id: &str) -> Option<&'a mut cfa4_project::EffectInstance> {
    it.effects.iter_mut().find(|e| e.effect == id)
}

/// Makes sure the clip has the effect: intrinsic ones are normally there, Gaussian Blur is added
/// before the intrinsic effects, as `effects.apply` places it.
pub(crate) fn ensure_effect(it: &mut cfa4_project::TrackItem, id: &str) -> bool {
    if it.effects.iter().any(|e| e.effect == id) {
        return true;
    }
    let Some(def) = cfa4_project::find_effect(id) else { return false };
    let inst = def.instance();
    let pos = it.effects.iter().position(|e| e.def().is_some_and(|d| d.intrinsic)).unwrap_or(it.effects.len());
    it.effects.insert(pos, inst);
    true
}

/// The keys of a point parameter (position, anchor) made from its x and y tracks: the union of both
/// axes' key times; an axis with no track keeps the value `cur` has.
fn point_keys(xt: Option<&PropTrack>, yt: Option<&PropTrack>, cur: Vec2, media_of: &dyn Fn(Tick) -> Tick) -> Vec<Keyframe> {
    let xp = xt.map(|t| float_param(t, media_of));
    let yp = yt.map(|t| float_param(t, media_of));
    let mut at: Vec<Tick> = xp.iter().chain(yp.iter()).flat_map(|p| p.keyframes.iter().map(|k| k.time)).collect();
    at.sort();
    at.dedup();
    at.iter()
        .map(|t| {
            let kx = xp.as_ref().and_then(|p| p.keyframes.iter().find(|k| k.time == *t));
            let ky = yp.as_ref().and_then(|p| p.keyframes.iter().find(|k| k.time == *t));
            let x = xp.as_ref().map(|p| p.f64_at(*t)).unwrap_or(cur.x);
            let y = yp.as_ref().map(|p| p.f64_at(*t)).unwrap_or(cur.y);
            let mut k = Keyframe::new(*t, ParamValue::Vec2(Vec2::new(x, y)));
            // both axes ease together; a key that either axis eases keeps that easing
            let (ia, ib) = (kx.map(|k| k.interp), ky.map(|k| k.interp));
            k.interp = match (ia, ib) {
                (Some(a), Some(b)) if a != b && a != Interpolation::Linear => a,
                (Some(a), Some(b)) if a != b => b,
                (Some(a), _) => a,
                (None, Some(b)) => b,
                (None, None) => Interpolation::Linear,
            };
            // custom handles come along (the x axis' when both have them)
            if let Some(src) = kx.or(ky) {
                k.out_influence = src.out_influence;
                k.in_influence = src.in_influence;
            }
            k
        })
        .collect()
}

/// Writes the tracks of one slot onto one clip. Returns how many keyframes were written.
fn write_slot(
    it: &mut cfa4_project::TrackItem,
    tracks: &[&PropTrack],
    shapes: &[&cfa4_recipe::schema::MaskSpec],
    frame: (u32, u32),
    replace: bool,
) -> Result<usize> {
    // the timeline → media times of every key, taken before the effects are borrowed
    let map: BTreeMap<Tick, Tick> = tracks.iter().flat_map(|t| t.keys.iter().map(|k| (k.0, it.source_time_at(k.0)))).collect();
    let to_media = |t: Tick| map.get(&t).copied().unwrap_or(t);
    let mut written = 0usize;
    let find = |p: Property| tracks.iter().find(|t| t.property == p).copied();
    let mk = |t: &PropTrack, conv: &dyn Fn(f64) -> ParamValue| -> Vec<Keyframe> {
        let mut keys: Vec<Keyframe> = t
            .keys
            .iter()
            .map(|(time, v, i)| {
                let mut k = Keyframe::new(to_media(*time), conv(*v));
                k.interp = *i;
                k
            })
            .collect();
        set_influence(&mut keys, &t.influence, &to_media);
        keys
    };
    // Motion: position, scale, rotation
    let (px, py) = (find(Property::PositionX), find(Property::PositionY));
    let (sx, sy) = (find(Property::ScaleX), find(Property::ScaleY));
    let rot = find(Property::Rotation);
    let op = find(Property::Opacity);
    let blur = find(Property::Blur);
    let (ax, ay) = (find(Property::AnchorX), find(Property::AnchorY));
    let shutter = find(Property::ShutterAngle);
    let (swivel, tilt, dist) = (find(Property::Swivel), find(Property::Tilt), find(Property::Distance));
    let mask_tracks = [(find(Property::MaskFeather), "feather"), (find(Property::MaskOpacity), "opacity"), (find(Property::MaskExpansion), "expansion")];
    let wants_mask = !shapes.is_empty() || mask_tracks.iter().any(|(t, _)| t.is_some());
    let mut missing = Vec::new();
    if wants_mask && !ensure_effect(it, "opacity") {
        missing.push("opacity");
    }
    if px.is_some() || py.is_some() || ax.is_some() || ay.is_some() || sx.is_some() || sy.is_some() || rot.is_some() {
        // work on a copy so a missing effect cannot leave half an apply behind
        if !ensure_effect(it, "motion") {
            missing.push("motion");
        }
    }
    if op.is_some() && !ensure_effect(it, "opacity") {
        missing.push("opacity");
    }
    if blur.is_some() && !ensure_effect(it, "gaussian_blur") {
        missing.push("gaussian_blur");
    }
    if shutter.is_some() && !ensure_effect(it, "transform") {
        missing.push("transform");
    }
    if (swivel.is_some() || tilt.is_some() || dist.is_some()) && !ensure_effect(it, "basic_3d") {
        missing.push("basic_3d");
    }
    if let Some(m) = missing.first() {
        return Err(bad("recipe.apply", format!("the effect `{m}` does not exist")));
    }
    let centre = Vec2::new(frame.0 as f64 / 2.0, frame.1 as f64 / 2.0);
    let media_of = to_media;
    if wants_mask {
        // a mask on the Opacity effect: drawn when the clip has none, then animated
        let e = effect_mut(it, "opacity").ok_or_else(|| bad("recipe.apply", "no opacity effect"))?;
        if e.masks.is_empty() {
            let Some(m) = shapes.first() else {
                return Err(bad("recipe.apply", "the recipe animates a mask, but the clip has none and the recipe draws none (add a mask_shape step)"));
            };
            let (c, h) = (Vec2::new(m.center[0], m.center[1]), Vec2::new(m.size[0] / 2.0, m.size[1] / 2.0));
            let path = match m.shape {
                cfa4_recipe::schema::MaskShape::Ellipse => cfa4_project::mask::MaskPath::ellipse(c, h),
                cfa4_recipe::schema::MaskShape::Rect => cfa4_project::mask::MaskPath::rect(c.x - h.x, c.y - h.y, c.x + h.x, c.y + h.y),
            };
            e.masks.push(cfa4_project::mask::Mask::new("Recipe mask", path));
        }
        let mask = e.masks.first_mut().ok_or_else(|| bad("recipe.apply", "no mask"))?;
        for (track, id) in mask_tracks {
            if let Some(t) = track {
                let p = mask.param_mut(id).ok_or_else(|| bad("recipe.apply", format!("no mask parameter `{id}`")))?;
                let cur = p.value.clone();
                written += put_keys(p, id, cur, mk(t, &ParamValue::Float), replace)?;
            }
        }
    }
    if px.is_some() || py.is_some() {
        let first = [px, py].into_iter().flatten().flat_map(|t| t.keys.first().map(|k| k.0)).min().unwrap_or(Tick::ZERO);
        let e = effect_mut(it, "motion").ok_or_else(|| bad("recipe.apply", "no motion effect"))?;
        let cur = e.params.get("position").map(|p| p.value_at(media_of(first))).and_then(|v| v.as_vec2()).unwrap_or(centre);
        let cur = Vec2::new(if cur.x.is_nan() { centre.x } else { cur.x }, if cur.y.is_nan() { centre.y } else { cur.y });
        let keys = point_keys(px, py, cur, &media_of);
        written += put_param(e, "position", ParamValue::Vec2(cur), keys, replace)?;
    }
    if ax.is_some() || ay.is_some() {
        // the anchor's "auto" (NaN) is the clip's own centre: an axis the recipe leaves alone stays auto
        let first = [ax, ay].into_iter().flatten().flat_map(|t| t.keys.first().map(|k| k.0)).min().unwrap_or(Tick::ZERO);
        let e = effect_mut(it, "motion").ok_or_else(|| bad("recipe.apply", "no motion effect"))?;
        let cur = e.params.get("anchor").map(|p| p.value_at(media_of(first))).and_then(|v| v.as_vec2()).unwrap_or(Vec2::new(f64::NAN, f64::NAN));
        let keys = point_keys(ax, ay, cur, &media_of);
        written += put_param(e, "anchor", ParamValue::Vec2(cur), keys, replace)?;
    }
    if sx.is_some() || sy.is_some() {
        let first = [sx, sy].into_iter().flatten().flat_map(|t| t.keys.first().map(|k| k.0)).min().unwrap_or(Tick::ZERO);
        let e = effect_mut(it, "motion").ok_or_else(|| bad("recipe.apply", "no motion effect"))?;
        let cur = |id: &str| e.params.get(id).map(|p| p.f64_at(media_of(first))).unwrap_or(100.0);
        let (cw, ch) = (cur("scale_width"), cur("scale"));
        // separate width and height from here on
        put_param(e, "uniform_scale", ParamValue::Bool(false), Vec::new(), true)?;
        if let Some(t) = sx {
            written += put_param(e, "scale_width", ParamValue::Float(cw), mk(t, &ParamValue::Float), replace)?;
        }
        if let Some(t) = sy {
            written += put_param(e, "scale", ParamValue::Float(ch), mk(t, &ParamValue::Float), replace)?;
        }
    }
    if let Some(t) = rot {
        let e = effect_mut(it, "motion").ok_or_else(|| bad("recipe.apply", "no motion effect"))?;
        let cur = e.params.get("rotation").map(|p| p.value.clone()).unwrap_or(ParamValue::Float(0.0));
        written += put_param(e, "rotation", cur, mk(t, &ParamValue::Float), replace)?;
    }
    if let Some(t) = op {
        let e = effect_mut(it, "opacity").ok_or_else(|| bad("recipe.apply", "no opacity effect"))?;
        let cur = e.params.get("opacity").map(|p| p.value.clone()).unwrap_or(ParamValue::Float(100.0));
        written += put_param(e, "opacity", cur, mk(t, &ParamValue::Float), replace)?;
    }
    if let Some(t) = shutter {
        // motion blur: the Transform effect's own shutter angle, switched on
        let e = effect_mut(it, "transform").ok_or_else(|| bad("recipe.apply", "no transform effect"))?;
        put_param(e, "shutter_override", ParamValue::Bool(true), Vec::new(), true)?;
        let cur = e.params.get("shutter_angle").map(|p| p.value.clone()).unwrap_or(ParamValue::Float(180.0));
        written += put_param(e, "shutter_angle", cur, mk(t, &ParamValue::Float), replace)?;
    }
    for (track, id) in [(swivel, "swivel"), (tilt, "tilt"), (dist, "distance")] {
        if let Some(t) = track {
            // the Basic 3D effect: one plane turned in space (the full camera is TITLE-CREDITS C19)
            let e = effect_mut(it, "basic_3d").ok_or_else(|| bad("recipe.apply", "no basic_3d effect"))?;
            e.enabled = true;
            let cur = e.params.get(id).map(|p| p.value.clone()).unwrap_or(ParamValue::Float(0.0));
            written += put_param(e, id, cur, mk(t, &ParamValue::Float), replace)?;
        }
    }
    if let Some(t) = blur {
        let e = effect_mut(it, "gaussian_blur").ok_or_else(|| bad("recipe.apply", "no blur effect"))?;
        e.enabled = true;
        let cur = e.params.get("blurriness").map(|p| p.value.clone()).unwrap_or(ParamValue::Float(0.0));
        written += put_param(e, "blurriness", cur, mk(t, &ParamValue::Float), replace)?;
    }
    Ok(written)
}

// ---------- commands ----------

fn recipe_json(r: &Recipe) -> Value {
    serde_json::to_value(r).unwrap_or(Value::Null)
}

fn status_name(a: ApprovalStatus) -> &'static str {
    match a {
        ApprovalStatus::Draft => "DRAFT",
        ApprovalStatus::PendingReview => "PENDING_REVIEW",
        ApprovalStatus::Approved => "APPROVED",
        ApprovalStatus::Rejected => "REJECTED",
        ApprovalStatus::Superseded => "SUPERSEDED",
        ApprovalStatus::Quarantined => "QUARANTINED",
    }
}

/// `major.minor.patch` as numbers; a pre-release or build suffix is ignored.
fn version_parts(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let parts = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(parts)
}

/// Why this CFA4 cannot apply the recipe (J-6: the `compat` record), or `None`.
pub(crate) fn incompatible(r: &Recipe) -> Option<String> {
    let c = r.compat.as_ref()?;
    if let Some(min) = &c.min_app_version {
        let have = version_parts(env!("CARGO_PKG_VERSION"));
        if let (Some(need), Some(have)) = (version_parts(min), have)
            && need > have
        {
            return Some(format!("needs CFA4 {min} or newer (this is {})", env!("CARGO_PKG_VERSION")));
        }
    }
    c.requires.iter().find(|f| !cfa4_recipe::schema::FEATURES.contains(&f.as_str())).map(|f| format!("needs `{f}`, which this CFA4 does not have"))
}

fn summary(reg: &Registry, id: &str) -> Option<Value> {
    let e = reg.latest(id)?;
    let r = &e.recipe;
    Some(json!({
        "id": r.id, "name": r.name, "category": r.category.as_str(), "summary": r.summary, "tags": r.tags,
        "duration": r.duration.0, "version": e.meta.version, "status": status_name(e.meta.approval),
        "parameters": r.parameters.len(), "slots": slots(r), "incompatible": incompatible(r),
    }))
}

fn load_dir(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recipe.loadDir";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    // the registry is replaced as a whole: a failed load leaves the previous one in place
    let mut reg = Registry::new();
    let report = cfa4_recipe::fsload::load_dir(Path::new(path), &mut reg).map_err(|e| refuse(CMD, &e))?;
    s.recipes = reg;
    Ok(json!({
        "accepted": report.accepted.len(),
        "rejected": report.rejected.iter().map(|(f, e)| json!({"file": f, "code": e.code, "message": e.to_string()})).collect::<Vec<_>>(),
        "recipes": s.recipes.len(),
    }))
}

/// `recipe.save {source, dir, replace?}`: files the recipe text of the Source tab into the library
/// folder `dir` as `<id>.json`. The text takes the same way in as an import: it is parsed and
/// validated by `parse_recipe`, and tried against the folder's own library in a throw-away registry
/// (so a duplicate of other content or a full registry refuses it), and it must say
/// `provenance.origin = user_made`. Nothing is written when any check fails. The file is written to a
/// temporary name and renamed, never over a symbolic link, and never over an existing file of the same
/// id unless `replace` is true. The recipe enters the library on the next `recipe.loadDir` like every
/// import: as `Draft`, approval only by the approval flow (F4/E1); this command never approves.
fn save(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recipe.save";
    let text = str_p(p, "source").ok_or_else(|| bad(CMD, "need `source` (the recipe text)"))?;
    let dir = str_p(p, "dir").filter(|d| !d.is_empty()).ok_or_else(|| bad(CMD, "need `dir` (the library folder)"))?;
    let replace = bool_p(p, "replace").unwrap_or(false);
    let recipe = cfa4_recipe::parse_recipe(text.as_bytes()).map_err(|e| refuse(CMD, &e))?;
    if recipe.provenance.origin != cfa4_recipe::schema::Origin::UserMade {
        return Err(bad(CMD, "only a recipe with `provenance.origin` = `user_made` can be saved from the editor (own and imported recipes come from packs)"));
    }
    // the id is a validated slug (a-z, 0-9, '-', '_', '.'); the file name must still be one plain name
    let name = format!("{}.json", recipe.id);
    cfa4_recipe::fsload::check_relative_path(&name).map_err(|e| refuse(CMD, &e))?;
    if name.contains('/') || name.starts_with('.') {
        return Err(bad(CMD, "the id cannot be used as a file name"));
    }
    let root = Path::new(dir);
    if root.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(bad(CMD, "the folder path contains '..'"));
    }
    let meta = std::fs::symlink_metadata(root).map_err(|e| bad(CMD, format!("the folder cannot be read: {e}")))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(bad(CMD, "the library folder must be a real folder (no symbolic link)"));
    }
    // the same checks as an import, against what the folder holds now
    let mut trial = Registry::new();
    cfa4_recipe::fsload::load_dir(root, &mut trial).map_err(|e| refuse(CMD, &e))?;
    let target = root.join(&name);
    let exists = match std::fs::symlink_metadata(&target) {
        Ok(m) if m.file_type().is_symlink() || !m.is_file() => return Err(bad(CMD, format!("`{name}` exists and is not a regular file"))),
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(bad(CMD, format!("`{name}` cannot be checked: {e}"))),
    };
    if exists && !replace {
        return Err(bad(CMD, format!("`{name}` already exists in the folder; save with `replace: true` to overwrite it")));
    }
    let outcome = trial.import(recipe.clone()).map_err(|e| refuse(CMD, &e))?;
    let (kind, meta) = match outcome {
        cfa4_recipe::ImportOutcome::Added(m) => ("added", m),
        cfa4_recipe::ImportOutcome::NewVersion(m) => ("new_version", m),
        cfa4_recipe::ImportOutcome::Unchanged(m) => ("unchanged", m),
    };
    let tmp = root.join(format!(".{name}.tmp"));
    let written = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, &target)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(bad(CMD, format!("the file could not be written: {e}")));
    }
    let _ = s; // the session's library is replaced only by `recipe.loadDir`
    Ok(json!({"id": meta.id, "file": name, "outcome": kind, "status": status_name(meta.approval), "contentHash": meta.content_hash, "replaced": exists}))
}

fn search(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recipe.search";
    let query = str_p(p, "query").unwrap_or("").trim().to_string();
    let limit = u64_p(p, "limit").map(|n| n as usize).unwrap_or(cfa4_recipe::limits::MAX_HITS).clamp(1, cfa4_recipe::limits::MAX_HITS);
    let category = match str_p(p, "category") {
        None | Some("") | Some("all") => None,
        Some(c) => Some(c.to_string()),
    };
    if let Some(c) = &category
        && ![
            Category::Opening,
            Category::Outro,
            Category::Transition,
            Category::Typography,
            Category::Camera,
            Category::Rhythm,
            Category::Effects,
            Category::Interaction,
            Category::UiEntrance,
            Category::Data,
        ]
        .iter()
        .any(|k| k.as_str() == c)
    {
        return Err(bad(CMD, format!("unknown category `{c}`")));
    }
    let tag = str_p(p, "tag").filter(|t| !t.is_empty()).map(str::to_lowercase);
    // where the recipe comes from (J-5): own work, taken from a donor with an open licence, or made by the user
    let origin = match str_p(p, "origin") {
        None | Some("") | Some("all") => None,
        Some(o @ ("own" | "imported" | "user_made")) => Some(o.to_string()),
        Some(o) => return Err(bad(CMD, format!("unknown origin `{o}` (own, imported, user_made)"))),
    };
    // the kind of motion: a family (`position`) or one property (`position_x`)
    let motion = str_p(p, "property").filter(|m| !m.is_empty() && *m != "all").map(str::to_lowercase);
    // a slot name the recipe animates
    let target = str_p(p, "target").filter(|m| !m.is_empty()).map(str::to_lowercase);
    // only these ids (the panel's favourites and recently used)
    let only: Option<Vec<String>> = match p.get("ids") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) => Some(a.iter().filter_map(|v| v.as_str().map(str::to_string)).take(1000).collect()),
        Some(_) => return Err(bad(CMD, "`ids` must be a list of recipe ids")),
    };
    let ids: Vec<String> = if query.is_empty() {
        // an empty query lists every offerable recipe by name
        let mut v: Vec<(String, String)> = s
            .recipes
            .ids()
            .filter_map(|id| s.recipes.latest(id).filter(|e| e.meta.approval.usable()).map(|e| (e.recipe.name.to_lowercase(), id.to_string())))
            .collect();
        v.sort();
        v.into_iter().map(|(_, id)| id).collect()
    } else {
        s.recipes.search(&query, cfa4_recipe::limits::MAX_HITS).into_iter().map(|h| h.id).collect()
    };
    let mut out = Vec::new();
    for id in ids {
        if only.as_ref().is_some_and(|o| !o.contains(&id)) {
            continue;
        }
        let Some(mut j) = summary(&s.recipes, &id) else { continue };
        let Some(e) = s.recipes.latest(&id) else { continue };
        let props = motion_properties(&e.recipe);
        let org = e.recipe.provenance.origin.as_str();
        if origin.as_deref().is_some_and(|o| o != org) {
            continue;
        }
        if motion.as_deref().is_some_and(|m| !props.iter().any(|p| p == m || p.split('_').next() == Some(m))) {
            continue;
        }
        if target.as_deref().is_some_and(|t| !slots(&e.recipe).iter().any(|s| s.to_lowercase() == t)) {
            continue;
        }
        j["origin"] = json!(org);
        j["properties"] = json!(props);
        if category.as_deref().is_some_and(|c| j["category"] != json!(c)) {
            continue;
        }
        if tag.as_deref().is_some_and(|t| !j["tags"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|x| x.to_lowercase() == t)))) {
            continue;
        }
        out.push(j);
        if out.len() >= limit {
            break;
        }
    }
    // the facets of the whole library, so a filter row can be drawn without a second query
    let mut categories: BTreeMap<&str, u32> = BTreeMap::new();
    let mut tags: BTreeMap<String, u32> = BTreeMap::new();
    let mut origins: BTreeMap<&str, u32> = BTreeMap::new();
    let mut motions: BTreeMap<String, u32> = BTreeMap::new();
    for id in s.recipes.ids() {
        if let Some(e) = s.recipes.latest(id).filter(|e| e.meta.approval.usable()) {
            *categories.entry(e.recipe.category.as_str()).or_default() += 1;
            *origins.entry(e.recipe.provenance.origin.as_str()).or_default() += 1;
            let mut families: Vec<String> = motion_properties(&e.recipe).iter().filter_map(|p| p.split('_').next().map(str::to_string)).collect();
            families.sort();
            families.dedup();
            for f in families {
                *motions.entry(f).or_default() += 1;
            }
            for t in &e.recipe.tags {
                *tags.entry(t.to_lowercase()).or_default() += 1;
            }
        }
    }
    Ok(json!({"recipes": out, "categories": categories, "tags": tags, "origins": origins, "motions": motions, "total": s.recipes.len()}))
}

/// The properties a recipe moves, sorted and unique (`position_y`, `opacity`, …).
fn motion_properties(r: &Recipe) -> Vec<String> {
    let mut v: Vec<String> = r.steps.iter().map(|s| s.property.as_str().to_string()).collect();
    v.sort();
    v.dedup();
    v
}

fn refuse_incompatible(cmd: &str, r: &Recipe) -> Result<()> {
    match incompatible(r) {
        Some(why) => Err(bad(cmd, format!("`{}` cannot be applied: it {why}", r.id))),
        None => Ok(()),
    }
}

pub(crate) fn find_recipe<'a>(s: &'a Session, cmd: &str, p: &Value) -> Result<&'a cfa4_recipe::registry::Entry> {
    let id = str_p(p, "recipe").or_else(|| str_p(p, "id")).ok_or_else(|| bad(cmd, "need `recipe` (the recipe id)"))?;
    let e = s.recipes.latest(id).ok_or_else(|| bad(cmd, format!("no recipe `{id}` (load a folder with recipe.loadDir)")))?;
    if !e.meta.approval.usable() {
        return Err(bad(cmd, format!("`{id}` is {} and cannot be used", status_name(e.meta.approval))));
    }
    Ok(e)
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    let e = find_recipe(s, "recipe.get", p)?;
    Ok(
        json!({"recipe": recipe_json(&e.recipe), "version": e.meta.version, "status": status_name(e.meta.approval), "contentHash": e.meta.content_hash, "slots": slots(&e.recipe)}),
    )
}

/// The recipe a preview is about: a library recipe by id, or `source` (the text the source view
/// holds): parsed and validated by the same code as an import, and not stored anywhere.
fn preview_recipe(s: &Session, cmd: &str, p: &Value) -> Result<Recipe> {
    match p.get("source") {
        None | Some(Value::Null) => Ok(find_recipe(s, cmd, p)?.recipe.clone()),
        Some(Value::String(text)) => cfa4_recipe::parse_recipe(text.as_bytes()).map_err(|e| refuse(cmd, &e)),
        Some(_) => Err(bad(cmd, "`source` must be the recipe text")),
    }
}

/// Sampled native curves of every (slot, property): the panel's preview.
fn curves(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recipe.curves";
    let r = preview_recipe(s, CMD, p)?;
    let r = &r;
    let params = resolve_params(CMD, r, p.get("params").unwrap_or(&Value::Null))?;
    let n = match p.get("samples") {
        None | Some(Value::Null) => 60,
        Some(v) => {
            v.as_u64().filter(|n| (2..=MAX_SAMPLES as u64).contains(n)).ok_or_else(|| bad(CMD, format!("`samples` must be 2 to {MAX_SAMPLES}")))? as usize
        }
    };
    let tracks = build_tracks(CMD, r, &params, Tick::ZERO)?;
    let end = r.duration.0.max(1);
    let out: Vec<Value> = tracks
        .iter()
        .map(|t| {
            let prm = float_param(t, |x| x);
            let pts: Vec<Value> = (0..n)
                .map(|i| {
                    // exact ticks: the sample times are integers of the duration
                    let at = Tick((end as i128 * i as i128 / (n as i128 - 1)) as i64);
                    json!([at.0, prm.f64_at(at)])
                })
                .collect();
            let vals: Vec<f64> = pts.iter().filter_map(|p| p[1].as_f64()).collect();
            let (lo, hi) = vals.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            json!({"slot": t.slot, "property": t.property.as_str(), "unit": unit(t.property), "min": lo, "max": hi,
                   "keys": t.keys.iter().map(|k| json!([k.0 .0, k.1])).collect::<Vec<_>>(), "points": pts})
        })
        .collect();
    Ok(json!({"id": r.id, "duration": r.duration.0, "ticksPerSecond": TICKS_PER_SECOND, "parameters": r.parameters, "slots": slots(r), "tracks": out}))
}

fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recipe.apply";
    // 1. everything that can be wrong is checked first
    let e = find_recipe(s, CMD, p)?;
    let r = e.recipe.clone();
    refuse_incompatible(CMD, &r)?;
    let (given, notes) = crate::styles::merged_params(s, CMD, p, &r)?;
    let params = resolve_params(CMD, &r, &given)?;
    let slot_names = slots(&r);
    let clips = clips_p(s, p);
    if clips.is_empty() {
        return Err(bad(CMD, "select a clip first (or give `clips`)"));
    }
    if clips.len() > MAX_CLIPS {
        return Err(bad(CMD, format!("at most {MAX_CLIPS} clips")));
    }
    // slot → clip: `bind` names them, else the clips in order of the slots
    let mut binding: BTreeMap<String, ClipId> = BTreeMap::new();
    match p.get("bind") {
        None | Some(Value::Null) => {
            if slot_names.len() > clips.len() {
                return Err(bad(
                    CMD,
                    format!("the recipe animates {} slots ({}); select that many clips or give `bind`", slot_names.len(), slot_names.join(", ")),
                ));
            }
            for (name, c) in slot_names.iter().zip(&clips) {
                binding.insert(name.clone(), *c);
            }
        }
        Some(Value::Object(o)) => {
            for name in &slot_names {
                let c = o.get(name).and_then(Value::as_u64).ok_or_else(|| bad(CMD, format!("`bind` has no clip for the slot `{name}`")))?;
                binding.insert(name.clone(), ClipId(c));
            }
            if let Some(k) = o.keys().find(|k| !slot_names.contains(k)) {
                return Err(bad(CMD, format!("the recipe has no slot `{k}`")));
            }
        }
        Some(_) => return Err(bad(CMD, "`bind` must be an object of slot → clip")),
    }
    let replace = match p.get("replace") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad(CMD, "`replace` must be true or false")),
    };
    // where the recipe starts: `time` (timeline ticks), else the first bound clip's start
    let origin = match p.get("time").filter(|v| !v.is_null()) {
        Some(_) => time_p(s, p, "").ok_or_else(|| bad(CMD, "`time` must be a time"))?,
        None => {
            let first = binding.values().next().copied().ok_or_else(|| bad(CMD, "no clip"))?;
            s.active_sequence().and_then(|q| q.find_item(first).map(|(_, it)| it.start)).unwrap_or(Tick::ZERO)
        }
    };
    let mut out = apply_bound(s, CMD, &r, &params, &binding, origin, false, replace)?;
    crate::styles::note(&mut out, notes);
    Ok(out)
}

/// The shared tail of `recipe.apply` and `recipe.applyTransition`: checks that every bound clip is a
/// video clip, builds the curves at `origin` and writes them in one undo step. With `clip_to_clip`
/// the keys that fall outside a clip's own range are cut off (a boundary key keeps the curve's shape
/// at the clip edge), so a transition window that straddles a cut writes only what each clip shows.
fn apply_bound(
    s: &mut Session,
    cmd: &str,
    r: &Recipe,
    params: &BTreeMap<String, f64>,
    binding: &BTreeMap<String, ClipId>,
    origin: Tick,
    clip_to_clip: bool,
    replace: bool,
) -> Result<Value> {
    let rid = r.id.clone();
    let (fw, fh) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).unwrap_or((1920, 1080));
    let mut ranges: BTreeMap<ClipId, (Tick, Tick)> = BTreeMap::new();
    {
        let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
        for c in binding.values() {
            let it = q.all_tracks().filter(|t| t.kind == cfa4_project::TrackKind::Video).find_map(|t| t.item(*c));
            let Some(it) = it else {
                return Err(bad(cmd, format!("clip {} is not a clip on a video track", c.0)));
            };
            ranges.insert(*c, (it.start, it.end()));
        }
    }
    let tracks = build_tracks(cmd, r, params, origin)?;
    // 2. one undo step
    let label = format!("Apply Recipe {}", r.name);
    let written = s.edit_sequence_as(&label, None, |q, _, _| {
        let mut written = Vec::new();
        for (slot, c) in binding {
            let mine: Vec<PropTrack> = tracks
                .iter()
                .filter(|t| &t.slot == slot)
                .filter_map(|t| match ranges.get(c) {
                    Some(&(lo, hi)) if clip_to_clip => cut_to_range(t, lo, hi),
                    _ => Some(t.clone()),
                })
                .collect();
            let mine: Vec<&PropTrack> = mine.iter().collect();
            let (_, it) = q.find_item_mut(*c).ok_or(cfa4_edit::EditError::NoItem(*c))?;
            let shapes: Vec<&cfa4_recipe::schema::MaskSpec> =
                r.steps.iter().filter(|st| st.property == Property::MaskShape && &st.target == slot).filter_map(|st| st.mask.as_ref()).collect();
            let n = write_slot(it, &mine, &shapes, (fw, fh), replace)?;
            written.push(json!({"slot": slot, "clip": c.0, "keyframes": n}));
        }
        Ok(written)
    })?;
    Ok(json!({"recipe": rid, "applied": written, "origin": origin.0}))
}

/// The part of a track inside `lo..=hi`: the keys that lie there, plus a linear boundary key at each
/// edge the curve crosses. `None` when the curve only touches the range at an edge or lies outside it.
fn cut_to_range(t: &PropTrack, lo: Tick, hi: Tick) -> Option<PropTrack> {
    let (first, last) = (t.keys.first()?.0, t.keys.last()?.0);
    if last <= lo || first >= hi {
        return None;
    }
    let prm = float_param(t, |x| x);
    let mut keys: Vec<(Tick, f64, Interpolation)> = Vec::new();
    if first < lo {
        keys.push((lo, prm.f64_at(lo), Interpolation::Linear));
    }
    keys.extend(t.keys.iter().filter(|k| k.0 >= lo && k.0 <= hi).cloned());
    if last > hi {
        keys.push((hi, prm.f64_at(hi), Interpolation::Linear));
    }
    keys.dedup_by_key(|k| k.0);
    let influence = t.influence.iter().filter(|(at, _)| keys.iter().any(|k| k.0 == **at)).map(|(a, v)| (*a, *v)).collect();
    Some(PropTrack { slot: t.slot.clone(), property: t.property, keys, influence })
}

/// `recipe.applyTransition`: a recipe of the `transition` category laid over an edit. The recipe
/// animates the two slots `from` (the clip that ends) and `to` (the clip that starts).
fn apply_transition(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recipe.applyTransition";
    let e = find_recipe(s, CMD, p)?;
    let r = e.recipe.clone();
    refuse_incompatible(CMD, &r)?;
    if r.category != Category::Transition {
        return Err(bad(CMD, format!("`{}` is a {} recipe, not a transition", r.id, r.category.as_str())));
    }
    let slot_names = slots(&r);
    if let Some(x) = slot_names.iter().find(|n| !matches!(n.as_str(), "from" | "to")) {
        return Err(bad(CMD, format!("a transition recipe animates `from` and `to`, this one has the slot `{x}`")));
    }
    let (given, notes) = crate::styles::merged_params(s, CMD, p, &r)?;
    let params = resolve_params(CMD, &r, &given)?;
    let replace = match p.get("replace") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad(CMD, "`replace` must be true or false")),
    };
    let (a, b) = match (p.get("from"), p.get("to")) {
        (None, None) => {
            // no clips named: the two selected clips, the earlier one first
            let sel = clips_p(s, p);
            let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
            let mut two: Vec<(Tick, ClipId)> = sel.iter().filter_map(|c| q.find_item(*c).map(|(_, it)| (it.start, *c))).collect();
            two.sort();
            two.dedup();
            match two.as_slice() {
                [x, y] => (x.1, y.1),
                _ => return Err(bad(CMD, "select the two clips of the edit (or give `from` and `to`)")),
            }
        }
        _ => {
            let clip = |k: &str| p.get(k).and_then(Value::as_u64).map(ClipId).ok_or_else(|| bad(CMD, format!("need `{k}` (the clip id)")));
            (clip("from")?, clip("to")?)
        }
    };
    if a == b {
        return Err(bad(CMD, "`from` and `to` must be two different clips"));
    }
    let (a_end, b_start) = {
        let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
        let find = |c: ClipId| q.all_tracks().filter(|t| t.kind == cfa4_project::TrackKind::Video).find_map(|t| t.item(c).map(|it| (it.start, it.end())));
        let ia = find(a).ok_or_else(|| bad(CMD, format!("clip {} is not a clip on a video track", a.0)))?;
        let ib = find(b).ok_or_else(|| bad(CMD, format!("clip {} is not a clip on a video track", b.0)))?;
        if ib.0 > ia.1 {
            return Err(bad(CMD, "the clips do not touch: `to` starts after `from` ends"));
        }
        if ib.1 <= ia.1 || ib.0 < ia.0 {
            return Err(bad(CMD, "`to` must start after `from` starts and end after it ends"));
        }
        (ia.1, ib.0)
    };
    // the middle of the shared edit: the cut itself, or the middle of an overlap
    let mid = Tick(b_start.0 + (a_end.0 - b_start.0) / 2);
    let origin = match str_p(p, "align").unwrap_or("center") {
        "center" => mid - r.duration.mul_ratio(1, 2),
        "start" => mid,
        "end" => mid - r.duration,
        other => return Err(bad(CMD, format!("`align` must be center, start or end, got `{other}`"))),
    };
    let mut binding = BTreeMap::new();
    for n in &slot_names {
        binding.insert(n.clone(), if n == "from" { a } else { b });
    }
    let mut out = apply_bound(s, CMD, &r, &params, &binding, origin, true, replace)?;
    crate::styles::note(&mut out, notes);
    Ok(out)
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "recipe.loadDir",
            label: "Load Recipe Folder",
            menu: &[],
            shortcut: None,
            params: r#"{"path":str (a folder of *.json recipes; no symbolic link)}"#,
            enabled: always,
            run: load_dir,
            journal: false,
        },
        CommandSpec {
            id: "recipe.save",
            label: "Save Recipe to Library",
            menu: &[],
            shortcut: None,
            params: r#"{"source":str (recipe text with provenance.origin user_made, checked like an import),"dir":str (the library folder; no symbolic link),"replace":bool=false (overwrite the same id's file)}"#,
            enabled: always,
            run: save,
            journal: false,
        },
        CommandSpec {
            id: "recipe.search",
            label: "Search Recipes",
            menu: &[],
            shortcut: None,
            params: r#"{"query":str? (empty lists all by name),"category":str?,"tag":str?,"origin":"own"|"imported"|"user_made"?,"property":str? (a family such as position, or one property such as position_x),"target":str? (a slot name),"ids":[id]? (only these),"limit":n?}"#,
            enabled: always,
            run: search,
            journal: false,
        },
        CommandSpec {
            id: "recipe.get",
            label: "Recipe Details",
            menu: &[],
            shortcut: None,
            params: r#"{"recipe":id}"#,
            enabled: always,
            run: get,
            journal: false,
        },
        CommandSpec {
            id: "recipe.curves",
            label: "Recipe Preview Curves",
            menu: &[],
            shortcut: None,
            params: r#"{"recipe":id|"source":str (recipe text, checked like an import, stored nowhere),"params":{name:value}?,"samples":n=60 (2-480)}"#,
            enabled: always,
            run: curves,
            journal: false,
        },
        CommandSpec {
            id: "recipe.applyTransition",
            label: "Apply Transition Recipe",
            menu: &[],
            shortcut: None,
            params: r#"{"recipe":id (category transition),"from":clipId (the clip that ends)?,"to":clipId (the clip that starts)? (both default to the two selected clips, the earlier one first),"align":"center"|"start"|"end"="center","params":{name:value}?,"style":"id"|"id@hash"? (its tokens fill the parameters you did not give),"replace":bool=false (overwrite keyframes inside the window)}"#,
            enabled: has_seq,
            run: apply_transition,
            journal: true,
        },
        CommandSpec {
            id: "recipe.apply",
            label: "Apply Recipe",
            menu: &[],
            shortcut: None,
            params: r#"{"recipe":id,"params":{name:value}?,"style":"id"|"id@hash"? (its tokens `recipe-id.parameter` fill the parameters you did not give),"replace":bool=false (overwrite keyframes the clip already has inside the recipe's time range; outside it they always stay),"clips":[id]? (default: the selection),"bind":{slot:clipId}?,"time":ticks? (default: the first clip's start)}"#,
            enabled: has_seq,
            run: apply,
            journal: true,
        },
    ]
}
