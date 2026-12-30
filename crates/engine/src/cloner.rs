//! `motion.cloner` (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, D-3b): the Cloner and Effector of
//! `cfa4-motion` as a command. One video clip becomes `count` native clips, each on a video track
//! of its own above the others, with the Motion position, rotation and scale and the Opacity the
//! repeater (and, when given, the effector) works out for it. Nothing new is rendered: the copies
//! are ordinary clips, so every renderer, export and undo already handles them.
//!
//! * Everything is validated before anything changes; the whole command is one undo step.
//! * A value the clip already animates stays animated: the copy's change is added to the static
//!   value and to every keyframe (position and rotation add, scale and opacity multiply).
//! * The start delay shifts each copy by its stagger rank: `(rank - rank of the original) * delay`
//!   seconds, never earlier than the original (`order`: forward, reverse, fromCenter, toCenter).
//! * Layouts: line, grid, circle, spiral and a seeded random scatter.
//! * The effector's strength, phase and falloff blend can be keyed (`effector.keys`, clip time in
//!   seconds): the copies' Motion and Opacity then get native keyframes, one per key.
//! * Nothing here reads a clock or a random source (the effector's random field is a seeded hash).

use cfa4_geom::Vec2;
use cfa4_motion::{Delta, Effector, EffectorKey, Falloff, Field, Instance, Layout, Repeater, StaggerOrder, unit_rank};
use cfa4_project::{ClipId, EffectInstance, Keyframe, Param, ParamValue, TrackKind};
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
        "spiral" => Layout::Spiral {
            start_radius: num(p, "innerRadius")?.unwrap_or(40.0),
            end_radius: num(p, "radius")?.unwrap_or(300.0),
            turns: num(p, "turns")?.unwrap_or(3.0),
            start_deg: num(p, "startDeg")?.unwrap_or(0.0),
        },
        "scatter" => Layout::Scatter {
            half: vec2(p, "extent")?.unwrap_or(Vec2::new(400.0, 300.0)),
            seed: match p.get("seed") {
                None | Some(Value::Null) => 1,
                Some(v) => v.as_u64().ok_or_else(|| bad(CMD, "`seed` must be a whole number 0 or more"))?,
            },
        },
        other => return Err(bad(CMD, format!("`layout` must be linear, grid, circle, spiral or scatter, got `{other}`"))),
    };
    let order = match p.get("order").and_then(Value::as_str).unwrap_or("forward") {
        "forward" => StaggerOrder::Forward,
        "reverse" => StaggerOrder::Reverse,
        "fromCenter" => StaggerOrder::FromCenter,
        "toCenter" => StaggerOrder::ToCenter,
        other => return Err(bad(CMD, format!("`order` must be forward, reverse, fromCenter or toCenter, got `{other}`"))),
    };
    Ok(Repeater {
        count,
        layout,
        rotation_step_deg: num(p, "rotationStep")?.unwrap_or(0.0),
        scale_step: scale_step(p, "scaleStep")?.unwrap_or(Vec2::new(1.0, 1.0)),
        opacity_step: num(p, "opacityStep")?.unwrap_or(1.0),
        delay: Tick::ZERO,
        order,
    })
}

/// The most keys of one effector.
const MAX_KEYS: usize = cfa4_motion::limits::MAX_EFFECTOR_KEYS;

/// `effector.keys`: `[{"time": seconds, "strength": n, "phase": n, "falloffMix": 0..=1}]`, strictly
/// increasing in time. A missing field takes the effector's own value (mix 1).
fn effector_keys(e: &Value, strength: f64, phase: f64) -> Result<Vec<EffectorKey>> {
    let arr = match e.get("keys") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) if !a.is_empty() && a.len() <= MAX_KEYS => a,
        Some(_) => return Err(bad(CMD, format!("`effector.keys` must be a list of 1..={MAX_KEYS} keys"))),
    };
    let mut out: Vec<EffectorKey> = Vec::with_capacity(arr.len());
    for (i, k) in arr.iter().enumerate() {
        let time = num(k, "time")?.ok_or_else(|| bad(CMD, format!("key {i} needs a `time` in seconds")))?;
        if !(0.0..=3_600.0).contains(&time) {
            return Err(bad(CMD, format!("key {i}: `time` must be 0..=3600 seconds")));
        }
        let at = Tick((time * TICKS_PER_SECOND as f64).round() as i64);
        if out.last().is_some_and(|l| l.at >= at) {
            return Err(bad(CMD, format!("key {i} is not later than the one before it")));
        }
        let mix = num(k, "falloffMix")?.unwrap_or(1.0);
        if !(0.0..=1.0).contains(&mix) {
            return Err(bad(CMD, format!("key {i}: `falloffMix` must be 0..=1")));
        }
        out.push(EffectorKey { at, strength: num(k, "strength")?.unwrap_or(strength), phase: num(k, "phase")?.unwrap_or(phase), falloff_mix: mix });
    }
    Ok(out)
}

