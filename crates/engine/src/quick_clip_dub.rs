//! Quick Dub (CFA4-CFA3-CREATIVE-001 0.4 §5, F4): the quick clip's speech spoken again by a
//! narration voice, one sentence at a time, in its own place.
//!
//! | Command | What it does |
//! |---|---|
//! | `quickClip.dub` | transcript → (translation, only with a translation engine) → a narration voice for each sentence → each fitted to its slot → an editable audio track and captions; one undo step |
//!
//! **The chain.** The words of the quick clip's transcript ([`tx::sequence_words`]) are grouped
//! into sentences: a sentence ends at a full stop, question or exclamation mark, at a pause of
//! [`SENTENCE_GAP`] or where the speaker changes. Each sentence's slot runs from its first word to
//! the next sentence's first word (the last one to the end of the quick clip). With `language`
//! other than the transcript's, each sentence is translated by the existing `translate.text` (the
//! Hungarian Translation Engine's command, CFA4-HUNGARIAN-TRANSLATION-ENGINE-001; Quick Dub only
//! calls it): without an engine for the pair the command fails and nothing changes (fail-closed,
//! the plan's rule for a missing translation model). Every sentence is then spoken with
//! `tts.create` on the quick mode's dub track, at the slowest pace in `minPace..=maxPace` at
//! which it fits its slot (the Fit-to-Clip search, [`crate::quick_clip_fit`]); one that does not
//! fit even at `maxPace` is spoken at `maxPace`, its clip ends where the slot does (the file keeps
//! the whole speech, so trimming its end out reveals the rest) and it is listed in `overflow`.
//! The dub clips are ordinary narrations: Fit-to-Clip and `tts.edit` work on them.
//!
//! **Around it.** The original speech clips are lowered to [`LOWER_DB`] (`original: "lower"`),
//! muted ([`MUTE_DB`], `"mute"`) or left alone (`"keep"`), through their clip gain
//! (`clip.audioGain`); the dub clips get the Dialogue audio type, and Music and Ambience clips
//! are ducked under them with the existing `essentialSound.generateDucking`. With `captions`
//! (default on) the quick mode's caption track ([`crate::quick_clip_captions`]) is replaced by
//! captions of the dubbed text, in its current style.
//!
//! **No voice cloning** (plan Q-1): only the narration voices (`tts.voices`). The voice must speak
//! the language the dub is in: a sentence in another language, with no translation asked, is
//! refused before anything changes. The dub track's id, voice and language are remembered in the
//! sequence's item metadata ([`TRACK_KEY`], [`VOICE_KEY`], [`LANGUAGE_KEY`]); a second run
//! replaces that track's clips and never touches a track the user made.

use std::collections::BTreeSet;

use cfa4_edit::transcript::{self as tx, SeqWord};
use cfa4_project::essential::{AudioType, Section};
use cfa4_project::{ItemId, Narration, TrackId, VocalPitch};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad};
use crate::quick_clip::marked;
use crate::{EngineError, Result, Session};

const CMD: &str = "quickClip.dub";
/// Item metadata of the quick clip's sequence: the id of the audio track Quick Dub made.
pub const TRACK_KEY: &str = "CFA4 Quick Clip Dub";
/// Item metadata: the voice of the last dub.
pub const VOICE_KEY: &str = "CFA4 Quick Clip Dub Voice";
/// Item metadata: the language of the last dub (ISO 639-1).
pub const LANGUAGE_KEY: &str = "CFA4 Quick Clip Dub Language";
/// The name of the dub track.
pub const TRACK_NAME: &str = "Quick Dub";
/// What happens to the original speech, the default first.
pub const ORIGINAL: [&str; 3] = ["lower", "mute", "keep"];
/// Clip gain of the original speech with `original: "lower"` (dB).
pub const LOWER_DB: f64 = -18.0;
/// Clip gain of the original speech with `original: "mute"` (dB, the clip gain's floor).
pub const MUTE_DB: f64 = -96.0;
/// Default pace range: never slower than the voice's own pace, at most as fast as Fit-to-Clip.
pub const MIN_DUB_PACE: f64 = 1.0;
pub const MAX_DUB_PACE: f64 = crate::quick_clip_fit::MAX_FIT_PACE;
/// A pause this long ends a sentence (seconds).
pub const SENTENCE_GAP: f64 = 0.7;
/// At most this many sentences are dubbed (a hostile transcript may hold more).
pub const MAX_SEGMENTS: usize = 2_000;
/// At most this many words are read (as the clip suggestions).
const MAX_WORDS: usize = 200_000;

