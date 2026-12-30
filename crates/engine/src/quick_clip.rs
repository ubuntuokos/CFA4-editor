//! Quick Clip (CFA4-CFA3-CREATIVE-001 0.4 §2, F1): a short vertical video in one window, without
//! the full editor, and one step to the full editor and back.
//!
//! | Command | What it does |
//! |---|---|
//! | `quickClip.open` | makes a sequence the quick clip (the marked one, the active one, or a new empty 1080 × 1920 one) and enters quick mode; with `aspect`, switches to that aspect |
//! | `quickClip.newFromMedia` | imports files, puts them back to back in a sequence and makes it the quick clip at the asked aspect (9:16 by default) |
//! | `quickClip.openInEditor` | leaves quick mode: the same sequence stays open in the full editor's Timeline |
//! | `quickClip.state` | the quick clip as the quick-mode window shows it (serde, read through the control channel) |
//! | `quickClip.fitToClip` | fits a narration to a clip's length (F4, [`crate::quick_clip_fit`]) |
//! | `quickClip.captions`, `quickClip.captionStyle` | the captions step: transcribe and caption in a phone-readable style (F2, [`crate::quick_clip_captions`]) |
//! | `quickClip.reframeSubject`, `quickClip.splitScreen`, `face.model`, `face.downloadModel` | face-framed Auto Reframe (YuNet) and the split-screen layout (F2, [`crate::quick_clip_reframe`]) |
//! | `quickClip.suggestClips`, `quickClip.applySuggestion` | candidate stretches for a short video from the transcript, and keeping one of them (F3, [`crate::quick_clip_suggest`]) |
//! | `quickClip.templateFromReference`, `quickClip.replaceShot` | a reference video's shots and beats as an editable skeleton, and the user's own picture in a shot (F3, [`crate::quick_clip_template`]) |
//! | `quickClip.dub` | the quick clip's speech spoken again by a narration voice, sentence by sentence, optionally translated (F4, [`crate::quick_clip_dub`]) |
//! | `quickClip.reveal`, `quickClip.sticker` | text reveals started on the beat, and text stickers on a rounded badge (F2, [`crate::quick_clip_reveal`]) |
//! | `quickClip.variants` | one sequence per row of a variant table (hook, call to action, narrator, language, aspect), each queued for export (F5, [`crate::quick_clip_variants`]) |
//!
//! There is no own file format: the quick clip is an ordinary sequence of the `.fcproj`, and the
//! only thing stored is a marker in that sequence's item metadata ([`QUICK_CLIP_KEY`]). At most one
//! sequence carries it. Aspects reuse Auto Reframe Sequence (`crate::social`): another aspect is a
//! reframed copy of the original sequence, made once and reused.

use cfa4_project::{ItemId, ItemKind};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, item_p, str_p};
use crate::social;
use crate::{EngineError, Result, Session};

/// Item metadata of the sequence that is the quick clip (value [`MARKED`]).
pub const QUICK_CLIP_KEY: &str = "CFA4 Quick Clip";
const MARKED: &str = "1";
/// The frame of a new, empty quick clip (VISION 7, plan 0.4 §2/1).
pub const NEW_WIDTH: u32 = 1080;
pub const NEW_HEIGHT: u32 = 1920;
/// The step list on the right of the quick-mode window, in order, and whether it is live.
/// The audio step is live since F4's Fit-to-Clip (`quickClip.fitToClip`), the captions step since
/// F2 (`quickClip.captions`).
pub const STEPS: [(&str, bool); 4] = [("trim", true), ("captions", true), ("audio", true), ("export", true)];
/// The aspects the quick mode offers, the default first.
pub const QUICK_ASPECTS: [&str; 4] = ["9:16", "1:1", "4:5", "16:9"];
/// At most this many files are imported by one `quickClip.newFromMedia` (hostile callers).
const MAX_PATHS: usize = 256;

