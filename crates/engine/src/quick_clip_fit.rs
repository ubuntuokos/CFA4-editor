//! Quick Clip Fit-to-Clip (CFA4-CFA3-CREATIVE-001 0.4 §5, F4): fit a Text to Speech narration
//! to the length of a clip.
//!
//! `quickClip.fitToClip {clip?, target?, duration?, mode, text?, minPace, maxPace}` works on a
//! narration clip (`clip`, else the selected one) and a target length: `duration` (ticks), else
//! the length of the clip `target`, else of the first video track's clip under the narration's
//! start. Four modes (plan 0.4 §5):
//!
//! | `mode` | What changes |
//! |---|---|
//! | `pace` (default) | the narration is spoken again at a pace in `minPace`–`maxPace` (0.85–1.15×) so it fits, and the clip takes the target length (silence pads the end); if it does not fit even at `maxPace`, nothing changes and the reply says by how much it is too long |
//! | `text` | without `text`: only a *suggestion* of a shorter script (pause markers, filler words, brackets, then whole sentences from the end are left out), with its spoken length; nothing changes. With `text`: that script (as the user confirmed it, word for word) is spoken and fitted as in `pace` |
//! | `video` | the target video clip (and its linked sound) changes speed so it is exactly as long as the narration's speech; later clips ripple |
//! | `original` | the narration at its natural pace (1×), the clip exactly as long as the speech; the video is not changed |
//!
//! The script is never rewritten silently: only `text` mode with an explicit `text` changes it.
//! Every change is one undo step ("Fit to Clip"); a failure changes nothing. Lengths are exact
//! `Tick`s: after `pace` and `text` the narration clip is exactly the target length and its speech
//! ends within it; after `video` the video clip is exactly as long as the speech.

use cfa4_edit as edit;
use cfa4_edit::transcript as tx;
use cfa4_project::{ClipId, Narration, TrackId};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq, str_p};
use crate::narration;
use crate::{EngineError, Result, Session};

const CMD: &str = "quickClip.fitToClip";
/// The pace range of `pace` mode (plan 0.4 §5: "korlátos beszédsebesség, pl. 0,85–1,15×").
pub const MIN_FIT_PACE: f64 = 0.85;
pub const MAX_FIT_PACE: f64 = 1.15;
/// The modes, the default first.
pub const MODES: [&str; 4] = ["pace", "text", "video", "original"];
/// At most this many syntheses to home in on a pace (each one is cached).
const PACE_STEPS: usize = 6;
/// At most this many shorter-script candidates are spoken for a suggestion.
const MAX_CANDIDATES: usize = 12;
/// `video` mode refuses speeds outside 10 %–1000 % (a hostile or mistaken target).
const MIN_SPEED: f64 = 0.1;
const MAX_SPEED: f64 = 10.0;

fn has_narration(s: &Session) -> std::result::Result<(), String> {
    has_seq(s)?;
    narration::target_clip(s, &Value::Null).map(|_| ()).ok_or_else(|| "select a narration clip".into())
}

/// The narration clip, its start and its narration.
struct Subject {
    clip: ClipId,
    start: Tick,
    narration: Narration,
}

fn subject(s: &Session, p: &Value) -> Result<Subject> {
    if p.get("clip").is_some_and(|v| !v.is_null() && v.as_u64().is_none()) {
        return Err(bad(CMD, "`clip` must be a clip id"));
    }
    let clip = narration::target_clip(s, p).ok_or_else(|| bad(CMD, "select a narration clip (or pass `clip`)"))?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(CMD, "no such clip"))?;
    let narration = s.project.narrations.get(&it.item).cloned().ok_or_else(|| bad(CMD, "the clip is not a narration"))?;
    Ok(Subject { clip, start: it.start, narration })
}

