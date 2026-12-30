//! `spatial.apply`: chosen findings of the last `spatial.analyze` become project data, in one undo
//! step (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-7).
//!
//! Events, stretches of motion and relations become markers of the sequence. A join makes one
//! object of two tracks: the one that comes first in the media goes on with the samples of the
//! other, and the masks that followed the other follow it. Findings that are out of date are
//! refused, because they name times and objects that are no longer so.

use std::collections::{BTreeMap, BTreeSet};

use cfa4_project::mask::MaskSource;
use cfa4_project::object::{ObjectId, ObjectTrack};
use cfa4_project::{Label, Marker, MarkerId, MarkerKind, Project};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq};
use crate::spatial_analysis::{Finding, List, Run, can_join};
use crate::{Result, Session};

const C: &str = "spatial.apply";
/// Most findings one call applies.
const MAX_IDS: usize = 10_000;
const COMMENT: &str = "Spatial Analysis";

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: C,
        label: "Apply Spatial Findings",
        menu: &[],
        shortcut: None,
        params: r#"{"run":n,"list":"events"|"motion"|"relations"|"joins"? (default events),"ids":[n]} (joins: one object of two tracks; the others: sequence markers)"#,
        enabled: has_seq,
        run: apply,
        journal: true,
    }]
}

fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    let (list, _) = List::param(p, C)?;
    let ids: BTreeSet<usize> = p
        .get("ids")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty() && l.len() <= MAX_IDS)
        .and_then(|l| l.iter().map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok())).collect::<Option<_>>())
        .ok_or_else(|| bad(C, format!("`ids` is a list of 1 to {MAX_IDS} row ids of `spatial.results`")))?;
    let run = s.spatial.last().ok_or_else(|| bad(C, "nothing was analyzed yet"))?;
    if p.get("run").and_then(Value::as_u64) != Some(run.id) {
        return Err(bad(C, format!("`run` is not the last analysis ({})", run.id)));
    }
    if s.state.active_sequence != Some(run.sequence()) {
        return Err(bad(C, "the analysis is of another sequence"));
    }
    if run.is_stale(s) {
        return Err(bad(C, "the sequence changed since the analysis; analyze again"));
    }
    let rows = run.list(list);
    let chosen: Vec<&Finding> = ids.iter().map(|i| rows.get(*i).ok_or_else(|| bad(C, format!("no row {i} in this list")))).collect::<Result<_>>()?;
    if list == List::Joins {
        let pairs = chosen.iter().filter_map(|f| Some((f.who.object, f.other?.object))).collect();
        return join(s, pairs);
    }
    let planned = chosen.iter().map(|f| (f.range.start, marker_length(f), marker_name(run, f))).collect();
    mark(s, planned)
}

/// What lasts gets a range; a moment gets a point.
fn marker_length(f: &Finding) -> Tick {
    match f.kind {
        "zoneEnter" | "zoneExit" | "lineCross" | "appear" | "disappear" | "stop" => Tick::ZERO,
        _ => f.range.duration,
    }
}

fn marker_name(run: &Run, f: &Finding) -> String {
    let label = |id: ObjectId| run.object(id).map_or("", |t| t.label.as_str());
    let who = label(f.who.object);
    let what = match f.kind {
        "zoneEnter" => "enters",
        "zoneExit" => "leaves",
        "zoneDwell" => "stays in",
        "lineCross" => "crosses",
        "appear" => "appears",
        "disappear" => "disappears",
        "stop" => "stops",
        "approach" | "approaching" => "nears",
        "still" => "stands still",
        "steady" => "moves steadily",
        "accelerating" => "speeds up",
        "decelerating" => "slows down",
        "turning" => "turns",
        "leftOf" => "is left of",
        "rightOf" => "is right of",
        "overlaps" => "overlaps",
        "inFrontOf" => "is in front of",
        "behind" => "is behind",
        "receding" => "moves away from",
        other => other,
    };
    let whom = f.zone.map(|z| run.zone_name(z)).or_else(|| f.other.map(|o| label(o.object)));
    match whom {
        Some(whom) => format!("{who} {what} {whom}"),
        None => format!("{who} {what}"),
    }
}

