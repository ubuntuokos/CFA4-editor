//! Quick Clip template from a reference video (CFA4-CFA3-CREATIVE-001 0.4 §5a, F3): a loaded video's
//! shots, beats and speech become an editable skeleton in the quick mode.
//!
//! | Command | What it does |
//! |---|---|
//! | `quickClip.templateFromReference` | makes the reference video the quick clip, cut at its shot changes (Scene Edit Detection), with beat markers on its sound (Add Beat Markers); one undo step |
//! | `quickClip.replaceShot` | puts the user's own picture into one shot of the skeleton: the shot keeps its place and length, the reference's sound stays under it; one undo step |
//!
//! The skeleton is made of the existing commands only (`quickClip.newFromMedia`,
//! `clip.sceneEditDetection`, `markers.addBeats`, `clip.link`, `clip.replaceFromBin`), so it is an
//! ordinary sequence: the shots are clips, the beats are markers, and the reference's speech becomes
//! editable text with the Captions step (`quickClip.captions`). It keeps the reference's structure
//! (shot lengths, cut points, beats, words); it does not claim to rebuild the project the
//! reference was made in. The quick clip remembers that it is a template in its item metadata
//! ([`TEMPLATE_KEY`]).

use cfa4_project::{ClipId, ItemId, TrackKind};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, f64_p, str_p, u64_p};
use crate::quick_clip::marked;
use crate::{EngineError, Result, Session};

const CMD: &str = "quickClip.templateFromReference";
const SHOT_CMD: &str = "quickClip.replaceShot";
/// Item metadata of the quick clip's sequence when it was made from a reference video.
pub const TEMPLATE_KEY: &str = "CFA4 Quick Clip Template";
/// At most this many shots are listed in `quickClip.state` (a hostile project may hold more).
const MAX_LISTED: usize = 2_000;

/// The clips of the first video track of `seq`, in time order.
fn v1_clips(s: &Session, seq: ItemId) -> Vec<ClipId> {
    let Some(q) = s.project.sequence(seq) else { return Vec::new() };
    let Some(t) = q.video_tracks.iter().find(|t| t.kind == TrackKind::Video) else { return Vec::new() };
    let mut v: Vec<(cfa4_time::Tick, ClipId)> = t.items.iter().map(|i| (i.start, i.id)).collect();
    v.sort();
    v.into_iter().map(|(_, c)| c).collect()
}

/// The enabled sound clips of `seq` (the beats are looked for in each).
fn audio_clips(s: &Session, seq: ItemId) -> Vec<ClipId> {
    let Some(q) = s.project.sequence(seq) else { return Vec::new() };
    q.audio_tracks.iter().flat_map(|t| t.items.iter()).filter(|i| i.enabled && !i.reverse && i.speed > 0.0).map(|i| i.id).collect()
}

fn template_from_reference(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_p(p, "path").map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(CMD, "need `path`: the reference video"))?.to_string();
    let sensitivity = match p.get("sensitivity") {
        None | Some(Value::Null) => 50.0,
        Some(_) => {
            f64_p(p, "sensitivity").filter(|v| v.is_finite() && (0.0..=100.0).contains(v)).ok_or_else(|| bad(CMD, "`sensitivity` must be from 0 to 100"))?
        }
    };
    let mut open = json!({"paths": [path]});
    if let Some(a) = p.get("aspect").filter(|v| !v.is_null()) {
        open["aspect"] = a.clone();
    }
    let (seq, shots, beats, beat_error) = s.edit_group_isolated("Quick Clip Template", |s| {
        let r = s.execute("quickClip.newFromMedia", open)?;
        if let Some(e) = r["importErrors"].as_array().and_then(|e| e.first()).and_then(Value::as_str) {
            return Err(EngineError::Other(e.to_string()));
        }
        let seq = marked(s).ok_or(EngineError::NoSequence)?;
        let clips = v1_clips(s, seq);
        if clips.is_empty() {
            return Err(bad(CMD, "the reference has no picture: a template needs a video"));
        }
        s.execute(
            "clip.sceneEditDetection",
            json!({"clips": clips.iter().map(|c| c.0).collect::<Vec<_>>(), "sensitivity": sensitivity, "applyCuts": true, "wait": true}),
        )?;
        // beats: speech without music has none; the skeleton is still a template then
        let (mut beats, mut beat_error) = (0u64, None);
        for c in audio_clips(s, seq) {
            match s.execute("markers.addBeats", json!({"clip": c.0})) {
                Ok(r) => beats += r["count"].as_u64().unwrap_or(0),
                Err(e) => beat_error = Some(e.to_string()),
            }
        }
        s.edit("Quick Clip Template", |pr, _| {
            let it = pr.item_mut(seq).ok_or(EngineError::NoSequence)?;
            it.metadata.insert(TEMPLATE_KEY.into(), "1".into());
            Ok(())
        })?;
        Ok((seq, v1_clips(s, seq).len(), beats, if beats == 0 { beat_error } else { None }))
    })?;
    let mut out = crate::quick_clip::state_json(s);
    out["template"] = json!({"sequence": seq.0, "shots": shots, "beats": beats, "beatsNote": beat_error});
    Ok(out)
}

