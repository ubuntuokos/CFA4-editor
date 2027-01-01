//! Quick Clip captions step (CFA4-CFA3-CREATIVE-001 0.4 §3, F2): transcribe the quick clip and
//! turn its speech into captions that are readable on a phone, with one button.
//!
//! | Command | What it does |
//! |---|---|
//! | `quickClip.captions` | transcribes the quick clip's sound that has no transcript yet (`transcript.generate`), makes captions of it (`transcript.createCaptions`) with the rules of a style, styles the new caption track and replaces the captions an earlier run made; one undo step |
//! | `quickClip.captionStyle` | gives the quick clip's captions another style (one undo step); the captions themselves are edited with the existing `captions.*` commands |
//!
//! The styles ([`STYLES`]) are made of the caption track's existing style fields only (size,
//! colour, outline, background box, anchor, margin): no new field and no change of the `.fcproj`
//! format. Their geometry follows the frame: in a vertical frame the captions sit above the
//! bottom inset every platform covers ([`social::strictest_safe_rect`]), and the size is chosen so
//! that a full line of the style's characters fits the safe width.
//!
//! The quick mode remembers which caption track is its own in the sequence's item metadata
//! ([`CAPTIONS_KEY`] = track id, [`STYLE_KEY`] = style), as it marks the quick clip itself; a track
//! the user made in the full editor is never replaced. Speech-to-text needs a speech model: when
//! the build has none or none is installed, the command fails and nothing changes (the window asks
//! for the model's licence and download first, as Transcribe does; G19).

use cfa4_edit::transcript as tx;
use cfa4_project::{CaptionAlign, CaptionAnchor, CaptionStyle, ClipId, ItemId, Sequence, TrackId};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, str_p};
use crate::quick_clip::marked;
use crate::social;
use crate::{EngineError, Result, Session};

const CMD: &str = "quickClip.captions";
const STYLE_CMD: &str = "quickClip.captionStyle";
/// Item metadata of the quick clip's sequence: the id of the caption track the quick mode made.
pub const CAPTIONS_KEY: &str = "CFA4 Quick Clip Captions";
/// Item metadata of the quick clip's sequence: the style of that track (one of [`STYLES`]).
pub const STYLE_KEY: &str = "CFA4 Quick Clip Caption Style";
/// The caption styles of the quick mode, the default first.
pub const STYLES: [&str; 3] = ["bold", "boxed", "yellow"];
/// The name of the caption track the quick mode makes.
pub const TRACK_NAME: &str = "Quick Clip Captions";
/// At most this many captions are listed in `quickClip.state` (a hostile project may hold more).
const MAX_LISTED: usize = 2_000;
/// A character of the caption font is at most this wide, as a fraction of the font size (a
/// conservative figure for a bold sans; the size rule uses it so a full line fits).
const CHAR_WIDTH: f64 = 0.6;
/// The gap between the captions and the covered bottom of a vertical frame, as a fraction of the
/// frame height.
const ZONE_GAP: f64 = 0.02;
/// The bottom margin in a frame that is not vertical (no platform buttons over it).
const LANDSCAPE_MARGIN: f32 = 0.06;
/// The share of a frame's width captions may use when the frame is not vertical.
const LANDSCAPE_WIDTH: f64 = 0.9;

/// What a style is: the caption rules and the look.
struct Preset {
    max_chars: usize,
    lines: usize,
    /// The largest font size (pixels at 1080 lines) the style uses when the line fits anyway.
    max_size: f32,
    color: [u8; 4],
    outline: f32,
    background: bool,
}

fn preset(style: &str) -> Option<Preset> {
    let p = match style {
        // white, thick dark outline, no box: the usual short-video look
        "bold" => Preset { max_chars: 16, lines: 2, max_size: 72.0, color: [255, 255, 255, 255], outline: 5.0, background: false },
        // white on a dark box: readable on any picture, a few more characters per line
        "boxed" => Preset { max_chars: 18, lines: 2, max_size: 60.0, color: [255, 255, 255, 255], outline: 0.0, background: true },
        // yellow, thick dark outline
        "yellow" => Preset { max_chars: 16, lines: 2, max_size: 72.0, color: [255, 230, 0, 255], outline: 5.0, background: false },
        _ => return None,
    };
    Some(p)
}