/// Adds the markers that are not there yet.
fn mark(s: &mut Session, planned: Vec<(Tick, Tick, String)>) -> Result<Value> {
    let q = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
    let there: BTreeSet<(Tick, Tick, &str)> = q.markers.iter().map(|m| (m.start, m.duration, m.name.as_str())).collect();
    let all = planned.len();
    let new: BTreeSet<(Tick, Tick, String)> = planned.into_iter().filter(|(a, b, n)| !there.contains(&(*a, *b, n.as_str()))).collect();
    let skipped = all - new.len();
    if new.is_empty() {
        return Ok(json!({"markers": [], "skipped": skipped}));
    }
    let ids = s.edit_sequence("Add Spatial Markers", |q, ctx, _| {
        let mut ids = Vec::with_capacity(new.len());
        for (start, duration, name) in new {
            let id = MarkerId(ctx.alloc());
            q.markers.push(Marker {
                shot_ref: None,
                author: Default::default(),
                url: Default::default(),
                custom_color: None,
                id,
                start,
                duration,
                name,
                comment: COMMENT.into(),
                kind: MarkerKind::Comment,
                color: Label::Teal,
            });
            ids.push(id.0);
        }
        q.markers.sort_by_key(|m| m.start);
        Ok(ids)
    })?;
    Ok(json!({"markers": ids, "skipped": skipped}))
}

/// Makes one object of each pair; a chain (a–b, b–c) becomes one object.
fn join(s: &mut Session, pairs: Vec<(ObjectId, ObjectId)>) -> Result<Value> {
    if s.object_jobs.iter().any(|j| pairs.iter().any(|(a, b)| j.object == *a || j.object == *b)) {
        return Err(bad(C, "one of the objects is being tracked; cancel the job first"));
    }
    let joined = s.edit("Join Objects", |pr, _| {
        // an object that is gone → the one that has its samples now
        let mut now: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
        for (a, b) in pairs {
            let (a, b) = (now.get(&a).copied().unwrap_or(a), now.get(&b).copied().unwrap_or(b));
            let (kept, gone) = merge(pr, a, b)?;
            now.values_mut().filter(|v| **v == gone).for_each(|v| *v = kept);
            now.insert(gone, kept);
        }
        follow(pr, &now);
        Ok(now)
    })?;
    let joined: Vec<Value> = joined.iter().map(|(gone, kept)| json!({"object": kept.0, "removed": gone.0})).collect();
    Ok(json!({"joined": joined}))
}

/// The track that is first in the media takes the samples of the other, which is removed.
fn merge(pr: &mut Project, a: ObjectId, b: ObjectId) -> Result<(ObjectId, ObjectId)> {
    let gone = |id: ObjectId| bad(C, format!("no object {}", id.0));
    let list = pr.objects.values_mut().find(|v| v.iter().any(|t| t.id == a)).ok_or_else(|| gone(a))?;
    let at = |list: &[ObjectTrack], id: ObjectId| list.iter().position(|t| t.id == id).ok_or_else(|| gone(id));
    let (ia, ib) = (at(list, a)?, at(list, b)?);
    let (Some(ta), Some(tb)) = (list.get(ia), list.get(ib)) else { return Err(gone(a)) };
    if ia == ib || !can_join(ta, tb) {
        return Err(bad(C, format!("the objects {} and {} are both there at one time", a.0, b.0)));
    }
    let (first, second) = if ta.time_range() < tb.time_range() { (a, ib) } else { (b, ia) };
    let second = list.remove(second);
    let first = at(list, first)?;
    let kept = list.get_mut(first).ok_or_else(|| gone(a))?;
    for x in second.samples() {
        kept.insert_sample(x.clone()).map_err(|e| bad(C, e.to_string()))?;
    }
    kept.prompts.extend(second.prompts);
    kept.validate().map_err(|e| bad(C, e.to_string()))?;
    Ok((kept.id, second.id))
}

/// Masks that followed a joined object follow the one that is left.
fn follow(pr: &mut Project, now: &BTreeMap<ObjectId, ObjectId>) {
    let ids: Vec<_> = pr.sequences().map(|i| i.id).collect();
    for id in ids {
        let affected = |src: &MaskSource| src.object().and_then(|o| now.get(&o)).copied();
        let used = pr.sequence(id).is_some_and(|q| {
            q.video_tracks.iter().flat_map(|t| &t.items).flat_map(|c| &c.effects).flat_map(|e| &e.masks).any(|m| affected(&m.source).is_some())
        });
        if !used {
            continue;
        }
        let Some(q) = pr.sequence_mut(id) else { continue };
        for m in q.video_tracks.iter_mut().flat_map(|t| &mut t.items).flat_map(|c| &mut c.effects).flat_map(|e| &mut e.masks) {
            if let Some(kept) = affected(&m.source) {
                m.source = MaskSource::Object(kept);
            }
        }
    }
}
