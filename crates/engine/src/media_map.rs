//! `mi.map`: the Media Context Map of the open project (CFA4-KATOPSIS-ADAPTATION-001, KA-F1).
//!
//! The map is a computed view, never a store: every call reads the project (which is the
//! authority for structure) and the media index (through [`cfa4_mi::MediaIndex`]), and the same
//! input gives the same answer. Without an index the project part is still answered. Nothing here
//! writes: a changed, moved or missing file simply changes what the next call returns.

use std::collections::{BTreeMap, BTreeSet};

use cfa4_mi::{MapAsset, MapSegment, Provenance, SegmentKind};
use cfa4_project::{ItemId, ItemKind, Marker, MarkerKind, MediaRef, Sequence, TrackItem};
use cfa4_time::Tick;
use serde_json::{Map, Value, json};

use crate::commands::{bad, str_p, u64_p};
use crate::{Result, Session};

const CMD: &str = "mi.map";
/// Default and largest number of entities of one answer.
const DEFAULT_LIMIT: u64 = 200;
const MAX_LIMIT: u64 = 1_000;
/// At most this many relations of one answer.
const MAX_RELATIONS: usize = 4_000;
/// How many following segments of the same file are compared for overlaps.
const OVERLAP_LOOKAHEAD: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Project,
    Sequence,
    Clip,
    Scene,
}

/// A half-open range in ticks, in media or timeline time.
#[derive(Clone, Copy)]
struct Span {
    start: i64,
    end: i64,
}

impl Span {
    fn overlaps(self, other: Span) -> bool {
        self.start < other.end && other.start < self.end
    }
}

fn range_json(span: Span, time_base: &str) -> Value {
    json!({ "start": span.start, "end": span.end, "timeBase": time_base })
}

struct Entity {
    id: String,
    provenance: Provenance,
    body: Map<String, Value>,
}

struct Relation {
    kind: &'static str,
    from: String,
    to: String,
    range: Option<Value>,
}

#[derive(Default)]
struct Graph {
    entities: Vec<Entity>,
    seen: BTreeSet<String>,
    relations: Vec<Relation>,
}

impl Graph {
    fn add(&mut self, id: &str, kind: &str, provenance: Provenance, extra: Value) {
        if !self.seen.insert(id.to_owned()) {
            return;
        }
        let mut body = match extra {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        body.insert("id".into(), Value::String(id.to_owned()));
        body.insert("type".into(), Value::String(kind.to_owned()));
        self.entities.push(Entity { id: id.to_owned(), provenance, body });
    }

    fn link(&mut self, kind: &'static str, from: &str, to: &str, range: Option<Value>) {
        self.relations.push(Relation { kind, from: from.to_owned(), to: to.to_owned(), range });
    }
}

/// The source range a clip shows, in media time.
fn source_span(it: &TrackItem) -> Option<Span> {
    let last = it.duration.0.checked_sub(1)?;
    if last < 0 {
        return None;
    }
    let a = it.source_time_at(it.start).0;
    let b = it.source_time_at(Tick(it.start.0.saturating_add(last))).0;
    Some(Span { start: a.min(b).max(0), end: a.max(b).saturating_add(1).max(1) })
}

fn marker_provenance(m: &Marker) -> Provenance {
    // a segmentation marker may come from a detector; the project does not record which
    if m.kind == MarkerKind::Segmentation { Provenance::Unknown } else { Provenance::Human }
}

fn add_markers(g: &mut Graph, owner: &str, markers: &[Marker], time_base: &str) {
    for m in markers {
        let id = format!("marker:{}", m.id.0);
        let span = Span { start: m.start.0, end: m.start.0.saturating_add(m.duration.0) };
        g.add(&id, "marker", marker_provenance(m), json!({ "name": m.name, "comment": m.comment, "range": range_json(span, time_base) }));
        g.link("annotated_by", owner, &id, Some(range_json(span, time_base)));
    }
}

/// The media item behind `item` (a subclip points at its parent) and its file.
fn media_of(s: &Session, item: ItemId) -> Option<(ItemId, String, bool)> {
    let mut id = item;
    // a broken chain of subclips ends the walk instead of looping
    for _ in 0..32 {
        match &s.project.items.get(&id)?.kind {
            ItemKind::Subclip { parent, .. } => id = *parent,
            ItemKind::Media(m) => {
                return match &m.media {
                    MediaRef::File { path } => Some((id, path.clone(), m.offline)),
                    MediaRef::Generator(_) => None,
                };
            }
            _ => return None,
        }
    }
    None
}

struct Request {
    scope: Scope,
    target: Option<String>,
    window: Option<Span>,
    offset: usize,
    limit: usize,
    provenance: Option<Provenance>,
    relation: Option<String>,
}

fn parse(p: &Value) -> Result<Request> {
    let scope = match str_p(p, "scope").unwrap_or("project") {
        "project" => Scope::Project,
        "sequence" => Scope::Sequence,
        "clip" => Scope::Clip,
        "scene" => Scope::Scene,
        other => return Err(bad(CMD, format!("unknown scope `{other}` (project, sequence, clip, scene)"))),
    };
    let target = match p.get("target") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if !t.is_empty() && t.len() <= 128 => Some(t.clone()),
        Some(Value::Number(n)) if n.is_u64() => Some(n.to_string()),
        Some(_) => return Err(bad(CMD, "`target` is an id (a number, or a segment id)")),
    };
    let tick = |key: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().filter(|t| *t >= 0).map(Some).ok_or_else(|| bad(CMD, format!("`{key}` is a tick count of at least 0"))),
    };
    let window = match (tick("from")?, tick("to")?) {
        (None, None) => None,
        (from, to) => {
            let span = Span { start: from.unwrap_or(0), end: to.unwrap_or(i64::MAX) };
            if span.end <= span.start {
                return Err(bad(CMD, "`to` must be after `from`"));
            }
            if !matches!(scope, Scope::Sequence | Scope::Clip) {
                return Err(bad(CMD, "`from`/`to` are timeline ticks: they apply to the sequence and clip scopes"));
            }
            Some(span)
        }
    };
    let limit = u64_p(p, "limit").unwrap_or(DEFAULT_LIMIT);
    if limit == 0 || limit > MAX_LIMIT {
        return Err(bad(CMD, format!("`limit` is 1..={MAX_LIMIT}")));
    }
    let provenance = match str_p(p, "provenance") {
        None => None,
        Some(text) => Some(serde_json::from_value(Value::String(text.to_owned())).map_err(|_| bad(CMD, format!("unknown provenance `{text}`")))?),
    };
    Ok(Request {
        scope,
        target,
        window,
        offset: usize::try_from(u64_p(p, "offset").unwrap_or(0)).map_err(|_| bad(CMD, "`offset` is too large"))?,
        limit: usize::try_from(limit).map_err(|_| bad(CMD, "`limit` is too large"))?,
        provenance,
        relation: str_p(p, "relation").map(str::to_owned),
    })
}