fn style_p(p: &Value, cmd: &str, default: Option<&'static str>) -> Result<&'static str> {
    match p.get("style") {
        None | Some(Value::Null) => default.ok_or_else(|| bad(cmd, "need `style`: bold, boxed or yellow")),
        Some(v) => {
            let name = v.as_str().ok_or_else(|| bad(cmd, "`style` must be a string: bold, boxed or yellow"))?;
            STYLES.iter().copied().find(|s| *s == name).ok_or_else(|| bad(cmd, format!("unknown style `{name}`; use bold, boxed or yellow")))
        }
    }
}

/// The caption track style of `style` for a `w` × `h` frame (pixels as displayed).
pub fn style_for(style: &str, w: u32, h: u32) -> Option<CaptionStyle> {
    let p = preset(style)?;
    let (wf, hf) = (f64::from(w.max(2)), f64::from(h.max(2)));
    let (safe_width, margin) = if h > w {
        let r = social::strictest_safe_rect(wf, hf);
        let covered_bottom = (hf - r[3]) / hf;
        ((r[2] - r[0]).max(1.0), (covered_bottom + ZONE_GAP) as f32)
    } else {
        (wf * LANDSCAPE_WIDTH, LANDSCAPE_MARGIN)
    };
    // the size is in pixels at 1080 lines and scales with the frame height
    let fits = safe_width * 1080.0 / (p.max_chars as f64 * CHAR_WIDTH * hf);
    let size = if fits.is_finite() { (fits as f32).min(p.max_size) } else { p.max_size };
    Some(CaptionStyle {
        size: size.clamp(16.0, 400.0),
        color: p.color,
        background: p.background,
        outline: p.outline,
        outline_color: [0, 0, 0, 255],
        align: CaptionAlign::Center,
        anchor: CaptionAnchor::Bottom,
        margin: margin.clamp(0.0, 0.45),
        ..CaptionStyle::default()
    })
}

/// The quick clip's own caption track: the one its metadata names, when the sequence still has it.
pub fn own_track(s: &Session, seq: ItemId) -> Option<TrackId> {
    let id = s.project.item(seq)?.metadata.get(CAPTIONS_KEY)?.parse::<u64>().ok().map(TrackId)?;
    s.project.sequence(seq)?.caption_tracks.iter().any(|t| t.id == id).then_some(id)
}

pub(crate) fn own_style(s: &Session, seq: ItemId) -> &'static str {
    let name = s.project.item(seq).and_then(|i| i.metadata.get(STYLE_KEY));
    STYLES.iter().copied().find(|st| name.is_some_and(|n| n == st)).unwrap_or(STYLES[0])
}

/// The quick clip, opened in the Timeline (the transcript and caption commands work on the open
/// sequence).
fn quick_seq(s: &mut Session, cmd: &str) -> Result<ItemId> {
    let seq = marked(s).ok_or_else(|| bad(cmd, "there is no quick clip yet: open media in the quick mode first"))?;
    if s.state.active_sequence != Some(seq) {
        s.execute("sequence.open", json!({"item": seq.0}))?;
    }
    Ok(seq)
}

/// The frame of a sequence as displayed.
fn frame(q: &Sequence) -> (u32, u32) {
    (social::display_width(q), q.settings.height)
}

/// The media of the quick clip's enabled sound clips that has no transcript yet (all of it with
/// `again`).
pub(crate) fn untranscribed(s: &Session, seq: ItemId, again: bool) -> Vec<u64> {
    let Some(q) = s.project.sequence(seq) else { return Vec::new() };
    let mut out: Vec<u64> = Vec::new();
    for it in q.audio_tracks.iter().flat_map(|t| t.items.iter()).filter(|it| it.enabled) {
        if (again || !s.project.transcripts.contains_key(&it.item)) && !out.contains(&it.item.0) {
            out.push(it.item.0);
        }
    }
    out
}

