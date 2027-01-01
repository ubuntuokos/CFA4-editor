//! `motion.particles` (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, N-7): the basic particle emitter as a
//! command. It puts the `particles` effect on a video clip (when the clip has none) and sets the
//! emitter's numbers in one undo step. The effect is drawn by `cfa4_render` from the
//! `cfa4_motion::ParticleEmitter`, a closed-form function of the clip time, so every frame is the
//! same on every machine and no earlier frame has to be rendered.
//!
//! * Every number is checked before anything changes (finite, inside the effect's range, and the
//!   emitter's own `validate`); a refused request changes nothing.
//! * Only the numbers that are given change; the rest keep the effect's value.
//! * Opposite of the effect's own parameters in the inspector: this command is the one-step way to
//!   make an emitter; the inspector keeps editing the same parameters.

use cfa4_geom::Vec2;
use cfa4_motion::{ParticleEmitter, ParticleShape};
use cfa4_project::{ClipId, ParamValue, TrackKind};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, clips_p, has_seq};
use crate::recipes::ensure_effect;
use crate::{Result, Session};

const CMD: &str = "motion.particles";

/// (JSON key, effect parameter id, lowest, highest): the numbers of the effect.
const NUMBERS: &[(&str, &str, f64, f64)] = &[
    ("areaWidth", "area_width", 0.0, 5000.0),
    ("areaHeight", "area_height", 0.0, 5000.0),
    ("rate", "rate", 0.0, 500.0),
    ("life", "life", 0.05, 10.0),
    ("direction", "direction", -1.0e6, 1.0e6),
    ("spread", "spread", 0.0, 360.0),
    ("speed", "speed", 0.0, 5000.0),
    ("speedRandom", "speed_random", 0.0, 100.0),
    ("gravity", "gravity", -5000.0, 5000.0),
    ("wind", "wind", -5000.0, 5000.0),
    ("drag", "drag", 0.0, 20.0),
    ("turbulence", "turbulence", 0.0, 500.0),
    ("turbulenceSpeed", "turbulence_speed", 0.0, 100.0),
    ("swirl", "swirl", -3600.0, 3600.0),
    ("floorHeight", "floor_height", 0.0, 100.0),
    ("bounce", "bounce", 0.0, 100.0),
    ("friction", "friction", 0.0, 100.0),
    ("size", "size", 0.0, 200.0),
    ("sizeEnd", "size_end", 0.0, 400.0),
    ("trail", "trail", 0.0, 2.0),
    ("seed", "seed", 0.0, 1.0e6),
];

fn num(p: &Value, k: &str, lo: f64, hi: f64) -> Result<Option<f64>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            v.as_f64().filter(|x| x.is_finite() && (lo..=hi).contains(x)).map(Some).ok_or_else(|| bad(CMD, format!("`{k}` must be a number in {lo}..={hi}")))
        }
    }
}

fn colour(p: &Value, k: &str) -> Result<Option<[f32; 4]>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) if a.len() == 4 => {
            let mut c = [0.0f32; 4];
            for (o, v) in c.iter_mut().zip(a) {
                *o = v
                    .as_f64()
                    .filter(|x| x.is_finite() && (0.0..=1.0).contains(x))
                    .ok_or_else(|| bad(CMD, format!("`{k}` must be four numbers [r, g, b, a] in 0..=1")))? as f32;
            }
            Ok(Some(c))
        }
        Some(_) => Err(bad(CMD, format!("`{k}` must be four numbers [r, g, b, a] in 0..=1"))),
    }
}

fn flag(p: &Value, k: &str) -> Result<Option<bool>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(bad(CMD, format!("`{k}` must be true or false"))),
    }
}

