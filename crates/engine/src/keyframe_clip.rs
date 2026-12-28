//! Copy and paste of selected keyframes (CFA4-CINELERRA-GG-ADAPTATION-001 CG2). The keyframe
//! clipboard is separate from the Timeline clipboard and lasts for the session. Offsets are kept
//! in timeline time, so a copy keeps its timing on a clip with another frame rate or speed.
use std::collections::{BTreeMap, HashSet};

use cfa4_project::{ClipId, Keyframe, Param, ParamKind, ParamValue, TrackItem};
use cfa4_time::Tick;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Result, Session, commands::bad};

const COPY: &str = "effects.copyKeyframes";
const PASTE: &str = "effects.pasteKeyframes";
const MAX_KEYS: usize = 4096;
const MAX_CLIPS: usize = 4096;

/// One copied keyframe.
#[derive(Clone, Debug)]
pub struct CopiedKeyframe {
    /// Effect id, and which of the clip's effects of that id it was.
    effect: String,
    occurrence: usize,
    mask: Option<usize>,
    param: String,
    /// Timeline time after the earliest copied keyframe.
    offset: Tick,
    key: Keyframe,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyRef {
    clip: u64,
    effect: usize,
    param: String,
    #[serde(default)]
    mask: Option<usize>,
    time: Tick,
}

/// Signed source ticks per timeline tick.
fn direction(it: &TrackItem) -> Option<f64> {
    let d = it.speed.abs() * if it.reverse { -1.0 } else { 1.0 };
    (d.is_finite() && d != 0.0).then_some(d)
}

pub(crate) fn copy(s: &mut Session, p: &Value) -> Result<Value> {
    let raw = p.get("keyframes").and_then(Value::as_array).ok_or_else(|| bad(COPY, "need keyframes"))?;
    if raw.is_empty() || raw.len() > MAX_KEYS {
        return Err(bad(COPY, "keyframe count must be between 1 and 4096"));
    }
    let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
    let mut unique = HashSet::new();
    let mut found = Vec::with_capacity(raw.len());
    for v in raw {
        let r = KeyRef::deserialize(v).map_err(|_| bad(COPY, "invalid keyframe reference"))?;
        if r.param.len() > 256 || !unique.insert((r.clip, r.effect, r.mask, r.param.clone(), r.time)) {
            return Err(bad(COPY, "duplicate or invalid keyframe reference"));
        }
        let (_, it) = q.find_item(ClipId(r.clip)).ok_or_else(|| bad(COPY, "clip does not exist"))?;
        let effect = it.effects.get(r.effect).ok_or_else(|| bad(COPY, "effect does not exist"))?;
        let param = match r.mask {
            Some(mask) => effect.masks.get(mask).and_then(|m| m.param(&r.param)),
            None => effect.params.get(&r.param),
        }
        .ok_or_else(|| bad(COPY, "parameter does not exist"))?;
        let key = param.keyframes.iter().find(|k| k.time == r.time).ok_or_else(|| bad(COPY, "keyframe does not exist"))?;
        let dir = direction(it).ok_or_else(|| bad(COPY, "the clip does not play"))?;
        let origin = it.moving_source_time_at(it.start);
        let timeline = it.start.0.saturating_add((key.time.0.saturating_sub(origin.0) as f64 / dir).round() as i64);
        let occurrence = it.effects.iter().take(r.effect).filter(|e| e.effect == effect.effect).count();
        found
            .push((timeline, CopiedKeyframe { effect: effect.effect.clone(), occurrence, mask: r.mask, param: r.param, offset: Tick::ZERO, key: key.clone() }));
    }
    let first = found.iter().map(|(t, _)| *t).min().unwrap_or_default();
    // two source clips can hold the same parameter at the same offset: the first one wins
    let mut slots = HashSet::new();
    let copied: Vec<CopiedKeyframe> = found
        .into_iter()
        .filter_map(|(t, mut c)| {
            c.offset = Tick(t.saturating_sub(first));
            slots.insert((c.effect.clone(), c.occurrence, c.mask, c.param.clone(), c.offset)).then_some(c)
        })
        .collect();
    let count = copied.len();
    s.state.keyframe_clipboard = copied;
    Ok(json!({"copied": count}))
}

/// The value as it can be stored in the target parameter, and whether it had to be clamped.
/// `None`: the types do not match.
fn fit(effect: &str, param: &str, target: &Param, value: &ParamValue) -> Option<(ParamValue, bool)> {
    if std::mem::discriminant(&target.value) != std::mem::discriminant(value) {
        return None;
    }
    let kind = cfa4_project::find_effect(effect).and_then(|d| d.param(param)).map(|d| &d.kind);
    Some(match (kind, value) {
        (Some(ParamKind::Float { min, max, .. }), ParamValue::Float(v)) if min <= max => {
            let c = v.clamp(*min, *max);
            (ParamValue::Float(c), c != *v)
        }
        (Some(ParamKind::Choice(names)), ParamValue::Choice(v)) => {
            let c = (*v).min(u32::try_from(names.len().saturating_sub(1)).unwrap_or(u32::MAX));
            (ParamValue::Choice(c), c != *v)
        }
        _ => (value.clone(), false),
    })
}

/// The parameter the copied keyframe goes to on `it`.
struct Lane {
    effect: usize,
    mask: Option<usize>,
    param: String,
}

pub(crate) fn paste(s: &mut Session, p: &Value) -> Result<Value> {
    let copied = s.state.keyframe_clipboard.clone();
    if copied.is_empty() {
        return Err(bad(PASTE, "no keyframes have been copied"));
    }
    let clips: Vec<ClipId> = match p.get("clips").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(Value::as_u64).map(ClipId).collect(),
        None => s.state.selection.clone(),
    };
    let clips: Vec<ClipId> = {
        let mut seen = HashSet::new();
        clips.into_iter().filter(|c| seen.insert(*c)).collect()
    };
    if clips.is_empty() || clips.len() > MAX_CLIPS {
        return Err(bad(PASTE, "need between 1 and 4096 target clips"));
    }
    let at = crate::commands::time_p(s, p, "").unwrap_or_else(|| s.playhead());
    // `param` (with an optional `effect` index) redirects a one-parameter copy to another one
    let other_param = p.get("param").and_then(Value::as_str);
    let other_effect = p.get("effect").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
    if other_param.is_some() || other_effect.is_some() {
        let lanes: HashSet<_> = copied.iter().map(|c| (&c.effect, c.occurrence, c.mask, &c.param)).collect();
        if lanes.len() != 1 {
            return Err(bad(PASTE, "`param` needs keyframes copied from one parameter"));
        }
    }

