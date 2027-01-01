//! Caption track revisions (SUBTITLE-STUDIO-PLAN-001, F1 specification §3, AC-16).
//!
//! Every caption track carries a `revision`. A command that changes a track, run from outside (the
//! UI, the CLI, the control channel, MCP), raises the revision of each track it changed by one;
//! undo and redo raise it too, to one above the highest value either side had, so a revision is
//! never seen twice for different content. A mutating `captions.*` command may pass
//! `expectedRevision`: when the track's revision is not that number the command is refused with
//! `CONFLICT_STALE_REVISION` and nothing is written, so a stale client never overwrites a newer
//! edit silently. Without `expectedRevision` a command behaves as before.
//!
//! **Change log (F2.5).** Every revision raise also records a [`ChangeEntry`]: an `op_id`
//! (UUIDv7), the command, the base and the new revision and the cues it added, removed or changed
//! (with the fields). The log lives in the session, not in the project file, and is bounded by
//! [`MAX_LOGGED_CUES`]. A stale-revision error lists what changed since the caller's revision, and
//! `captions.changes` returns the entries.

use std::sync::Arc;

use serde_json::Value;

use cfa4_project::{Caption, CaptionTrack, ItemId, Project, TrackId};

use crate::captions::track_param;
use crate::commands::bad;
use crate::{EngineError, Result, Session};

/// `captions.*` commands that change a caption track and so accept `expectedRevision`.
const GUARDED: &[&str] = &[
    "captions.deleteTrack",
    "captions.setTrack",
    "captions.setStyle",
    "captions.addStyle",
    "captions.setNamedStyle",
    "captions.deleteStyle",
    "captions.add",
    "captions.split",
    "captions.merge",
    "captions.setText",
    "captions.setCue",
    "captions.setTimes",
    "captions.trim",
    "captions.move",
    "captions.duplicate",
    "captions.delete",
];

/// `"any"`: the caller knowingly overwrites whatever the track holds (no revision check).
fn is_any(v: &Value) -> bool {
    v.as_str() == Some("any")
}

/// Whether `id` is a `captions.*` command that changes a track and so takes `expectedRevision`.
pub fn is_guarded(id: &str) -> bool {
    GUARDED.contains(&id)
}

/// F3.4 (AC-16): the rule of the external entries (CLI, control channel, MCP). A guarded command
/// without `expectedRevision` is refused, so a stale client cannot overwrite a newer edit by
/// leaving the field out; `"any"` says so explicitly. The Qt GUI, the UI entry, sends its own
/// revision and shows the conflict dialog, so it is not held to this rule. Nothing is written.
pub fn require_expected(id: &str, p: &Value) -> Result<()> {
    if is_guarded(id) && p.get("expectedRevision").is_none() {
        return Err(EngineError::ExpectedRevisionRequired(id.to_string()));
    }
    Ok(())
}

/// The track a guarded command works on: the one owning its first caption id, else the one named
/// by `track`, else the first.
pub(crate) fn target_track(s: &Session, p: &Value) -> Option<TrackId> {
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
    if is_any(expected) {
        return Ok(());
    }
    let expected =
        expected.as_u64().ok_or_else(|| EngineError::BadParams { cmd: id.to_string(), msg: "`expectedRevision` must be a non-negative integer".into() })?;
    let Some(tid) = target_track(s, p) else { return Ok(()) };
    let current = s.active_sequence().and_then(|q| q.caption_track(tid)).map_or(0, |t| t.revision);
    if current != expected {
        return Err(EngineError::StaleRevision { track: tid.0, expected, current, changes: summary_since(s, tid.0, expected) });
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

/// Most cue changes the session log keeps (oldest entries go first); one entry keeps at most
/// [`MAX_CHANGES_PER_ENTRY`] of them.
pub const MAX_LOGGED_CUES: usize = 10_000;
/// Most cue changes one entry lists; a bigger edit is marked `truncated`.
pub const MAX_CHANGES_PER_ENTRY: usize = 200;
/// Most change lines in a conflict error message.
const MAX_LINES_IN_ERROR: usize = 12;

/// What happened to one cue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueChange {
    pub caption: u64,
    pub cue_uuid: String,
    /// `added`, `removed` or `changed`.
    pub kind: &'static str,
    /// For `changed`: the fields that differ (`text`, `start`, `duration`, `speaker`, `style`,
    /// `layer`, `review`, `edit_lock`, `other`).
    pub fields: Vec<&'static str>,
}

/// One revision step of a caption track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeEntry {
    /// UUIDv7; lets a client recognise a step it already saw (idempotent replay).
    pub op_id: String,
    pub track: u64,
    pub command: String,
    pub base_revision: u64,
    pub revision: u64,
    /// The track's own settings (name, style, language…) changed too.
    pub track_changed: bool,
    pub changes: Vec<CueChange>,
    pub truncated: bool,
}

