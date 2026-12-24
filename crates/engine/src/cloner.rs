//! `motion.cloner` (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, D-3b): the Cloner and Effector of
//! `cfa4-motion` as a command. One video clip becomes `count` native clips, each on a video track
//! of its own above the others, with the Motion position, rotation and scale and the Opacity the
//! repeater (and, when given, the effector) works out for it. Nothing new is rendered: the copies
//! are ordinary clips, so every renderer, export and undo already handles them.
//!
//! * Everything is validated before anything changes; the whole command is one undo step.
//! * A value the clip already animates stays animated: the copy's change is added to the static
//!   value and to every keyframe (position and rotation add, scale and opacity multiply).
//! * The start delay of the repeater shifts copy `i` by `i * delay` seconds.
//! * Nothing here reads a clock or a random source (the effector's random field is a seeded hash).

use cfa4_geom::Vec2;
use cfa4_motion::{Delta, Effector, Falloff, Field, Instance, Layout, Repeater, StaggerOrder};
use cfa4_project::{ClipId, EffectInstance, Param, ParamValue, TrackKind};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, clips_p, has_seq};
use crate::recipes::ensure_effect;
use crate::{Result, Session};

const CMD: &str = "motion.cloner";
/// The most copies one run makes (each one gets a video track).
pub const MAX_CLONES: usize = 64;
/// The most video tracks a sequence may have.
const MAX_VIDEO_TRACKS: usize = 99;

fn num(p: &Value, k: &str) -> Result<Option<f64>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(CMD, format!("`{k}` must be a finite number"))),
    }
}

fn vec2(p: &Value, k: &str) -> Result<Option<Vec2>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) if a.len() == 2 => match (a[0].as_f64(), a[1].as_f64()) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok(Some(Vec2::new(x, y))),
            _ => Err(bad(CMD, format!("`{k}` must be two finite numbers [x, y]"))),
        },
        Some(_) => Err(bad(CMD, format!("`{k}` must be two numbers [x, y]"))),
    }
}

/// A scale step: one number (both axes) or `[x, y]`.
fn scale_step(p: &Value, k: &str) -> Result<Option<Vec2>> {
    match p.get(k) {
        Some(Value::Number(_)) => Ok(num(p, k)?.map(|v| Vec2::new(v, v))),
        _ => vec2(p, k),
    }
}

fn repeater(p: &Value) -> Result<Repeater> {
    let count = match p.get("count") {
        None | Some(Value::Null) => 5,
        Some(v) => {
            v.as_u64().filter(|n| (1..=MAX_CLONES as u64).contains(n)).ok_or_else(|| bad(CMD, format!("`count` must be a whole number 1..={MAX_CLONES}")))?
                as usize
        }
    };
    let layout = match p.get("layout").and_then(Value::as_str).unwrap_or("linear") {
        "linear" => Layout::Linear { step: vec2(p, "step")?.unwrap_or(Vec2::new(120.0, 0.0)) },
        "grid" => {
            let columns = match p.get("columns") {
                None | Some(Value::Null) => 3,
                Some(v) => {
                    v.as_u64().filter(|n| *n >= 1 && *n <= MAX_CLONES as u64).ok_or_else(|| bad(CMD, "`columns` must be a whole number 1..=64"))? as usize
                }
            };
            Layout::Grid { columns, spacing: vec2(p, "spacing")?.unwrap_or(Vec2::new(120.0, 120.0)) }
        }
        "circle" => Layout::Circle {
            radius: num(p, "radius")?.unwrap_or(300.0),
            start_deg: num(p, "startDeg")?.unwrap_or(0.0),
            sweep_deg: num(p, "sweepDeg")?.unwrap_or(360.0),
        },
        other => return Err(bad(CMD, format!("`layout` must be linear, grid or circle, got `{other}`"))),
    };
    Ok(Repeater {
        count,
        layout,
        rotation_step_deg: num(p, "rotationStep")?.unwrap_or(0.0),
        scale_step: scale_step(p, "scaleStep")?.unwrap_or(Vec2::new(1.0, 1.0)),
        opacity_step: num(p, "opacityStep")?.unwrap_or(1.0),
        delay: Tick::ZERO,
        order: StaggerOrder::Forward,
    })
}

