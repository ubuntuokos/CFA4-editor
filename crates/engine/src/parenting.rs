//! Parenting (CFA4-VFX-001 E6b): a video clip inherits the Motion of another clip of its sequence
//! (`TrackItem::parent`), and the null object, an empty graphic clip to parent to.

use cfa4_project::{ClipId, MAX_PARENT_DEPTH, Sequence};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq, u64_p};
use crate::{Result, Session};

/// The selected (or listed) clips that are on video tracks, bottom track first: linked audio has
/// no picture to place.
fn video_clips(seq: &Sequence, ids: &[ClipId]) -> Vec<ClipId> {
    seq.video_tracks.iter().flat_map(|t| t.items.iter().map(|i| i.id)).filter(|id| ids.contains(id)).collect()
}

fn listed(s: &Session, p: &Value) -> Vec<ClipId> {
    match p.get("clips").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(Value::as_u64).map(ClipId).collect(),
        None => s.state.selection.clone(),
    }
}

fn set_parent(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "clip.setParent";
    let seq = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
    let mut clips = video_clips(seq, &listed(s, p));
    // from the menu: the top-most of the selected clips is the parent of the others
    let parent = match u64_p(p, "parent") {
        Some(id) => ClipId(id),
        None => clips.pop().ok_or_else(|| bad(CMD, "select the clips and, above them, their parent"))?,
    };
    if !seq.video_tracks.iter().any(|t| t.item(parent).is_some()) {
        return Err(bad(CMD, "the parent must be a video clip of this sequence"));
    }
    clips.retain(|c| *c != parent || p.get("parent").is_some());
    if clips.is_empty() {
        return Err(bad(CMD, "no video clip to parent"));
    }
    if clips.contains(&parent) {
        return Err(bad(CMD, "a clip cannot be its own parent"));
    }
    let ids = clips.clone();
    s.edit_sequence("Set Parent", move |q, _, _| {
        // clips whose chain works now must still work afterwards, the new children included
        let sound: Vec<ClipId> = q.video_tracks.iter().flat_map(|t| t.items.iter()).filter(|i| !q.parent_chain(i).is_empty()).map(|i| i.id).collect();
        for c in &ids {
            if let Some((_, it)) = q.find_item_mut(*c) {
                it.parent = Some(parent);
            }
        }
        let broken = ids.iter().chain(&sound).any(|c| q.find_item(*c).is_some_and(|(_, i)| i.parent.is_some() && q.parent_chain(i).is_empty()));
        if broken {
            return Err(bad(CMD, format!("that would make a loop, or a chain of more than {MAX_PARENT_DEPTH} parents")));
        }
        Ok(())
    })?;
    Ok(json!({"parent": parent.0, "clips": clips.iter().map(|c| c.0).collect::<Vec<_>>()}))
}

fn clear_parent(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "clip.clearParent";
    let ids = listed(s, p);
    let seq = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
    let ids: Vec<ClipId> = ids.into_iter().filter(|c| seq.find_item(*c).is_some_and(|(_, i)| i.parent.is_some())).collect();
    if ids.is_empty() {
        return Err(bad(CMD, "none of the clips has a parent"));
    }
    let out = ids.iter().map(|c| c.0).collect::<Vec<_>>();
    s.edit_sequence("Clear Parent", move |q, _, _| {
        for c in &ids {
            if let Some((_, it)) = q.find_item_mut(*c) {
                it.parent = None;
            }
        }
        Ok(())
    })?;
    Ok(json!({"clips": out}))
}

/// A graphic clip with no layers: it shows nothing, and its Motion moves the clips parented to it.
fn new_null(s: &mut Session, p: &Value) -> Result<Value> {
    let seconds = crate::commands::f64_p(p, "seconds").unwrap_or(5.0).max(0.01);
    let mut placement = p.clone();
    if let Some(params) = placement.as_object_mut() {
        params.remove("seconds");
    }
    let id = crate::graphics::place_video_clip(s, "graphics.newNull", "Null Object", &placement, "New Null Object", Vec::new(), move |pr, (w, h, rate)| {
        let src = crate::graphics::graphic_source(pr, w, h, rate);
        (src, rate.snap_nearest(cfa4_time::Tick::from_seconds_f64(seconds)).max(rate.frame_duration()))
    })?;
    Ok(json!({"clip": id.0}))
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, menu, params, run| CommandSpec {
        id,
        label,
        menu,
        shortcut: None,
        params,
        enabled: has_seq,
        run,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        spec("clip.setParent", "Parent to Top Clip", &["Clip"], r#"{"clips":[id]?=selection,"parent":id?=top-most of the clips}"#, set_parent),
        spec("clip.clearParent", "Clear Parent", &["Clip"], r#"{"clips":[id]?=selection}"#, clear_parent),
        spec("graphics.newNull", "Null Object", &["Graphics and Titles", "New Layer"], r#"{"seconds":f64=5,"track":index?,"time":ticks?}"#, new_null),
    ]
}
