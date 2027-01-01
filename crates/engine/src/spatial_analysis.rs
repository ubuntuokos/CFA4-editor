//! `spatial.analyze`, `spatial.results`, `spatial.overlay.set`: what the tracked objects of the
//! active sequence do at its zones and lines, how they move and how they lie to each other
//! (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-4, SMI-7).
//!
//! Every object box is placed in the sequence frame as its clip shows it (Motion, speed, holds),
//! once per sequence frame, so an event is on the exact timeline frame it can be seen on. A box
//! that Motion turned counts as the upright box around it. Other effects that move the picture are
//! not followed.
//!
//! Motion is motion on the picture: no camera is known here, so a panning shot moves everything.
//!
//! Results are suggestions: they live in the session, change nothing in the project (that is
//! `spatial.apply`) and are only filtered, never deleted, by `spatial.results`. When a clip, an object or a zone they were made
//! from changes, they are reported as `stale`.

use std::collections::{BTreeMap, BTreeSet};

use cfa4_geom::{Rect, Vec2};
use cfa4_project::object::{ObjectId, ObjectTrack};
use cfa4_project::zone::{Zone, ZoneId, ZoneShape};
use cfa4_project::{ClipId, ItemId, SequenceSettings, Shared, TrackItem};
use cfa4_spatial::join::{self, JoinConfig};
use cfa4_spatial::motion::{self, MotionConfig};
use cfa4_spatial::ops::zone as ops;
use cfa4_spatial::relations::{self, Observed};
use cfa4_spatial::{Anchor, PathSample, TrackPath, scene_events};
use cfa4_spatial_model::{EventKind, FrameId, MAX_COORDINATE, MotionKind, MotionTrajectory, RelationKind, SceneEvent, TrackKey};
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

/// Most samples compared in pairs for the relations of one analysis.
const MAX_PAIR_SAMPLES: usize = 20_000_000;
/// The trajectory is drawn this long before and after the playhead.
const TRAIL: Tick = Tick(2 * cfa4_time::TICKS_PER_SECOND);

/// The four lists of an analysis, by the names the commands use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum List {
    Events,
    Motion,
    Relations,
    Joins,
}

impl List {
    const ALL: [(List, &'static str); 4] = [(List::Events, "events"), (List::Motion, "motion"), (List::Relations, "relations"), (List::Joins, "joins")];

    pub(crate) fn param(p: &Value, cmd: &str) -> Result<(List, &'static str)> {
        match p.get("list") {
            None | Some(Value::Null) => Ok(List::ALL[0]),
            Some(v) => List::ALL.into_iter().find(|(_, n)| v.as_str() == Some(n)).ok_or_else(|| bad(cmd, "`list` is events, motion, relations or joins")),
        }
    }
}

/// Every kind a row can have.
const KINDS: [&str; 21] = [
    "zoneEnter",
    "zoneExit",
    "zoneDwell",
    "lineCross",
    "appear",
    "disappear",
    "stop",
    "approach",
    "still",
    "steady",
    "accelerating",
    "decelerating",
    "turning",
    "leftOf",
    "rightOf",
    "overlaps",
    "inFrontOf",
    "behind",
    "approaching",
    "receding",
    "join",
];

fn event_kind(k: EventKind) -> &'static str {
    match k {
        EventKind::ZoneEnter => "zoneEnter",
        EventKind::ZoneExit => "zoneExit",
        EventKind::ZoneDwell => "zoneDwell",
        EventKind::LineCross => "lineCross",
        EventKind::Appear => "appear",
        EventKind::Disappear => "disappear",
        EventKind::Stop => "stop",
        EventKind::Approach => "approach",
    }
}

fn motion_kind(k: MotionKind) -> &'static str {
    match k {
        MotionKind::Still => "still",
        MotionKind::Steady => "steady",
        MotionKind::Accelerating => "accelerating",
        MotionKind::Decelerating => "decelerating",
        MotionKind::Turning => "turning",
    }
}

fn relation_kind(k: RelationKind) -> &'static str {
    match k {
        RelationKind::LeftOf => "leftOf",
        RelationKind::RightOf => "rightOf",
        RelationKind::Overlaps => "overlaps",
        RelationKind::InFrontOf => "inFrontOf",
        RelationKind::Behind => "behind",
        RelationKind::Approaching => "approaching",
        RelationKind::Receding => "receding",
    }
}