    let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
    let mut writes: BTreeMap<(ClipId, usize, Option<usize>, String), Vec<Keyframe>> = BTreeMap::new();
    let mut used = vec![false; copied.len()];
    let (mut pasted, mut dropped, mut clamped) = (0usize, 0usize, 0usize);
    for &clip in &clips {
        let (_, it) = q.find_item(clip).ok_or_else(|| bad(PASTE, "clip does not exist"))?;
        for (c, used) in copied.iter().zip(used.iter_mut()) {
            let index = match other_effect {
                Some(i) => Some(i),
                None => it.effects.iter().enumerate().filter(|(_, e)| e.effect == c.effect).nth(c.occurrence).map(|(i, _)| i),
            };
            let Some(index) = index else { continue };
            let lane = Lane { effect: index, mask: c.mask, param: other_param.unwrap_or(&c.param).to_string() };
            let Some(effect) = it.effects.get(lane.effect) else { continue };
            let target = match lane.mask {
                Some(mask) => effect.masks.get(mask).and_then(|m| m.param(&lane.param)),
                None => effect.params.get(&lane.param),
            };
            let Some(target) = target else { continue };
            let animatable = lane.mask.is_some() || cfa4_project::find_effect(&effect.effect).and_then(|d| d.param(&lane.param)).is_none_or(|d| d.animatable);
            let fitted = animatable.then(|| fit(&effect.effect, &lane.param, target, &c.key.value)).flatten();
            let Some((value, was_clamped)) = fitted else {
                return Err(bad(PASTE, format!("`{}` cannot take the copied keyframes", lane.param)));
            };
            *used = true;
            let timeline = Tick(at.0.saturating_add(c.offset.0));
            if timeline < it.start || timeline >= it.end() {
                dropped += 1;
                continue;
            }
            let mut key = c.key.clone();
            key.time = it.moving_source_time_at(timeline);
            key.value = value;
            clamped += usize::from(was_clamped);
            pasted += 1;
            writes.entry((clip, lane.effect, lane.mask, lane.param)).or_default().push(key);
        }
    }
    let skipped = used.iter().filter(|u| !**u).count();
    if skipped == copied.len() {
        return Err(bad(PASTE, "no target clip has the copied parameters"));
    }
    if !writes.is_empty() {
        s.edit_sequence("Paste Keyframes", |sequence, _, _| {
            for ((clip, effect, mask, param), keys) in writes {
                let (_, it) = sequence.find_item_mut(clip).ok_or_else(|| bad(PASTE, "clip does not exist"))?;
                let effect = it.effects.get_mut(effect).ok_or_else(|| bad(PASTE, "effect does not exist"))?;
                let target = match mask {
                    Some(mask) => effect.masks.get_mut(mask).and_then(|m| m.param_mut(&param)),
                    None => effect.params.get_mut(&param),
                }
                .ok_or_else(|| bad(PASTE, "parameter does not exist"))?;
                for key in keys {
                    target.keyframes.retain(|k| k.time != key.time);
                    let at = target.keyframes.partition_point(|k| k.time < key.time);
                    target.keyframes.insert(at, key);
                }
            }
            Ok(())
        })?;
    }
    Ok(json!({"pasted": pasted, "outsideClip": dropped, "clamped": clamped, "skipped": skipped}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Session, u64, u64) {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let items = &s.active_sequence().unwrap().video_tracks[0].items;
        let (a, b) = (items[0].id.0, items[1].id.0);
        (s, a, b)
    }

    fn keys(s: &Session, clip: u64, effect: &str, param: &str) -> Vec<Keyframe> {
        let (_, it) = s.active_sequence().unwrap().find_item(ClipId(clip)).unwrap();
        it.effect(effect).unwrap().param(param).unwrap().keyframes.clone()
    }

    fn start(s: &Session, clip: u64) -> Tick {
        s.active_sequence().unwrap().find_item(ClipId(clip)).unwrap().1.start
    }

    fn effect_index(s: &Session, clip: u64, effect: &str) -> usize {
        let (_, it) = s.active_sequence().unwrap().find_item(ClipId(clip)).unwrap();
        it.effects.iter().position(|e| e.effect == effect).unwrap()
    }

    /// Two Bezier keyframes on the first clip's Scale, copied.
    fn copy_two(s: &mut Session, a: u64) -> Vec<Keyframe> {
        let frame = s.active_sequence().unwrap().settings.frame_rate.frame_duration();
        let from = start(s, a);
        for (i, v) in [(1, 120.0), (6, 180.0)] {
            let at = Tick(from.0 + frame.0 * i);
            s.execute("effects.addKeyframe", json!({"clip": a, "effect": "motion", "param": "scale", "time": at.0})).unwrap();
            let media = keys(s, a, "motion", "scale").last().unwrap().time.0;
            let edit = json!({"clip": a, "effect": "motion", "param": "scale", "mediaTime": media, "value": v, "inInfluence": 0.7, "outInfluence": 0.2});
            s.execute("effects.setKeyframe", edit).unwrap();
            s.execute("effects.setInterpolation", json!({"clip": a, "effect": "motion", "param": "scale", "mediaTime": media, "interpolation": "bezier"}))
                .unwrap();
        }
        let source = keys(s, a, "motion", "scale");
        let index = effect_index(s, a, "motion");
        let refs: Vec<Value> = source.iter().map(|k| json!({"clip": a, "effect": index, "param": "scale", "time": k.time.0})).collect();
        assert_eq!(s.execute(COPY, json!({"keyframes": refs})).unwrap()["copied"], 2);
        source
    }

    #[test]
    fn paste_keeps_timing_values_and_handles_in_one_undo_step() {
        let (mut s, a, b) = fixture();
        let source = copy_two(&mut s, a);
        let at = start(&s, b);
        let reply = s.execute(PASTE, json!({"clips": [b], "time": at.0})).unwrap();
        assert_eq!(reply["pasted"], 2, "{reply}");
        let got = keys(&s, b, "motion", "scale");
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].time - got[0].time, source[1].time - source[0].time);
        for (g, k) in got.iter().zip(&source) {
            assert_eq!((&g.value, g.interp), (&k.value, k.interp));
            assert_eq!(g.in_influence.to_bits(), k.in_influence.to_bits());
            assert_eq!(g.out_influence.to_bits(), k.out_influence.to_bits());
        }
        s.execute("edit.undo", json!({})).unwrap();
        assert!(keys(&s, b, "motion", "scale").is_empty());
        assert_eq!(keys(&s, a, "motion", "scale"), source);
    }

    #[test]
    fn keyframes_past_the_clip_end_are_dropped_and_counted() {
        let (mut s, a, b) = fixture();
        copy_two(&mut s, a);
        let (_, it) = s.active_sequence().unwrap().find_item(ClipId(b)).unwrap();
        let frame = s.active_sequence().unwrap().settings.frame_rate.frame_duration();
        let at = it.end() - frame;
        let reply = s.execute(PASTE, json!({"clips": [b], "time": at.0})).unwrap();
        assert_eq!((&reply["pasted"], &reply["outsideClip"]), (&json!(1), &json!(1)), "{reply}");
        assert_eq!(keys(&s, b, "motion", "scale").len(), 1);
    }

    #[test]
    fn another_parameter_is_clamped_and_a_wrong_type_changes_nothing() {
        let (mut s, a, b) = fixture();
        copy_two(&mut s, a);
        let at = start(&s, b);
        let motion = effect_index(&s, b, "motion");
        let err = s.execute(PASTE, json!({"clips": [b], "time": at.0, "effect": motion, "param": "position"}));
        assert!(err.is_err());
        assert!(keys(&s, b, "motion", "position").is_empty());
        let opacity = effect_index(&s, b, "opacity");
        let reply = s.execute(PASTE, json!({"clips": [b], "time": at.0, "effect": opacity, "param": "opacity"})).unwrap();
        assert_eq!(reply["clamped"], 2, "{reply}");
        assert!(keys(&s, b, "opacity", "opacity").iter().all(|k| k.value == ParamValue::Float(100.0)));
    }

    #[test]
    fn empty_clipboard_and_bad_references_are_errors() {
        let (mut s, a, b) = fixture();
        assert!(s.execute(PASTE, json!({"clips": [b]})).is_err());
        assert!(s.execute(COPY, json!({"keyframes": []})).is_err());
        assert!(s.execute(COPY, json!({"keyframes": [{"clip": a, "effect": 99, "param": "scale", "time": 0}]})).is_err());
        assert!(s.execute(COPY, json!({"keyframes": [{"clip": a}]})).is_err());
    }

    #[test]
    fn pasted_keyframes_survive_save_and_reload() {
        let (mut s, a, b) = fixture();
        copy_two(&mut s, a);
        let at = start(&s, b);
        s.execute(PASTE, json!({"clips": [b], "time": at.0})).unwrap();
        let pasted = keys(&s, b, "motion", "scale");
        let dir = std::env::temp_dir().join(format!("cfa4-keyframe-clip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("kf.cfa4");
        s.execute("file.saveAs", json!({"path": path})).unwrap();
        let mut reloaded = Session::default();
        reloaded.execute("file.open", json!({"path": path})).unwrap();
        assert_eq!(keys(&reloaded, b, "motion", "scale"), pasted);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