/// `effector`: absent means none.
fn effector(p: &Value) -> Result<Option<(Effector, f64)>> {
    let e = match p.get("effector") {
        None | Some(Value::Null) => return Ok(None),
        Some(v @ Value::Object(_)) => v,
        Some(_) => return Err(bad(CMD, "`effector` must be an object")),
    };
    let field = match e.get("field").and_then(Value::as_str).unwrap_or("index") {
        "linear" => Field::Linear { from: vec2(e, "from")?.unwrap_or(Vec2::ZERO), to: vec2(e, "to")?.unwrap_or(Vec2::new(600.0, 0.0)) },
        "radial" => {
            Field::Radial { center: vec2(e, "center")?.unwrap_or(Vec2::ZERO), inner: num(e, "inner")?.unwrap_or(0.0), outer: num(e, "outer")?.unwrap_or(300.0) }
        }
        "index" => Field::Index,
        "random" => Field::Random { seed: e.get("seed").and_then(Value::as_u64).unwrap_or(1) },
        other => return Err(bad(CMD, format!("`effector.field` must be linear, radial, index or random, got `{other}`"))),
    };
    let falloff = match e.get("falloff").and_then(Value::as_str).unwrap_or("linear") {
        "linear" => Falloff::Linear,
        "smooth" => Falloff::Smooth,
        "sharp" => Falloff::Sharp,
        "step" => Falloff::Step,
        other => return Err(bad(CMD, format!("`effector.falloff` must be linear, smooth, sharp or step, got `{other}`"))),
    };
    let delta = Delta {
        position: vec2(e, "position")?.unwrap_or(Vec2::ZERO),
        rotation_deg: num(e, "rotation")?.unwrap_or(0.0),
        scale: scale_step(e, "scale")?.unwrap_or(Vec2::ZERO),
        opacity: num(e, "opacity")?.unwrap_or(0.0),
    };
    let invert = match e.get("invert") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad(CMD, "`effector.invert` must be true or false")),
    };
    Ok(Some((Effector { field, falloff, invert, strength: num(e, "strength")?.unwrap_or(1.0), delta }, num(e, "phase")?.unwrap_or(0.0))))
}

/// The copies' final instances: the repeater, then the effector.
pub(crate) fn plan(p: &Value) -> Result<Vec<Instance>> {
    let rep = repeater(p)?;
    let mut inst = rep.instances().map_err(|e| bad(CMD, e.to_string()))?;
    if let Some((eff, phase)) = effector(p)? {
        inst = eff.apply_all(&inst, phase).map_err(|e| bad(CMD, e.to_string()))?;
    }
    Ok(inst)
}

/// Runs `f` over the static value and every keyframe value of the parameter.
fn map_param(p: &mut Param, f: &dyn Fn(&ParamValue) -> ParamValue) {
    p.value = f(&p.value);
    for k in &mut p.keyframes {
        k.value = f(&k.value);
    }
}

fn float_param<'a>(e: &'a mut EffectInstance, id: &str) -> Result<&'a mut Param> {
    e.params.get_mut(id).ok_or_else(|| bad(CMD, format!("the effect `{}` has no parameter `{id}`", e.effect)))
}