/// Put `style` on the caption track `tid` of `seq` and remember both (one edit).
fn apply_style(s: &mut Session, seq: ItemId, tid: TrackId, style: &'static str, label: &str, cmd: &str) -> Result<()> {
    let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let (w, h) = frame(q);
    let look = style_for(style, w, h).ok_or_else(|| bad(cmd, format!("unknown style `{style}`")))?;
    s.edit(label, |pr, _| {
        let t = pr.sequence_mut(seq).and_then(|q| q.caption_track_mut(tid)).ok_or_else(|| bad(cmd, "the quick clip's caption track is gone"))?;
        t.style = look;
        let it = pr.item_mut(seq).ok_or(EngineError::NoSequence)?;
        it.metadata.insert(CAPTIONS_KEY.into(), tid.0.to_string());
        it.metadata.insert(STYLE_KEY.into(), style.into());
        Ok(())
    })
}

fn captions(s: &mut Session, p: &Value) -> Result<Value> {
    let style = style_p(p, CMD, Some(STYLES[0]))?;
    let again = bool_p(p, "retranscribe").unwrap_or(false);
    let rules = preset(style).ok_or_else(|| bad(CMD, "unknown style"))?;
    let mut generate = json!({});
    for key in ["model", "language"] {
        if let Some(v) = str_p(p, key) {
            generate[key] = json!(v);
        }
    }
    let (track, count, transcribed) = s.edit_group("Quick Clip Captions", |s| {
        let seq = quick_seq(s, CMD)?;
        let items = untranscribed(s, seq, again);
        if !items.is_empty() {
            crate::transcript::can_transcribe(s).map_err(EngineError::Other)?;
            generate["items"] = json!(items);
            s.execute("transcript.generate", generate)?;
        }
        let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
        if tx::sequence_words(q, &s.project.transcripts).is_empty() {
            return Err(EngineError::Other("no speech was found in the quick clip, so there is nothing to caption".into()));
        }
        // the captions an earlier run made are replaced, never a track the user made
        if let Some(old) = own_track(s, seq) {
            s.execute("captions.deleteTrack", json!({"track": old.0}))?;
        }
        let r = s.execute("transcript.createCaptions", json!({"maxChars": rules.max_chars, "lines": rules.lines, "name": TRACK_NAME}))?;
        let tid = r["track"].as_u64().map(TrackId).ok_or_else(|| EngineError::Other("no caption track was made".into()))?;
        apply_style(s, seq, tid, style, "Quick Clip Captions", CMD)?;
        Ok((tid, r["captions"].as_u64().unwrap_or(0), items.len()))
    })?;
    Ok(json!({"track": track.0, "captions": count, "style": style, "transcribed": transcribed}))
}

/// Words spread over `[start, end)` in proportion to their length, so caption blocks can be laid
/// out for a text that has no word times of its own (Quick Dub's spoken text, F4).
fn spread_words(text: &str, start: Tick, end: Tick, out: &mut Vec<tx::SeqWord>) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let weight = |w: &str| w.chars().count().saturating_add(1) as i64;
    let total: i64 = words.iter().map(|w| weight(w)).sum();
    let span = (end - start).max(Tick::ZERO);
    if total <= 0 || span <= Tick::ZERO {
        return;
    }
    let mut done: i64 = 0;
    for w in words {
        let at = |n: i64| start + Tick((i128::from(span.0) * i128::from(n) / i128::from(total)) as i64);
        let a = at(done);
        done = done.saturating_add(weight(w));
        let index = out.len();
        out.push(tx::SeqWord {
            text: w.to_string(),
            start: a,
            end: at(done),
            clip: ClipId(0),
            item: ItemId(0),
            index,
            track: 0,
            speaker: None,
            confidence: 1.0,
        });
    }
}

