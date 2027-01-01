//! Explainer videos from a build list (CFA4-EXPLAINER-VIDEO-001 EX-3, contract chapter 11).
//!
//! | Command | What it does |
//! |---|---|
//! | `explainer.build` | every scene of the list becomes a narration clip and a template graphic as long as the speech plus a tail, with captions, reveals at cue points and transitions; one undo step |
//! | `explainer.update` | the same list changed: changed narrations are spoken again at their new length, later scenes move, graphics changed by hand keep their changes; one undo step |
//!
//! The build list is not a scene format and is never rendered: the result is ordinary clips. A
//! failed command changes nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::sync::atomic::Ordering;

use cfa4_project::graphic::{self, layer_display_name};
use cfa4_project::gtemplate::layer_uid;
use cfa4_project::{ClipId, ExplainerBuild, ExplainerScene, Interpolation, Keyframe, Narration, ParamValue, TrackId, TrackKind};
use cfa4_time::Tick;

use crate::commands::{CommandSpec, always, bad, has_seq, str_p, time_p};
use crate::{EngineError, Result, Session};

const BUILD: &str = "explainer.build";
const UPDATE: &str = "explainer.update";
const CANCEL: &str = "explainer.cancel";
/// The only build list version.
pub const VERSION: u64 = 1;
pub const MAX_SCENES: usize = 200;
pub const MAX_SCRIPT_BYTES: usize = 4 << 20;
const DEFAULT_NAME: &str = "Explainer";
const DEFAULT_TAIL: f64 = 0.5;
const MAX_TAIL: f64 = 10.0;
/// How long a revealed layer takes to appear.
const REVEAL_SECONDS: f64 = 0.25;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Script {
    version: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pace: Option<f64>,
    #[serde(default)]
    captions: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    video_track: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    audio_track: Option<String>,
    scenes: Vec<Scene>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Scene {
    id: String,
    narration: String,
    template: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    values: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reveal: Vec<Reveal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transition: Option<Transition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tail_seconds: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reveal {
    layer: String,
    cue: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Transition {
    recipe: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    params: Map<String, Value>,
}

impl Script {
    fn name(&self) -> &str {
        self.name.as_deref().unwrap_or(DEFAULT_NAME)
    }

    /// The `tts.*` parameters of a scene's narration.
    fn speech(&self, sc: &Scene) -> Value {
        let mut p = json!({"text": sc.narration, "pace": self.pace.unwrap_or(1.0)});
        if let Some(v) = &self.voice {
            p["voice"] = json!(v);
        }
        p
    }
}

/// What a scene will be: how long its speech and its picture are, and when its cues fall (from
/// the start of the scene).
struct Planned {
    /// The voice already spoken while planning, so that making the clips does not speak it again.
    spoken: crate::narration::Spoken,
    speech: Tick,
    length: Tick,
    cues: BTreeMap<String, Tick>,
}

fn load(s: &Session, cmd: &str, p: &Value) -> Result<Script> {
    let value = match (p.get("script"), str_p(p, "path")) {
        (Some(v), None) if v.is_object() => {
            if serde_json::to_vec(v).map_or(true, |b| b.len() > MAX_SCRIPT_BYTES) {
                return Err(bad(cmd, "the build list is larger than 4 MiB"));
            }
            v.clone()
        }
        (None, Some(path)) => {
            let bytes = s.services.read_file(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            if bytes.len() > MAX_SCRIPT_BYTES {
                return Err(bad(cmd, "the build list is larger than 4 MiB"));
            }
            serde_json::from_slice(&bytes).map_err(|e| bad(cmd, format!("{path}: {e}")))?
        }
        _ => return Err(bad(cmd, "give either `script` (the build list) or `path` (its JSON file)")),
    };
    let script: Script = serde_json::from_value(value).map_err(|e| bad(cmd, format!("build list: {e}")))?;
    if script.version != VERSION {
        return Err(bad(cmd, format!("build list version {} is not supported (this build reads {VERSION})", script.version)));
    }
    if script.scenes.is_empty() || script.scenes.len() > MAX_SCENES {
        return Err(bad(cmd, format!("a build list has 1 to {MAX_SCENES} scenes")));
    }
    let mut ids = BTreeSet::new();
    for (i, sc) in script.scenes.iter().enumerate() {
        if sc.id.is_empty() || !ids.insert(sc.id.as_str()) {
            return Err(bad(cmd, format!("scene {}: `id` must be unique and not empty", i + 1)));
        }
        let tail = sc.tail_seconds.unwrap_or(DEFAULT_TAIL);
        if !(0.0..=MAX_TAIL).contains(&tail) {
            return Err(bad(cmd, format!("scene `{}`: `tailSeconds` must be 0 to {MAX_TAIL}", sc.id)));
        }
        if i == 0 && sc.transition.is_some() {
            return Err(bad(cmd, "the first scene cannot have a transition"));
        }
    }
    for (key, value, kind) in [("videoTrack", &script.video_track, TrackKind::Video), ("audioTrack", &script.audio_track, TrackKind::Audio)] {
        if let Some(v) = value {
            track_index(s, v, kind).ok_or_else(|| bad(cmd, format!("`{key}`: no track {v}")))?;
        }
    }
    Ok(script)
}

/// `V2` / `A1` → the index of that track.
fn track_index(s: &Session, name: &str, kind: TrackKind) -> Option<usize> {
    let q = s.active_sequence()?;
    let (letter, tracks) = if kind == TrackKind::Video { ('v', &q.video_tracks) } else { ('a', &q.audio_tracks) };
    let n: usize = name.strip_prefix(letter).or_else(|| name.strip_prefix(letter.to_ascii_uppercase()))?.parse().ok()?;
    let i = n.checked_sub(1)?;
    (i < tracks.len()).then_some(i)
}

/// An error once the host asked to stop; the caller's edit group then rolls everything back.
fn stop_if_cancelled(s: &Session, cmd: &str) -> Result<()> {
    if s.explainer_cancel.load(Ordering::Relaxed) {
        return Err(bad(cmd, "cancelled"));
    }
    Ok(())
}

fn cancel(s: &mut Session, _: &Value) -> Result<Value> {
    s.explainer_cancel.store(false, Ordering::Relaxed);
    Ok(json!({}))
}

/// Check every name in the list and measure every scene, changing nothing.
fn plan(s: &Session, cmd: &str, script: &Script) -> Result<Vec<Planned>> {
    let rate = s.sequence_rate();
    let mut out = Vec::new();
    for sc in &script.scenes {
        stop_if_cancelled(s, cmd)?;
        let here = |m: String| bad(cmd, format!("scene `{}`: {m}", sc.id));
        let t = crate::graphic_templates::find_template(s, &sc.template).map_err(|e| here(e.to_string()))?.template;
        for key in sc.values.keys() {
            if !t.controls.iter().any(|c| c.id == *key || c.name.eq_ignore_ascii_case(key)) {
                return Err(here(format!("the template has no property `{key}`")));
            }
        }
        if !sc.reveal.is_empty() {
            let (w, h) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).ok_or(EngineError::NoSequence)?;
            let (layers, _) = t.instantiate((w, h));
            let names: Vec<String> = layers.iter().filter(|e| graphic::is_layer(e)).enumerate().map(|(i, e)| layer_display_name(e, i)).collect();
            if let Some(r) = sc.reveal.iter().find(|r| !names.iter().any(|n| n.eq_ignore_ascii_case(&r.layer))) {
                return Err(here(format!("the template has no layer `{}`", r.layer)));
            }
        }
        if let Some(tr) = &sc.transition {
            let e = crate::recipes::find_recipe(s, cmd, &json!({"recipe": tr.recipe})).map_err(|e| here(e.to_string()))?;
            if e.recipe.category != cfa4_recipe::schema::Category::Transition {
                return Err(here(format!("`{}` is not a transition recipe", tr.recipe)));
            }
        }
        let n: Narration = crate::narration::settings(cmd, &script.speech(sc), None).map_err(|e| here(e.to_string()))?;
        let audio = crate::narration::synthesize(s, cmd, &n).map_err(|e| here(e.to_string()))?;
        let spoken = (crate::narration::cache_key(&n), audio.clone());
        let (samples, sample_rate) = crate::narration::to_sequence_audio(s, &audio);
        let speech = Tick::from_units(samples.len() as i64, i64::from(sample_rate.max(1)));
        let at = |sample: usize| Tick::from_units(sample as i64, i64::from(audio.sample_rate.max(1)));
        let cues: BTreeMap<String, Tick> = audio.cues.iter().map(|c| (c.name.clone(), at(c.at))).collect();
        if let Some(r) = sc.reveal.iter().find(|r| !cues.contains_key(&r.cue)) {
            return Err(here(format!("no time for the cue `{}` (is it in the narration, and is the voice a natural one?)", r.cue)));
        }
        if script.captions && audio.words.is_empty() {
            return Err(here("captions need a natural voice: this one gives no word times".into()));
        }
        // whole frames, so that the next scene starts on one
        let tail = Tick::from_seconds_f64(sc.tail_seconds.unwrap_or(DEFAULT_TAIL));
        let want = Tick(speech.0.saturating_add(tail.0));
        let mut length = rate.snap(want);
        if length < want {
            length = Tick(length.0.saturating_add(rate.frame_duration().0));
        }
        out.push(Planned { spoken, speech, length: length.max(rate.frame_duration()), cues });
    }
    Ok(out)
}

fn item_start_duration(s: &Session, clip: ClipId) -> Option<(Tick, Tick)> {
    s.active_sequence()?.find_item(clip).map(|(_, it)| (it.start, it.duration))
}

/// The clips of one scene while they are being made.
struct Made {
    scene: ExplainerScene,
}

/// Speak the narration, apply the template and set the clip to the scene's length, at `at`.
#[allow(clippy::too_many_arguments)]
fn make_clips(
    s: &mut Session,
    cmd: &str,
    script: &Script,
    sc: &Scene,
    plan: &Planned,
    at: Tick,
    video: &mut Option<usize>,
    audio: &mut Option<String>,
) -> Result<Made> {
    let mut p = script.speech(sc);
    p["time"] = json!(at.0);
    if let Some(a) = audio.as_ref().or(script.audio_track.as_ref()) {
        p["track"] = json!(a);
    }
    crate::narration::keep(s, &plan.spoken);
    let r = s.execute("tts.create", p)?;
    let narration = ClipId(r["clip"].as_u64().ok_or_else(|| bad(cmd, "no narration clip"))?);
    *audio = r["track"].as_str().map(str::to_string);

    let mut p = json!({"template": sc.template, "values": sc.values, "time": at.0});
    if let Some(v) = *video {
        p["track"] = json!(v);
    }
    let r = s.execute("graphics.template.apply", p)?;
    let graphic = ClipId(r["clip"].as_u64().ok_or_else(|| bad(cmd, "no graphic clip"))?);
    *video = s.active_sequence().and_then(|q| q.video_tracks.iter().position(|t| t.item(graphic).is_some()));
    let length = plan.length;
    s.edit_sequence("Explainer Build", move |q, _, _| {
        let (_, it) = q.find_item_mut(graphic).ok_or(cfa4_edit::EditError::NoItem(graphic))?;
        it.duration = length;
        q.video_tracks.iter_mut().for_each(|t| t.sort());
        Ok(())
    })?;
    // the values come from the list: they are generated content, not changes made by hand
    rebaseline_values(s, graphic, sc.values.keys())?;
    Ok(Made { scene: ExplainerScene { id: sc.id.clone(), narration, graphic, captions: Vec::new(), transition_lead: Tick::ZERO } })
}

/// The (layer uid, parameter) a template property writes, for the named properties.
fn value_units<'a>(s: &Session, graphic: ClipId, keys: impl Iterator<Item = &'a String>) -> Vec<(String, u64, String)> {
    let Some(link) = s.active_sequence().and_then(|q| q.find_item(graphic)).and_then(|(_, it)| it.graphic.as_ref().and_then(|m| m.template.clone())) else {
        return Vec::new();
    };
    keys.filter_map(|k| {
        let c = link.controls.iter().find(|c| c.id == *k).or_else(|| link.controls.iter().find(|c| c.name.eq_ignore_ascii_case(k)))?;
        Some((k.clone(), c.layer, c.param.clone()))
    })
    .collect()
}

fn rebaseline_values<'a>(s: &mut Session, graphic: ClipId, keys: impl Iterator<Item = &'a String>) -> Result<()> {
    let units = value_units(s, graphic, keys);
    rebaseline(s, graphic, units.into_iter().map(|(_, uid, param)| (uid, param)).collect())
}

fn rebaseline(s: &mut Session, graphic: ClipId, units: Vec<(u64, String)>) -> Result<()> {
    if units.is_empty() {
        return Ok(());
    }
    s.edit_sequence("Explainer Build", move |q, _, _| {
        let (_, it) = q.find_item_mut(graphic).ok_or(cfa4_edit::EditError::NoItem(graphic))?;
        let Some(meta) = it.graphic.as_mut() else { return Ok(()) };
        for (uid, unit) in &units {
            if let Some(e) = it.effects.iter().find(|e| graphic::is_layer(e) && layer_uid(e) == *uid) {
                crate::graphic_merge::rebaseline(&mut meta.baseline, e, unit);
            }
        }
        Ok(())
    })
}

/// Make the named layers appear at their cue: one-time opacity keyframes. A layer whose opacity
/// was changed by hand (or is animated by the template) is left alone and named in the warnings.
fn reveal(s: &mut Session, graphic: ClipId, sc: &Scene, plan: &Planned, before: &[Reveal], warnings: &mut Vec<String>) -> Result<()> {
    let ramp = Tick::from_seconds_f64(REVEAL_SECONDS);
    let layers: Vec<(u64, String, bool, bool)> = s
        .active_sequence()
        .and_then(|q| q.find_item(graphic))
        .map(|(_, it)| {
            it.effects
                .iter()
                .filter(|e| graphic::is_layer(e))
                .enumerate()
                .map(|(i, e)| {
                    let uid = layer_uid(e);
                    let manual = crate::graphic_merge::manual_of(it, uid).iter().any(|u| u == "opacity");
                    let animated = e.params.get("opacity").is_some_and(|p| p.is_animated());
                    (uid, layer_display_name(e, i), manual, animated)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut writes: Vec<(u64, Option<Tick>)> = Vec::new();
    for r in &sc.reveal {
        let Some((uid, name, manual, animated)) = layers.iter().find(|(_, n, _, _)| n.eq_ignore_ascii_case(&r.layer)) else { continue };
        // keyframes written by an earlier build of this reveal are ours to replace
        let ours = before.iter().any(|b| b.layer.eq_ignore_ascii_case(name));
        if *manual || (*animated && !ours) {
            warnings.push(format!("the opacity of layer `{name}` was changed by hand or is animated: its reveal was not written"));
            continue;
        }
        if let Some(at) = plan.cues.get(&r.cue) {
            writes.push((*uid, Some(*at)));
        }
    }
    // reveals that were removed from the list
    for b in before.iter().filter(|b| !sc.reveal.iter().any(|r| r.layer.eq_ignore_ascii_case(&b.layer))) {
        if let Some((uid, _, false, _)) = layers.iter().find(|(_, n, _, _)| n.eq_ignore_ascii_case(&b.layer)) {
            writes.push((*uid, None));
        }
    }
    if writes.is_empty() {
        return Ok(());
    }
    let units: Vec<(u64, String)> = writes.iter().map(|(uid, _)| (*uid, "opacity".to_string())).collect();
    s.edit_sequence("Explainer Build", move |q, _, _| {
        let (_, it) = q.find_item_mut(graphic).ok_or(cfa4_edit::EditError::NoItem(graphic))?;
        for (uid, at) in &writes {
            let Some(e) = it.effects.iter_mut().find(|e| graphic::is_layer(e) && layer_uid(e) == *uid) else { continue };
            let Some(p) = e.params.get_mut("opacity") else { continue };
            // the value the layer ends at is the static value; keyframes never replace it
            p.keyframes.clear();
            let Some(at) = *at else { continue };
            let full = p.value.clone();
            let key = |t: Tick, v: ParamValue| {
                let mut k = Keyframe::new(t, v);
                k.interp = Interpolation::Linear;
                k
            };
            p.keyframes.push(key(Tick::ZERO, ParamValue::Float(0.0)));
            if at > Tick::ZERO {
                p.keyframes.push(key(at, ParamValue::Float(0.0)));
            }
            p.keyframes.push(key(Tick(at.0.saturating_add(ramp.0)), full));
        }
        Ok(())
    })?;
    rebaseline(s, graphic, units)
}

/// The transition from the previous scene's graphic into this one; returns how long before the
/// previous clip's end it starts.
fn transition(s: &mut Session, cmd: &str, tr: &Transition, from: ClipId, to: ClipId, replace: bool) -> Result<Tick> {
    let r = s.execute("recipe.applyTransition", json!({"recipe": tr.recipe, "params": tr.params, "from": from.0, "to": to.0, "replace": replace}))?;
    let origin = r["origin"].as_i64().map(Tick).ok_or_else(|| bad(cmd, "the transition gave no position"))?;
    let end = item_start_duration(s, from).map(|(a, d)| Tick(a.0.saturating_add(d.0))).ok_or_else(|| bad(cmd, "the previous scene's graphic is gone"))?;
    Ok(Tick(end.0.saturating_sub(origin.0).max(0)))
}

/// Captions of one narration, gathered on `track` (the first one's new track, named after the
/// video, keeps the later ones too).
fn captions(s: &mut Session, script: &Script, narration: ClipId, track: &mut Option<TrackId>) -> Result<Vec<ClipId>> {
    let r = s.execute("captions.fromNarration", json!({"clip": narration.0, "name": script.name()}))?;
    let new = TrackId(r["track"].as_u64().ok_or_else(|| bad(BUILD, "no caption track"))?);
    let ids = s.active_sequence().and_then(|q| q.caption_track(new)).map(|t| t.captions.iter().map(|c| c.id).collect()).unwrap_or_default();
    match *track {
        Some(to) if to != new => s.edit_sequence("Explainer captions", |q, _, _| {
            let Some(at) = q.caption_tracks.iter().position(|t| t.id == new) else { return Ok(()) };
            let made = q.caption_tracks.remove(at).captions;
            if let Some(t) = q.caption_tracks.iter_mut().find(|t| t.id == to) {
                t.captions.extend(made);
                t.captions.sort_by_key(|c| c.start);
            }
            Ok(())
        })?,
        _ => *track = Some(new),
    }
    Ok(ids)
}

fn reply(s: &Session, name: &str, scenes: &[ExplainerScene], warnings: &BTreeMap<String, Vec<String>>) -> Value {
    let list: Vec<Value> = scenes
        .iter()
        .map(|sc| {
            let (start, duration) = item_start_duration(s, sc.graphic).unwrap_or_default();
            json!({"id": sc.id, "start": start.0, "duration": duration.0, "narrationClip": sc.narration.0, "graphicClip": sc.graphic.0,
                   "captions": sc.captions.iter().map(|c| c.0).collect::<Vec<_>>(), "warnings": warnings.get(&sc.id).cloned().unwrap_or_default()})
        })
        .collect();
    json!({"name": name, "scenes": list})
}

fn dry_reply(name: &str, script: &Script, plan: &[Planned], start: Tick, actions: &[&str], warnings: &BTreeMap<String, Vec<String>>) -> Value {
    let mut at = start;
    let list: Vec<Value> = script
        .scenes
        .iter()
        .zip(plan)
        .enumerate()
        .map(|(i, (sc, p))| {
            let v = json!({"id": sc.id, "start": at.0, "duration": p.length.0, "speechDuration": p.speech.0, "action": actions.get(i).copied().unwrap_or("new"),
                           "warnings": warnings.get(&sc.id).cloned().unwrap_or_default()});
            at = Tick(at.0.saturating_add(p.length.0));
            v
        })
        .collect();
    json!({"name": name, "dryRun": true, "scenes": list, "duration": at.0.saturating_sub(start.0)})
}

fn stored_index(s: &Session, name: &str) -> Option<usize> {
    let seq = s.state.active_sequence?;
    s.project.explainers.iter().position(|e| e.sequence == seq && e.name == name)
}

fn build(s: &mut Session, p: &Value) -> Result<Value> {
    let seq = s.state.active_sequence.ok_or(EngineError::NoSequence)?;
    let script = load(s, BUILD, p)?;
    let name = script.name().to_string();
    if stored_index(s, &name).is_some_and(|i| {
        // a build whose clips were all removed no longer counts
        s.project.explainers.get(i).is_some_and(|e| e.scenes.iter().any(|sc| item_start_duration(s, sc.graphic).is_some()))
    }) {
        return Err(bad(BUILD, format!("`{name}` is already in this sequence: use explainer.update")));
    }
    let start = s.sequence_rate().snap(time_p(s, p, "").unwrap_or_else(|| s.playhead()));
    if start < Tick::ZERO {
        return Err(bad(BUILD, "the start time cannot be negative"));
    }
    let plan = plan(s, BUILD, &script)?;
    if p.get("dryRun").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(dry_reply(&name, &script, &plan, start, &[], &BTreeMap::new()));
    }
    let stored = serde_json::to_string(&script).map_err(|e| bad(BUILD, e.to_string()))?;
    let (scenes, warnings) = s.edit_group("Explainer Build", |s| {
        let mut video = match &script.video_track {
            Some(v) => track_index(s, v, TrackKind::Video),
            None => None,
        };
        let mut audio = None;
        let mut track = None;
        let mut at = start;
        let mut scenes: Vec<ExplainerScene> = Vec::new();
        let mut warnings = BTreeMap::new();
        for (sc, planned) in script.scenes.iter().zip(&plan) {
            stop_if_cancelled(s, BUILD)?;
            let mut made = make_clips(s, BUILD, &script, sc, planned, at, &mut video, &mut audio)?.scene;
            let mut w = Vec::new();
            reveal(s, made.graphic, sc, planned, &[], &mut w)?;
            if let Some(tr) = &sc.transition {
                let from = scenes.last().map(|x| x.graphic).ok_or_else(|| bad(BUILD, "no previous scene"))?;
                let lead = transition(s, BUILD, tr, from, made.graphic, false)?;
                if let Some(prev) = scenes.last_mut() {
                    prev.transition_lead = lead;
                }
            }
            if script.captions {
                made.captions = captions(s, &script, made.narration, &mut track)?;
            }
            if !w.is_empty() {
                warnings.insert(sc.id.clone(), w);
            }
            at = Tick(at.0.saturating_add(planned.length.0));
            scenes.push(made);
        }
        store(s, ExplainerBuild { sequence: seq, script: stored.clone(), name: name.clone(), scenes: scenes.clone() })?;
        Ok((scenes, warnings))
    })?;
    Ok(reply(s, &name, &scenes, &warnings))
}

fn store(s: &mut Session, build: ExplainerBuild) -> Result<()> {
    s.edit("Explainer Build", move |pr, _| {
        pr.explainers.retain(|e| !(e.sequence == build.sequence && e.name == build.name));
        pr.explainers.push(build);
        Ok(())
    })
}

/// Keyframes of the clip's effects in the last `lead` before its end stay that far from the end.
fn move_outro(it: &mut cfa4_project::TrackItem, lead: Tick, new: Tick) {
    let old = it.duration;
    let delta = new.0.saturating_sub(old.0);
    if lead <= Tick::ZERO || delta == 0 {
        return;
    }
    let from = Tick(old.0.saturating_sub(lead.0));
    for e in it.effects.iter_mut().filter(|e| !graphic::is_layer(e)) {
        for p in e.params.values_mut() {
            for k in p.keyframes.iter_mut().filter(|k| k.time >= from) {
                k.time = Tick(k.time.0.saturating_add(delta).max(0));
            }
            p.keyframes.sort_by_key(|k| k.time);
        }
    }
}

fn update(s: &mut Session, p: &Value) -> Result<Value> {
    let seq = s.state.active_sequence.ok_or(EngineError::NoSequence)?;
    let script = load(s, UPDATE, p)?;
    let name = script.name().to_string();
    let index = stored_index(s, &name).ok_or_else(|| bad(UPDATE, format!("no explainer `{name}` in this sequence: use explainer.build")))?;
    let stored = s.project.explainers.get(index).cloned().ok_or_else(|| bad(UPDATE, "no such explainer"))?;
    let old: Script = serde_json::from_str(&stored.script).map_err(|e| bad(UPDATE, format!("the stored build list is damaged: {e}")))?;
    let old_scene = |id: &str| old.scenes.iter().find(|x| x.id == id);
    let made = |id: &str| stored.scenes.iter().find(|x| x.id == id);

    let mut actions = Vec::new();
    let mut warnings: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for sc in &script.scenes {
        let action = match (old_scene(&sc.id), made(&sc.id)) {
            (Some(o), Some(m)) => {
                if item_start_duration(s, m.graphic).is_none() || item_start_duration(s, m.narration).is_none() {
                    return Err(bad(UPDATE, format!("scene `{}`: its clips were deleted; build the video again", sc.id)));
                }
                if o.template != sc.template {
                    return Err(bad(UPDATE, format!("scene `{}`: another template needs a new build", sc.id)));
                }
                if o.transition != sc.transition {
                    warnings.entry(sc.id.clone()).or_default().push("a changed transition needs a new build: it was left as it is".into());
                }
                if script.speech(sc) != old.speech(o) { "speak" } else { "keep" }
            }
            _ => "new",
        };
        actions.push(action);
    }
    let plan = plan(s, UPDATE, &script)?;
    // the video starts where its first remaining scene is now
    let start = stored
        .scenes
        .iter()
        .filter_map(|m| item_start_duration(s, m.graphic).map(|(a, _)| a))
        .min()
        .ok_or_else(|| bad(UPDATE, "the explainer's clips were deleted; build the video again"))?;
    if p.get("dryRun").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(dry_reply(&name, &script, &plan, start, &actions, &warnings));
    }
    let stored_script = serde_json::to_string(&script).map_err(|e| bad(UPDATE, e.to_string()))?;
    let (scenes, warnings) = s.edit_group("Explainer Update", |s| {
        let mut video = stored.scenes.first().and_then(|m| s.active_sequence().and_then(|q| q.video_tracks.iter().position(|t| t.item(m.graphic).is_some())));
        let mut audio = stored.scenes.first().and_then(|m| {
            let q = s.active_sequence()?;
            let t = q.audio_tracks.iter().find(|t| t.item(m.narration).is_some())?;
            Some(crate::mixer::strip_label(q, t.id))
        });
        let mut track = stored
            .scenes
            .iter()
            .flat_map(|m| m.captions.iter())
            .find_map(|c| s.active_sequence().and_then(|q| q.caption_tracks.iter().find(|t| t.captions.iter().any(|x| x.id == *c)).map(|t| t.id)));

        // removed scenes, and the captions that will be made again
        let removed: Vec<&ExplainerScene> = stored.scenes.iter().filter(|m| !script.scenes.iter().any(|sc| sc.id == m.id)).collect();
        let mut drop_clips: Vec<ClipId> = removed.iter().flat_map(|m| [m.graphic, m.narration]).collect();
        let mut drop_captions: BTreeSet<ClipId> = removed.iter().flat_map(|m| m.captions.iter().copied()).collect();
        for (sc, action) in script.scenes.iter().zip(&actions) {
            if let Some(m) = made(&sc.id)
                && (*action != "keep" || !script.captions)
            {
                drop_captions.extend(m.captions.iter().copied());
            }
        }
        drop_clips.sort();
        s.edit_sequence("Explainer Update", |q, _, st| {
            for t in q.video_tracks.iter_mut().chain(q.audio_tracks.iter_mut()) {
                t.items.retain(|it| drop_clips.binary_search(&it.id).is_err());
            }
            for t in &mut q.caption_tracks {
                t.captions.retain(|c| !drop_captions.contains(&c.id));
            }
            st.selection.clear();
            Ok(())
        })?;

        // speak changed narrations again (keeping the old clip length for now) and make new scenes
        // past the end of the sequence; the layout below puts everything in place
        let mut park = s.active_sequence().map(|q| q.all_tracks().flat_map(|t| t.items.iter().map(|i| i.end())).max().unwrap_or_default()).unwrap_or_default();
        park = s.sequence_rate().snap(Tick(park.0.saturating_add(Tick::from_seconds_f64(3600.0).0)));
        let mut scenes = Vec::new();
        for ((sc, planned), action) in script.scenes.iter().zip(&plan).zip(&actions) {
            stop_if_cancelled(s, UPDATE)?;
            let entry = match made(&sc.id) {
                Some(m) => {
                    if *action == "speak" {
                        let mut q = script.speech(sc);
                        q["clip"] = json!(m.narration.0);
                        s.execute("tts.edit", q)?;
                    }
                    let mut m = m.clone();
                    if *action != "keep" || !script.captions {
                        m.captions.clear();
                    }
                    m
                }
                None => {
                    let m = make_clips(s, UPDATE, &script, sc, planned, park, &mut video, &mut audio)?.scene;
                    park = Tick(park.0.saturating_add(planned.length.0).saturating_add(Tick::from_seconds_f64(60.0).0));
                    m
                }
            };
            scenes.push(entry);
        }

        // lay the scenes out one after the other
        let mut at = start;
        let mut layout = Vec::new();
        for (m, planned) in scenes.iter().zip(&plan) {
            let caption_shift = item_start_duration(s, m.graphic).map_or(0, |(a, _)| at.0.saturating_sub(a.0));
            layout.push((m.clone(), at, planned.speech, planned.length, caption_shift));
            at = Tick(at.0.saturating_add(planned.length.0));
        }
        s.edit_sequence("Explainer Update", move |q, _, _| {
            for (m, at, speech, length, shift) in &layout {
                if let Some((_, it)) = q.find_item_mut(m.narration) {
                    it.start = *at;
                    it.duration = *speech;
                }
                if let Some((_, it)) = q.find_item_mut(m.graphic) {
                    move_outro(it, m.transition_lead, *length);
                    it.start = *at;
                    it.duration = *length;
                }
                for c in q.caption_tracks.iter_mut().flat_map(|t| t.captions.iter_mut()).filter(|c| m.captions.contains(&c.id)) {
                    c.start = Tick(c.start.0.saturating_add(*shift));
                    for w in &mut c.ext.word_times {
                        w.start = Tick(w.start.0.saturating_add(*shift));
                        w.end = Tick(w.end.0.saturating_add(*shift));
                    }
                }
            }
            q.video_tracks.iter_mut().chain(q.audio_tracks.iter_mut()).for_each(|t| t.sort());
            q.caption_tracks.iter_mut().for_each(|t| t.captions.sort_by_key(|c| c.start));
            Ok(())
        })?;

        // values, reveals, transitions and captions
        for i in 0..scenes.len() {
            let (Some(sc), Some(planned), Some(action)) = (script.scenes.get(i), plan.get(i), actions.get(i)) else { break };
            let Some(mut m) = scenes.get(i).cloned() else { break };
            let mut w = warnings.remove(&sc.id).unwrap_or_default();
            let before = old_scene(&sc.id).filter(|_| *action != "new");
            if let Some(o) = before {
                update_values(s, m.graphic, sc, o, &mut w)?;
            }
            reveal(s, m.graphic, sc, planned, before.map_or(&[][..], |o| &o.reveal), &mut w)?;
            if *action == "new"
                && let Some(tr) = &sc.transition
                && i > 0
                && let Some(from) = scenes.get(i - 1).map(|x| x.graphic)
            {
                let lead = transition(s, UPDATE, tr, from, m.graphic, true)?;
                if let Some(prev) = scenes.get_mut(i - 1) {
                    prev.transition_lead = lead;
                }
            }
            if script.captions && (*action != "keep" || m.captions.is_empty()) {
                m.captions = captions(s, &script, m.narration, &mut track)?;
            }
            if let Some(slot) = scenes.get_mut(i) {
                *slot = m;
            }
            if !w.is_empty() {
                warnings.insert(sc.id.clone(), w);
            }
        }
        store(s, ExplainerBuild { sequence: seq, script: stored_script.clone(), name: name.clone(), scenes: scenes.clone() })?;
        Ok((scenes, warnings.clone()))
    })?;
    Ok(reply(s, &name, &scenes, &warnings))
}

/// Write the template properties whose value changed in the list, except where the graphic was
/// changed by hand.
fn update_values(s: &mut Session, graphic: ClipId, sc: &Scene, old: &Scene, warnings: &mut Vec<String>) -> Result<()> {
    let changed: Vec<String> = sc.values.iter().filter(|(k, v)| old.values.get(*k) != Some(v)).map(|(k, _)| k.clone()).collect();
    if changed.is_empty() {
        return Ok(());
    }
    let units = value_units(s, graphic, changed.iter());
    let mut values = Map::new();
    let mut written = Vec::new();
    for (key, uid, param) in units {
        let manual = s.active_sequence().and_then(|q| q.find_item(graphic)).is_some_and(|(_, it)| crate::graphic_merge::manual_of(it, uid).contains(&param));
        if manual {
            warnings.push(format!("`{key}` was changed by hand: the new value was not written"));
        } else if let Some(v) = sc.values.get(&key) {
            values.insert(key, v.clone());
            written.push((uid, param));
        }
    }
    if values.is_empty() {
        return Ok(());
    }
    s.execute("graphics.template.set", json!({"clip": graphic.0, "values": values}))?;
    rebaseline(s, graphic, written)
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec {
        id,
        label,
        // only the build has a menu entry: it opens the Qt6 window, which also updates
        menu: if id == BUILD { &["Graphics and Titles"] } else { &[] },
        shortcut: None,
        params,
        enabled: has_seq as fn(&Session) -> std::result::Result<(), String>,
        run,
        journal: true,
    };
    vec![
        spec(
            BUILD,
            "Build Explainer Video",
            r#"{"script":{"version":1,"scenes":[{"id":str,"narration":str,"template":id,"values":{}?,"reveal":[{"layer":str,"cue":str}]?,"transition":{"recipe":id,"params":{}?}?,"tailSeconds":f64?}],"name":str?,"voice":id?,"pace":f64?,"captions":bool?,"videoTrack":"V1"?,"audioTrack":"A1"?}|"path":str,"time":ticks?,"dryRun":bool?}"#,
            build as fn(&mut Session, &Value) -> Result<Value>,
        ),
        spec(UPDATE, "Update Explainer Video", r#"{"script":{…}|"path":str,"dryRun":bool?}"#, update),
        // stopping must work whatever the project holds
        CommandSpec { enabled: always, journal: false, ..spec(CANCEL, "Cancel Explainer Video", "{}", cancel) },
    ]
}