/// Changes the clip's Motion and Opacity by one copy's instance.
fn apply_instance(it: &mut cfa4_project::TrackItem, inst: &Instance, centre: Vec2) -> Result<()> {
    let (moved, turned) = (inst.position != Vec2::ZERO, inst.rotation_deg != 0.0);
    let scaled = inst.scale != Vec2::new(1.0, 1.0);
    if (moved || turned || scaled) && !ensure_effect(it, "motion") {
        return Err(bad(CMD, "the effect `motion` does not exist"));
    }
    if inst.opacity != 1.0 && !ensure_effect(it, "opacity") {
        return Err(bad(CMD, "the effect `opacity` does not exist"));
    }
    if moved || turned || scaled {
        let e = it.effects.iter_mut().find(|e| e.effect == "motion").ok_or_else(|| bad(CMD, "no motion effect"))?;
        e.enabled = true;
        if moved {
            let d = inst.position;
            // the automatic position (NaN) is the centre of the frame
            map_param(float_param(e, "position")?, &|v| match v.as_vec2() {
                Some(c) => ParamValue::Vec2(Vec2::new(if c.x.is_nan() { centre.x } else { c.x } + d.x, if c.y.is_nan() { centre.y } else { c.y } + d.y)),
                None => v.clone(),
            });
        }
        if turned {
            let d = inst.rotation_deg;
            map_param(float_param(e, "rotation")?, &|v| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a + d)));
        }
        if scaled {
            // with a uniform scale the width is not used: it starts from the height
            let uniform = e.params.get("uniform_scale").and_then(|p| p.value.as_bool()).unwrap_or(true);
            if uniform && (inst.scale.x - inst.scale.y).abs() < 1e-12 {
                let f = inst.scale.y;
                map_param(float_param(e, "scale")?, &|v| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * f)));
            } else {
                if uniform {
                    let base = float_param(e, "scale")?.clone();
                    *float_param(e, "scale_width")? = base;
                    float_param(e, "uniform_scale")?.value = ParamValue::Bool(false);
                }
                let (fx, fy) = (inst.scale.x, inst.scale.y);
                map_param(float_param(e, "scale_width")?, &|v| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * fx)));
                map_param(float_param(e, "scale")?, &|v| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * fy)));
            }
        }
    }
    if inst.opacity != 1.0 {
        let e = it.effects.iter_mut().find(|e| e.effect == "opacity").ok_or_else(|| bad(CMD, "no opacity effect"))?;
        e.enabled = true;
        let f = inst.opacity;
        map_param(float_param(e, "opacity")?, &|v| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * f)));
    }
    Ok(())
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let clips = clips_p(s, p);
    let clip: ClipId = match clips.as_slice() {
        [c] => *c,
        [] => return Err(bad(CMD, "select a clip first (or give `clip`)")),
        _ => return Err(bad(CMD, "give exactly one clip")),
    };
    let instances = plan(p)?;
    let delay = num(p, "delay")?.unwrap_or(0.0);
    if !(0.0..=3_600.0).contains(&delay) {
        return Err(bad(CMD, "`delay` must be 0..=3600 seconds"));
    }
    let step = Tick((delay * TICKS_PER_SECOND as f64).round() as i64);
    let (centre, start0) = {
        let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
        let (tid, it) = q.find_item(clip).ok_or_else(|| bad(CMD, format!("clip {} is not in the active sequence", clip.0)))?;
        if q.track(tid).is_none_or(|t| t.kind != TrackKind::Video) {
            return Err(bad(CMD, format!("clip {} is not a clip on a video track", clip.0)));
        }
        if q.video_tracks.len() + instances.len() - 1 > MAX_VIDEO_TRACKS {
            return Err(bad(CMD, format!("the sequence would get more than {MAX_VIDEO_TRACKS} video tracks")));
        }
        (Vec2::new(q.settings.width as f64 / 2.0, q.settings.height as f64 / 2.0), it.start)
    };
    let label = format!("Cloner ({} copies)", instances.len());
    let (ids, tracks) = s.edit_sequence_as(&label, None, |q, ctx, _| {
        // the original keeps its track; each further copy gets a new track on top
        let mut tracks = Vec::new();
        let mut moves = Vec::new();
        for inst in instances.iter().skip(1) {
            let id = cfa4_project::TrackId(ctx.alloc());
            let n = q.video_tracks.len() + 1;
            q.video_tracks.push(cfa4_project::Track::new(id, TrackKind::Video, format!("Clone {n}")).into());
            let at = start0 + Tick(step.0.saturating_mul(inst.index as i64));
            moves.push((clip, id, at));
            tracks.push(id);
        }
        let mut ids = vec![clip];
        if !moves.is_empty() {
            ids.extend(cfa4_edit::copy_items(q, &moves, false, ctx)?);
        }
        for (id, inst) in ids.iter().zip(&instances) {
            let (_, it) = q.find_item_mut(*id).ok_or(cfa4_edit::EditError::NoItem(*id))?;
            apply_instance(it, inst, centre)?;
        }
        Ok((ids, tracks))
    })?;
    let out: Vec<Value> = ids
        .iter()
        .zip(&instances)
        .map(|(c, i)| json!({"clip": c.0, "index": i.index, "position": [i.position.x, i.position.y], "rotation": i.rotation_deg, "scale": [i.scale.x, i.scale.y], "opacity": i.opacity}))
        .collect();
    Ok(json!({"clips": out, "tracks": tracks.iter().map(|t| t.0).collect::<Vec<_>>()}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Cloner…",
        menu: &["Clip", "Motion"],
        shortcut: None,
        params: r#"{"clip":clipId? (default: the one selected video clip),"count":n=5 (1..=64, the original counts),"layout":"linear"|"grid"|"circle"="linear","step":[x,y]=[120,0] (linear),"columns":n=3,"spacing":[x,y]=[120,120] (grid),"radius":px=300,"startDeg":deg=0,"sweepDeg":deg=360 (circle),"rotationStep":deg=0,"scaleStep":n|[x,y]=1 (multiplied per copy),"opacityStep":n=1 (multiplied per copy),"delay":seconds=0 (copy i starts i*delay later),"effector":{"field":"index"|"linear"|"radial"|"random"="index","from":[x,y],"to":[x,y],"center":[x,y],"inner":px,"outer":px,"seed":n,"falloff":"linear"|"smooth"|"sharp"|"step"="linear","invert":bool,"strength":n=1,"phase":n=0,"position":[x,y],"rotation":deg,"scale":n|[x,y] (added),"opacity":n (added)}?}"#,
        enabled: has_seq,
        run,
        journal: true,
    }]
}
