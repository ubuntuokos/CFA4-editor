//! Quick Clip F2 (rest): reveal and sticker presets (CFA4-CFA3-CREATIVE-001 1.0 §4).
//!
//! | command | menu | what it does |
//! |---|---|---|
//! | `quickClip.reveal` | – (quick-mode window, Captions step) | gives the quick clip's text clips a reveal (word by word, typewriter, pop, scramble), started on the next beat |
//! | `quickClip.sticker` | – (quick-mode window, Captions step) | a sticker: a short text on a coloured, rounded badge at the playhead, revealed with a pop |
//!
//! Both are presets of what the editor already has: the reveal is the text layer's Text Animator
//! (`graphics.textAnimator.*`), its start the first beat marker inside the clip (`markers.addBeats`
//! on the quick clip's music when it has none yet; without music the reveal starts with the
//! clip). A sticker is an ordinary text layer with the layer's own background (`graphics.newText`,
//! `graphics.set`), so it stays editable in the full editor. No image, icon or font is added (R4).
//! Each command is one undo step.

use cfa4_project::essential::AudioType;
use cfa4_project::graphic::{TEXT_LAYER, layer_indices};
use cfa4_project::{ClipId, ItemId};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::beat_markers::BEAT_COMMENT;
use crate::commands::{CommandSpec, bad, f64_p, str_p};
use crate::quick_clip::marked;
use crate::{EngineError, Result, Session};

const REVEAL: &str = "quickClip.reveal";
const STICKER: &str = "quickClip.sticker";
/// The reveal presets, the default first: (id, Text Animator command).
pub const REVEALS: [(&str, &str); 5] = [
    ("wordByWord", "graphics.textAnimator.wordByWord"),
    ("typewriter", "graphics.textAnimator.typewriter"),
    ("pop", "graphics.textAnimator.glitchPop"),
    ("scramble", "graphics.textAnimator.scramble"),
    ("none", "graphics.textAnimator.none"),
];
/// The sticker styles, the default first.
pub const STICKER_STYLES: [&str; 3] = ["badge", "bubble", "outline"];
/// Where a sticker goes: (id, height as a fraction of the frame), above the platforms' bottom bars.
pub const STICKER_PLACES: [(&str, f64); 3] = [("center", 0.5), ("top", 0.25), ("bottom", 0.62)];
/// Longest sticker text (characters).
pub const MAX_STICKER_TEXT: usize = 40;
/// At most this many text clips get a reveal in one run.
const MAX_CLIPS: usize = 500;

fn quick(s: &mut Session, cmd: &str) -> Result<ItemId> {
    let seq = marked(s).ok_or_else(|| bad(cmd, "there is no quick clip yet: open media in the quick mode first"))?;
    if s.state.active_sequence != Some(seq) {
        s.execute("sequence.open", json!({"item": seq.0}))?;
    }
    Ok(seq)
}

/// The quick clip's text clips: (clip, start, end, index of its first text layer among the layers).
fn text_clips(s: &Session, seq: ItemId) -> Vec<(ClipId, Tick, Tick, usize)> {
    let Some(q) = s.project.sequence(seq) else { return Vec::new() };
    let mut out = Vec::new();
    for t in &q.video_tracks {
        for it in &t.items {
            let layers = layer_indices(&it.effects);
            if let Some(l) = layers.iter().position(|&e| it.effects.get(e).is_some_and(|x| x.effect == TEXT_LAYER)) {
                out.push((it.id, it.start, it.start + it.duration, l));
            }
        }
    }
    out.sort_by_key(|(c, a, _, _)| (*a, c.0));
    out
}

fn beats(s: &Session, seq: ItemId) -> Vec<Tick> {
    let mut v: Vec<Tick> =
        s.project.sequence(seq).map(|q| q.markers.iter().filter(|m| m.comment.starts_with(BEAT_COMMENT)).map(|m| m.start).collect()).unwrap_or_default();
    v.sort();
    v
}

/// The quick clip's first music clip (Essential Sound type Music), if any.
fn music(s: &Session, seq: ItemId) -> Option<ClipId> {
    let q = s.project.sequence(seq)?;
    q.audio_tracks
        .iter()
        .flat_map(|t| t.items.iter())
        .filter(|it| it.enabled && it.essential.as_ref().is_some_and(|e| e.kind == AudioType::Music))
        .min_by_key(|it| (it.start, it.id.0))
        .map(|it| it.id)
}

/// The delay (seconds) from `start` to the first beat in `start..end`; 0 without one.
pub fn beat_delay(beats: &[Tick], start: Tick, end: Tick) -> (f64, Option<Tick>) {
    match beats.iter().copied().find(|b| *b >= start && *b < end) {
        Some(b) => ((b - start).seconds().max(0.0), Some(b)),
        None => (0.0, None),
    }
}