/// The sequence marked as the quick clip (the lowest id if a hand-edited project marks several).
pub fn marked(s: &Session) -> Option<ItemId> {
    s.project.sequences().filter(|i| i.metadata.get(QUICK_CLIP_KEY).map(String::as_str) == Some(MARKED)).map(|i| i.id).min()
}

/// Make `seq` the only marked sequence (one undoable edit; nothing when it already is).
fn mark(s: &mut Session, seq: ItemId) -> Result<()> {
    let others: Vec<ItemId> = s.project.sequences().filter(|i| i.id != seq && i.metadata.contains_key(QUICK_CLIP_KEY)).map(|i| i.id).collect();
    let already = s.project.item(seq).is_some_and(|i| i.metadata.get(QUICK_CLIP_KEY).map(String::as_str) == Some(MARKED));
    if already && others.is_empty() {
        return Ok(());
    }
    s.edit("Quick Clip", |pr, _| {
        for id in &others {
            if let Some(it) = pr.item_mut(*id) {
                it.metadata.remove(QUICK_CLIP_KEY);
            }
        }
        let it = pr.item_mut(seq).ok_or_else(|| bad("quickClip.open", "no such sequence"))?;
        it.metadata.insert(QUICK_CLIP_KEY.into(), MARKED.into());
        Ok(())
    })
}

/// The aspect name (`9:16` …) of a sequence's frame as displayed, if it is one of [`ASPECTS`].
fn aspect_of_seq(s: &Session, seq: ItemId) -> Option<&'static str> {
    let q = s.project.sequence(seq)?;
    social::aspect_of(social::display_width(q), q.settings.height)
}

/// The sequence the quick clip at `aspect` is, starting from `seq`: `seq` itself when it already
/// has that aspect, else the original it was reframed from (when that has it), else the reframed
/// copy of the original an earlier switch made, else a new reframed copy (one undo step).
fn at_aspect(s: &mut Session, seq: ItemId, aspect: (&'static str, u32, u32), cmd: &str) -> Result<ItemId> {
    if aspect_of_seq(s, seq) == Some(aspect.0) {
        return Ok(seq);
    }
    // always reframe from the original: a 9:16 copy reframed again to 16:9 would have lost the sides
    let original = s
        .project
        .item(seq)
        .and_then(|i| i.metadata.get(social::REFRAMED_FROM))
        .and_then(|v| v.parse::<u64>().ok())
        .map(ItemId)
        .filter(|o| s.project.sequence(*o).is_some())
        .unwrap_or(seq);
    if aspect_of_seq(s, original) == Some(aspect.0) {
        return Ok(original);
    }
    if let Some(copy) = social::reframed_copy(s, original, aspect.0) {
        return Ok(copy);
    }
    social::reframe_sequence(s, original, aspect, None).map_err(|e| bad(cmd, e.to_string()))
}

fn aspect_param(p: &Value, cmd: &str) -> Result<Option<(&'static str, u32, u32)>> {
    match p.get("aspect") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let a = v.as_str().ok_or_else(|| bad(cmd, "`aspect` must be a string (9:16, 1:1, 4:5 or 16:9)"))?;
            social::aspect_p(a).map(Some).ok_or_else(|| bad(cmd, format!("unknown aspect `{a}`; use 9:16, 1:1, 4:5 or 16:9")))
        }
    }
}

/// Enter quick mode on `seq`: open it in the Timeline and remember the mode.
fn enter(s: &mut Session, seq: ItemId) -> Result<Value> {
    s.execute("sequence.open", json!({"item": seq.0}))?;
    s.state.quick_clip = true;
    Ok(state_json(s))
}