/// A sentence of the transcript: words `a..=b`.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub a: usize,
    pub b: usize,
    pub start: Tick,
    pub end: Tick,
    pub text: String,
    /// The transcript's language code (lower case, primary subtag; empty when unknown).
    pub language: String,
}

fn primary(code: &str) -> String {
    code.split(['-', '_']).next().unwrap_or_default().trim().to_ascii_lowercase()
}

/// The sentences of `words` (time order). `language` gives the transcript language of a word.
pub fn segments(words: &[SeqWord], language: impl Fn(&SeqWord) -> String) -> Vec<Segment> {
    let gap = Tick::from_seconds_f64(SENTENCE_GAP);
    let mut out = Vec::new();
    let mut a = 0;
    for (i, w) in words.iter().enumerate() {
        let next = words.get(i + 1);
        let end = match next {
            None => true,
            Some(n) => crate::quick_clip_suggest::ends_sentence(&w.text) || n.start - w.end >= gap || n.speaker != w.speaker,
        };
        if end {
            let part = words.get(a..=i).unwrap_or_default();
            let text = part.iter().map(|w| w.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
            if let (Some(first), Some(last)) = (part.first(), part.last()) {
                out.push(Segment { a, b: i, start: first.start, end: last.end, text, language: primary(&language(first)) });
            }
            a = i + 1;
        }
    }
    out
}

/// The slot of each segment: from its start to the next one's start, the last one to `end` (never
/// shorter than the segment's own words, never empty).
pub fn slots(segs: &[Segment], end: Tick) -> Vec<Tick> {
    segs.iter()
        .enumerate()
        .map(|(k, sg)| {
            let until = segs.get(k + 1).map_or(end.max(sg.end), |n| n.start);
            (until - sg.start).max(Tick(1))
        })
        .collect()
}

fn opt_str<'a>(p: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(v)) => Ok(Some(v.as_str())),
        Some(_) => Err(bad(CMD, format!("`{key}` must be a string"))),
    }
}

fn pace_range(p: &Value) -> Result<(f64, f64)> {
    let num = |key: &str, default: f64| -> Result<f64> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(v) => v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(CMD, format!("`{key}` must be a number"))),
        }
    };
    let (lo, hi) = (num("minPace", MIN_DUB_PACE)?, num("maxPace", MAX_DUB_PACE)?);
    let ok = |x: f64| (cfa4_tts::MIN_PACE..=cfa4_tts::MAX_PACE).contains(&x);
    if !ok(lo) || !ok(hi) || lo > hi {
        return Err(bad(CMD, format!("`minPace` and `maxPace` must be in {}–{} with minPace ≤ maxPace", cfa4_tts::MIN_PACE, cfa4_tts::MAX_PACE)));
    }
    Ok((lo, hi))
}

/// The options of a dub, checked before anything changes.
struct Options {
    voice: String,
    voice_language: String,
    /// The dub's language (primary subtag), or None: each sentence in its own language.
    language: Option<String>,
    original: &'static str,
    lo: f64,
    hi: f64,
    captions: bool,
}

fn options(p: &Value) -> Result<Options> {
    if !p.is_object() && !p.is_null() {
        return Err(bad(CMD, "params must be an object"));
    }
    let voice = opt_str(p, "voice")?.map(str::to_string).unwrap_or_else(|| cfa4_tts::default_voice_id().to_string());
    let info = cfa4_tts::voices_in(crate::transcript::models_dir().as_deref())
        .into_iter()
        .find(|v| v.id == voice)
        .ok_or_else(|| bad(CMD, format!("unknown voice `{voice}` (see tts.voices)")))?;
    if !info.installed {
        return Err(bad(CMD, format!("the voice `{voice}` is not downloaded yet: Text to Speech ▸ Download natural voices (tts.downloadVoices)")));
    }
    let language = match opt_str(p, "language")? {
        None => None,
        Some(l) => {
            let code = primary(l);
            if code.len() < 2 || code.len() > 3 || !code.chars().all(|c| c.is_ascii_lowercase()) {
                return Err(bad(CMD, format!("`language` must be a language code such as `en`, not `{l}`")));
            }
            Some(code)
        }
    };
    let original = match opt_str(p, "original")? {
        None => ORIGINAL[0],
        Some(o) => ORIGINAL.iter().copied().find(|x| *x == o).ok_or_else(|| bad(CMD, format!("unknown `original` `{o}`; use lower, mute or keep")))?,
    };
    let (lo, hi) = pace_range(p)?;
    let captions = match p.get("captions") {
        None | Some(Value::Null) => true,
        Some(v) => v.as_bool().ok_or_else(|| bad(CMD, "`captions` must be true or false"))?,
    };
    Ok(Options { voice, voice_language: primary(info.language), language, original, lo, hi, captions })
}