/// Replace the quick mode's caption track with captions of `texts` (`(start, end, text)` in time
/// order), laid out by the rules of its current style and styled the same way; a track the user
/// made is never touched. Used by Quick Dub (F4) for the dubbed text. Returns the track and the
/// number of captions.
pub(crate) fn replace_with_texts(s: &mut Session, seq: ItemId, texts: &[(Tick, Tick, String)], label: &str, cmd: &str) -> Result<(TrackId, usize)> {
    let style = own_style(s, seq);
    let rules = preset(style).ok_or_else(|| bad(cmd, "unknown style"))?;
    let caption_rules = tx::CaptionRules { max_chars: rules.max_chars, lines: rules.lines, ..Default::default() };
    let rate = s.sequence_rate();
    // each text is laid out on its own, so a caption never runs across two of them
    let mut blocks = Vec::new();
    for (a, b, t) in texts {
        let mut words = Vec::new();
        spread_words(t, *a, *b, &mut words);
        blocks.extend(tx::caption_blocks(&words, &caption_rules, rate));
    }
    if let Some(old) = own_track(s, seq) {
        s.execute("captions.deleteTrack", json!({"track": old.0}))?;
    }
    let n = blocks.len();
    let tid = s.edit_sequence(label, |q, ctx, st| {
        let tid = TrackId(ctx.alloc());
        let mut t = cfa4_project::CaptionTrack::new(tid, TRACK_NAME.to_string(), Default::default());
        // the words are spread evenly over the text, not measured: no word times
        t.captions = tx::blocks_to_captions(&blocks, &[], ctx);
        q.caption_tracks.insert(0, t);
        st.caption_selection.clear();
        Ok(tid)
    })?;
    apply_style(s, seq, tid, style, label, cmd)?;
    Ok((tid, n))
}

fn caption_style(s: &mut Session, p: &Value) -> Result<Value> {
    let style = style_p(p, STYLE_CMD, None)?;
    let seq = marked(s).ok_or_else(|| bad(STYLE_CMD, "there is no quick clip yet"))?;
    let tid = own_track(s, seq).ok_or_else(|| bad(STYLE_CMD, "the quick clip has no captions yet: make them first (quickClip.captions)"))?;
    apply_style(s, seq, tid, style, "Quick Clip Caption Style", STYLE_CMD)?;
    Ok(json!({"track": tid.0, "style": style}))
}

/// The `captions` entry of `quickClip.state`: the quick mode's caption track, its style and its
/// captions in time order (null when there is none).
pub fn captions_json(s: &Session, seq: ItemId, q: &Sequence) -> Value {
    let Some(tid) = own_track(s, seq) else { return Value::Null };
    let Some(t) = q.caption_tracks.iter().find(|t| t.id == tid) else { return Value::Null };
    let mut list: Vec<&cfa4_project::Caption> = t.captions.iter().collect();
    list.sort_by_key(|c| (c.start, c.id.0));
    let items: Vec<Value> =
        list.iter().take(MAX_LISTED).map(|c| json!({"caption": c.id.0, "start": c.start.0, "duration": c.duration.0, "text": c.text})).collect();
    json!({"track": tid.0, "style": own_style(s, seq), "count": t.captions.len(), "items": items})
}

fn has_own_captions(s: &Session) -> std::result::Result<(), String> {
    match marked(s) {
        Some(seq) if own_track(s, seq).is_some() => Ok(()),
        Some(_) => Err("the quick clip has no captions yet".into()),
        None => Err("there is no quick clip yet".into()),
    }
}

fn has_quick_clip(s: &Session) -> std::result::Result<(), String> {
    if marked(s).is_some() { Ok(()) } else { Err("there is no quick clip yet".into()) }
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: CMD,
            label: "Make Quick Clip Captions",
            menu: &[],
            shortcut: None,
            params: r#"{"style":"bold|boxed|yellow"="bold","retranscribe":bool=false,"model":str?,"language":str?}"#,
            enabled: has_quick_clip,
            run: captions,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: STYLE_CMD,
            label: "Quick Clip Caption Style",
            menu: &[],
            shortcut: None,
            params: r#"{"style":"bold|boxed|yellow"}"#,
            enabled: has_own_captions,
            run: caption_style,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
