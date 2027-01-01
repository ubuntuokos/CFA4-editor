//! Tacks: review notes on a time range of a sequence (CFA4-FINAL-PLAN F4, W-1, D-21): `tack.add`,
//! `tack.list`, `tack.remove`.
//!
//! A Tack is not project content: it lives in session memory, is never saved or exported, takes no
//! undo step and goes away with the project. The notes themselves are `cfa4-approval`'s
//! [`TackStore`]; this module ties each one to a sequence, follows the content it was made on, and
//! says when its range no longer plays as it did (*stale*). Persistence is F9's.
//!
//! A Tack may also point at the picture (CFA4-OPENFILM-CAPABILITY-ADAPTATION-001, OF-4): a point or
//! a rectangle in sequence frame pixels, with the clip and graphic layer under it when it was made.

use std::collections::{BTreeMap, BTreeSet};

use cfa4_approval::{TackKind, TackStore};
use cfa4_geom::{Affine, Vec2};
use cfa4_project::graphic::LayerContent;
use cfa4_project::{ClipId, ItemId, ItemKind, Project, Sequence, TrackItem};
use cfa4_time::{Tick, TimeRange};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::commands::{CommandSpec, always, bad, str_p, tick_or_time_p, u64_p};
use crate::{EngineError, Event, Result, Session};

/// Deepest chain of nested sequences looked into when comparing how a range plays.
const MAX_NESTING: usize = 8;

/// The content a Tack follows: a clip, and where it stood when the Tack was made.
#[derive(Clone, Copy)]
struct Anchor {
    clip: ClipId,
    start: Tick,
    source_in: Tick,
}

/// Where on the picture a note points.
#[derive(Clone, Copy)]
enum Shape {
    Point([f64; 2]),
    /// `[x, y, width, height]`.
    Rect([f64; 4]),
}

impl Shape {
    /// The point the clip and layer are looked up under: a rectangle's middle.
    fn centre(self) -> Vec2 {
        match self {
            Shape::Point([x, y]) => Vec2::new(x, y),
            Shape::Rect([x, y, w, h]) => Vec2::new(x + w / 2.0, y + h / 2.0),
        }
    }
}

/// A note's place on the picture and what was under it.
#[derive(Clone, Copy)]
struct Spot {
    shape: Shape,
    clip: Option<ClipId>,
    /// The graphic layer's uid.
    uid: Option<u64>,
}

impl Spot {
    fn json(self) -> Value {
        let (key, shape) = match self.shape {
            Shape::Point(p) => ("point", json!(p)),
            Shape::Rect(r) => ("rect", json!(r)),
        };
        let mut v = json!({ "clip": self.clip.map(|c| c.0), "uid": self.uid });
        v[key] = shape;
        v
    }
}

#[derive(Clone, Copy)]
struct Place {
    sequence: ItemId,
    /// The range's start when the Tack was made.
    start: Tick,
    anchor: Option<Anchor>,
    spot: Option<Spot>,
}

/// The Tacks of one session.
#[derive(Default)]
pub struct TackBook {
    store: TackStore,
    places: BTreeMap<u64, Place>,
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        spec(
            "tack.add",
            "Add Review Note",
            r#"{"text":str,"kind":"note"|"question"|"error"=note,"start":ticks|time?,"end":ticks|time?,"sequence":id?,"point":[x,y]?,"rect":[x,y,width,height]?} (point/rect: sequence frame pixels; without start/end such a note belongs to the frame at the playhead)"#,
            add,
            true,
        ),
        spec("tack.list", "List Review Notes", r#"{"sequence":id?}"#, list, false),
        spec("tack.remove", "Remove Review Note", r#"{"id":u64}"#, remove, true),
    ]
}

fn sequence_p(s: &Session, p: &Value) -> Result<ItemId> {
    let id = u64_p(p, "sequence").map(ItemId).or(s.state.active_sequence).ok_or(EngineError::NoSequence)?;
    s.project.sequence(id).ok_or(EngineError::NoSequence)?;
    Ok(id)
}

/// The note would be lost with the dry run's session, so it is refused rather than dropped.
fn refuse_in_plan(s: &Session, cmd: &str) -> Result<()> {
    match s.layer_refs {
        Some(_) => Err(bad(cmd, "a review note is not an edit and cannot be a step of a plan")),
        None => Ok(()),
    }
}

fn kind_p(cmd: &str, p: &Value) -> Result<TackKind> {
    match str_p(p, "kind") {
        None | Some("note") => Ok(TackKind::Note),
        Some("question") => Ok(TackKind::Question),
        Some("error") => Ok(TackKind::Error),
        Some(k) => Err(bad(cmd, format!("`kind` must be note, question or error, not `{k}`"))),
    }
}

fn kind_name(k: TackKind) -> &'static str {
    match k {
        TackKind::Note => "note",
        TackKind::Question => "question",
        TackKind::Error => "error",
    }
}