/// One sentence ready to speak.
struct Line {
    seg: Segment,
    slot: Tick,
    /// What the voice says (the translation, or the sentence itself).
    text: String,
    translated: bool,
    pace: f64,
    speech: Tick,
    overflow: bool,
}

/// The dub text of each segment: its own text, or its translation into `target`.
fn texts(s: &mut Session, segs: &[Segment], target: &str) -> Result<Vec<(String, bool)>> {
    let mut out = Vec::with_capacity(segs.len());
    for sg in segs {
        if sg.language.is_empty() || sg.language == target {
            out.push((sg.text.clone(), false));
            continue;
        }
        let r = s.execute("translate.text", json!({"source": sg.language, "target": target, "text": sg.text, "wait": true}))?;
        match (r["state"].as_str(), r["text"].as_str()) {
            (Some("done"), Some(t)) if !t.trim().is_empty() => out.push((t.trim().to_string(), true)),
            _ => {
                let why = r["error"].as_str().unwrap_or("no translation came back");
                return Err(EngineError::Other(format!("the translation into {target} failed ({why}); nothing was changed")));
            }
        }
    }
    Ok(out)
}

fn quick_words(s: &Session, seq: ItemId) -> Result<Vec<SeqWord>> {
    let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let dub = own_track(s, seq);
    // the words of the original speech only: a dub track has no transcript of its own anyway
    let words: Vec<SeqWord> = tx::sequence_words(q, &s.project.transcripts)
        .into_iter()
        .filter(|w| dub.is_none_or(|d| q.audio_tracks.get(w.track).is_none_or(|t| t.id != d)))
        .collect();
    if words.is_empty() {
        return Err(EngineError::Other("the quick clip has no transcript yet: transcribe it first (Make Captions, or transcript.generate)".into()));
    }
    if words.len() > MAX_WORDS {
        return Err(EngineError::Other(format!("the transcript has {} words; at most {MAX_WORDS} can be dubbed", words.len())));
    }
    Ok(words)
}

/// The audio track Quick Dub made in `seq`, if it still exists.
pub fn own_track(s: &Session, seq: ItemId) -> Option<TrackId> {
    let id = s.project.item(seq)?.metadata.get(TRACK_KEY)?.parse::<u64>().ok().map(TrackId)?;
    s.project.sequence(seq)?.audio_tracks.iter().any(|t| t.id == id).then_some(id)
}

/// The dub track, emptied (a second run), or a new one at the bottom.
fn dub_track(s: &mut Session, seq: ItemId) -> Result<TrackId> {
    if let Some(t) = own_track(s, seq) {
        s.edit_sequence("Quick Dub", |q, _, _| {
            let track = q.audio_tracks.iter_mut().find(|x| x.id == t).ok_or_else(|| bad(CMD, "the dub track is gone"))?;
            if track.locked {
                return Err(bad(CMD, "the dub track is locked"));
            }
            track.items.clear();
            Ok(())
        })?;
        return Ok(t);
    }
    let before: Vec<TrackId> = s.project.sequence(seq).map(|q| q.audio_tracks.iter().map(|t| t.id).collect()).unwrap_or_default();
    s.execute("sequence.addTracks", json!({"video": 0, "audio": 1, "audioAfter": "last"}))?;
    let t = s
        .project
        .sequence(seq)
        .and_then(|q| q.audio_tracks.iter().map(|t| t.id).find(|id| !before.contains(id)))
        .ok_or_else(|| EngineError::Other("could not add an audio track".into()))?;
    s.edit_sequence("Quick Dub", |q, _, _| {
        if let Some(track) = q.audio_tracks.iter_mut().find(|x| x.id == t) {
            track.name = TRACK_NAME.to_string();
        }
        Ok(())
    })?;
    Ok(t)
}

fn dub(s: &mut Session, p: &Value) -> Result<Value> {
    let seq = marked(s).ok_or_else(|| bad(CMD, "there is no quick clip yet: open media in the quick mode first"))?;
    let dubbed = dub_in(s, p, seq)?;
    let mut out = crate::quick_clip::state_json(s);
    out["dubbed"] = dubbed;
    Ok(out)
}