fn open(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "quickClip.open";
    let aspect = aspect_param(p, CMD)?;
    let asked = match p.get("sequence") {
        None | Some(Value::Null) => None,
        Some(_) => {
            let id = item_p(p, "sequence").ok_or_else(|| bad(CMD, "`sequence` must be a sequence id"))?;
            s.project.sequence(id).ok_or_else(|| bad(CMD, "no such sequence"))?;
            Some(id)
        }
    };
    let create = bool_p(p, "create").unwrap_or(true);
    let seq = s.edit_group("Quick Clip", |s| {
        let found = asked.or_else(|| marked(s)).or(s.state.active_sequence.filter(|a| s.project.sequence(*a).is_some()));
        let seq = match found {
            Some(seq) => seq,
            None if create => {
                let (w, h) = aspect.map_or((NEW_WIDTH, NEW_HEIGHT), |(_, aw, ah)| social::reframed_size(NEW_WIDTH, NEW_HEIGHT, aw, ah));
                let r = s.execute("file.newSequence", json!({"name": "Quick Clip", "width": w, "height": h}))?;
                r["sequence"].as_u64().map(ItemId).ok_or(EngineError::NoSequence)?
            }
            None => return Err(EngineError::NoSequence),
        };
        let seq = match aspect {
            Some(a) => at_aspect(s, seq, a, CMD)?,
            None => seq,
        };
        mark(s, seq)?;
        Ok(seq)
    })?;
    enter(s, seq)
}