/// What the Program monitor shows of the spatial data (UI state; never part of the picture).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpatialOverlay {
    pub zones: bool,
    pub objects: bool,
    pub labels: bool,
    /// The way of the objects around the playhead, from the last analysis.
    pub trajectories: bool,
    /// Classes whose boxes are not shown; `""` stands for objects without a class.
    pub hidden_classes: BTreeSet<String>,
}

impl Default for SpatialOverlay {
    fn default() -> Self {
        Self { zones: false, objects: false, labels: true, trajectories: false, hidden_classes: BTreeSet::new() }
    }
}

/// The last analysis of the session.
#[derive(Debug, Default)]
pub struct SpatialSession {
    runs: u64,
    last: Option<Run>,
}

#[derive(Debug)]
pub(crate) struct Run {
    pub(crate) id: u64,
    request: Request,
    inputs: Inputs,
    tracks: Vec<Subject>,
    events: Vec<Finding>,
    motion: Vec<Finding>,
    relations: Vec<Finding>,
    /// Two tracks of one clip that may be the same object; the range is the time between them.
    joins: Vec<Finding>,
    trajectories: Vec<MotionTrajectory>,
    counts: Vec<ops::ZoneCount>,
    /// Too many objects at once to compare them in pairs.
    too_many: bool,
    /// Boxes left out because they are empty or not a usable number.
    skipped: usize,
}

/// One row of a result list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Finding {
    pub(crate) kind: &'static str,
    pub(crate) range: TimeRange,
    /// Whom it is about; a relation, an approach and a join have two.
    pub(crate) who: Subject,
    pub(crate) other: Option<Subject>,
    pub(crate) zone: Option<u64>,
    direction: Option<&'static str>,
    score: f32,
}

impl Run {
    pub(crate) fn sequence(&self) -> ItemId {
        self.request.sequence
    }

    pub(crate) fn list(&self, list: List) -> &[Finding] {
        match list {
            List::Events => &self.events,
            List::Motion => &self.motion,
            List::Relations => &self.relations,
            List::Joins => &self.joins,
        }
    }

    pub(crate) fn object(&self, id: ObjectId) -> Option<&ObjectTrack> {
        self.inputs.clips.iter().flat_map(|(_, t)| t).find(|t| t.id == id)
    }

    pub(crate) fn zone_name(&self, id: u64) -> &str {
        self.inputs.zones.iter().find(|z| z.id.0 == id).map_or("", |z| &z.name)
    }

    /// True when a clip, an object or a zone it was made from is no longer the same.
    pub(crate) fn is_stale(&self, s: &Session) -> bool {
        gather(s, &self.request).is_none_or(|now| !now.same_as(&self.inputs))
    }
}

impl SpatialSession {
    pub(crate) fn last(&self) -> Option<&Run> {
        self.last.as_ref()
    }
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
#[derive(Debug)]
struct Inputs {
    settings: SequenceSettings,
    zones: Vec<Zone>,
    clips: Vec<(Shared<TrackItem>, Vec<ObjectTrack>)>,
}

/// The same as [`Inputs`] in the project as it is now.
struct Current<'a> {
    settings: &'a SequenceSettings,
    zones: Vec<&'a Zone>,
    clips: Vec<(&'a Shared<TrackItem>, Vec<&'a ObjectTrack>)>,
}

