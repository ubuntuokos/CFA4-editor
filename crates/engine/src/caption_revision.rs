//! Caption track revisions (SUBTITLE-STUDIO-PLAN-001, F1 specification §3, AC-16).
//!
//! Every caption track carries a `revision`. A command that changes a track, run from outside (the
//! UI, the CLI, the control channel, MCP), raises the revision of each track it changed by one;
//! undo and redo raise it too, to one above the highest value either side had, so a revision is
//! never seen twice for different content. A mutating `captions.*` command may pass
//! `expectedRevision`: when the track's revision is not that number the command is refused with
//! `CONFLICT_STALE_REVISION` and nothing is written, so a stale client never overwrites a newer
//! edit silently. Without `expectedRevision` a command behaves as before.

use std::sync::Arc;

use serde_json::Value;

use cfa4_project::{CaptionTrack, ItemId, Project, TrackId};

use crate::captions::track_param;
use crate::{EngineError, Result, Session};

/// `captions.*` commands that change a caption track and so accept `expectedRevision`.
const GUARDED: &[&str] = &[
    "captions.deleteTrack",
    "captions.setTrack",
    "captions.setStyle",
    "captions.add",
    "captions.split",
    "captions.merge",
    "captions.setText",
    "captions.setTimes",
    "captions.trim",
    "captions.move",
    "captions.duplicate",
    "captions.delete",
];

/// The track a guarded command works on: the one owning its first caption id, else the one named
/// by `track`, else the first.
fn target_track(s: &Session, p: &Value) -> Option<TrackId> {
    let seq = s.active_sequence()?;
    let first_id = p
        .get("captions")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find_map(Value::as_u64))
        .or_else(|| p.get("caption").and_then(Value::as_u64))
        .map(cfa4_project::ClipId);
    match first_id {
        Some(id) => seq.find_caption(id).map(|(t, _)| t),
        None => track_param(s, p),
    }
}

/// Refuse a top-level guarded command whose `expectedRevision` is not the track's revision.
pub(crate) fn check_expected(s: &Session, id: &str, p: &Value) -> Result<()> {
    if !GUARDED.contains(&id) {
        return Ok(());
    }
    let Some(expected) = p.get("expectedRevision") else { return Ok(()) };
    let expected =
        expected.as_u64().ok_or_else(|| EngineError::BadParams { cmd: id.to_string(), msg: "`expectedRevision` must be a non-negative integer".into() })?;
    let Some(tid) = target_track(s, p) else { return Ok(()) };
    let current = s.active_sequence().and_then(|q| q.caption_track(tid)).map_or(0, |t| t.revision);
    if current != expected {
        return Err(EngineError::StaleRevision { track: tid.0, expected, current });
    }
    Ok(())
}

/// Whether any sequence has a caption track (otherwise there is nothing to revise).
pub(crate) fn any_caption_tracks(p: &Project) -> bool {
    p.sequences().any(|i| p.sequence(i.id).is_some_and(|q| !q.caption_tracks.is_empty()))
}

fn same_content(a: &CaptionTrack, b: &CaptionTrack) -> bool {
    if a.revision == b.revision {
        return a == b;
    }
    let mut a = a.clone();
    a.revision = b.revision;
    a == *b
}

/// New revisions for every caption track whose content differs between `before` and `after`.
fn changed(before: &Project, after: &Project) -> Vec<(ItemId, TrackId, u64)> {
    let mut out = Vec::new();
    for item in after.sequences() {
        let (Some(new), Some(old)) = (after.sequence(item.id), before.sequence(item.id)) else { continue };
        for t in &new.caption_tracks {
            if let Some(o) = old.caption_track(t.id)
                && !same_content(o, t)
            {
                out.push((item.id, t.id, o.revision.max(t.revision).saturating_add(1)));
            }
        }
    }
    out
}

/// After a top-level command that changed the project: raise the revision of every caption track
/// it changed. The raise is not an undo step of its own; an undone edit brings back the older
/// revision, and the undo itself is raised past both (see the module comment).
pub(crate) fn bump_changed(before: &Arc<Project>, now: &mut Arc<Project>) {
    if Arc::ptr_eq(before, now) {
        return;
    }
    let todo = changed(before, now);
    if todo.is_empty() {
        return;
    }
    let p = Arc::make_mut(now);
    for (seq, track, rev) in todo {
        if let Some(t) = p.sequence_mut(seq).and_then(|q| q.caption_track_mut(track)) {
            t.revision = rev;
        }
    }
}