fn reveal_cmd(p: &Value) -> Result<(&'static str, &'static str)> {
    let id = str_p(p, "preset").unwrap_or(REVEALS[0].0);
    REVEALS
        .iter()
        .copied()
        .find(|(k, _)| *k == id)
        .ok_or_else(|| bad(REVEAL, format!("unknown preset `{id}`; use wordByWord, typewriter, pop, scramble or none")))
}

fn duration_p(p: &Value, cmd: &str) -> Result<Option<f64>> {
    match p.get("duration") {
        None | Some(Value::Null) => Ok(None),
        Some(_) => match f64_p(p, "duration") {
            Some(d) if d.is_finite() && d > 0.0 && d <= 60.0 => Ok(Some(d)),
            _ => Err(bad(cmd, "`duration` must be more than 0 and at most 60 seconds")),
        },
    }
}

fn reveal(s: &mut Session, p: &Value) -> Result<Value> {
    let (preset, animator) = reveal_cmd(p)?;
    let on_beat = match p.get("onBeat") {
        None | Some(Value::Null) => true,
        Some(v) => v.as_bool().ok_or_else(|| bad(REVEAL, "`onBeat` must be true or false"))?,
    };
    let duration = duration_p(p, REVEAL)?;
    let wanted: Option<Vec<u64>> = match p.get("clips") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) if a.len() <= MAX_CLIPS => {
            Some(a.iter().map(|v| v.as_u64().ok_or_else(|| bad(REVEAL, "`clips` must be clip ids"))).collect::<Result<_>>()?)
        }
        Some(_) => Err(bad(REVEAL, format!("`clips` must be a list of at most {MAX_CLIPS} clip ids")))?,
    };
    let seq = marked(s).ok_or_else(|| bad(REVEAL, "there is no quick clip yet: open media in the quick mode first"))?;
    let all = text_clips(s, seq);
    let targets: Vec<_> = match &wanted {
        None => all,
        Some(ids) => {
            for id in ids {
                if !all.iter().any(|(c, ..)| c.0 == *id) {
                    return Err(bad(REVEAL, format!("clip {id} is not a text clip of the quick clip")));
                }
            }
            all.into_iter().filter(|(c, ..)| ids.contains(&c.0)).collect()
        }
    };
    if targets.is_empty() {
        return Err(bad(REVEAL, "the quick clip has no text yet: add a hook, a sticker or a title first"));
    }
    let (revealed, beat_count, note) = s.edit_group("Quick Clip Reveal", |s| {
        quick(s, REVEAL)?;
        let mut note = Value::Null;
        let mut grid = beats(s, seq);
        if on_beat && grid.is_empty() {
            match music(s, seq) {
                // the beats of the quick clip's music; a sound that cannot be analysed only leaves a note
                Some(m) => match s.execute("markers.addBeats", json!({"clip": m.0})) {
                    Ok(_) => grid = beats(s, seq),
                    Err(e) => note = json!(e.to_string()),
                },
                None => note = json!("the quick clip has no music: the reveals start with their clips"),
            }
        }
        let mut out = Vec::with_capacity(targets.len());
        for (clip, start, end, layer) in &targets {
            let (delay, beat) = if on_beat { beat_delay(&grid, *start, *end) } else { (0.0, None) };
            let mut q = json!({"clip": clip.0, "layer": layer, "delay": delay});
            if let Some(d) = duration {
                q["duration"] = json!(d);
            }
            s.execute(animator, q)?;
            out.push(json!({"clip": clip.0, "delay": delay, "beat": beat.map(|b| b.0)}));
        }
        Ok((out, grid.len(), note))
    })?;
    let mut out = crate::quick_clip::state_json(s);
    out["revealed"] = json!({"preset": preset, "onBeat": on_beat, "beats": beat_count, "beatsNote": note, "clips": revealed});
    Ok(out)
}

/// The text-layer properties of a sticker style.
pub fn sticker_props(style: &str, size: f64) -> Option<Value> {
    let radius = (size * 0.4).round();
    let pad = (size * 0.3).round();
    Some(match style {
        "badge" => json!({
            "fill_color": [0.05, 0.05, 0.05, 1.0], "background": true, "background_color": [1.0, 0.85, 0.2, 1.0],
            "background_opacity": 100.0, "background_size": pad, "background_radius": radius
        }),
        "bubble" => json!({
            "fill_color": [0.05, 0.05, 0.05, 1.0], "background": true, "background_color": [1.0, 1.0, 1.0, 1.0],
            "background_opacity": 100.0, "background_size": pad, "background_radius": (size * 0.9).round()
        }),
        "outline" => {
            json!({"fill_color": [1.0, 1.0, 1.0, 1.0], "stroke": true, "stroke_color": [0.0, 0.0, 0.0, 1.0], "stroke_width": (size / 10.0).round().max(2.0)})
        }
        _ => return None,
    })
}