/// Check `p` (the `quickClip.dub` options) without changing anything: the voice is installed and
/// its language is the dub's (F5's variants check every row before they make one).
pub(crate) fn check_options(s: &Session, p: &Value, seq: ItemId) -> Result<()> {
    let o = options(p)?;
    let words = quick_words(s, seq)?;
    let lang_of = |w: &SeqWord| s.project.transcripts.get(&w.item).map(|t| t.language.clone()).unwrap_or_default();
    let targets = translation_targets(s);
    for sg in segments(&words, lang_of) {
        let spoken = o.language.clone().unwrap_or_else(|| sg.language.clone());
        if !spoken.is_empty() && spoken != o.voice_language {
            return Err(bad(CMD, format!("the voice `{}` speaks {}, but the dub would be in {spoken}", o.voice, o.voice_language)));
        }
        if o.language.is_some() && !sg.language.is_empty() && sg.language != spoken && !targets.contains(&spoken) {
            return Err(bad(CMD, format!("no translation model translates into {spoken}; nothing was changed")));
        }
    }
    Ok(())
}

/// Quick Dub in sequence `seq` (the quick clip, or one of its F5 variants): the `dubbed` reply.
pub(crate) fn dub_in(s: &mut Session, p: &Value, seq: ItemId) -> Result<Value> {
    let o = options(p)?;
    let dir = opt_str(p, "dir")?.map(str::to_string);
    let words = quick_words(s, seq)?;
    let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let lang_of = |w: &SeqWord| s.project.transcripts.get(&w.item).map(|t| t.language.clone()).unwrap_or_default();
    let segs = segments(&words, lang_of);
    if segs.len() > MAX_SEGMENTS {
        return Err(EngineError::Other(format!("the transcript has {} sentences; at most {MAX_SEGMENTS} can be dubbed", segs.len())));
    }
    let slot_list = slots(&segs, q.duration());
    let originals: BTreeSet<u64> = words.iter().map(|w| w.clip.0).collect();
    // the language the voice will speak: asked, else the transcript's (each sentence's own)
    let target = o.language.clone().unwrap_or_else(|| o.voice_language.clone());
    for sg in &segs {
        let spoken = if o.language.is_some() { target.as_str() } else { sg.language.as_str() };
        if !spoken.is_empty() && spoken != o.voice_language {
            return Err(bad(
                CMD,
                format!(
                    "the voice `{}` speaks {}, but the dub would be in {spoken}: choose a voice of that language, or translate (language: \"{}\")",
                    o.voice, o.voice_language, o.voice_language
                ),
            ));
        }
    }
    // translations first: a failure changes nothing
    let said = if o.language.is_some() { texts(s, &segs, &target)? } else { segs.iter().map(|sg| (sg.text.clone(), false)).collect() };
    let base = Narration {
        text: String::new(),
        language: o.voice_language.clone(),
        voice: o.voice.clone(),
        pitch: VocalPitch::default(),
        pace: 1.0,
        speech_duration: Tick::ZERO,
        words: Vec::new(),
        cues: Vec::new(),
    };
    let mut lines = Vec::new();
    let mut skipped = Vec::new();
    for ((sg, slot), (text, translated)) in segs.into_iter().zip(slot_list).zip(said) {
        if cfa4_tts::check_text(&text).is_err() {
            skipped.push(json!({"start": sg.start.0, "text": text}));
            continue;
        }
        let (pace, speech, overflow) = match crate::quick_clip_fit::fit_pace_for(s, CMD, &base, &text, slot, o.lo, o.hi)? {
            Ok((pace, speech)) => (pace, speech, false),
            Err(speech) => (o.hi, speech, true),
        };
        lines.push(Line { seg: sg, slot, text, translated, pace, speech, overflow });
    }
    if lines.is_empty() {
        return Err(EngineError::Other("the transcript has nothing a voice can say".into()));
    }
    let (track, clips, captions) = s.edit_group("Quick Dub", |s| {
        if s.state.active_sequence != Some(seq) {
            s.execute("sequence.open", json!({"item": seq.0}))?;
        }
        let track = dub_track(s, seq)?;
        let mut clips = Vec::with_capacity(lines.len());
        for l in &lines {
            let mut create = json!({"text": l.text, "voice": o.voice, "pace": l.pace, "time": l.seg.start.0, "track": track.0});
            if let Some(d) = &dir {
                create["dir"] = json!(d);
            }
            let r = s.execute("tts.create", create)?;
            let clip = r["clip"].as_u64().ok_or_else(|| EngineError::Other("no narration clip was made".into()))?;
            if l.speech > l.slot {
                // too long even at maxPace: the clip ends with its slot, the file keeps the rest
                crate::narration::regenerate(s, CMD, &json!({"clip": clip}), Some(l.slot))?;
            }
            clips.push(clip);
        }
        if o.original != "keep" {
            let db = if o.original == "mute" { MUTE_DB } else { LOWER_DB };
            let list: Vec<u64> = originals.iter().copied().collect();
            s.execute("clip.audioGain", json!({"clips": list, "mode": "set", "db": db}))?;
        }
        s.execute("essentialSound.setType", json!({"clips": clips, "type": "dialogue"}))?;
        let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
        let music: Vec<u64> = q
            .audio_tracks
            .iter()
            .flat_map(|t| t.items.iter())
            .filter(|it| {
                it.enabled && it.essential.as_ref().is_some_and(|e| matches!(e.kind, AudioType::Music | AudioType::Ambience) && e.kind.has(Section::Ducking))
            })
            .map(|it| it.id.0)
            .collect();
        if !music.is_empty() {
            s.execute("essentialSound.generateDucking", json!({"clips": music}))?;
        }
        let captions = if o.captions {
            let texts: Vec<(Tick, Tick, String)> = lines.iter().map(|l| (l.seg.start, l.seg.start + l.speech.min(l.slot), l.text.clone())).collect();
            let (t, n) = crate::quick_clip_captions::replace_with_texts(s, seq, &texts, "Quick Dub", CMD)?;
            json!({"track": t.0, "count": n})
        } else {
            Value::Null
        };
        let language = target.clone();
        s.edit("Quick Dub", |pr, _| {
            let it = pr.item_mut(seq).ok_or(EngineError::NoSequence)?;
            it.metadata.insert(TRACK_KEY.into(), track.0.to_string());
            it.metadata.insert(VOICE_KEY.into(), o.voice.clone());
            it.metadata.insert(LANGUAGE_KEY.into(), language);
            Ok(())
        })?;
        Ok((track, clips, captions))
    })?;
    let segments: Vec<Value> = lines
        .iter()
        .zip(&clips)
        .map(|(l, c)| {
            json!({
                "clip": c,
                "start": l.seg.start.0,
                "slot": l.slot.0,
                "speechDuration": l.speech.0,
                "pace": l.pace,
                "text": l.text,
                "source": l.seg.text,
                "translated": l.translated,
                "overflow": l.overflow,
            })
        })
        .collect();
    let overflow: Vec<u64> = lines.iter().zip(&clips).filter(|(l, _)| l.overflow).map(|(_, c)| *c).collect();
    Ok(json!({
        "track": track.0,
        "voice": o.voice,
        "language": target,
        "translated": lines.iter().any(|l| l.translated),
        "original": o.original,
        "segments": segments,
        "overflow": overflow,
        "skipped": skipped,
        "captions": captions,
    }))
}

