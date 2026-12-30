//! Quick Clip clip suggestions (CFA4-CFA3-CREATIVE-001 0.4 §4, F3): candidate stretches of the
//! quick clip, found in its transcript, for a short video of a target length.
//!
//! | Command | What it does |
//! |---|---|
//! | `quickClip.suggestClips` | lists candidate stretches (start, end, score, reasons) of the quick clip; **changes nothing** |
//! | `quickClip.applySuggestion` | keeps only one stretch of the quick clip (everything before and after it is ripple-deleted); one undo step |
//!
//! The first version is a deterministic heuristic (plan Q-2, no model, nothing leaves the
//! machine): the transcript's words are grouped into phrases (split at a sentence end, a pause or
//! a change of speaker); a candidate runs from a phrase start to a phrase end and is 60–125 % of the
//! target length. Its score (0–100) is the weighted mean of
//!
//! - **length**: how close it is to the target (15, 30 or 60 s …),
//! - **boundaries**: whether it starts and ends at a sentence end with a pause around it,
//! - **flow**: how little of it is silence between words (the pauses of the word timings),
//! - **energy**: how loud its words are against the clip's words (10 ms RMS levels of the sound,
//!   as the energy voice detector measures them: the median word is 0.5, a stretch as much louder
//!   as the clip's 10th–90th percentile spread is 1; left out when the sound cannot be read),
//! - **keywords**: how many of the asked keywords it contains (left out without keywords).
//!
//! The best candidate of each start phrase is kept, then the best ones that do not overlap. The
//! same transcript, sound and options give the same list, byte for byte. The score is evidence, not
//! permission: a suggestion is only listed; nothing goes on the timeline or is exported until the
//! user accepts one with `quickClip.applySuggestion` (the window plays it first, which changes
//! nothing in the project).

use std::collections::HashMap;

use cfa4_edit::transcript::{self as tx, SeqWord};
use cfa4_project::{ClipId, ItemId};
use cfa4_render::SourceProvider;
use cfa4_time::{FrameRate, TICKS_PER_SECOND, Tick, TimeRange};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad};
use crate::quick_clip::marked;
use crate::{EngineError, Result, Session};

const CMD: &str = "quickClip.suggestClips";
const APPLY_CMD: &str = "quickClip.applySuggestion";
/// The target lengths the quick mode offers (seconds), the default first.
pub const LENGTHS: [u32; 3] = [30, 15, 60];
/// A target length must be within this range (seconds).
const MIN_LENGTH: u32 = 5;
const MAX_LENGTH: u32 = 180;
/// The default and the largest number of suggestions.
const DEFAULT_COUNT: usize = 5;
const MAX_COUNT: usize = 20;
/// At most this many keywords, each at most this many characters.
const MAX_KEYWORDS: usize = 32;
const MAX_KEYWORD_CHARS: usize = 64;
/// A transcript longer than this is refused (a hostile project may hold any number of words).
pub const MAX_WORDS: usize = 200_000;
/// A candidate spans at most this many phrases (bounds the search when the timings are hostile).
const MAX_SPAN_PHRASES: usize = 400;
/// The sound read for the energy measure is at most this many seconds in all; longer, the measure
/// is left out.
const MAX_ENERGY_SECONDS: i64 = 3 * 3600;
/// The sound is read in pieces of this many seconds.
const CHUNK_SECONDS: usize = 30;
/// At most this many characters of a suggestion's text are listed.
const MAX_TEXT_CHARS: usize = 280;
/// A candidate is this share of the target length at least and at most.
const MIN_SHARE: f64 = 0.6;
const MAX_SHARE: f64 = 1.25;
/// A pause between words of at least this many seconds ends a phrase.
const PHRASE_GAP: f64 = 0.3;
/// A pause of at least this many seconds also ends a sentence.
const SENTENCE_GAP: f64 = 0.7;
/// A pause of this many seconds around a candidate counts as a clean boundary.
const CLEAN_GAP: f64 = 0.5;
/// The weights of the score's parts.
const W_LENGTH: f64 = 0.30;
const W_BOUNDARIES: f64 = 0.20;
const W_FLOW: f64 = 0.20;
const W_ENERGY: f64 = 0.15;
const W_KEYWORDS: f64 = 0.15;
/// The level spread (dB) the energy part is measured against is at least this (speech varies this
/// much anyway; a clip of one level would make every small difference count fully).
const MIN_SPREAD_DB: f64 = 10.0;
/// A part at least this good is named as a reason.
const REASON_AT: f64 = 0.7;