/// `effector`: absent means none.
fn effector(p: &Value) -> Result<Option<(Effector, f64, Vec<EffectorKey>)>> {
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
    let (strength, phase) = (num(e, "strength")?.unwrap_or(1.0), num(e, "phase")?.unwrap_or(0.0));
    let keys = effector_keys(e, strength, phase)?;
    Ok(Some((Effector { field, falloff, invert, strength, delta }, phase, keys)))
}

/// What the copies become: one instance list for a static effector, or one per key time (clip time
/// of the key, then every copy's instance at that key) for a keyed one.
pub(crate) struct Plan {
    /// Key times; empty when nothing is keyed.
    pub times: Vec<Tick>,
    /// `frames[j][i]` is copy `i` at key `j`; one frame when nothing is keyed.
    pub frames: Vec<Vec<Instance>>,
}

impl Plan {
    /// The copies' instances without keys (the first frame).
    pub(crate) fn first(&self) -> &[Instance] {
        self.frames.first().map_or(&[], Vec::as_slice)
    }
}

/// The copies' final instances: the repeater, then the effector (once per key when it is keyed).
pub(crate) fn plan(p: &Value) -> Result<Plan> {
    let rep = repeater(p)?;
    let base = rep.instances().map_err(|e| bad(CMD, e.to_string()))?;
    let Some((eff, phase, keys)) = effector(p)? else {
        return Ok(Plan { times: Vec::new(), frames: vec![base] });
    };
    if keys.is_empty() {
        let inst = eff.apply_all(&base, phase).map_err(|e| bad(CMD, e.to_string()))?;
        return Ok(Plan { times: Vec::new(), frames: vec![inst] });
    }
    let mut frames = Vec::with_capacity(keys.len());
    for k in &keys {
        // the key's own value: sampling exactly at its time returns it
        let inst = eff.apply_all_keyed(&base, &keys, k.at).map_err(|e| bad(CMD, e.to_string()))?;
        frames.push(inst);
    }
    Ok(Plan { times: keys.iter().map(|k| k.at).collect(), frames })
}

/// Changes a parameter: without `times` the static value and every keyframe get `f(value, 0)`; with
/// `times` the parameter must be static and gets one native keyframe per key, `f(static, j)`.
fn shape(p: &mut Param, times: &[Tick], f: &dyn Fn(&ParamValue, usize) -> ParamValue) -> Result<()> {
    if times.is_empty() {
        p.value = f(&p.value, 0);
        for k in &mut p.keyframes {
            k.value = f(&k.value, 0);
        }
        return Ok(());
    }
    if p.is_animated() {
        return Err(bad(CMD, "a keyed effector needs a Motion/Opacity value that is not animated already"));
    }
    let keys: Vec<Keyframe> = times.iter().enumerate().map(|(j, t)| Keyframe::new(*t, f(&p.value, j))).collect();
    p.value = keys.first().map_or_else(|| p.value.clone(), |k| k.value.clone());
    p.keyframes = keys;
    Ok(())
}

fn float_param<'a>(e: &'a mut EffectInstance, id: &str) -> Result<&'a mut Param> {
    e.params.get_mut(id).ok_or_else(|| bad(CMD, format!("the effect `{}` has no parameter `{id}`", e.effect)))
}

