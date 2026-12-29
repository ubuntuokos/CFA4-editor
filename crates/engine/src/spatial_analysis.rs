//! `spatial.analyze`, `spatial.results`, `spatial.overlay.set`: what the tracked objects of the
//! active sequence do at its zones and lines (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-4).
//!
//! Every object box is placed in the sequence frame as its clip shows it (Motion, speed, holds),
//! once per sequence frame, so an event is on the exact timeline frame it can be seen on. A box
//! that Motion turned counts as the upright box around it. Other effects that move the picture are
//! not followed.
//!
//! Results are suggestions: they live in the session, change nothing in the project and are only
//! filtered, never deleted, by `spatial.results`. When a clip, an object or a zone they were made
//! from changes, they are reported as `stale`.

use std::collections::BTreeSet;

use cfa4_geom::{Rect, Vec2};
use cfa4_project::object::{ObjectId, ObjectTrack};
use cfa4_project::zone::{Zone, ZoneId, ZoneShape};
use cfa4_project::{ClipId, ItemId, SequenceSettings, Shared, TrackItem};
use cfa4_spatial::ops::zone as ops;
use cfa4_spatial::{Anchor, PathSample, TrackPath};
use cfa4_spatial_model::{EventKind, MAX_COORDINATE, TrackKey};
use cfa4_time::{Tick, TimeRange};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, has_seq};
use crate::{EngineError, Result, Session};

/// Most boxes (tracks × sequence frames) one analysis reads.
const MAX_BOXES: usize = 2_000_000;
/// Between two samples further apart than this the object was not seen: there is no box, so
/// nothing is reported there.
const MAX_SAMPLE_GAP: Tick = Tick(cfa4_time::TICKS_PER_SECOND);
/// Events `spatial.results` returns at once, by default and at most.
const PAGE: usize = 500;
const MAX_PAGE: usize = 10_000;
/// Longest list of hidden classes.
const MAX_CLASSES: usize = 1024;

const KINDS: [(EventKind, &str); 4] =
    [(EventKind::ZoneEnter, "zoneEnter"), (EventKind::ZoneExit, "zoneExit"), (EventKind::ZoneDwell, "zoneDwell"), (EventKind::LineCross, "lineCross")];

/// What the Program monitor shows of the spatial data (UI state; never part of the picture).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpatialOverlay {
    pub zones: bool,
    pub objects: bool,
    pub labels: bool,
    /// Classes whose boxes are not shown; `""` stands for objects without a class.
    pub hidden_classes: BTreeSet<String>,
}

impl Default for SpatialOverlay {
    fn default() -> Self {
        Self { zones: false, objects: false, labels: true, hidden_classes: BTreeSet::new() }
    }
}

/// The last analysis of the session.
#[derive(Debug, Default)]
pub struct SpatialSession {
    runs: u64,
    last: Option<Run>,
}

#[derive(Debug)]
struct Run {
    id: u64,
    request: Request,
    inputs: Inputs,
    tracks: Vec<Subject>,
    events: Vec<ops::ZoneEvent>,
    /// Boxes left out because they are empty or not a usable number.
    skipped: usize,
}

#[derive(Clone, Debug)]
struct Request {
    sequence: ItemId,
    /// `None`: every clip, object or zone of the sequence.
    clips: Option<BTreeSet<ClipId>>,
    objects: Option<BTreeSet<ObjectId>>,
    zones: Option<BTreeSet<ZoneId>>,
    anchor: Anchor,
    min_dwell: Tick,
}