/// The given range; without `start`/`end`, the sequence's In/Out marks, else the frame at the
/// playhead.
/// A note on the picture (`on_picture`) is about what is on screen, so the marks do not count.
fn range_p(s: &Session, p: &Value, id: ItemId, on_picture: bool, cmd: &str) -> Result<TimeRange> {
    let seq = s.project.sequence(id).ok_or(EngineError::NoSequence)?;
    let (rate, drop) = (seq.settings.frame_rate, seq.settings.drop_frame);
    let frame = rate.tick_of(1);
    let playhead = s.state.playheads.get(&id).copied().unwrap_or_default();
    let start = tick_or_time_p(p, "start", rate, drop, cmd)?;
    let end = tick_or_time_p(p, "end", rate, drop, cmd)?;
    let (start, end) = match (start, end) {
        (None, None) if !on_picture && (seq.mark_in.is_some() || seq.mark_out.is_some()) => {
            let a = seq.mark_in.unwrap_or_default();
            // the Out mark is the start of the last frame inside
            (a, seq.mark_out.map(|o| Tick(o.0.saturating_add(frame.0))).unwrap_or_else(|| seq.duration()))
        }
        (None, None) => (playhead, Tick(playhead.0.saturating_add(frame.0))),
        (a, b) => {
            let a = a.unwrap_or(playhead);
            (a, b.unwrap_or(Tick(a.0.saturating_add(frame.0))))
        }
    };
    if start < Tick::ZERO || end <= start {
        return Err(bad(cmd, "the range must start at 0 or later and end after it starts"));
    }
    Ok(TimeRange::from_bounds(start, end))
}

/// The `point` or `rect` of a new note, checked against the sequence's frame.
fn shape_p(seq: &Sequence, p: &Value, cmd: &str) -> Result<Option<Shape>> {
    let given = |k: &str| p.get(k).filter(|v| !v.is_null());
    let (width, height) = (f64::from(seq.settings.width), f64::from(seq.settings.height));
    let numbers = |v: &Value, n: usize| -> Option<Vec<f64>> {
        let a = v.as_array().filter(|a| a.len() == n)?;
        a.iter().map(|x| x.as_f64().filter(|x| x.is_finite() && *x >= 0.0)).collect()
    };
    match (given("point"), given("rect")) {
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err(bad(cmd, "give `point` or `rect`, not both")),
        (Some(v), None) => match numbers(v, 2).as_deref() {
            Some(&[x, y]) if x <= width && y <= height => Ok(Some(Shape::Point([x, y]))),
            _ => Err(bad(cmd, "`point` must be [x, y] inside the frame")),
        },
        (None, Some(v)) => match numbers(v, 4).as_deref() {
            Some(&[x, y, w, h]) if w > 0.0 && h > 0.0 && x + w <= width && y + h <= height => Ok(Some(Shape::Rect([x, y, w, h]))),
            _ => Err(bad(cmd, "`rect` must be [x, y, width, height] inside the frame, with a size")),
        },
    }
}

/// Whether `at` (frame pixels) is inside the box `[x0, y0, x1, y1]` that `to_frame` places.
fn under(to_frame: &Affine, b: [f64; 4], at: Vec2) -> bool {
    to_frame.inverse().is_some_and(|inverse| {
        let p = inverse.apply(at);
        p.x >= b[0] && p.x <= b[2] && p.y >= b[1] && p.y <= b[3]
    })
}