/// Changes the clip's Motion and Opacity by one copy's instances: `insts[j]` at key time `times[j]`,
/// or the single static instance when `times` is empty.
fn apply_instance(it: &mut cfa4_project::TrackItem, insts: &[&Instance], times: &[Tick], centre: Vec2) -> Result<()> {
    let neutral = Vec2::new(1.0, 1.0);
    let moved = insts.iter().any(|i| i.position != Vec2::ZERO);
    let turned = insts.iter().any(|i| i.rotation_deg != 0.0);
    let scaled = insts.iter().any(|i| i.scale != neutral);
    let faded = insts.iter().any(|i| i.opacity != 1.0);
    if (moved || turned || scaled) && !ensure_effect(it, "motion") {
        return Err(bad(CMD, "the effect `motion` does not exist"));
    }
    if faded && !ensure_effect(it, "opacity") {
        return Err(bad(CMD, "the effect `opacity` does not exist"));
    }
    if moved || turned || scaled {
        let e = it.effects.iter_mut().find(|e| e.effect == "motion").ok_or_else(|| bad(CMD, "no motion effect"))?;
        e.enabled = true;
        if moved {
            // the automatic position (NaN) is the centre of the frame
            shape(float_param(e, "position")?, times, &|v, j| match v.as_vec2() {
                Some(c) => {
                    let d = insts[j].position;
                    ParamValue::Vec2(Vec2::new(if c.x.is_nan() { centre.x } else { c.x } + d.x, if c.y.is_nan() { centre.y } else { c.y } + d.y))
                }
                None => v.clone(),
            })?;
        }
        if turned {
            shape(float_param(e, "rotation")?, times, &|v, j| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a + insts[j].rotation_deg)))?;
        }
        if scaled {
            // with a uniform scale the width is not used: it starts from the height
            let uniform = e.params.get("uniform_scale").and_then(|p| p.value.as_bool()).unwrap_or(true);
            if uniform && insts.iter().all(|i| (i.scale.x - i.scale.y).abs() < 1e-12) {
                shape(float_param(e, "scale")?, times, &|v, j| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * insts[j].scale.y)))?;
            } else {
                if uniform {
                    let base = float_param(e, "scale")?.clone();
                    *float_param(e, "scale_width")? = base;
                    float_param(e, "uniform_scale")?.value = ParamValue::Bool(false);
                }
                shape(float_param(e, "scale_width")?, times, &|v, j| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * insts[j].scale.x)))?;
                shape(float_param(e, "scale")?, times, &|v, j| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * insts[j].scale.y)))?;
            }
        }
    }
    if faded {
        let e = it.effects.iter_mut().find(|e| e.effect == "opacity").ok_or_else(|| bad(CMD, "no opacity effect"))?;
        e.enabled = true;
        shape(float_param(e, "opacity")?, times, &|v, j| v.as_f64().map_or_else(|| v.clone(), |a| ParamValue::Float(a * insts[j].opacity)))?;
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
    let plan = plan(p)?;
    let instances = plan.first().to_vec();
    let order = repeater(p)?.order;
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
        // keyed effectors write keyframes: refuse before anything changes when a value is animated
        if !plan.times.is_empty() {
            let animated = it.effects.iter().filter(|e| e.effect == "motion" || e.effect == "opacity").any(|e| e.params.values().any(Param::is_animated));
            if animated {
                return Err(bad(CMD, "a keyed effector needs a clip whose Motion and Opacity are not animated already"));
            }
        }
        (Vec2::new(q.settings.width as f64 / 2.0, q.settings.height as f64 / 2.0), it.start)
    };
    // the start shift of each copy: its stagger rank, relative to the original's, never earlier
    let n = instances.len();
    let rank = |i: usize| unit_rank(i, n, order).map_err(|e| bad(CMD, e.to_string()));
    let rank0 = rank(0)?;
    let mut shifts = Vec::with_capacity(n);
    for i in 0..n {
        shifts.push(Tick(step.0.saturating_mul(rank(i)?.saturating_sub(rank0) as i64)));
    }
    let label = format!("Cloner ({} copies)", instances.len());
    let (ids, tracks) = s.edit_sequence_as(&label, None, |q, ctx, _| {
        // the original keeps its track; each further copy gets a new track on top
        let mut tracks = Vec::new();
        let mut moves = Vec::new();
        for inst in instances.iter().skip(1) {
            let id = cfa4_project::TrackId(ctx.alloc());
            let n = q.video_tracks.len() + 1;
            q.video_tracks.push(cfa4_project::Track::new(id, TrackKind::Video, format!("Clone {n}")).into());
            let at = start0 + shifts[inst.index];
            moves.push((clip, id, at));
            tracks.push(id);
        }
        let mut ids = vec![clip];
        if !moves.is_empty() {
            ids.extend(cfa4_edit::copy_items(q, &moves, false, ctx)?);
        }
        for (i, id) in ids.iter().enumerate() {
            let (_, it) = q.find_item_mut(*id).ok_or(cfa4_edit::EditError::NoItem(*id))?;
            let per_key: Vec<&Instance> = plan.frames.iter().filter_map(|f| f.get(i)).collect();
            apply_instance(it, &per_key, &plan.times, centre)?;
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
        params: r#"{"clip":clipId? (default: the one selected video clip),"count":n=5 (1..=64, the original counts),"layout":"linear"|"grid"|"circle"|"spiral"|"scatter"="linear","step":[x,y]=[120,0] (linear),"columns":n=3,"spacing":[x,y]=[120,120] (grid),"radius":px=300,"startDeg":deg=0,"sweepDeg":deg=360 (circle),"innerRadius":px=40,"turns":n=3 (spiral: radius is the outer one; negative turns wind the other way),"extent":[halfX,halfY]=[400,300],"seed":n=1 (scatter: repeatable random positions in the box),"rotationStep":deg=0,"scaleStep":n|[x,y]=1 (multiplied per copy),"opacityStep":n=1 (multiplied per copy),"delay":seconds=0 (each copy starts rank*delay after the original),"order":"forward"|"reverse"|"fromCenter"|"toCenter"="forward" (rank of the copies for the delay),"effector":{"field":"index"|"linear"|"radial"|"random"="index","from":[x,y],"to":[x,y],"center":[x,y],"inner":px,"outer":px,"seed":n,"falloff":"linear"|"smooth"|"sharp"|"step"="linear","invert":bool,"strength":n=1,"phase":n=0,"position":[x,y],"rotation":deg,"scale":n|[x,y] (added),"opacity":n (added),"keys":[{"time":seconds,"strength":n,"phase":n,"falloffMix":0..=1}]? (keyframes of the effector over clip time, strictly increasing; the copies get native Motion/Opacity keyframes, so the clip must not be animated already)}?}"#,
        enabled: has_seq,
        run,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    }]
}