impl Current<'_> {
    fn same_as(&self, i: &Inputs) -> bool {
        *self.settings == i.settings
            && self.zones.iter().copied().eq(&i.zones)
            && self.clips.len() == i.clips.len()
            && self.clips.iter().zip(&i.clips).all(|((a, x), (b, y))| *a == b && x.iter().copied().eq(y))
    }

    fn to_owned(&self) -> Inputs {
        Inputs {
            settings: self.settings.clone(),
            zones: self.zones.iter().copied().cloned().collect(),
            clips: self.clips.iter().map(|(it, t)| ((*it).clone(), t.iter().copied().cloned().collect())).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Subject {
    pub(crate) clip: ClipId,
    pub(crate) object: ObjectId,
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "spatial.analyze",
            label: "Analyze Tracked Objects",
            menu: &[],
            shortcut: None,
            params: r#"{"clips":[id]? (default: the selected clips that have objects, else all),"objects":[id]?,"zones":[id]?,"anchor":"bottom"|"center"?,"minDwell":ticks? (default 1 s)}"#,
            enabled: has_seq,
            run: analyze,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "spatial.results",
            label: "Spatial Analysis Results",
            menu: &[],
            shortcut: None,
            params: r#"{"list":"events"|"motion"|"relations"|"joins"? (default events),"kinds":[s]?,"clips":[id]?,"objects":[id]?,"zones":[id]?,"from":ticks?,"to":ticks?,"offset":n?,"limit":n?}"#,
            enabled: always,
            run: results,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "spatial.overlay.set",
            label: "Set Spatial Overlay",
            menu: &[],
            shortcut: None,
            params: r#"{"zones":bool?,"objects":bool?,"labels":bool?,"trajectories":bool?,"hiddenClasses":[s]? ("" = objects without a class)}"#,
            enabled: always,
            run: overlay_set,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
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

fn gather<'a>(s: &'a Session, r: &Request) -> Option<Current<'a>> {
    let q = s.project.sequence(r.sequence)?;
    let mut clips = Vec::new();
    for it in q.video_tracks.iter().filter(|t| t.enabled).flat_map(|t| &t.items).filter(|it| it.enabled) {
        if r.clips.as_ref().is_some_and(|c| !c.contains(&it.id)) {
            continue;
        }
        let Some(tracks) = s.project.objects.get(&it.item) else { continue };
        let tracks: Vec<&ObjectTrack> = tracks.iter().filter(|t| r.objects.as_ref().is_none_or(|o| o.contains(&t.id))).collect();
        if !tracks.is_empty() {
            clips.push((it, tracks));
        }
    }
    let zones = q.zones.iter().filter(|z| r.zones.as_ref().is_none_or(|w| w.contains(&z.id))).collect();
    Some(Current { settings: &q.settings, zones, clips })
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

/// The boxes of the objects of one clip.
struct ClipPaths {
    /// The frames of the clip.
    span: TimeRange,
    /// Its tracks in [`Placed::paths`].
    tracks: std::ops::Range<usize>,
}

struct Placed {
    paths: Vec<TrackPath>,
    subjects: Vec<Subject>,
    clips: Vec<ClipPaths>,
    skipped: usize,
}

/// The boxes of every object in the sequence frame, one per sequence frame.
fn paths(s: &Session, r: &Request, inputs: &Inputs, run: u64) -> Result<Placed> {
    const C: &str = "spatial.analyze";
    let q = s.project.sequence(r.sequence).ok_or(EngineError::NoSequence)?;
    let rate = q.frame_rate();
    let mut out = Placed { paths: Vec::new(), subjects: Vec::new(), clips: Vec::new(), skipped: 0 };
    let mut boxes = 0_usize;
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
        let mut span: Option<TimeRange> = None;
        let mut of_clip: Vec<Vec<PathSample>> = tracks.iter().map(|_| Vec::new()).collect();
        for f in first..=last {
            // a clip may start between two frames: its first picture is the next one
            let (t, next) = (rate.tick_of(f), rate.tick_of(f + 1));
            if t < start || t >= it.end() {
                continue;
            }
            span = Some(TimeRange::from_bounds(span.map_or(t, |s| s.start), next));
            let m = cfa4_render::placement_matrix(&s.project, q, it, size, par, t, it.effect_time_at(t));
            let media = it.source_time_at(t);
            for (track, samples) in tracks.iter().zip(&mut of_clip) {
                let Some(b) = seen_box(track, media) else { continue };
                match placed(&m, &b) {
                    Some(rect) => samples.push(PathSample { range: TimeRange::from_bounds(t, next), rect }),
                    None => out.skipped += 1,
                }
            }
        }
        let before = out.paths.len();
        for (track, samples) in tracks.iter().zip(of_clip) {
            out.paths.push(TrackPath { track: key(run, out.subjects.len()), samples });
            out.subjects.push(Subject { clip: it.id, object: track.id });
        }
        if let Some(span) = span {
            out.clips.push(ClipPaths { span, tracks: before..out.paths.len() });
        }
    }
    Ok(out)
}

/// Turns the results of `cfa4-spatial` into rows; a track key leads back to its subject.
struct Rows<'a>(&'a [Subject]);