/// Everything the result depends on, kept to tell when it is out of date.
#[derive(Debug, PartialEq)]
struct Inputs {
    settings: SequenceSettings,
    zones: Vec<Zone>,
    clips: Vec<(Shared<TrackItem>, Vec<ObjectTrack>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Subject {
    clip: ClipId,
    object: ObjectId,
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "spatial.analyze",
            label: "Analyze Zones",
            menu: &[],
            shortcut: None,
            params: r#"{"clips":[id]? (default: the selected clips that have objects, else all),"objects":[id]?,"zones":[id]?,"anchor":"bottom"|"center"?,"minDwell":ticks? (default 1 s)}"#,
            enabled: has_seq,
            run: analyze,
            journal: false,
        },
        CommandSpec {
            id: "spatial.results",
            label: "Zone Analysis Results",
            menu: &[],
            shortcut: None,
            params: r#"{"kinds":["zoneEnter"|"zoneExit"|"zoneDwell"|"lineCross"]?,"clips":[id]?,"objects":[id]?,"zones":[id]?,"from":ticks?,"to":ticks?,"offset":n?,"limit":n?}"#,
            enabled: always,
            run: results,
            journal: false,
        },
        CommandSpec {
            id: "spatial.overlay.set",
            label: "Set Spatial Overlay",
            menu: &[],
            shortcut: None,
            params: r#"{"zones":bool?,"objects":bool?,"labels":bool?,"hiddenClasses":[s]? ("" = objects without a class)}"#,
            enabled: always,
            run: overlay_set,
            journal: false,
        },
    ]
}

fn ids_p(p: &Value, key: &str, cmd: &str) -> Result<Option<BTreeSet<u64>>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            v.as_array().and_then(|l| l.iter().map(Value::as_u64).collect::<Option<_>>()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is a list of ids")))
        }
    }
}

fn ticks_p(p: &Value, key: &str, cmd: &str) -> Result<Option<Tick>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().filter(|t| (0..=Tick::MAX.0).contains(t)).map(|t| Some(Tick(t))).ok_or_else(|| bad(cmd, format!("`{key}` is ticks, 0 or more"))),
    }
}

fn count_p(p: &Value, key: &str, default: usize, cmd: &str) -> Result<usize> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, format!("`{key}` is a whole number, 0 or more"))),
    }
}

fn gather(s: &Session, r: &Request) -> Option<Inputs> {
    let q = s.project.sequence(r.sequence)?;
    let mut clips = Vec::new();
    for it in q.video_tracks.iter().filter(|t| t.enabled).flat_map(|t| &t.items).filter(|it| it.enabled) {
        if r.clips.as_ref().is_some_and(|c| !c.contains(&it.id)) {
            continue;
        }
        let Some(tracks) = s.project.objects.get(&it.item) else { continue };
        let tracks: Vec<ObjectTrack> = tracks.iter().filter(|t| r.objects.as_ref().is_none_or(|o| o.contains(&t.id))).cloned().collect();
        if !tracks.is_empty() {
            clips.push((it.clone(), tracks));
        }
    }
    let zones = q.zones.iter().filter(|z| r.zones.as_ref().is_none_or(|w| w.contains(&z.id))).cloned().collect();
    Some(Inputs { settings: q.settings.clone(), zones, clips })
}

/// The object's box at media time `t`: the one the Object Mask shows, but not across a time in
/// which the object was not seen.
pub(crate) fn seen_box(track: &ObjectTrack, t: Tick) -> Option<Rect> {
    let samples = track.samples();
    let after = samples.partition_point(|x| x.time < t);
    let next = samples.get(after)?;
    if next.time != t && next.time - samples.get(after.checked_sub(1)?)?.time > MAX_SAMPLE_GAP {
        return None;
    }
    track.bbox_at(t)
}

/// The upright box around `r` after `m`, if it is a box the analysis can read.
fn placed(m: &cfa4_geom::Affine, r: &Rect) -> Option<Rect> {
    let corners = [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())].map(|(x, y)| m.apply(Vec2::new(x, y)));
    if !corners.iter().all(|c| c.x.is_finite() && c.y.is_finite() && c.x.abs() <= MAX_COORDINATE && c.y.abs() <= MAX_COORDINATE) {
        return None;
    }
    let (mut lo, mut hi) = (corners[0], corners[0]);
    for c in &corners[1..] {
        lo = Vec2::new(lo.x.min(c.x), lo.y.min(c.y));
        hi = Vec2::new(hi.x.max(c.x), hi.y.max(c.y));
    }
    Some(Rect::new(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y)).filter(|b| b.w > 0.0 && b.h > 0.0)
}

fn key(run: u64, local_id: usize) -> TrackKey {
    TrackKey { run_id: format!("zones-{run}"), stream_index: 0, local_id: local_id as u64 }
}