/// The target video clip: `target`, else the first video track's clip under `at`.
fn target_clip(s: &Session, p: &Value, at: Tick) -> Result<Option<(ClipId, Tick)>> {
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    match p.get("target") {
        None | Some(Value::Null) => {
            Ok(seq.video_tracks.first().and_then(|t| t.items.iter().find(|i| i.start <= at && at < i.end())).map(|i| (i.id, i.duration)))
        }
        Some(v) => {
            let id = v.as_u64().map(ClipId).ok_or_else(|| bad(CMD, "`target` must be a clip id"))?;
            let (_, it) = seq.find_item(id).ok_or_else(|| bad(CMD, "no such target clip"))?;
            Ok(Some((id, it.duration)))
        }
    }
}

/// The length to fit to: `duration`, else the target clip's.
fn target_length(s: &Session, p: &Value, at: Tick) -> Result<Tick> {
    let t = match p.get("duration") {
        None | Some(Value::Null) => {
            target_clip(s, p, at)?.map(|(_, d)| d).ok_or_else(|| bad(CMD, "there is no video clip under the narration: pass `target` (a clip) or `duration`"))
        }
        Some(v) => {
            let d = v.as_i64().ok_or_else(|| bad(CMD, "`duration` must be a whole number of ticks"))?;
            if d <= 0 {
                return Err(bad(CMD, "`duration` must be positive"));
            }
            Ok(Tick(d))
        }
    }?;
    // a narration is at most tts::MAX_SECONDS long: a longer target is a mistake, not silence
    if t > Tick::from_seconds_f64(cfa4_tts::MAX_SECONDS) {
        return Err(bad(CMD, format!("the target is longer than a narration can be ({} min)", cfa4_tts::MAX_SECONDS / 60.0)));
    }
    Ok(t)
}

fn pace_range(p: &Value) -> Result<(f64, f64)> {
    let num = |key: &str, default: f64| -> Result<f64> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(v) => v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(CMD, format!("`{key}` must be a number"))),
        }
    };
    let (lo, hi) = (num("minPace", MIN_FIT_PACE)?, num("maxPace", MAX_FIT_PACE)?);
    if !(cfa4_tts::MIN_PACE..=cfa4_tts::MAX_PACE).contains(&lo) || !(cfa4_tts::MIN_PACE..=cfa4_tts::MAX_PACE).contains(&hi) || lo > hi {
        return Err(bad(CMD, format!("`minPace` and `maxPace` must be in {}–{} with minPace ≤ maxPace", cfa4_tts::MIN_PACE, cfa4_tts::MAX_PACE)));
    }
    Ok((lo, hi))
}

fn at_pace(n: &Narration, text: &str, pace: f64) -> Narration {
    Narration { text: text.to_string(), pace, speech_duration: Tick::ZERO, words: Vec::new(), cues: Vec::new(), ..n.clone() }
}

/// A pace rounded to thousandths (the narration settings keep a readable value).
fn round_pace(p: f64) -> f64 {
    (p * 1000.0).round() / 1000.0
}

/// How `text` fits into `target` at a pace in `lo..=hi`: `Ok((pace, speech))` with the slowest
/// tried pace whose speech is not longer than `target`, or `Err((maxPace speech))` when even
/// `hi` is too slow.
fn fit_pace(s: &Session, base: &Narration, text: &str, target: Tick, lo: f64, hi: f64) -> Result<std::result::Result<(f64, Tick), Tick>> {
    fit_pace_for(s, CMD, base, text, target, lo, hi)
}