impl Rows<'_> {
    fn subject(&self, t: &TrackKey) -> Option<Subject> {
        self.0.get(usize::try_from(t.local_id).ok()?).copied()
    }

    fn event(&self, e: &SceneEvent, direction: Option<&'static str>) -> Option<Finding> {
        Some(Finding {
            kind: event_kind(e.kind),
            range: e.range,
            who: self.subject(e.subjects.first()?)?,
            other: e.subjects.get(1).and_then(|t| self.subject(t)),
            zone: e.zone.as_ref().and_then(|z| z.parse().ok()),
            direction,
            score: e.score,
        })
    }

    fn row(&self, kind: &'static str, range: TimeRange, who: &TrackKey, other: Option<&TrackKey>, score: f32) -> Option<Finding> {
        let other = match other {
            Some(t) => Some(self.subject(t)?),
            None => None,
        };
        Some(Finding { kind, range, who: self.subject(who)?, other, zone: None, direction: None, score })
    }
}

/// Which tracks of one clip may be one object that was hidden for a while. Only tracks of the same
/// class are compared, and only those that are nowhere in the media at the same time.
fn joins(
    placed: &Placed,
    inputs: &Inputs,
    config: &MotionConfig,
    rows: &Rows<'_>,
) -> std::result::Result<(Vec<Finding>, bool), cfa4_spatial_model::SpatialError> {
    let object = |o: ObjectId| inputs.clips.iter().flat_map(|(_, t)| t).find(|t| t.id == o);
    let (mut out, mut too_many): (Vec<Finding>, bool) = (Vec::new(), false);
    let mut known = BTreeSet::new();
    for clip in &placed.clips {
        let mut classes: BTreeMap<Option<&str>, Vec<TrackPath>> = BTreeMap::new();
        for (path, who) in placed.paths.iter().zip(&placed.subjects).skip(clip.tracks.start).take(clip.tracks.len()) {
            classes.entry(object(who.object).and_then(|t| t.class.as_deref())).or_default().push(path.clone());
        }
        for paths in classes.into_values() {
            if paths.len() > join::MAX_TRACKS {
                too_many = true;
                continue;
            }
            for j in join::propose(&paths, config, &JoinConfig::default())? {
                let Some(row) = rows.row("join", j.hidden, &j.earlier, Some(&j.later), j.score) else { continue };
                let Some(b) = row.other.map(|o| o.object) else { continue };
                let a = row.who.object;
                let apart = object(a).zip(object(b)).is_some_and(|(x, y)| can_join(x, y));
                // the same media in two clips gives the same proposal twice
                if apart && known.insert((a.min(b), a.max(b))) {
                    out.push(row);
                }
            }
        }
    }
    out.sort_by_key(|f| f.range.start);
    Ok((out, too_many))
}