/// The boxes of every object in the sequence frame, one per sequence frame.
fn paths(s: &Session, r: &Request, inputs: &Inputs, run: u64) -> Result<(Vec<TrackPath>, Vec<Subject>, usize)> {
    const C: &str = "spatial.analyze";
    let q = s.project.sequence(r.sequence).ok_or(EngineError::NoSequence)?;
    let rate = q.frame_rate();
    let (mut out, mut subjects, mut skipped, mut boxes) = (Vec::new(), Vec::new(), 0_usize, 0_usize);
    for (it, tracks) in &inputs.clips {
        let Some(size) = cfa4_render::source_size(&s.project, it.item) else { continue };
        let par = cfa4_render::source_par(&s.project, it.item);
        let start = it.start.max(Tick::ZERO);
        let first = rate.frame_at(start);
        let last = rate.frame_at((it.end() - Tick(1)).max(start));
        let frames = usize::try_from(last.saturating_sub(first)).unwrap_or(0).saturating_add(1);
        boxes = boxes.saturating_add(frames.saturating_mul(tracks.len()));
        if boxes > MAX_BOXES {
            return Err(bad(C, "too much to analyze at once: pass fewer `clips` or `objects`"));
        }
        let mut of_clip: Vec<Vec<PathSample>> = tracks.iter().map(|_| Vec::new()).collect();
        for f in first..=last {
            // a clip may start between two frames: its first picture is the next one
            let (t, next) = (rate.tick_of(f), rate.tick_of(f + 1));
            if t < start || t >= it.end() {
                continue;
            }
            let m = cfa4_render::motion_matrix(q, it, size, par, it.effect_time_at(t));
            let media = it.source_time_at(t);
            for (track, samples) in tracks.iter().zip(&mut of_clip) {
                let Some(b) = seen_box(track, media) else { continue };
                match placed(&m, &b) {
                    Some(rect) => samples.push(PathSample { range: TimeRange::from_bounds(t, next), rect }),
                    None => skipped += 1,
                }
            }
        }
        for (track, samples) in tracks.iter().zip(of_clip) {
            out.push(TrackPath { track: key(run, subjects.len()), samples });
            subjects.push(Subject { clip: it.id, object: track.id });
        }
    }
    Ok((out, subjects, skipped))
}

fn analyze(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "spatial.analyze";
    let sequence = s.state.active_sequence.ok_or(EngineError::NoSequence)?;
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let has_objects = |c: &ClipId| q.find_item(*c).is_some_and(|(_, it)| s.project.objects.get(&it.item).is_some_and(|v| !v.is_empty()));
    let clips: Option<BTreeSet<ClipId>> = match ids_p(p, "clips", C)? {
        Some(ids) => Some(ids.into_iter().map(ClipId).collect()),
        None => Some(s.state.selection.iter().copied().filter(has_objects).collect()).filter(|c: &BTreeSet<ClipId>| !c.is_empty()),
    };
    if let Some(c) = clips.iter().flatten().find(|c| q.find_item(**c).is_none()) {
        return Err(bad(C, format!("no clip {}", c.0)));
    }
    let objects: Option<BTreeSet<ObjectId>> = ids_p(p, "objects", C)?.map(|v| v.into_iter().map(ObjectId).collect());
    if let Some(o) = objects.iter().flatten().find(|o| !s.project.objects.values().flatten().any(|t| t.id == **o)) {
        return Err(bad(C, format!("no object {}", o.0)));
    }
    let zones: Option<BTreeSet<ZoneId>> = ids_p(p, "zones", C)?.map(|v| v.into_iter().map(ZoneId).collect());
    if let Some(z) = zones.iter().flatten().find(|z| !q.zones.iter().any(|x| x.id == **z)) {
        return Err(bad(C, format!("no zone {}", z.0)));
    }
    let anchor = match p.get("anchor") {
        None | Some(Value::Null) => Anchor::BottomCenter,
        Some(v) => match v.as_str() {
            Some("bottom") => Anchor::BottomCenter,
            Some("center") => Anchor::Center,
            _ => return Err(bad(C, "`anchor` is bottom or center")),
        },
    };
    let min_dwell = ticks_p(p, "minDwell", C)?.unwrap_or(Tick(cfa4_time::TICKS_PER_SECOND));
    let request = Request { sequence, clips, objects, zones, anchor, min_dwell };
    let inputs = gather(s, &request).ok_or(EngineError::NoSequence)?;
    if inputs.zones.is_empty() {
        return Err(bad(C, "the sequence has no zone or line yet"));
    }
    if inputs.clips.is_empty() {
        return Err(bad(C, "there is no tracked object to analyze"));
    }
    let id = s.spatial.runs.saturating_add(1);
    let (paths, tracks, skipped) = paths(s, &request, &inputs, id)?;
    let shapes: Vec<ops::Zone> = inputs
        .zones
        .iter()
        .map(|z| ops::Zone {
            id: z.id.0.to_string(),
            shape: match &z.shape {
                ZoneShape::Area { points } => ops::ZoneShape::Polygon(points.clone()),
                ZoneShape::Line { from, to } => ops::ZoneShape::Line { from: *from, to: *to },
            },
        })
        .collect();
    // no gap is bridged here: a frame without a box is one the object was not seen on
    let config = ops::ZoneConfig { anchor, min_dwell, max_gap: Tick::ZERO };
    let events = ops::events(&shapes, &paths, &config).map_err(|e| bad(C, e.to_string()))?;
    s.spatial.runs = id;
    s.spatial.last = Some(Run { id, request, inputs, tracks, events, skipped });
    results(s, &json!({}))
}