/// [`fit_pace`] reporting a synthesis error as `cmd`'s (Quick Dub uses it too).
pub(crate) fn fit_pace_for(
    s: &Session,
    cmd: &str,
    base: &Narration,
    text: &str,
    target: Tick,
    lo: f64,
    hi: f64,
) -> Result<std::result::Result<(f64, Tick), Tick>> {
    let natural = narration::speech_length(s, cmd, &at_pace(base, text, 1.0))?;
    // the speech is about inversely proportional to the pace: start there, then correct
    let mut pace = round_pace((natural.0 as f64 / target.0.max(1) as f64).clamp(lo, hi));
    let mut best: Option<(f64, Tick)> = None;
    for _ in 0..PACE_STEPS {
        let speech = narration::speech_length(s, cmd, &at_pace(base, text, pace))?;
        if speech <= target {
            if best.is_none_or(|(b, _)| pace < b) {
                best = Some((pace, speech));
            }
            // fits: try a little slower unless already at the floor or within a frame's worth
            let slack = target.0.saturating_sub(speech.0) as f64 / target.0.max(1) as f64;
            if pace <= lo || slack < 0.002 {
                break;
            }
            let slower = round_pace((pace * speech.0 as f64 / target.0 as f64).max(lo));
            if slower >= pace || best.is_some_and(|(b, _)| slower >= b) {
                break;
            }
            pace = slower;
        } else {
            if pace >= hi {
                return Ok(best.ok_or(speech));
            }
            // too long: faster, a thousandth past the estimate so the next try lands inside
            let faster = round_pace((pace * speech.0 as f64 / target.0 as f64 + 0.001).min(hi));
            if faster <= pace {
                break;
            }
            pace = faster;
        }
    }
    match best {
        Some(b) => Ok(Ok(b)),
        None => {
            let speech = narration::speech_length(s, cmd, &at_pace(base, text, hi))?;
            Ok(if speech <= target { Ok((hi, speech)) } else { Err(speech) })
        }
    }
}

fn secs(t: Tick) -> String {
    format!("{:.2} s", t.seconds())
}

/// Speak `text` at the fitting pace and make the clip exactly `target` long (one undo step).
fn apply_pace(s: &mut Session, sub: &Subject, text: &str, target: Tick, lo: f64, hi: f64, mode: &str) -> Result<Value> {
    let (pace, speech) = match fit_pace(s, &sub.narration, text, target, lo, hi)? {
        Ok(fit) => fit,
        Err(speech) => {
            return Err(bad(
                CMD,
                format!(
                    "the narration is {} too long even at {hi}× ({} for {}); suggest a shorter text (mode text) or stretch the video (mode video)",
                    secs(speech - target),
                    secs(speech),
                    secs(target)
                ),
            ));
        }
    };
    let r = s.edit_group("Fit to Clip", |s| narration::regenerate(s, CMD, &json!({"clip": sub.clip.0, "text": text, "pace": pace}), Some(target)))?;
    Ok(json!({
        "mode": mode,
        "applied": true,
        "clip": sub.clip.0,
        "pace": pace,
        "speechDuration": speech.0,
        "duration": target.0,
        "target": target.0,
        "item": r["item"],
    }))
}

/// The pieces of a script, each a sentence with its closing punctuation (pause markers stay
/// pieces of their own).
fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?' | '…') && chars.peek().is_none_or(|n| n.is_whitespace()) {
            let t = cur.trim();
            if !t.is_empty() {
                out.push(t.to_string());
            }
            cur.clear();
        }
    }
    let t = cur.trim();
    if !t.is_empty() {
        out.push(t.to_string());
    }
    out
}

/// `text` without the `[…]` and `(…)` spans that start with `open` (bounded: unclosed spans stay).
fn without_spans(text: &str, open: &str, close: char) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(open) {
        let Some(j) = rest[i..].find(close) else { break };
        out.push_str(&rest[..i]);
        rest = &rest[i + j + close.len_utf8()..];
    }
    out.push_str(rest);
    tidy(&out)
}