/// What to look for.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The target length.
    pub target: Tick,
    /// Normalised keywords (`normalize_word`); a word matches when it starts with one.
    pub keywords: Vec<String>,
    /// At most this many suggestions.
    pub count: usize,
}

/// The parts of a score, each 0..1 (`None`: left out).
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    pub length: f64,
    pub boundaries: f64,
    pub flow: f64,
    pub energy: Option<f64>,
    pub keywords: Option<f64>,
}

/// A candidate stretch: words `from..=to` of the sequence transcript.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub from: usize,
    pub to: usize,
    /// Sequence time of the first word's start and the last word's end.
    pub start: Tick,
    pub end: Tick,
    /// 0..=100.
    pub score: u32,
    pub parts: Parts,
    /// The keywords it contains, in the order asked.
    pub hits: Vec<String>,
}

/// A phrase: words `a..=b`, and whether a sentence ends after it.
#[derive(Clone, Copy, Debug)]
struct Phrase {
    a: usize,
    b: usize,
    sentence_end: bool,
}

fn secs(t: Tick) -> f64 {
    t.0 as f64 / TICKS_PER_SECOND as f64
}

pub(crate) fn ends_sentence(text: &str) -> bool {
    let t = text.trim_end_matches(['"', '\'', ')', ']', '»', '”', '’']);
    t.ends_with(['.', '!', '?', '…', '。', '！', '？'])
}

/// The silence between word `i` and the next one (0 when they touch or overlap).
fn gap_after(words: &[SeqWord], i: usize) -> Tick {
    match (words.get(i), words.get(i + 1)) {
        (Some(w), Some(n)) => (n.start - w.end).max(Tick::ZERO),
        _ => Tick::ZERO,
    }
}

fn phrases(words: &[SeqWord]) -> Vec<Phrase> {
    let (phrase_gap, sentence_gap) = (Tick::from_seconds_f64(PHRASE_GAP), Tick::from_seconds_f64(SENTENCE_GAP));
    let mut out = Vec::new();
    let mut a = 0;
    for (i, w) in words.iter().enumerate() {
        let last = i + 1 == words.len();
        let gap = gap_after(words, i);
        let speaker_change = words.get(i + 1).is_some_and(|n| n.speaker != w.speaker);
        let sentence = last || ends_sentence(&w.text) || gap >= sentence_gap || speaker_change;
        if sentence || gap >= phrase_gap {
            out.push(Phrase { a, b: i, sentence_end: sentence });
            a = i + 1;
        }
    }
    out
}

/// How clean a boundary is: a sentence boundary with a pause of [`CLEAN_GAP`] is 1.
fn boundary(sentence: bool, gap: Tick) -> f64 {
    let pause = (secs(gap) / CLEAN_GAP).clamp(0.0, 1.0);
    0.6 * f64::from(u8::from(sentence)) + 0.4 * pause
}

/// Percentile `q` (0..1) of sorted values.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted.get(i.min(sorted.len() - 1)).copied().unwrap_or(0.0)
}