fn kind_name(kind: EventKind) -> Option<&'static str> {
    KINDS.iter().find(|(k, _)| *k == kind).map(|(_, n)| *n)
}

fn results(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "spatial.results";
    let kinds: Option<Vec<EventKind>> = match p.get("kinds") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_array()
                .and_then(|l| l.iter().map(|k| KINDS.iter().find(|(_, n)| k.as_str() == Some(n)).map(|(k, _)| *k)).collect::<Option<_>>())
                .ok_or_else(|| bad(C, "`kinds` is a list of zoneEnter, zoneExit, zoneDwell, lineCross"))?,
        ),
    };
    let (clips, objects, zones) = (ids_p(p, "clips", C)?, ids_p(p, "objects", C)?, ids_p(p, "zones", C)?);
    let (from, to) = (ticks_p(p, "from", C)?.unwrap_or(Tick::ZERO), ticks_p(p, "to", C)?.unwrap_or(Tick::MAX));
    let (offset, limit) = (count_p(p, "offset", 0, C)?, count_p(p, "limit", PAGE, C)?.min(MAX_PAGE));
    let Some(run) = &s.spatial.last else { return Ok(json!({"run": null, "events": [], "total": 0, "matching": 0})) };

    let mut matching = 0_usize;
    let mut events = Vec::new();
    for (i, e) in run.events.iter().enumerate() {
        let Some(who) = e.event.subjects.first().and_then(|t| usize::try_from(t.local_id).ok()).and_then(|n| run.tracks.get(n)) else { continue };
        let Some(zone) = e.event.zone.as_ref().and_then(|z| z.parse::<u64>().ok()) else { continue };
        let r = e.event.range;
        let wanted = |set: &Option<BTreeSet<u64>>, id: u64| set.as_ref().is_none_or(|w| w.contains(&id));
        if kinds.as_ref().is_some_and(|k| !k.contains(&e.event.kind))
            || !wanted(&clips, who.clip.0)
            || !wanted(&objects, who.object.0)
            || !wanted(&zones, zone)
            || r.end() <= from
            || r.start >= to
        {
            continue;
        }
        matching += 1;
        if matching <= offset || events.len() >= limit {
            continue;
        }
        events.push(json!({
            "id": i, "kind": kind_name(e.event.kind), "start": r.start.0, "duration": r.duration.0,
            "zone": zone, "clip": who.clip.0, "object": who.object.0,
            "direction": e.crossing.map(|c| match c { ops::Crossing::LeftToRight => "leftToRight", ops::Crossing::RightToLeft => "rightToLeft" }),
        }));
    }
    let counts = ops::count(&run.events);
    let counts: Vec<Value> = run
        .inputs
        .zones
        .iter()
        .map(|z| {
            let c = counts.get(&z.id.0.to_string()).cloned().unwrap_or_default();
            json!({
                "zone": z.id.0, "name": z.name, "entered": c.entered, "left": c.left,
                "leftToRight": c.left_to_right, "rightToLeft": c.right_to_left, "dwell": c.dwell.0, "objects": c.tracks.len(),
            })
        })
        .collect();
    let stale = gather(s, &run.request).is_none_or(|now| now != run.inputs);
    Ok(json!({
        "run": run.id, "sequence": run.request.sequence.0, "stale": stale,
        "anchor": if run.request.anchor == Anchor::Center { "center" } else { "bottom" }, "minDwell": run.request.min_dwell.0,
        "tracks": run.tracks.len(), "skipped": run.skipped, "counts": counts,
        "total": run.events.len(), "matching": matching, "events": events,
    }))
}