/// The clips of a scope: `(sequence, track index in all tracks, clip)`.
struct ClipRef<'a> {
    seq: ItemId,
    track: cfa4_project::TrackId,
    clip: &'a TrackItem,
}

fn clips_of<'a>(seq_id: ItemId, seq: &'a Sequence) -> impl Iterator<Item = ClipRef<'a>> {
    seq.video_tracks.iter().chain(&seq.audio_tracks).flat_map(move |t| t.items.iter().map(move |c| ClipRef { seq: seq_id, track: t.id, clip: c }))
}

fn sequences(s: &Session) -> impl Iterator<Item = (ItemId, &Sequence)> {
    s.project.items.values().filter_map(|i| i.as_sequence().map(|q| (i.id, q)))
}

/// What the scope selects from the project, before the index is asked.
struct Selection<'a> {
    sequences: Vec<ItemId>,
    clips: Vec<ClipRef<'a>>,
    /// Media items of the scope (the file items the selected clips use, or all of them).
    items: BTreeSet<ItemId>,
}

fn select<'a>(s: &'a Session, req: &Request) -> Result<Selection<'a>> {
    let mut sel = Selection { sequences: Vec::new(), clips: Vec::new(), items: BTreeSet::new() };
    let number =
        |what: &str| req.target.as_deref().and_then(|t| t.parse::<u64>().ok()).ok_or_else(|| bad(CMD, format!("the {what} scope needs `target`: its id")));
    match req.scope {
        Scope::Project | Scope::Scene => {
            for (id, q) in sequences(s) {
                sel.sequences.push(id);
                sel.clips.extend(clips_of(id, q));
            }
            sel.items.extend(s.project.items.keys().copied());
        }
        Scope::Sequence => {
            let id = match req.target {
                Some(_) => ItemId(number("sequence")?),
                None => s.state.active_sequence.ok_or_else(|| bad(CMD, "no active sequence: give `target`"))?,
            };
            let q = s.project.items.get(&id).and_then(|i| i.as_sequence()).ok_or_else(|| bad(CMD, "no such sequence"))?;
            sel.sequences.push(id);
            sel.clips.extend(clips_of(id, q));
        }
        Scope::Clip => {
            let id = number("clip")?;
            let found = sequences(s).find_map(|(seq, q)| clips_of(seq, q).find(|c| c.clip.id.0 == id)).ok_or_else(|| bad(CMD, "no such clip"))?;
            sel.sequences.push(found.seq);
            sel.clips.push(found);
        }
    }
    if let Some(window) = req.window {
        sel.clips.retain(|c| window.overlaps(Span { start: c.clip.start.0, end: c.clip.end().0 }));
    }
    if matches!(req.scope, Scope::Sequence | Scope::Clip) {
        sel.items.extend(sel.clips.iter().map(|c| c.clip.item));
        // a subclip keeps its parent file in the scope
        let parents: Vec<ItemId> = sel.items.iter().filter_map(|id| media_of(s, *id).map(|(m, _, _)| m)).collect();
        sel.items.extend(parents);
    }
    Ok(sel)
}