/// The front-most graphic layer of `it` under `at`, by its uid. The outer option: was there one.
fn layer_under(project: &Project, seq: &Sequence, it: &TrackItem, canvas: (u32, u32), t: Tick, at: Vec2) -> Option<Option<u64>> {
    let mt = it.effect_time_at(t);
    let base = cfa4_render::placement_matrix(project, seq, it, canvas, None, t, mt);
    cfa4_render::graphic_clip::item_layer_specs(it, mt, canvas).into_iter().rev().find_map(|(_, spec)| {
        // groups and cameras draw nothing, a mask layer only cuts
        let drawn = spec.enabled
            && spec.mask.is_none()
            && spec.transform.opacity > 0.0
            && !matches!(spec.content, LayerContent::Group(_) | LayerContent::Camera(_) | LayerContent::Ink(_));
        let to_frame = base.then_apply(&cfa4_render::graphic_clip::layer_matrix(&spec));
        let local = cfa4_render::graphic_clip::layer_local_bounds(&spec).map(f64::from);
        (drawn && under(&to_frame, local, at)).then_some((spec.uid != 0).then_some(spec.uid))
    })
}

/// The top-most clip showing something under `at` at `t`, and its graphic layer there. A graphic
/// shows only where its layers are; an adjustment layer has no picture of its own.
fn hit(project: &Project, seq: &Sequence, t: Tick, at: Vec2) -> (Option<ClipId>, Option<u64>) {
    let frame = (seq.settings.width.max(1), seq.settings.height.max(1));
    for track in seq.video_tracks.iter().rev().filter(|t| t.enabled) {
        let Some(it) = track.item_at(t).filter(|it| it.enabled) else { continue };
        match project.item(it.item).map(|p| &p.kind) {
            Some(ItemKind::AdjustmentLayer { .. }) => {}
            Some(ItemKind::Graphic { width, height, .. }) => {
                if let Some(uid) = layer_under(project, seq, it, (*width, *height), t, at) {
                    return (Some(it.id), uid);
                }
            }
            _ => {
                let size = cfa4_render::source_size(project, it.item).unwrap_or(frame);
                let to_frame = cfa4_render::placement_matrix(project, seq, it, size, cfa4_render::source_par(project, it.item), t, it.effect_time_at(t));
                if under(&to_frame, [0.0, 0.0, f64::from(size.0), f64::from(size.1)], at) {
                    return (Some(it.id), None);
                }
            }
        }
    }
    (None, None)
}

fn clips(seq: &Sequence) -> impl Iterator<Item = &TrackItem> {
    // top video track first, then the audio tracks: the picture a note is most likely about
    seq.video_tracks.iter().rev().chain(&seq.audio_tracks).flat_map(|t| t.items.iter().map(|i| &**i))
}

fn anchor_for(seq: &Sequence, range: TimeRange) -> Option<Anchor> {
    clips(seq).find(|i| i.range().contains(range.start)).or_else(|| clips(seq).find(|i| i.range().overlaps(&range))).map(|i| Anchor {
        clip: i.id,
        start: i.start,
        source_in: i.source_in,
    })
}

/// Where the range starts now: moved by as much as its anchor's content moved. A trim of the
/// clip's head moves its start and source in together, which leaves the content where it was.
fn start_now(seq: &Sequence, place: Place) -> Option<Tick> {
    let a = place.anchor?;
    let item = clips(seq).find(|i| i.id == a.clip)?;
    let mut moved = item.start.0.saturating_sub(a.start.0);
    if item.speed == 1.0 && !item.reverse {
        moved = moved.saturating_sub(item.source_in.0.saturating_sub(a.source_in.0));
    }
    Some(Tick(place.start.0.saturating_add(moved).max(0)))
}

fn drop_keys(v: &mut Value, keys: &[&str]) {
    if let Value::Object(map) = v {
        for k in keys {
            map.remove(*k);
        }
    }
}