/// Two tracks can be one object only if one ends before the other starts.
pub(crate) fn can_join(a: &ObjectTrack, b: &ObjectTrack) -> bool {
    a.time_range().zip(b.time_range()).is_some_and(|((a0, a1), (b0, b1))| a1 < b0 || b1 < a0)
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
    let inputs = gather(s, &request).ok_or(EngineError::NoSequence)?.to_owned();
    if inputs.clips.is_empty() {
        return Err(bad(C, "there is no tracked object to analyze"));
    }
    let id = s.spatial.runs.saturating_add(1);
    let placed = paths(s, &request, &inputs, id)?;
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
    let failed = |e: cfa4_spatial_model::SpatialError| bad(C, e.to_string());
    let rows = Rows(&placed.subjects);
    let zone_events = if shapes.is_empty() { Vec::new() } else { ops::events(&shapes, &placed.paths, &config).map_err(failed)? };
    let counts = ops::count(&zone_events);
    let counts = shapes.iter().map(|z| counts.get(&z.id).cloned().unwrap_or_default()).collect();
    let mut events: Vec<Finding> = zone_events
        .iter()
        .filter_map(|e| {
            let way = e.crossing.map(|c| match c {
                ops::Crossing::LeftToRight => "leftToRight",
                ops::Crossing::RightToLeft => "rightToLeft",
            });
            rows.event(&e.event, way)
        })
        .collect();

    let motion_config = MotionConfig::for_image(inputs.settings.width, inputs.settings.height);
    let space = FrameId(0);
    let (mut segments, mut trajectories) = (Vec::new(), Vec::new());
    for path in placed.paths.iter().filter(|p| !p.samples.is_empty()) {
        let m = motion::on_picture(path, anchor, space, &motion_config).map_err(failed)?;
        segments.extend(m.segments);
        trajectories.push(m.trajectory);
    }
    // an object that is there when its clip starts did not appear: the cut brought it
    for clip in &placed.clips {
        let of_clip = placed.paths.get(clip.tracks.clone()).unwrap_or_default();
        let own: Vec<_> = segments.iter().filter(|g| usize::try_from(g.track.local_id).is_ok_and(|n| clip.tracks.contains(&n))).cloned().collect();
        events.extend(scene_events(clip.span, of_clip, &own, &[]).map_err(failed)?.iter().filter_map(|e| rows.event(e, None)));
    }
    let mut pairs = 0_usize;
    for (i, p) in placed.paths.iter().enumerate() {
        pairs = pairs.saturating_add(p.samples.len().saturating_mul(i));
    }
    let mut too_many = placed.paths.len() > relations::MAX_TRACKS || pairs > MAX_PAIR_SAMPLES;
    let related = if too_many {
        Vec::new()
    } else {
        let observed: Vec<_> = placed.paths.iter().map(|path| Observed { path, distances: None }).collect();
        relations::relations(&observed, &motion_config).map_err(failed)?
    };
    events.extend(scene_events(TimeRange::default(), &[], &[], &related).map_err(failed)?.iter().filter_map(|e| rows.event(e, None)));
    events.sort_by_key(|e| e.range.start);
    let (joins, more) = joins(&placed, &inputs, &motion_config, &rows).map_err(failed)?;
    too_many |= more;
    let mut motion: Vec<Finding> = segments.iter().filter_map(|g| rows.row(motion_kind(g.kind), g.range, &g.track, None, g.score)).collect();
    motion.sort_by_key(|e| e.range.start);
    let relations = related.iter().filter_map(|r| rows.row(relation_kind(r.kind), r.range, &r.subject, Some(&r.object), r.score)).collect();

    let Placed { subjects: tracks, skipped, .. } = placed;
    s.spatial.runs = id;
    s.spatial.last = Some(Run { id, request, inputs, tracks, events, motion, relations, joins, trajectories, counts, too_many, skipped });
    results(s, &json!({}))
}

fn results(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "spatial.results";
    let (list, list_name) = List::param(p, C)?;
    let kinds: Option<Vec<&'static str>> = match p.get("kinds") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_array()
                .and_then(|l| l.iter().map(|k| KINDS.into_iter().find(|n| k.as_str() == Some(n))).collect::<Option<_>>())
                .ok_or_else(|| bad(C, format!("`kinds` is a list of {}", KINDS.join(", "))))?,
        ),
    };
    let (clips, objects, zones) = (ids_p(p, "clips", C)?, ids_p(p, "objects", C)?, ids_p(p, "zones", C)?);
    let (from, to) = (ticks_p(p, "from", C)?.unwrap_or(Tick::ZERO), ticks_p(p, "to", C)?.unwrap_or(Tick::MAX));
    let (offset, limit) = (count_p(p, "offset", 0, C)?, count_p(p, "limit", PAGE, C)?.min(MAX_PAGE));
    let Some(run) = &s.spatial.last else {
        let mut none = json!({"run": null, "list": list_name, "total": 0, "matching": 0});
        none[list_name] = json!([]);
        return Ok(none);
    };

    let all = run.list(list);
    let mut matching = 0_usize;
    let mut shown = Vec::new();
    for (i, e) in all.iter().enumerate() {
        let wanted = |set: &Option<BTreeSet<u64>>, ids: [Option<u64>; 2]| set.as_ref().is_none_or(|w| ids.into_iter().flatten().any(|id| w.contains(&id)));
        if kinds.as_ref().is_some_and(|k| !k.contains(&e.kind))
            || !wanted(&clips, [Some(e.who.clip.0), e.other.map(|o| o.clip.0)])
            || !wanted(&objects, [Some(e.who.object.0), e.other.map(|o| o.object.0)])
            || !wanted(&zones, [e.zone, None])
            || e.range.end() <= from
            || e.range.start >= to
        {
            continue;
        }
        matching += 1;
        if matching <= offset || shown.len() >= limit {
            continue;
        }
        shown.push(json!({
            "id": i, "kind": e.kind, "start": e.range.start.0, "duration": e.range.duration.0,
            "zone": e.zone, "clip": e.who.clip.0, "object": e.who.object.0,
            "otherClip": e.other.map(|o| o.clip.0), "otherObject": e.other.map(|o| o.object.0),
            "direction": e.direction, "score": e.score,
        }));
    }
    let counts: Vec<Value> = run
        .inputs
        .zones
        .iter()
        .zip(&run.counts)
        .map(|(z, c)| {
            json!({
                "zone": z.id.0, "name": z.name, "entered": c.entered, "left": c.left,
                "leftToRight": c.left_to_right, "rightToLeft": c.right_to_left, "dwell": c.dwell.0, "objects": c.tracks.len(),
            })
        })
        .collect();
    let mut out = json!({
        "run": run.id, "sequence": run.request.sequence.0, "stale": run.is_stale(s),
        "anchor": if run.request.anchor == Anchor::Center { "center" } else { "bottom" }, "minDwell": run.request.min_dwell.0,
        "tracks": run.tracks.len(), "skipped": run.skipped, "counts": counts,
        "cameraCompensated": false, "tooManyToCompare": run.too_many,
        "list": list_name, "total": all.len(), "matching": matching,
    });
    out[list_name] = Value::Array(shown);
    Ok(out)
}