/// The candidate stretches of `words` (sequence transcript, in time order), best first. `levels`
/// is each word's sound level in dBFS (same length as `words`), when it could be measured.
pub fn suggest(words: &[SeqWord], levels: Option<&[f32]>, o: &Options) -> Vec<Candidate> {
    if words.is_empty() || o.target <= Tick::ZERO || o.count == 0 {
        return Vec::new();
    }
    let levels = levels.filter(|l| l.len() == words.len() && l.iter().all(|v| v.is_finite()));
    let target = secs(o.target);
    let (min_len, max_len) = (target * MIN_SHARE, target * MAX_SHARE);
    let ph = phrases(words);
    // the clip's level spread: the median word and the 10th–90th percentile range
    let spread = levels.map(|l| {
        let mut v: Vec<f64> = l.iter().map(|x| f64::from(*x)).collect();
        v.sort_by(f64::total_cmp);
        (percentile(&v, 0.5), (percentile(&v, 0.9) - percentile(&v, 0.1)).max(MIN_SPREAD_DB))
    });
    let mut best: Vec<Candidate> = Vec::new();
    for (pi, first) in ph.iter().enumerate() {
        let start = words[first.a].start;
        let before_sentence = pi == 0 || ph.get(pi.wrapping_sub(1)).is_some_and(|p| p.sentence_end);
        let gap_before = if pi == 0 { Tick::from_seconds_f64(CLEAN_GAP) } else { gap_after(words, first.a.saturating_sub(1)) };
        let start_quality = boundary(before_sentence, gap_before);
        let mut top: Option<Candidate> = None;
        for last in ph.iter().skip(pi).take(MAX_SPAN_PHRASES) {
            let end = words[last.b].end.max(start);
            let len = secs(end - start);
            if len > max_len {
                break;
            }
            if len < min_len {
                continue;
            }
            let gap_after_end = if last.b + 1 == words.len() { Tick::from_seconds_f64(CLEAN_GAP) } else { gap_after(words, last.b) };
            let boundaries = (start_quality + boundary(last.sentence_end, gap_after_end)) / 2.0;
            let length = (1.0 - (len - target).abs() / (target * 0.4)).clamp(0.0, 1.0);
            let span = first.a..=last.b;
            let silent: f64 = (first.a..last.b).map(|i| secs(gap_after(words, i))).filter(|g| *g >= PHRASE_GAP).sum();
            let flow = if len > 0.0 { (1.0 - 2.0 * silent / len).clamp(0.0, 1.0) } else { 0.0 };
            let energy = levels.zip(spread).map(|(l, (median, range))| {
                let (mut sum, mut weight) = (0.0, 0.0);
                for i in span.clone() {
                    let w = secs(words[i].end - words[i].start).max(0.01);
                    sum += f64::from(l[i]) * w;
                    weight += w;
                }
                let mean = if weight > 0.0 { sum / weight } else { median };
                (0.5 + (mean - median) / (2.0 * range)).clamp(0.0, 1.0)
            });
            let hits: Vec<String> = o.keywords.iter().filter(|k| span.clone().any(|i| words[i].normalized().starts_with(k.as_str()))).cloned().collect();
            let keywords = (!o.keywords.is_empty()).then(|| (hits.len() as f64 / o.keywords.len().min(3) as f64).min(1.0));
            let parts = Parts { length, boundaries, flow, energy, keywords };
            let c = Candidate { from: first.a, to: last.b, start, end, score: score(&parts), parts, hits };
            // the best of this start; a tie keeps the one closer to the target
            if top.as_ref().is_none_or(|t| c.score > t.score || (c.score == t.score && c.parts.length > t.parts.length)) {
                top = Some(c);
            }
        }
        best.extend(top);
    }
    best.sort_by(|a, b| b.score.cmp(&a.score).then(a.start.cmp(&b.start)).then(a.end.cmp(&b.end)));
    let mut out: Vec<Candidate> = Vec::new();
    for c in best {
        if out.len() >= o.count {
            break;
        }
        if out.iter().all(|p| c.end <= p.start || c.start >= p.end) {
            out.push(c);
        }
    }
    out
}

fn score(p: &Parts) -> u32 {
    let mut parts = vec![(p.length, W_LENGTH), (p.boundaries, W_BOUNDARIES), (p.flow, W_FLOW)];
    parts.extend(p.energy.map(|e| (e, W_ENERGY)));
    parts.extend(p.keywords.map(|k| (k, W_KEYWORDS)));
    let weight: f64 = parts.iter().map(|(_, w)| w).sum();
    let sum: f64 = parts.iter().map(|(v, w)| v * w).sum();
    let s = if weight > 0.0 { 100.0 * sum / weight } else { 0.0 };
    s.round().clamp(0.0, 100.0) as u32
}