fn sticker(s: &mut Session, p: &Value) -> Result<Value> {
    let text = match p.get("text") {
        Some(Value::String(t)) => t.trim().to_string(),
        _ => return Err(bad(STICKER, "need `text`: what the sticker says")),
    };
    if text.is_empty() || text.chars().count() > MAX_STICKER_TEXT || text.chars().any(char::is_control) {
        return Err(bad(STICKER, format!("`text` must be 1–{MAX_STICKER_TEXT} characters on one line")));
    }
    let style = str_p(p, "style").unwrap_or(STICKER_STYLES[0]);
    if !STICKER_STYLES.contains(&style) {
        return Err(bad(STICKER, format!("unknown style `{style}`; use badge, bubble or outline")));
    }
    let place = str_p(p, "position").unwrap_or(STICKER_PLACES[0].0);
    let y = STICKER_PLACES
        .iter()
        .find(|(k, _)| *k == place)
        .map(|(_, y)| *y)
        .ok_or_else(|| bad(STICKER, format!("unknown position `{place}`; use center, top or bottom")))?;
    let secs = match p.get("seconds") {
        None | Some(Value::Null) => 3.0,
        Some(_) => match f64_p(p, "seconds") {
            Some(v) if v.is_finite() && v > 0.0 && v <= 60.0 => v,
            _ => return Err(bad(STICKER, "`seconds` must be more than 0 and at most 60")),
        },
    };
    let reveal = match str_p(p, "reveal") {
        None => "pop",
        Some(r) => REVEALS.iter().find(|(k, _)| *k == r).map(|(k, _)| *k).ok_or_else(|| bad(STICKER, format!("unknown reveal `{r}`")))?,
    };
    let animator = REVEALS.iter().find(|(k, _)| *k == reveal).map(|(_, c)| *c).unwrap_or(REVEALS[0].1);
    let seq = marked(s).ok_or_else(|| bad(STICKER, "there is no quick clip yet: open media in the quick mode first"))?;
    let duration = s.project.sequence(seq).ok_or(EngineError::NoSequence)?.duration();
    let at = match p.get("time") {
        None | Some(Value::Null) => s.playhead(),
        Some(v) => Tick(v.as_i64().ok_or_else(|| bad(STICKER, "`time` must be ticks"))?),
    };
    if at.0 < 0 || (duration.0 > 0 && at >= duration) {
        return Err(bad(STICKER, "`time` must be inside the quick clip"));
    }
    let clip = s.edit_group("Quick Clip Sticker", |s| {
        quick(s, STICKER)?;
        let (w, h) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).ok_or(EngineError::NoSequence)?;
        let size = (f64::from(h.min(w.saturating_mul(2))) / 18.0).clamp(24.0, 220.0).round();
        let r = s.execute(
            "graphics.newText",
            json!({"text": text, "position": [f64::from(w) / 2.0, f64::from(h) * y], "size": size, "seconds": secs, "time": at.0, "newClip": true}),
        )?;
        let clip = r["clip"].as_u64().ok_or_else(|| EngineError::Other("no sticker clip was made".into()))?;
        let props = sticker_props(style, size).ok_or_else(|| bad(STICKER, "unknown style"))?;
        s.execute("graphics.set", json!({"clip": clip, "layer": 0, "props": props}))?;
        s.execute(animator, json!({"clip": clip, "layer": 0, "duration": 0.4}))?;
        Ok(clip)
    })?;
    let mut out = crate::quick_clip::state_json(s);
    out["sticker"] = json!({"clip": clip, "text": text, "style": style, "position": place, "reveal": reveal});
    Ok(out)
}

fn has_quick_clip(s: &Session) -> std::result::Result<(), String> {
    marked(s).map(|_| ()).ok_or_else(|| "there is no quick clip yet".to_string())
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: REVEAL,
            label: "Quick Clip Reveal",
            menu: &[],
            shortcut: None,
            params: r#"{"preset":"wordByWord|typewriter|pop|scramble|none"="wordByWord","clips":[id]?,"onBeat":bool=true,"duration":seconds?}"#,
            enabled: has_quick_clip,
            run: reveal,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: STICKER,
            label: "Quick Clip Sticker",
            menu: &[],
            shortcut: None,
            params: r#"{"text":str,"style":"badge|bubble|outline"="badge","position":"center|top|bottom"="center","time":ticks?,"seconds":f64=3,"reveal":"wordByWord|typewriter|pop|scramble|none"="pop"}"#,
            enabled: has_quick_clip,
            run: sticker,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