fn overlay_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "spatial.overlay.set";
    let mut o = s.state.spatial_overlay.clone();
    for (key, to) in [("zones", &mut o.zones), ("objects", &mut o.objects), ("labels", &mut o.labels), ("trajectories", &mut o.trajectories)] {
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
    json!({"zones": o.zones, "objects": o.objects, "labels": o.labels, "trajectories": o.trajectories, "hiddenClasses": o.hidden_classes})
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
            let m = cfa4_render::placement_matrix(&s.project, q, it, size, cfa4_render::source_par(&s.project, it.item), ph, it.effect_time_at(ph));
            let media = it.source_time_at(ph);
            for t in tracks.iter().filter(|t| !o.hidden_classes.contains(t.class.as_deref().unwrap_or(""))) {
                let Some(b) = seen_box(t, media).filter(|b| placed(&m, b).is_some()) else { continue };
                let quad =
                    [(b.x, b.y), (b.right(), b.y), (b.right(), b.bottom()), (b.x, b.bottom())].map(|(x, y)| m.apply(Vec2::new(x, y))).map(|v| [v.x, v.y]);
                boxes.push(json!({"object": t.id.0, "clip": it.id.0, "label": t.label, "class": t.class, "quad": quad}));
            }
        }
    }
    out["paths"] = Value::Array(if o.trajectories { trails(s) } else { Vec::new() });
    out["zoneShapes"] = Value::Array(zones);
    out["boxes"] = Value::Array(boxes);
    out
}

/// The way of every object of the clips at the playhead, [`TRAIL`] before and after it, broken
/// where the object was not seen. Nothing when the last analysis is out of date.
fn trails(s: &Session) -> Vec<Value> {
    let Some(run) = s.spatial.last.as_ref().filter(|r| Some(r.request.sequence) == s.state.active_sequence && !r.is_stale(s)) else { return Vec::new() };
    let ph = s.playhead();
    let frame = run.inputs.settings.frame_rate.tick_of(1);
    let here: Vec<ClipId> = run.inputs.clips.iter().filter(|(it, _)| it.start <= ph && ph < it.end()).map(|(it, _)| it.id).collect();
    let mut out = Vec::new();
    for t in &run.trajectories {
        let Some(who) = usize::try_from(t.track.local_id).ok().and_then(|n| run.tracks.get(n)).filter(|w| here.contains(&w.clip)) else { continue };
        let class = run.object(who.object).and_then(|o| o.class.as_deref()).unwrap_or("");
        if s.state.spatial_overlay.hidden_classes.contains(class) {
            continue;
        }
        let from = t.samples.partition_point(|x| x.time < ph - TRAIL);
        let to = t.samples.partition_point(|x| x.time <= ph + TRAIL);
        for piece in t.samples.get(from..to).unwrap_or_default().chunk_by(|a, b| b.time - a.time < frame + frame) {
            let points: Vec<[f64; 2]> = piece.iter().map(|x| [x.position.x, x.position.y]).collect();
            out.push(json!({"object": who.object.0, "clip": who.clip.0, "points": points}));
        }
    }
    out
}