/// The reasons a candidate is suggested: the codes of its good parts, in a fixed order.
fn reasons(p: &Parts) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (code, v) in [("length", Some(p.length)), ("boundaries", Some(p.boundaries)), ("flow", Some(p.flow)), ("energy", p.energy), ("keywords", p.keywords)] {
        if v.is_some_and(|v| v >= REASON_AT) {
            out.push(code);
        }
    }
    out
}

fn why(c: &Candidate, target: Tick) -> String {
    let mut out = vec![format!("{:.1} s for a {:.0} s target", secs(c.end - c.start), secs(target))];
    if c.parts.boundaries >= REASON_AT {
        out.push("starts and ends at a sentence with a pause".into());
    }
    if c.parts.flow >= REASON_AT {
        out.push("few pauses".into());
    }
    if c.parts.energy.is_some_and(|e| e >= REASON_AT) {
        out.push("louder than most of the clip".into());
    }
    if !c.hits.is_empty() {
        out.push(format!("keywords: {}", c.hits.join(", ")));
    }
    out.join("; ")
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn text_of(words: &[SeqWord], c: &Candidate) -> String {
    let all = words.get(c.from..=c.to).unwrap_or_default().iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    if all.chars().count() <= MAX_TEXT_CHARS {
        return all;
    }
    let mut t: String = all.chars().take(MAX_TEXT_CHARS - 1).collect();
    t.push('…');
    t
}

/// A candidate as `quickClip.suggestClips` lists it (frame-snapped outwards to the sequence's
/// frames, as `transcript.select` does).
fn candidate_json(words: &[SeqWord], c: &Candidate, rank: usize, target: Tick, rate: FrameRate) -> Value {
    let r = tx::word_range(words, c.from, c.to, rate).unwrap_or_else(|| TimeRange::from_bounds(c.start, c.end));
    json!({
        "rank": rank,
        "from": c.from,
        "to": c.to,
        "start": r.start.0,
        "end": r.end().0,
        "duration": r.duration.0,
        "score": c.score,
        "parts": {
            "length": round3(c.parts.length),
            "boundaries": round3(c.parts.boundaries),
            "flow": round3(c.parts.flow),
            "energy": c.parts.energy.map(round3),
            "keywords": c.parts.keywords.map(round3),
        },
        "keywordHits": c.hits,
        "reasons": reasons(&c.parts),
        "why": why(c, target),
        "text": text_of(words, c),
    })
}

/// Each word's sound level (dBFS, the mean of its 10 ms frames), read from the clips it is heard
/// through; `None` when any of that sound cannot be read (offline, speed-changed, too long), so
/// the energy part is left out for every candidate alike.
fn word_levels(s: &Session, seq: ItemId, words: &[SeqWord]) -> Option<Vec<f32>> {
    let q = s.project.sequence(seq)?;
    let sr = i64::from(cfa4_speech::SAMPLE_RATE);
    let frame = cfa4_speech::vad::FRAME_SAMPLES;
    let mut clips: Vec<ClipId> = words.iter().map(|w| w.clip).collect();
    clips.sort();
    clips.dedup();
    let mut total = 0i64;
    let mut reads = Vec::with_capacity(clips.len());
    for c in &clips {
        let (_, it) = q.find_item(*c)?;
        if it.speed != 1.0 || it.reverse {
            return None;
        }
        let n = it.duration.to_units_floor(sr).max(0);
        total = total.saturating_add(n);
        reads.push((*c, it.item, it.audio_stream, it.source_in.to_units_floor(sr), n as usize, it.start));
    }
    if total > MAX_ENERGY_SECONDS.saturating_mul(sr) {
        return None;
    }
    let provider = s.media.provider(s.project.clone(), s.services.clone());
    let chunk = CHUNK_SECONDS * sr as usize / frame * frame;
    let mut db: HashMap<ClipId, (Tick, Vec<f32>)> = HashMap::new();
    for (c, item, stream, m0, n, start) in reads {
        let src = provider.source(item)?;
        let mut frames = Vec::with_capacity(n / frame + 1);
        let mut at = 0usize;
        while at < n {
            let k = chunk.min(n - at);
            let buf = src.audio_stream(stream, m0.saturating_add(at as i64), k, cfa4_speech::SAMPLE_RATE).ok()?;
            let chans = buf.channels.len().max(1) as f32;
            let mut mono = vec![0.0f32; k];
            for ch in &buf.channels {
                for (m, v) in mono.iter_mut().zip(ch) {
                    *m += *v / chans;
                }
            }
            frames.extend(cfa4_speech::vad::frame_db(&mono));
            at += k;
        }
        db.insert(c, (start, frames));
    }
    let per_frame = Tick(TICKS_PER_SECOND / 100);
    let mut out = Vec::with_capacity(words.len());
    for w in words {
        let (start, frames) = db.get(&w.clip)?;
        let a = ((w.start - *start).0 / per_frame.0.max(1)).max(0) as usize;
        let b = ((w.end - *start).0 / per_frame.0.max(1)).max(0) as usize;
        let slice = frames.get(a.min(frames.len())..b.max(a + 1).min(frames.len())).unwrap_or_default();
        if slice.is_empty() {
            out.push(frames.last().copied().unwrap_or(-90.0).max(-90.0));
            continue;
        }
        let mean = slice.iter().map(|v| v.max(-90.0)).sum::<f32>() / slice.len() as f32;
        out.push(mean);
    }
    Some(out)
}

fn options(p: &Value) -> Result<Options> {
    let length = match p.get("length") {
        None | Some(Value::Null) => LENGTHS[0],
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (MIN_LENGTH..=MAX_LENGTH).contains(n))
            .ok_or_else(|| bad(CMD, format!("`length` must be whole seconds from {MIN_LENGTH} to {MAX_LENGTH} (15, 30 or 60 …)")))?,
    };
    let count = match p.get("count") {
        None | Some(Value::Null) => DEFAULT_COUNT,
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| (1..=MAX_COUNT).contains(n))
            .ok_or_else(|| bad(CMD, format!("`count` must be from 1 to {MAX_COUNT}")))?,
    };
    let keywords: Vec<String> = match p.get("keywords") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => {
            if a.len() > MAX_KEYWORDS {
                return Err(bad(CMD, format!("at most {MAX_KEYWORDS} keywords")));
            }
            let mut out: Vec<String> = Vec::new();
            for k in a {
                let k = k.as_str().ok_or_else(|| bad(CMD, "`keywords` must be a list of words"))?;
                if k.chars().count() > MAX_KEYWORD_CHARS {
                    return Err(bad(CMD, format!("a keyword is at most {MAX_KEYWORD_CHARS} characters")));
                }
                // a keyword of several words counts each of them
                for w in k.split_whitespace().map(cfa4_project::transcript::normalize_word).filter(|w| !w.is_empty()) {
                    if !out.contains(&w) {
                        out.push(w);
                    }
                }
            }
            out.truncate(MAX_KEYWORDS);
            out
        }
        Some(_) => return Err(bad(CMD, "`keywords` must be a list of words")),
    };
    Ok(Options { target: Tick::from_seconds_f64(f64::from(length)), keywords, count })
}