/// What a request changes: parameter id and new value, in order.
pub(crate) fn plan(p: &Value) -> Result<Vec<(&'static str, ParamValue)>> {
    let mut out: Vec<(&'static str, ParamValue)> = Vec::new();
    for (key, id, lo, hi) in NUMBERS {
        if let Some(v) = num(p, key, *lo, *hi)? {
            out.push((id, ParamValue::Float(v)));
        }
    }
    match p.get("emitter") {
        None | Some(Value::Null) => {}
        Some(Value::Array(a)) if a.len() == 2 => match (a[0].as_f64(), a[1].as_f64()) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() && x.abs() <= 1.0e6 && y.abs() <= 1.0e6 => {
                out.push(("emitter", ParamValue::Vec2(Vec2::new(x, y))));
            }
            _ => return Err(bad(CMD, "`emitter` must be two finite numbers [x, y] within ±1000000")),
        },
        Some(_) => return Err(bad(CMD, "`emitter` must be two numbers [x, y]")),
    }
    match p.get("shape").and_then(Value::as_str) {
        None => {
            if p.get("shape").is_some_and(|v| !v.is_null()) {
                return Err(bad(CMD, "`shape` must be \"sprite\", \"point\", \"square\" or \"star\""));
            }
        }
        Some("sprite") => out.push(("shape", ParamValue::Choice(0))),
        Some("point") => out.push(("shape", ParamValue::Choice(1))),
        Some("square") => out.push(("shape", ParamValue::Choice(2))),
        Some("star") => out.push(("shape", ParamValue::Choice(3))),
        Some(other) => return Err(bad(CMD, format!("`shape` must be \"sprite\", \"point\", \"square\" or \"star\", got `{other}`"))),
    }
    match p.get("area").and_then(Value::as_str) {
        None => {
            if p.get("area").is_some_and(|v| !v.is_null()) {
                return Err(bad(CMD, "`area` must be \"point\", \"line\", \"circle\" or \"box\""));
            }
        }
        Some("point") => out.push(("area", ParamValue::Choice(0))),
        Some("line") => out.push(("area", ParamValue::Choice(1))),
        Some("circle") => out.push(("area", ParamValue::Choice(2))),
        Some("box") => out.push(("area", ParamValue::Choice(3))),
        Some(other) => return Err(bad(CMD, format!("`area` must be \"point\", \"line\", \"circle\" or \"box\", got `{other}`"))),
    }
    if let Some(c) = colour(p, "color")? {
        out.push(("color", ParamValue::Color(c)));
    }
    if let Some(c) = colour(p, "endColor")? {
        out.push(("color_end", ParamValue::Color(c)));
        // giving an end colour switches the colour curve on, unless the request says otherwise
        out.push(("use_end_color", ParamValue::Bool(flag(p, "changeColor")?.unwrap_or(true))));
    } else if let Some(b) = flag(p, "changeColor")? {
        out.push(("use_end_color", ParamValue::Bool(b)));
    }
    // giving any floor number switches the floor on, unless the request says otherwise
    let floor_numbers = ["floorHeight", "bounce", "friction"].iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null()));
    if let Some(on) = flag(p, "floor")?.or(floor_numbers.then_some(true)) {
        out.push(("floor", ParamValue::Bool(on)));
    }
    if let Some(b) = flag(p, "fade")? {
        out.push(("fade", ParamValue::Bool(b)));
    }
    if let Some(b) = flag(p, "composite")? {
        out.push(("composite", ParamValue::Bool(b)));
    }
    // the video track that is the sprite: 1 = V1, 0 = the built-in dot
    if let Some(v) = num(p, "spriteTrack", 0.0, 4.0)? {
        if v.fract() != 0.0 {
            return Err(bad(CMD, "`spriteTrack` must be a whole number (0 = none, 1 = V1)"));
        }
        out.push(("sprite_source", ParamValue::Choice(v as u32)));
    }
    // the emitter itself has the last word on the combination (it is the one the renderer builds)
    let f = |id: &str| out.iter().find(|(k, _)| *k == id).and_then(|(_, v)| v.as_f64());
    let probe = ParticleEmitter {
        rate: f("rate").unwrap_or(40.0),
        life: f("life").unwrap_or(2.0),
        direction_deg: f("direction").unwrap_or(0.0),
        spread_deg: f("spread").unwrap_or(60.0),
        speed: f("speed").unwrap_or(300.0),
        speed_random: f("speed_random").unwrap_or(30.0) / 100.0,
        gravity: Vec2::new(f("wind").unwrap_or(0.0), f("gravity").unwrap_or(200.0)),
        drag: f("drag").unwrap_or(0.0),
        size_start: f("size").unwrap_or(6.0),
        size_end: f("size").unwrap_or(6.0) * f("size_end").unwrap_or(100.0) / 100.0,
        shape: ParticleShape::Sprite,
        ..ParticleEmitter::default()
    };
    probe.validate().map_err(|e| bad(CMD, e.to_string()))?;
    Ok(out)
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let clips = clips_p(s, p);
    let clip: ClipId = match clips.as_slice() {
        [c] => *c,
        [] => return Err(bad(CMD, "select a clip first (or give `clip`)")),
        _ => return Err(bad(CMD, "give exactly one clip")),
    };
    let changes = plan(p)?;
    {
        let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
        let (tid, _) = q.find_item(clip).ok_or_else(|| bad(CMD, format!("clip {} is not in the active sequence", clip.0)))?;
        if q.track(tid).is_none_or(|t| t.kind != TrackKind::Video) {
            return Err(bad(CMD, format!("clip {} is not a clip on a video track", clip.0)));
        }
        if let Some(source) = p.get("spriteTrack").and_then(Value::as_u64).filter(|n| *n > 0) {
            let index = q.video_tracks.iter().position(|t| t.id == tid);
            let wanted = source as usize - 1;
            if q.video_tracks.get(wanted).is_none() || index == Some(wanted) {
                return Err(bad(CMD, format!("`spriteTrack` {source} must be another video track of this sequence")));
            }
        }
    }
    let n = changes.len();
    s.edit_sequence_as("Particle emitter", None, |q, _ctx, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        if !ensure_effect(it, "particles") {
            return Err(bad(CMD, "the effect `particles` does not exist"));
        }
        let e = it.effects.iter_mut().find(|e| e.effect == "particles").ok_or_else(|| bad(CMD, "no particles effect"))?;
        e.enabled = true;
        for (id, v) in &changes {
            e.params.get_mut(*id).ok_or_else(|| bad(CMD, format!("the effect `particles` has no parameter `{id}`")))?.value = v.clone();
        }
        Ok(())
    })?;
    Ok(json!({"clip": clip.0, "effect": "particles", "changed": n}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Particle Emitter…",
        menu: &["Clip", "Motion"],
        shortcut: None,
        params: r#"{"clip":clipId? (default: the one selected video clip),"emitter":[x,y]? (pixels; default: the frame centre),"area":"point"|"line"|"circle"|"box"="point" (where around the emitter particles are born),"areaWidth":px=100,"areaHeight":px=100 (0..=5000),"rate":n=40 (births per second, 0..=500),"life":seconds=2 (0.05..=10),"direction":deg=0 (0 is up, clockwise),"spread":deg=60 (0..=360),"speed":px/s=300,"speedRandom":percent=30,"gravity":px/s²=200 (down),"wind":px/s²=0 (right),"drag":per second=0 (air resistance, 0..=20),"turbulence":px=0 (wobble, 0..=500),"turbulenceSpeed":cycles per second=1,"swirl":deg per second=0 (turns the path around the emitter, -3600..=3600),"floor":bool=false (bounce off a floor),"floorHeight":percent of the frame height from the top=90,"bounce":percent=50,"friction":percent=20 (giving one of these switches the floor on),"size":px=6 (0..=200),"sizeEnd":percent of size=100 (0..=400),"shape":"sprite"|"point"|"square"|"star"="sprite","spriteTrack":n=0 (the video track drawn as each particle, 1 = V1; 0 = a dot; switch that track off to hide it),"trail":seconds=0 (0..=2),"color":[r,g,b,a]=[1,0.85,0.4,1],"endColor":[r,g,b,a]? (switches the colour curve on),"changeColor":bool?,"fade":bool=true,"composite":bool=true,"seed":n=0}"#,
        enabled: has_seq,
        run,
        journal: true,
    }]
}