fn replace_shot(s: &mut Session, p: &Value) -> Result<Value> {
    let clip = u64_p(p, "clip").map(ClipId).ok_or_else(|| bad(SHOT_CMD, "need `clip`: the shot of the template"))?;
    let path = str_p(p, "path").map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(SHOT_CMD, "need `path`: your picture or video"))?.to_string();
    let seq = marked(s).ok_or_else(|| bad(SHOT_CMD, "there is no quick clip yet"))?;
    if !v1_clips(s, seq).contains(&clip) {
        return Err(bad(SHOT_CMD, "no such shot: `clip` must be a clip of the quick clip's first video track"));
    }
    let r = s.edit_group_isolated("Replace Shot", |s| {
        if s.state.active_sequence != Some(seq) {
            s.execute("sequence.open", json!({"item": seq.0}))?;
        }
        let r = s.execute("file.import", json!({"paths": [path]}))?;
        let item = r["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(ItemId)
            .find(|i| s.project.item(*i).is_some_and(|x| x.has_video()))
            .ok_or_else(|| {
                let why = r["errors"].as_array().and_then(|e| e.first()).and_then(Value::as_str).unwrap_or("the file has no picture");
                EngineError::Other(why.to_string())
            })?;
        // the reference's sound stays: the shot is unlinked from it first
        let linked = s.project.sequence(seq).and_then(|q| q.find_item(clip)).is_some_and(|(_, i)| i.link.is_some());
        if linked {
            s.execute("clip.link", json!({"clips": [clip.0]}))?;
        }
        s.execute("clip.replaceFromBin", json!({"clips": [clip.0], "item": item.0}))
    })?;
    let mut out = crate::quick_clip::state_json(s);
    out["replaced"] = json!({"clip": clip.0, "short": r.get("short").cloned().unwrap_or(json!([]))});
    Ok(out)
}

/// The `template` entry of `quickClip.state`: whether the quick clip was made from a reference, and
/// its shots (null when it was not).
pub fn template_json(s: &Session, seq: ItemId) -> Value {
    if s.project.item(seq).and_then(|i| i.metadata.get(TEMPLATE_KEY)).map(String::as_str) != Some("1") {
        return Value::Null;
    }
    let shots = v1_clips(s, seq);
    json!({"shots": shots.iter().take(MAX_LISTED).map(|c| c.0).collect::<Vec<_>>(), "count": shots.len()})
}

fn has_quick_clip(s: &Session) -> std::result::Result<(), String> {
    if marked(s).is_some() { Ok(()) } else { Err("there is no quick clip yet".into()) }
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: CMD,
            label: "Quick Clip Template from Reference…",
            menu: &[],
            shortcut: None,
            params: r#"{"path":str,"aspect":"9:16|1:1|4:5|16:9"="9:16","sensitivity":0..100=50}"#,
            enabled: always,
            run: template_from_reference,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: SHOT_CMD,
            label: "Replace Quick Clip Shot…",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id,"path":str}"#,
            enabled: has_quick_clip,
            run: replace_shot,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