/// The index's rows for `paths`, or why there are none.
fn index_rows(s: &Session, paths: &[String]) -> (BTreeMap<String, MapAsset>, Value) {
    let Some(index) = s.media_index.as_deref() else {
        return (BTreeMap::new(), json!({ "available": false, "reason": "the media index is not available" }));
    };
    let mut rows = BTreeMap::new();
    let mut truncated = false;
    for chunk in paths.chunks(cfa4_mi::map::MAX_MAP_PATHS) {
        match index.segments(chunk) {
            Ok(answer) => {
                truncated |= answer.truncated;
                rows.extend(answer.assets.into_iter().map(|a| (a.path.clone(), a)));
            }
            Err(e) => return (BTreeMap::new(), json!({ "available": false, "reason": e.to_string() })),
        }
    }
    (rows, json!({ "available": true, "truncated": truncated }))
}

fn segment_entity(g: &mut Graph, owner: &str, seg: &MapSegment, active: bool) {
    let id = format!("segment:{}", seg.id);
    let span = Span { start: seg.anchor.start().0, end: seg.anchor.end().0 };
    let mut extra = json!({ "kind": seg.kind.as_str(), "range": range_json(span, "media"), "active": active });
    if let Some(m) = extra.as_object_mut() {
        for (key, value) in [("text", &seg.text), ("lang", &seg.lang), ("speakerName", &seg.speaker_name)] {
            if let Some(v) = value {
                m.insert(key.into(), Value::String(v.clone()));
            }
        }
        if !seg.evidence.is_empty() {
            m.insert("evidence".into(), serde_json::to_value(&seg.evidence).unwrap_or(Value::Null));
        }
    }
    g.add(&id, "segment", seg.provenance, extra);
    g.link("contains", owner, &id, Some(range_json(span, "media")));
    if seg.text.is_some() {
        g.link("transcribed_from", &id, owner, Some(range_json(span, "media")));
    }
    for evidence in &seg.evidence {
        let analyzer = match &evidence.model_id {
            Some(model) => format!("analyzer:{model}"),
            None => format!("analyzer:{}", evidence.kind),
        };
        g.add(&analyzer, "analyzer", Provenance::MachineExtracted, json!({ "kind": evidence.kind, "modelId": evidence.model_id }));
        g.link("analyzed_by", &id, &analyzer, Some(range_json(span, "media")));
    }
}

/// `overlaps` between segments of different kinds of one file.
fn overlaps(g: &mut Graph, segments: &[&MapSegment]) {
    for (i, a) in segments.iter().enumerate() {
        for b in segments.iter().skip(i + 1).take(OVERLAP_LOOKAHEAD) {
            if b.anchor.start().0 >= a.anchor.end().0 {
                break;
            }
            if a.kind != b.kind
                && let Some(common) = a.anchor.intersection(&b.anchor)
            {
                let span = Span { start: common.start().0, end: common.end().0 };
                g.link("overlaps", &format!("segment:{}", a.id), &format!("segment:{}", b.id), Some(range_json(span, "media")));
            }
        }
    }
}