fn new_from_media(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "quickClip.newFromMedia";
    let paths: Vec<String> = match p.get("paths") {
        Some(Value::Array(a)) => {
            a.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(|| bad(CMD, "`paths` must be a list of file paths"))).collect::<Result<_>>()?
        }
        Some(_) => return Err(bad(CMD, "`paths` must be a list of file paths")),
        None => return Err(bad(CMD, "need `paths`: the media files of the quick clip")),
    };
    if paths.is_empty() {
        return Err(bad(CMD, "need `paths`: the media files of the quick clip"));
    }
    if paths.len() > MAX_PATHS {
        return Err(bad(CMD, format!("at most {MAX_PATHS} files at a time")));
    }
    let aspect = aspect_param(p, CMD)?.or_else(|| social::aspect_p(QUICK_ASPECTS[0])).ok_or_else(|| bad(CMD, "no default aspect"))?;
    let name = str_p(p, "name").map(str::to_string);
    let (seq, errors) = s.edit_group("Quick Clip From Media", |s| {
        let r = s.execute("file.import", json!({"paths": paths}))?;
        let errors = r.get("errors").cloned().unwrap_or_else(|| json!([]));
        // only media go on the timeline (a DCP or AS-02 package imports as sequences: not a clip)
        let items: Vec<u64> = r["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .filter(|i| s.project.item(ItemId(*i)).is_some_and(|it| matches!(it.kind, ItemKind::Media(_))))
            .collect();
        if items.is_empty() {
            let why = errors.as_array().map(|e| e.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; ")).unwrap_or_default();
            return Err(EngineError::Other(if why.is_empty() { "none of the files is a picture or sound file the quick mode can use".into() } else { why }));
        }
        let first = items.first().and_then(|i| s.project.item(ItemId(*i))).map(|i| i.name.clone()).unwrap_or_else(|| "Quick Clip".into());
        let r = s.execute("file.newSequence", json!({"name": name.clone().unwrap_or(first), "fromItems": items}))?;
        let seq = r["sequence"].as_u64().map(ItemId).ok_or(EngineError::NoSequence)?;
        let seq = at_aspect(s, seq, aspect, CMD)?;
        mark(s, seq)?;
        Ok((seq, errors))
    })?;
    let mut out = enter(s, seq)?;
    out["importErrors"] = errors;
    Ok(out)
}

fn open_in_editor(s: &mut Session, _p: &Value) -> Result<Value> {
    let seq = marked(s).or(s.state.active_sequence).ok_or(EngineError::NoSequence)?;
    s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    s.execute("sequence.open", json!({"item": seq.0}))?;
    s.state.quick_clip = false;
    Ok(json!({"sequence": seq.0, "mode": "editor"}))
}

fn has_quick_clip(s: &Session) -> std::result::Result<(), String> {
    if marked(s).is_some() || s.state.active_sequence.is_some() { Ok(()) } else { Err("no sequence is open".into()) }
}

/// The quick clip as the quick-mode window shows it: its frame, aspect, length, the clips of its
/// first video track in order, and the step list. `sequence` is null when there is none yet.
pub fn state_json(s: &Session) -> Value {
    let steps: Vec<Value> = STEPS.iter().map(|(id, on)| json!({"id": id, "enabled": on})).collect();
    let mode = if s.state.quick_clip { "quickClip" } else { "editor" };
    let Some((seq, q)) = marked(s).and_then(|id| s.project.sequence(id).map(|q| (id, q))) else {
        return json!({"mode": mode, "sequence": Value::Null, "steps": steps, "aspects": QUICK_ASPECTS});
    };
    let name = s.project.item(seq).map(|i| i.name.clone()).unwrap_or_default();
    let clips: Vec<Value> = q
        .video_tracks
        .first()
        .map(|t| {
            t.items
                .iter()
                .map(|i| {
                    let item_name = s.project.item(i.item).map(|x| x.name.clone()).unwrap_or_default();
                    json!({"clip": i.id.0, "item": i.item.0, "name": item_name, "start": i.start.0, "duration": i.duration.0})
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "mode": mode,
        "sequence": seq.0,
        "name": name,
        "width": q.settings.width,
        "height": q.settings.height,
        "aspect": social::aspect_of(social::display_width(q), q.settings.height),
        "fps": q.settings.frame_rate.as_f64(),
        "duration": q.duration().0,
        "clips": clips,
        "narrations": crate::quick_clip_fit::narrations_json(s, q),
        "captions": crate::quick_clip_captions::captions_json(s, seq, q),
        "captionStyles": crate::quick_clip_captions::STYLES,
        "reframeSubject": crate::quick_clip_reframe::subject_of(q),
        "untranscribed": crate::quick_clip_captions::untranscribed(s, seq, false),
        "suggestLengths": crate::quick_clip_suggest::LENGTHS,
        "template": crate::quick_clip_template::template_json(s, seq),
        "dub": crate::quick_clip_dub::dub_json(s, seq),
        "dubLanguages": crate::quick_clip_dub::translation_targets(s),
        "dubOriginal": crate::quick_clip_dub::ORIGINAL,
        "variants": crate::quick_clip_variants::variants_json(s, seq),
        "reveals": crate::quick_clip_reveal::REVEALS.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
        "stickerStyles": crate::quick_clip_reveal::STICKER_STYLES,
        "active": s.state.active_sequence == Some(seq),
        "steps": steps,
        "aspects": QUICK_ASPECTS,
    })
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "quickClip.open",
            label: "Open in Quick Clip",
            menu: &[],
            shortcut: None,
            params: r#"{"sequence":id?,"aspect":"9:16|1:1|4:5|16:9"?,"create":bool=true}"#,
            enabled: always,
            run: open,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "quickClip.newFromMedia",
            label: "New Quick Clip from Media…",
            menu: &[],
            shortcut: None,
            params: r#"{"paths":[str],"aspect":"9:16|1:1|4:5|16:9"="9:16","name":str?}"#,
            enabled: always,
            run: new_from_media,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "quickClip.openInEditor",
            label: "Open in Full Editor",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: has_quick_clip,
            run: open_in_editor,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "quickClip.state",
            label: "Quick Clip State",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: |s, _| Ok(state_json(s)),
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
    .into_iter()
    .chain(crate::quick_clip_fit::commands())
    .chain(crate::quick_clip_captions::commands())
    .chain(crate::quick_clip_reframe::commands())
    .chain(crate::quick_clip_suggest::commands())
    .chain(crate::quick_clip_template::commands())
    .chain(crate::quick_clip_dub::commands())
    .chain(crate::quick_clip_variants::commands())
    .chain(crate::quick_clip_reveal::commands())
    .collect()
}