fn overlay_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "spatial.overlay.set";
    let mut o = s.state.spatial_overlay.clone();
    for (key, to) in [("zones", &mut o.zones), ("objects", &mut o.objects), ("labels", &mut o.labels)] {
        match p.get(key) {
            None | Some(Value::Null) => {}
            Some(v) => *to = v.as_bool().ok_or_else(|| bad(C, format!("`{key}` is true or false")))?,
        }
    }
    match p.get("hiddenClasses") {
        None | Some(Value::Null) => {}
        Some(v) => {
            o.hidden_classes = v
                .as_array()
                .filter(|l| l.len() <= MAX_CLASSES)
                .and_then(|l| l.iter().map(|c| c.as_str().filter(|c| c.len() <= cfa4_project::object::MAX_TEXT).map(str::to_string)).collect::<Option<_>>())
                .ok_or_else(|| bad(C, format!("`hiddenClasses` is a list of at most {MAX_CLASSES} class names")))?;
        }
    }
    s.state.spatial_overlay = o;
    Ok(state_json(&s.state.spatial_overlay))
}

fn state_json(o: &SpatialOverlay) -> Value {
    json!({"zones": o.zones, "objects": o.objects, "labels": o.labels, "hiddenClasses": o.hidden_classes})
}

/// The `spatial` part of `program.overlay`: the settings, the zones and the object boxes at the
/// playhead (`quad`: TL, TR, BR, BL in frame pixels), whatever is switched on.
pub(crate) fn overlay(s: &Session) -> Value {
    let o = &s.state.spatial_overlay;
    let mut out = state_json(o);
    let (mut zones, mut boxes) = (Vec::new(), Vec::new());
    if let Some(q) = s.active_sequence() {
        if o.zones {
            zones = q.zones.iter().map(crate::spatial_zones::zone_json).collect();
        }
        let ph = s.playhead();
        for it in q.video_tracks.iter().rev().filter(|t| o.objects && t.enabled).filter_map(|t| t.item_at(ph)).filter(|it| it.enabled) {
            let (Some(tracks), Some(size)) = (s.project.objects.get(&it.item), cfa4_render::source_size(&s.project, it.item)) else { continue };
            let m = cfa4_render::motion_matrix(q, it, size, cfa4_render::source_par(&s.project, it.item), it.effect_time_at(ph));
            let media = it.source_time_at(ph);
            for t in tracks.iter().filter(|t| !o.hidden_classes.contains(t.class.as_deref().unwrap_or(""))) {
                let Some(b) = seen_box(t, media).filter(|b| placed(&m, b).is_some()) else { continue };
                let quad =
                    [(b.x, b.y), (b.right(), b.y), (b.right(), b.bottom()), (b.x, b.bottom())].map(|(x, y)| m.apply(Vec2::new(x, y))).map(|v| [v.x, v.y]);
                boxes.push(json!({"object": t.id.0, "clip": it.id.0, "label": t.label, "class": t.class, "quad": quad}));
            }
        }
    }
    out["zoneShapes"] = Value::Array(zones);
    out["boxes"] = Value::Array(boxes);
    out
}