/// Single spaces, no space before punctuation.
fn tidy(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(joined.len());
    for c in joined.chars() {
        if matches!(c, '.' | ',' | '!' | '?' | ';' | ':') && out.ends_with(' ') {
            out.pop();
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// `text` without the filler words (`um`, `uh` …, the Transcript's Remove Filler Words list).
fn without_fillers(text: &str) -> String {
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|w| {
            let bare: String = w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            !tx::DEFAULT_FILLERS.contains(&bare.as_str())
        })
        .collect();
    tidy(&words.join(" "))
}

/// Shorter scripts, least changed first, each shorter than the one before: pause markers out,
/// filler words out, brackets out, then whole sentences from the end (the first one stays).
fn candidates(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push = |t: String, out: &mut Vec<String>| {
        if !t.is_empty() && t.len() < out.last().map_or(text.len(), String::len) {
            out.push(t);
        }
    };
    let mut cur = without_spans(text, "[pause", ']');
    push(cur.clone(), &mut out);
    cur = without_fillers(&cur);
    push(cur.clone(), &mut out);
    cur = without_spans(&cur, "(", ')');
    push(cur.clone(), &mut out);
    let mut parts = sentences(&cur);
    while parts.len() > 1 {
        parts.pop();
        push(parts.join(" "), &mut out);
    }
    out.truncate(MAX_CANDIDATES);
    out
}

/// `text` mode without `text`: the least changed shorter script that fits, never applied.
fn suggest(s: &Session, sub: &Subject, target: Tick, lo: f64, hi: f64) -> Result<Value> {
    let text = sub.narration.text.as_str();
    let now = fit_pace(s, &sub.narration, text, target, lo, hi)?;
    let mut last: Option<(String, Tick)> = None;
    let mut found: Option<(String, f64, Tick)> = if let Ok((pace, speech)) = now { Some((text.to_string(), pace, speech)) } else { None };
    if found.is_none() {
        for c in candidates(text) {
            match fit_pace(s, &sub.narration, &c, target, lo, hi)? {
                Ok((pace, speech)) => {
                    found = Some((c, pace, speech));
                    break;
                }
                Err(speech) => last = Some((c, speech)),
            }
        }
    }
    let base = json!({"mode": "text", "applied": false, "clip": sub.clip.0, "text": text, "target": target.0});
    let mut out = base;
    match found {
        Some((t, pace, speech)) => {
            out["fits"] = json!(true);
            out["changed"] = json!(t != text);
            out["suggestion"] = json!(t);
            out["pace"] = json!(pace);
            out["speechDuration"] = json!(speech.0);
        }
        None => {
            // nothing fits: the shortest candidate, said to be still too long
            let (t, speech) = last.unwrap_or_else(|| (text.to_string(), now.err().unwrap_or_default()));
            out["fits"] = json!(false);
            out["changed"] = json!(t != text);
            out["suggestion"] = json!(t);
            out["pace"] = json!(hi);
            out["speechDuration"] = json!(speech.0);
        }
    }
    Ok(out)
}

/// `video` mode: the target clip (with its linked partners) at the speed that makes it exactly as
/// long as the narration's speech.
fn stretch_video(s: &mut Session, sub: &Subject, p: &Value) -> Result<Value> {
    let (target, len) = target_clip(s, p, sub.start)?.ok_or_else(|| bad(CMD, "there is no video clip under the narration: pass `target`"))?;
    if target == sub.clip {
        return Err(bad(CMD, "the target is the narration itself"));
    }
    let speech = narration::speech_length(s, CMD, &sub.narration)?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = seq.find_item(target).ok_or_else(|| bad(CMD, "no such target clip"))?;
    let src_len = it.source_out() - it.source_in;
    if src_len <= Tick::ZERO || speech <= Tick::ZERO {
        return Err(bad(CMD, "the clip or the narration has no length"));
    }
    let speed = src_len.0 as f64 / speech.0 as f64;
    if !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
        return Err(bad(CMD, format!("the video would need {:.0} % speed to last {} (allowed: 10–1000 %)", speed * 100.0, secs(speech))));
    }
    let clips = crate::commands::with_links(s, &[target]);
    let tracks: Vec<TrackId> = clips.iter().filter_map(|c| s.active_sequence().and_then(|q| q.find_item(*c)).map(|(t, _)| t)).collect();
    if tracks.iter().any(|t| s.active_sequence().and_then(|q| q.track(*t)).is_some_and(|tr| tr.locked)) {
        return Err(bad(CMD, "the video clip's track is locked"));
    }
    s.edit_group("Fit to Clip", |s| {
        s.edit_sequence("Fit to Clip", |q, ctx, _| {
            edit::set_speed_group(q, &clips, speed, false, true, ctx)?;
            Ok(())
        })?;
        // the narration clip plays its whole speech, no padding
        let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
        let nar = seq.find_item(sub.clip).map(|(_, it)| it.duration);
        if nar != Some(speech) {
            narration::regenerate(s, CMD, &json!({"clip": sub.clip.0}), Some(speech))?;
        }
        Ok(())
    })?;
    let got = s.active_sequence().and_then(|q| q.find_item(target)).map(|(_, it)| it.duration).unwrap_or_default();
    Ok(
        json!({"mode": "video", "applied": true, "clip": sub.clip.0, "target": target.0, "speed": speed * 100.0, "duration": got.0, "speechDuration": speech.0, "previousDuration": len.0}),
    )
}

/// `original` mode: natural pace, the clip as long as the speech.
fn original(s: &mut Session, sub: &Subject) -> Result<Value> {
    let n = at_pace(&sub.narration, &sub.narration.text, 1.0);
    let speech = narration::speech_length(s, CMD, &n)?;
    let r = s.edit_group("Fit to Clip", |s| narration::regenerate(s, CMD, &json!({"clip": sub.clip.0, "pace": 1.0}), Some(speech)))?;
    Ok(json!({"mode": "original", "applied": true, "clip": sub.clip.0, "pace": 1.0, "speechDuration": speech.0, "duration": speech.0, "item": r["item"]}))
}

fn fit_to_clip(s: &mut Session, p: &Value) -> Result<Value> {
    let mode = match p.get("mode") {
        None | Some(Value::Null) => MODES[0],
        Some(v) => {
            let m = v.as_str().ok_or_else(|| bad(CMD, "`mode` must be a string"))?;
            MODES.iter().copied().find(|x| *x == m).ok_or_else(|| bad(CMD, format!("unknown mode `{m}`; use pace, text, video or original")))?
        }
    };
    if p.get("text").is_some_and(|v| !v.is_null() && !v.is_string()) {
        return Err(bad(CMD, "`text` must be a string"));
    }
    let sub = subject(s, p)?;
    let (lo, hi) = pace_range(p)?;
    match mode {
        "pace" => {
            let target = target_length(s, p, sub.start)?;
            let text = sub.narration.text.clone();
            apply_pace(s, &sub, &text, target, lo, hi, mode)
        }
        "text" => {
            let target = target_length(s, p, sub.start)?;
            match str_p(p, "text") {
                // the script the user confirmed, word for word
                Some(t) => {
                    let t = t.to_string();
                    cfa4_tts::check_text(&t).map_err(|e| bad(CMD, e.to_string()))?;
                    apply_pace(s, &sub, &t, target, lo, hi, mode)
                }
                None => suggest(s, &sub, target, lo, hi),
            }
        }
        "video" => stretch_video(s, &sub, p),
        _ => original(s, &sub),
    }
}

/// The narration clips of `seq` for `quickClip.state`, in time order: script, pace, length,
/// spoken length, and the first video track's clip under each one's start (the default target).
pub fn narrations_json(s: &Session, seq: &cfa4_project::Sequence) -> Vec<Value> {
    let mut out: Vec<(Tick, u64, Value)> = Vec::new();
    for t in &seq.audio_tracks {
        for it in &t.items {
            let Some(n) = s.project.narrations.get(&it.item) else { continue };
            let under = seq.video_tracks.first().and_then(|v| v.items.iter().find(|i| i.start <= it.start && it.start < i.end()));
            out.push((
                it.start,
                it.id.0,
                json!({
                    "clip": it.id.0,
                    "track": crate::mixer::strip_label(seq, t.id),
                    "start": it.start.0,
                    "duration": it.duration.0,
                    "speechDuration": n.speech_duration.0,
                    "text": n.text,
                    "pace": n.pace,
                    "target": under.map(|u| u.id.0),
                    "targetDuration": under.map(|u| u.duration.0),
                }),
            ));
        }
    }
    out.sort_by_key(|(start, id, _)| (*start, *id));
    out.into_iter().map(|(_, _, v)| v).collect()
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Fit Narration to Clip",
        menu: &[],
        shortcut: None,
        params: r#"{"clip":id?,"target":id?,"duration":ticks?,"mode":"pace|text|video|original"="pace","text":str?,"minPace":f64=0.85,"maxPace":f64=1.15}"#,
        enabled: has_narration,
        run: fit_to_clip,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    }]
}