/// The quick clip and its transcript words (refused when there is no quick clip, no transcript or
/// a hostile number of words).
fn quick_words(s: &Session, cmd: &str) -> Result<(ItemId, Vec<SeqWord>)> {
    let seq = marked(s).ok_or_else(|| bad(cmd, "there is no quick clip yet: open media in the quick mode first"))?;
    let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let words = tx::sequence_words(q, &s.project.transcripts);
    if words.is_empty() {
        return Err(EngineError::Other("the quick clip has no transcript yet: transcribe it first (transcript.generate, or Make Captions)".into()));
    }
    if words.len() > MAX_WORDS {
        return Err(EngineError::Other(format!("the transcript has {} words; at most {MAX_WORDS} can be searched for clips", words.len())));
    }
    Ok((seq, words))
}

fn suggest_clips(s: &mut Session, p: &Value) -> Result<Value> {
    let o = options(p)?;
    let (seq, words) = quick_words(s, CMD)?;
    let levels = word_levels(s, seq, &words);
    let rate = s.project.sequence(seq).map(|q| q.frame_rate()).ok_or(EngineError::NoSequence)?;
    let found = suggest(&words, levels.as_deref(), &o);
    let list: Vec<Value> = found.iter().enumerate().map(|(i, c)| candidate_json(&words, c, i + 1, o.target, rate)).collect();
    Ok(json!({
        "sequence": seq.0,
        "length": o.target.0,
        "keywords": o.keywords,
        "energy": levels.is_some(),
        "words": words.len(),
        "suggestions": list,
    }))
}