/// The `dub` entry of `quickClip.state`: the dub track, voice, language and clip count (null
/// when there is no dub).
pub fn dub_json(s: &Session, seq: ItemId) -> Value {
    let Some(t) = own_track(s, seq) else { return Value::Null };
    let Some(q) = s.project.sequence(seq) else { return Value::Null };
    let Some(track) = q.audio_tracks.iter().find(|x| x.id == t) else { return Value::Null };
    let meta = |k: &str| s.project.item(seq).and_then(|i| i.metadata.get(k)).cloned().unwrap_or_default();
    json!({"track": t.0, "voice": meta(VOICE_KEY), "language": meta(LANGUAGE_KEY), "clips": track.items.len()})
}

/// The `dubLanguages` entry of `quickClip.state`: the target languages a translation engine
/// offers (empty without one, so the window can only dub in the transcript's language).
pub fn translation_targets(s: &Session) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for e in s.hte.orchestrator.engine_infos() {
        for pair in e.pairs {
            out.insert(pair.target.to_string());
        }
    }
    out.into_iter().collect()
}

fn has_transcribed_quick_clip(s: &Session) -> std::result::Result<(), String> {
    let seq = marked(s).ok_or_else(|| "there is no quick clip yet".to_string())?;
    let q = s.project.sequence(seq).ok_or_else(|| "there is no quick clip yet".to_string())?;
    let any =
        q.audio_tracks.iter().flat_map(|t| t.items.iter()).any(|it| it.enabled && s.project.transcripts.get(&it.item).is_some_and(|t| !t.words.is_empty()));
    if any { Ok(()) } else { Err("transcribe the quick clip first (Make Captions)".into()) }
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Quick Dub",
        menu: &[],
        shortcut: None,
        params: r#"{"voice":str?,"language":str?,"original":"lower|mute|keep"="lower","minPace":f64=1,"maxPace":f64=1.15,"captions":bool=true,"dir":str?}"#,
        enabled: has_transcribed_quick_clip,
        run: dub,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    }]
}