/// One clip or gap-free run of one source on a track, as it shows inside the range.
struct Piece {
    start: i64,
    end: i64,
    source: i64,
    /// Everything about the clip that changes what it plays, without its identity or position.
    look: Value,
    speed: f64,
    reverse: bool,
}

/// Where the source continues after `p`, when its direction and speed let two pieces join.
fn continues(a: &Piece, b: &Piece) -> bool {
    let plain = a.speed == 1.0 && !a.reverse;
    plain && a.end == b.start && a.source.saturating_add(a.end.saturating_sub(a.start)) == b.source && a.look == b.look
}

fn pieces(project: &Project, items: &[cfa4_project::Shared<TrackItem>], range: TimeRange, depth: usize, seen: &mut BTreeSet<ItemId>) -> Value {
    let mut out: Vec<Piece> = Vec::new();
    for i in items.iter().filter(|i| i.range().overlaps(&range)) {
        let from = i.start.max(range.start);
        let to = i.end().min(range.end());
        let into = from.0.saturating_sub(i.start.0);
        let plain = i.speed == 1.0 && !i.reverse;
        let mut look = serde_json::to_value(&**i).unwrap_or_default();
        drop_keys(&mut look, &["id", "name", "label", "start", "duration", "source_in", "link", "group", "markers"]);
        if depth < MAX_NESTING
            && let Some(nested) = project.sequence(i.item)
            && seen.insert(i.item)
        {
            if let Value::Object(map) = &mut look {
                map.insert("nested".into(), playing(project, nested, TimeRange::new(Tick::ZERO, nested.duration()), depth + 1, seen));
            }
            seen.remove(&i.item);
        }
        let piece = Piece {
            start: from.0.saturating_sub(range.start.0),
            end: to.0.saturating_sub(range.start.0),
            // at another speed the clip's own in point and offset say what shows
            source: if plain { i.source_in.0.saturating_add(into) } else { i.source_in.0 },
            look: if plain { look } else { json!([look, into, i.duration.0]) },
            speed: i.speed,
            reverse: i.reverse,
        };
        match out.last_mut() {
            // a razor cut that changes nothing on screen leaves the note as it was
            Some(last) if continues(last, &piece) => last.end = piece.end,
            _ => out.push(piece),
        }
    }
    out.iter().map(|p| json!([p.start, p.end, p.source, p.look])).collect()
}

/// How `range` of `seq` plays: what each track shows and how it is mixed.
fn playing(project: &Project, seq: &Sequence, range: TimeRange, depth: usize, seen: &mut BTreeSet<ItemId>) -> Value {
    let rel = |t: Tick| t.0.saturating_sub(range.start.0);
    let tracks: Vec<Value> = seq
        .video_tracks
        .iter()
        .chain(&seq.audio_tracks)
        .chain(&seq.submix_tracks)
        .map(|t| {
            let transitions: Vec<Value> = t
                .transitions
                .iter()
                .filter(|x| x.range().overlaps(&range))
                .map(|x| json!([rel(x.start), x.duration.0, x.effect, x.align, x.reverse]))
                .collect();
            let mut mixer = t.mixer.clone();
            for lane in mixer.lanes.values_mut() {
                for k in &mut lane.keyframes {
                    k.time = Tick(rel(k.time));
                }
            }
            json!({
                "kind": t.kind, "enabled": t.enabled, "muted": t.muted, "solo": t.solo,
                "volume": t.volume_db, "pan": t.pan, "effects": t.effects, "mixer": mixer,
                "items": pieces(project, &t.items, range, depth, seen), "transitions": transitions,
            })
        })
        .collect();
    let captions: Vec<Value> = seq
        .caption_tracks
        .iter()
        .filter(|t| t.enabled)
        .map(|t| {
            let cues: Vec<Value> = t
                .captions
                .iter()
                .filter(|c| TimeRange::new(c.start, c.duration).overlaps(&range))
                .map(|c| {
                    let mut v = serde_json::to_value(c).unwrap_or_default();
                    drop_keys(&mut v, &["id", "start", "duration", "cue_id"]);
                    json!([rel(c.start), c.duration.0, v])
                })
                .collect();
            json!([t.style, cues])
        })
        .collect();
    json!({
        "settings": seq.settings, "tracks": tracks, "captions": captions,
        "masterVolume": seq.master_volume_db, "masterEffects": seq.master_effects,
    })
}