fn tick_p(p: &Value, k: &str) -> Result<Tick> {
    p.get(k).and_then(Value::as_i64).map(Tick).ok_or_else(|| bad(APPLY_CMD, format!("need `{k}`: the suggestion's {k} (ticks)")))
}

fn apply_suggestion(s: &mut Session, p: &Value) -> Result<Value> {
    let (start, end) = (tick_p(p, "start")?, tick_p(p, "end")?);
    if start < Tick::ZERO || end <= start {
        return Err(bad(APPLY_CMD, "the suggestion must be a stretch inside the quick clip (0 ≤ start < end ≤ its length)"));
    }
    let seq = marked(s).ok_or_else(|| bad(APPLY_CMD, "there is no quick clip yet"))?;
    let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let (rate, duration) = (q.frame_rate(), q.duration());
    // frame-snapped outwards, as the suggestion was listed
    let snapped = rate.snap(end);
    let end = if snapped < end { snapped + rate.frame_duration() } else { snapped }.min(duration);
    let start = rate.snap(start);
    if start < Tick::ZERO || end <= start {
        return Err(bad(APPLY_CMD, "the suggestion must be a stretch inside the quick clip (0 ≤ start < end ≤ its length)"));
    }
    s.edit_group("Use Clip Suggestion", |s| {
        if s.state.active_sequence != Some(seq) {
            s.execute("sequence.open", json!({"item": seq.0}))?;
        }
        s.edit_sequence("Use Clip Suggestion", |q, ctx, _| {
            let ranges = vec![TimeRange::from_bounds(Tick::ZERO, start), TimeRange::from_bounds(end, q.duration().max(end))];
            tx::ripple_delete_ranges(q, ranges, ctx);
            q.mark_in = None;
            q.mark_out = None;
            Ok(())
        })?;
        // the kept stretch is the quick clip now: another aspect is reframed from it, not from the
        // whole original it was once reframed from
        s.edit("Use Clip Suggestion", |pr, _| {
            if let Some(it) = pr.item_mut(seq) {
                it.metadata.remove(crate::social::REFRAMED_FROM);
            }
            Ok(())
        })
    })?;
    s.set_playhead(Tick::ZERO);
    let mut out = crate::quick_clip::state_json(s);
    out["kept"] = json!({"start": start.0, "end": end.0});
    Ok(out)
}

fn has_quick_clip(s: &Session) -> std::result::Result<(), String> {
    if marked(s).is_some() { Ok(()) } else { Err("there is no quick clip yet".into()) }
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: CMD,
            label: "Suggest Quick Clips",
            menu: &[],
            shortcut: None,
            params: r#"{"length":n=30,"keywords":[str]?,"count":n=5}"#,
            enabled: has_quick_clip,
            run: suggest_clips,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: APPLY_CMD,
            label: "Use Clip Suggestion",
            menu: &[],
            shortcut: None,
            params: r#"{"start":ticks,"end":ticks}"#,
            enabled: has_quick_clip,
            run: apply_suggestion,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