/// The session's bounded change log.
#[derive(Clone, Debug, Default)]
pub struct ChangeLog {
    entries: std::collections::VecDeque<ChangeEntry>,
    cues: usize,
}

impl ChangeLog {
    fn push(&mut self, e: ChangeEntry) {
        self.cues = self.cues.saturating_add(e.changes.len().max(1));
        self.entries.push_back(e);
        while self.cues > MAX_LOGGED_CUES && self.entries.len() > 1 {
            if let Some(old) = self.entries.pop_front() {
                self.cues = self.cues.saturating_sub(old.changes.len().max(1));
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn push_for_test(&mut self, e: ChangeEntry) {
        self.push(e);
    }
    /// Entries of `track` whose revision is above `since`, oldest first, and whether the log
    /// still reaches back to `since` (false: older entries were dropped, the list is partial).
    pub fn since(&self, track: u64, since: u64) -> (Vec<&ChangeEntry>, bool) {
        let mine: Vec<&ChangeEntry> = self.entries.iter().filter(|e| e.track == track).collect();
        let complete = mine.iter().any(|e| e.base_revision <= since) || mine.is_empty();
        (mine.into_iter().filter(|e| e.revision > since).collect(), complete)
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.cues = 0;
    }
}

fn caption_fields(a: &Caption, b: &Caption) -> Vec<&'static str> {
    let mut f = Vec::new();
    if a.text != b.text {
        f.push("text");
    }
    if a.start != b.start {
        f.push("start");
    }
    if a.duration != b.duration {
        f.push("duration");
    }
    if a.speaker != b.speaker {
        f.push("speaker");
    }
    if a.ext.style_name != b.ext.style_name || a.ext.style_override != b.ext.style_override {
        f.push("style");
    }
    if a.ext.layer != b.ext.layer {
        f.push("layer");
    }
    if a.ext.review != b.ext.review {
        f.push("review");
    }
    if a.ext.edit_lock != b.ext.edit_lock {
        f.push("edit_lock");
    }
    let mut x = a.clone();
    x.text.clone_from(&b.text);
    x.start = b.start;
    x.duration = b.duration;
    x.speaker.clone_from(&b.speaker);
    x.ext.style_name.clone_from(&b.ext.style_name);
    x.ext.style_override.clone_from(&b.ext.style_override);
    x.ext.layer = b.ext.layer;
    x.ext.review = b.ext.review;
    x.ext.edit_lock = b.ext.edit_lock;
    if x != *b {
        f.push("other");
    }
    f
}

/// The cue-level difference between two states of a track: (changes, truncated, track settings changed).
fn diff_track(old: &CaptionTrack, new: &CaptionTrack) -> (Vec<CueChange>, bool, bool) {
    let mut out = Vec::new();
    let mut truncated = false;
    let mut push = |c: CueChange, out: &mut Vec<CueChange>| {
        if out.len() >= MAX_CHANGES_PER_ENTRY {
            truncated = true;
        } else {
            out.push(c);
        }
    };
    let by_id: std::collections::HashMap<u64, &Caption> = old.captions.iter().map(|c| (c.id.0, c)).collect();
    let mut seen = std::collections::HashSet::new();
    for c in &new.captions {
        seen.insert(c.id.0);
        match by_id.get(&c.id.0) {
            None => push(CueChange { caption: c.id.0, cue_uuid: c.ext.cue_uuid.clone(), kind: "added", fields: Vec::new() }, &mut out),
            Some(o) => {
                let fields = caption_fields(o, c);
                if !fields.is_empty() {
                    push(CueChange { caption: c.id.0, cue_uuid: c.ext.cue_uuid.clone(), kind: "changed", fields }, &mut out);
                }
            }
        }
    }
    for o in &old.captions {
        if !seen.contains(&o.id.0) {
            push(CueChange { caption: o.id.0, cue_uuid: o.ext.cue_uuid.clone(), kind: "removed", fields: Vec::new() }, &mut out);
        }
    }
    let mut a = old.clone();
    a.captions.clear();
    a.revision = new.revision;
    let mut b = new.clone();
    b.captions.clear();
    (out, truncated, a != b)
}

/// New revisions for every caption track whose content differs between `before` and `after`,
/// with the cue-level difference.
fn changed(before: &Project, after: &Project) -> Vec<(ItemId, TrackId, u64, u64, Vec<CueChange>, bool, bool)> {
    let mut out = Vec::new();
    for item in after.sequences() {
        let (Some(new), Some(old)) = (after.sequence(item.id), before.sequence(item.id)) else { continue };
        for t in &new.caption_tracks {
            if let Some(o) = old.caption_track(t.id)
                && !same_content(o, t)
            {
                let (changes, truncated, track_changed) = diff_track(o, t);
                out.push((item.id, t.id, o.revision.max(t.revision).saturating_add(1), o.revision, changes, truncated, track_changed));
            }
        }
    }
    out
}

/// After a top-level command that changed the project: raise the revision of every caption track
/// it changed and log what changed. The raise is not an undo step of its own; an undone edit
/// brings back the older revision, and the undo itself is raised past both (see the module comment).
pub(crate) fn bump_changed(before: &Arc<Project>, now: &mut Arc<Project>, log: &mut ChangeLog, command: &str) {
    if Arc::ptr_eq(before, now) {
        return;
    }
    let todo = changed(before, now);
    if todo.is_empty() {
        return;
    }
    let p = Arc::make_mut(now);
    for (seq, track, rev, base, changes, truncated, track_changed) in todo {
        if let Some(t) = p.sequence_mut(seq).and_then(|q| q.caption_track_mut(track)) {
            t.revision = rev;
        }
        log.push(ChangeEntry {
            op_id: uuid::Uuid::now_v7().to_string(),
            track: track.0,
            command: command.to_string(),
            base_revision: base,
            revision: rev,
            track_changed,
            changes,
            truncated,
        });
    }
}

fn entry_json(e: &ChangeEntry) -> Value {
    serde_json::json!({
        "opId": e.op_id, "track": e.track, "command": e.command, "baseRevision": e.base_revision, "revision": e.revision,
        "trackChanged": e.track_changed, "truncated": e.truncated,
        "changes": e.changes.iter().map(|c| serde_json::json!({"caption": c.caption, "cueUuid": c.cue_uuid, "kind": c.kind, "fields": c.fields})).collect::<Vec<_>>(),
    })
}

/// `captions.changes`: the logged changes of a track since a revision.
pub(crate) fn changes_json(s: &Session, p: &Value) -> Result<Value> {
    let tid = track_param(s, p).ok_or_else(|| bad("captions.changes", "no such caption track"))?;
    let since = p.get("sinceRevision").and_then(Value::as_u64).unwrap_or(0);
    let current = s.active_sequence().and_then(|q| q.caption_track(tid)).map_or(0, |t| t.revision);
    let (entries, complete) = s.caption_log.since(tid.0, since);
    Ok(
        serde_json::json!({"track": tid.0, "revision": current, "since": since, "complete": complete, "entries": entries.into_iter().map(entry_json).collect::<Vec<_>>()}),
    )
}

/// One line per changed cue since `expected`, for the conflict error.
fn summary_since(s: &Session, track: u64, expected: u64) -> String {
    let (entries, complete) = s.caption_log.since(track, expected);
    let mut lines: Vec<String> = Vec::new();
    for e in &entries {
        if e.track_changed {
            lines.push("track settings changed".into());
        }
        for c in &e.changes {
            let id = if c.cue_uuid.is_empty() { c.caption.to_string() } else { c.cue_uuid.clone() };
            lines.push(if c.fields.is_empty() { format!("cue {id} {}", c.kind) } else { format!("cue {id} {} ({})", c.kind, c.fields.join(", ")) });
        }
    }
    lines.dedup();
    let more = lines.len().saturating_sub(MAX_LINES_IN_ERROR);
    lines.truncate(MAX_LINES_IN_ERROR);
    let mut out = lines.join("; ");
    if more > 0 {
        out.push_str(&format!("; … {more} more"));
    }
    if !complete {
        out.push_str(if out.is_empty() { "older changes are no longer logged" } else { " (older changes are no longer logged)" });
    }
    out
}

/// F3.4: tell a top-level caller the revision its command left the track at (`trackRevision`), so a
/// CLI, MCP or GUI client can send it as the next `expectedRevision` without reading the list again.
pub(crate) fn add_track_revision(s: &Session, track: Option<TrackId>, reply: &mut Value) {
    let (Some(tid), Some(obj)) = (track, reply.as_object_mut()) else { return };
    if let Some(t) = s.active_sequence().and_then(|q| q.caption_track(tid)) {
        obj.insert("trackRevision".into(), Value::from(t.revision));
    }
}