/// Hash of how the range plays.
fn content(project: &Project, id: ItemId, range: TimeRange) -> Result<String> {
    let seq = project.sequence(id).ok_or(EngineError::NoSequence)?;
    let mut seen = BTreeSet::from([id]);
    let bytes = serde_json::to_vec(&playing(project, seq, range, 0, &mut seen)).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

fn changed(s: &mut Session) {
    // no edit, but the front ends redraw on this
    s.events.push(Event::ProjectChanged { revision: s.revision });
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "tack.add";
    refuse_in_plan(s, C)?;
    let text = str_p(p, "text").map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad(C, "need `text`"))?;
    let kind = kind_p(C, p)?;
    let sequence = sequence_p(s, p)?;
    let seq = s.project.sequence(sequence).ok_or(EngineError::NoSequence)?;
    let shape = shape_p(seq, p, C)?;
    let range = range_p(s, p, sequence, shape.is_some(), C)?;
    let hash = content(&s.project, sequence, range)?;
    let seq = s.project.sequence(sequence).ok_or(EngineError::NoSequence)?;
    let spot = shape.map(|shape| {
        let (clip, uid) = hit(&s.project, seq, range.start, shape.centre());
        Spot { shape, clip, uid }
    });
    // a note on the picture follows the clip it points at
    let anchor = spot
        .and_then(|x| x.clip)
        .and_then(|c| clips(seq).find(|i| i.id == c))
        .map(|i| Anchor { clip: i.id, start: i.start, source_in: i.source_in })
        .or_else(|| anchor_for(seq, range));
    let id = s.tacks.store.add(range, kind, text, &hash).map_err(|e| EngineError::Other(e.to_string()))?;
    s.tacks.places.insert(id, Place { sequence, start: range.start, anchor, spot });
    changed(s);
    let mut out = json!({ "id": id, "sequence": sequence.0, "start": range.start.0, "end": range.end().0 });
    if let Some(spot) = spot {
        out["spot"] = spot.json();
    }
    Ok(out)
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    let sequence = sequence_p(s, p)?;
    let project = s.project.clone();
    let seq = project.sequence(sequence).ok_or(EngineError::NoSequence)?;
    let rate = seq.settings.frame_rate;
    let here: Vec<(u64, Place)> = s.tacks.places.iter().filter(|(_, v)| v.sequence == sequence).map(|(k, v)| (*k, *v)).collect();
    for (id, place) in &here {
        if let (Some(now), Some(tack)) = (start_now(seq, *place), s.tacks.store.get(*id)) {
            let delta = Tick(now.0.saturating_sub(tack.range.start.0));
            s.tacks.store.follow(*id, delta);
        }
    }
    let mut out = Vec::with_capacity(here.len());
    for (id, place) in here {
        let Some(t) = s.tacks.store.get(id) else { continue };
        out.push((
            t.range.start,
            json!({
                "id": t.id, "kind": kind_name(t.kind), "text": t.text,
                "start": t.range.start.0, "end": t.range.end().0, "duration": t.range.duration.0,
                "startFrame": rate.frame_at(t.range.start), "endFrame": rate.frame_at(t.range.end()),
                "stale": t.is_stale(&content(&project, sequence, t.range)?),
                "spot": place.spot.map(Spot::json),
            }),
        ));
    }
    out.sort_by_key(|(start, _)| *start);
    Ok(json!({ "sequence": sequence.0, "tacks": out.into_iter().map(|(_, v)| v).collect::<Vec<_>>() }))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "tack.remove";
    refuse_in_plan(s, C)?;
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    if !s.tacks.store.remove(id) {
        return Err(EngineError::Other(format!("{C}: no review note {id}")));
    }
    s.tacks.places.remove(&id);
    changed(s);
    Ok(json!({ "id": id, "removed": true }))
}