/// `mi.map`: entities and typed relations of the project, with provenance and exact ranges.
pub(crate) fn map(s: &mut Session, p: &Value) -> Result<Value> {
    let req = parse(p)?;
    let sel = select(s, &req)?;

    let files: BTreeMap<ItemId, (String, bool)> = sel.items.iter().filter_map(|id| media_of(s, *id).map(|(m, path, offline)| (m, (path, offline)))).collect();
    let paths: Vec<String> = files.values().map(|(p, _)| p.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    let (rows, index) = index_rows(s, &paths);
    let missing: BTreeMap<ItemId, bool> = files
        .iter()
        .map(|(id, (path, offline))| (*id, *offline || rows.get(path).is_some_and(|a| a.missing) || !std::path::Path::new(path).exists()))
        .collect();

    // the scene scope keeps one scene and what overlaps it
    let scene: Option<(String, Span)> = match req.scope {
        Scope::Scene => {
            let want = req.target.as_deref().ok_or_else(|| bad(CMD, "the scene scope needs `target`: a segment id"))?;
            let want = want.strip_prefix("segment:").unwrap_or(want);
            let found = rows.values().find_map(|a| {
                a.segments
                    .iter()
                    .find(|x| x.id == want && matches!(x.kind, SegmentKind::Scene | SegmentKind::Shot))
                    .map(|x| (a.path.clone(), Span { start: x.anchor.start().0, end: x.anchor.end().0 }))
            });
            Some(found.ok_or_else(|| bad(CMD, "no such scene or shot in the media index"))?)
        }
        _ => None,
    };
    let clips: Vec<&ClipRef<'_>> = sel
        .clips
        .iter()
        .filter(|c| match &scene {
            Some((path, span)) => media_of(s, c.clip.item).is_some_and(|(_, p, _)| p == *path) && source_span(c.clip).is_some_and(|src| src.overlaps(*span)),
            None => true,
        })
        .collect();

    let mut g = Graph::default();
    let project_id = format!("project:{}", if s.project.project_uuid.is_empty() { "unsaved" } else { &s.project.project_uuid });
    g.add(&project_id, "project", Provenance::SourceDerived, json!({ "name": s.project.name }));

    let item_ids: BTreeSet<ItemId> = match &scene {
        Some((path, _)) => files.iter().filter(|(_, (p, _))| p == path).map(|(id, _)| *id).chain(clips.iter().map(|c| c.clip.item)).collect(),
        None => sel.items.clone(),
    };
    for id in &item_ids {
        let Some(item) = s.project.items.get(id) else { continue };
        let node = format!("item:{}", id.0);
        match &item.kind {
            ItemKind::Sequence(_) => continue,
            ItemKind::Subclip { parent, range, .. } => {
                let span = Span { start: range.start.0, end: range.start.0.saturating_add(range.duration.0) };
                g.add(&node, "subclip", Provenance::Human, json!({ "name": item.name, "range": range_json(span, "media") }));
                g.link("derived_from", &node, &format!("item:{}", parent.0), Some(range_json(span, "media")));
            }
            ItemKind::Media(m) => {
                let mut extra = json!({ "name": item.name, "durationTicks": m.duration().0 });
                if let (Some(map), MediaRef::File { path }) = (extra.as_object_mut(), &m.media) {
                    let gone = missing.get(id).copied().unwrap_or(false);
                    map.insert("path".into(), Value::String(path.clone()));
                    map.insert("missing".into(), Value::Bool(gone));
                    map.insert("active".into(), Value::Bool(!gone));
                    let state = rows.get(path).map_or_else(|| json!("not_indexed"), |a| serde_json::to_value(a.state).unwrap_or(Value::Null));
                    map.insert("indexState".into(), state);
                }
                g.add(&node, "media", Provenance::SourceDerived, extra);
                if let Some(proxy) = &m.proxy {
                    let proxy_id = format!("proxy:{}", id.0);
                    let path = match proxy {
                        MediaRef::File { path } => Some(path.clone()),
                        MediaRef::Generator(_) => None,
                    };
                    g.add(&proxy_id, "proxy", Provenance::MachineExtracted, json!({ "path": path, "stale": m.proxy_is_stale() }));
                    g.link("derived_from", &proxy_id, &node, None);
                }
                add_markers(&mut g, &node, &m.markers, "media");
            }
            _ => g.add(&node, "item", Provenance::MachineExtracted, json!({ "name": item.name })),
        }
        g.link("contains", &project_id, &node, None);
    }

    for seq_id in &sel.sequences {
        let Some(item) = s.project.items.get(seq_id) else { continue };
        let Some(seq) = item.as_sequence() else { continue };
        let mine: Vec<&&ClipRef<'_>> = clips.iter().filter(|c| c.seq == *seq_id).collect();
        if scene.is_some() && mine.is_empty() {
            continue;
        }
        let node = format!("item:{}", seq_id.0);
        g.add(&node, "sequence", Provenance::MachineExtracted, json!({ "name": item.name }));
        g.link("contains", &project_id, &node, None);
        add_markers(&mut g, &node, &seq.markers, "timeline");
        for track in seq.video_tracks.iter().chain(&seq.audio_tracks) {
            let used: Vec<&&&ClipRef<'_>> = mine.iter().filter(|c| c.track == track.id).collect();
            if used.is_empty() && req.scope != Scope::Project && req.scope != Scope::Sequence {
                continue;
            }
            let track_id = format!("track:{}:{}", seq_id.0, track.id.0);
            g.add(&track_id, "track", Provenance::MachineExtracted, json!({ "name": track.name, "kind": track.kind }));
            g.link("contains", &node, &track_id, None);
            for c in used {
                let clip = c.clip;
                let clip_id = format!("clip:{}", clip.id.0);
                let timeline = Span { start: clip.start.0, end: clip.end().0 };
                let mut extra = json!({ "name": clip.name, "range": range_json(timeline, "timeline"), "enabled": clip.enabled });
                if let (Some(map), Some(src)) = (extra.as_object_mut(), source_span(clip)) {
                    map.insert("sourceRange".into(), range_json(src, "media"));
                }
                if let (Some(map), Some((media, _, _))) = (extra.as_object_mut(), media_of(s, clip.item)) {
                    map.insert("active".into(), Value::Bool(!missing.get(&media).copied().unwrap_or(false)));
                }
                g.add(&clip_id, "clip", Provenance::MachineExtracted, extra);
                g.link("contains", &track_id, &clip_id, Some(range_json(timeline, "timeline")));
                g.link("placed_on_timeline", &format!("item:{}", clip.item.0), &clip_id, Some(range_json(timeline, "timeline")));
                add_markers(&mut g, &clip_id, &clip.markers, "media");
            }
        }
    }

    // the media ranges the selected clips use, per file item (the sequence and clip scopes show
    // only the segments that are actually on the timeline)
    let mut used: BTreeMap<ItemId, Vec<Span>> = BTreeMap::new();
    for c in &clips {
        if let (Some((media, _, _)), Some(span)) = (media_of(s, c.clip.item), source_span(c.clip)) {
            used.entry(media).or_default().push(span);
        }
    }
    let mut done: BTreeSet<&str> = BTreeSet::new();
    for (media, (path, _)) in &files {
        let Some(asset) = rows.get(path) else { continue };
        if !item_ids.contains(media) || !done.insert(path.as_str()) {
            continue;
        }
        let owner = format!("item:{}", media.0);
        let keep: Vec<&MapSegment> = asset
            .segments
            .iter()
            .filter(|x| {
                let span = Span { start: x.anchor.start().0, end: x.anchor.end().0 };
                match (&scene, req.scope) {
                    (Some((_, around)), _) => around.overlaps(span),
                    (None, Scope::Sequence | Scope::Clip) => used.get(media).is_some_and(|u| u.iter().any(|w| w.overlaps(span))),
                    _ => true,
                }
            })
            .collect();
        let active = !missing.get(media).copied().unwrap_or(false);
        for seg in &keep {
            segment_entity(&mut g, &owner, seg, active);
        }
        overlaps(&mut g, &keep);
    }

    Ok(answer(g, &req, index))
}

/// Filter and page the graph. A relation travels with the page that holds its `from` entity, so
/// paging through all entities returns every relation exactly once.
fn answer(g: Graph, req: &Request, index: Value) -> Value {
    let matching: Vec<Entity> = g.entities.into_iter().filter(|e| req.provenance.is_none_or(|p| e.provenance == p)).collect();
    let total = matching.len();
    let page: Vec<Entity> = matching.into_iter().skip(req.offset).take(req.limit).collect();
    let on_page: BTreeSet<&str> = page.iter().map(|e| e.id.as_str()).collect();
    let mut relations: Vec<Value> = Vec::new();
    let mut relations_truncated = false;
    for r in &g.relations {
        if !on_page.contains(r.from.as_str()) || req.relation.as_deref().is_some_and(|k| k != r.kind) {
            continue;
        }
        if relations.len() >= MAX_RELATIONS {
            relations_truncated = true;
            break;
        }
        let mut v = json!({ "type": r.kind, "from": r.from, "to": r.to });
        if let (Some(m), Some(range)) = (v.as_object_mut(), &r.range) {
            m.insert("range".into(), range.clone());
        }
        relations.push(v);
    }
    let next = req.offset.saturating_add(page.len());
    let entities: Vec<Value> = page
        .into_iter()
        .map(|e| {
            let mut body = e.body;
            body.insert("provenance".into(), serde_json::to_value(e.provenance).unwrap_or(Value::Null));
            Value::Object(body)
        })
        .collect();
    json!({
        "index": index,
        "entities": entities,
        "relations": relations,
        "total": total,
        "offset": req.offset,
        "nextOffset": if next < total { json!(next) } else { Value::Null },
        "relationsTruncated": relations_truncated,
    })
}

#[cfg(test)]
#[path = "media_map_tests.rs"]
mod tests;
