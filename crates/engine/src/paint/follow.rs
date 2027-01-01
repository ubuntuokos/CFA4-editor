//! Strokes that follow a tracked surface or object (CFA4-IMAGE-INTELLIGENCE-001 K3):
//! `paint.follow`, `paint.unfollow` and `paint.setTrackKey`.
//!
//! The existing trackers do the tracking (`tracking.plane`, `objects.track`); what they found is
//! copied into the Paint effect as keys, one per frame, so rendering never tracks again and a key
//! can be corrected by hand. Where the track knows nothing (lost, hidden, outside the tracked
//! span) a following stroke is not drawn, and `paint.list` names those frames.

use std::collections::BTreeMap;
use std::sync::Arc;

use cfa4_project::paint::{CloneTime, MAX_COORD, MAX_TRACK_KEYS, MAX_TRACKS, PaintData, PaintTrack, TrackKey};
use cfa4_project::{EffectInstance, Sequence, TrackItem};
use cfa4_time::Tick;
use serde_json::{Value, json};

use super::{edit_clip, effect_index};
use crate::commands::{CommandSpec, bad, clip_p, time_p, u64_p};
use crate::{Result, Session};

/// Untracked spans `paint.list` names per track.
const MAX_GAPS: usize = 100;
/// Frames of a clip `paint.list` looks through for untracked ones.
const MAX_SCAN: i64 = 200_000;

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![
        super::spec(
            "paint.follow",
            "Make Paint Strokes Follow a Track",
            r#"{"clip":id?,"effect":index|"paint"?,"ids":[n],"plane":job|[job]?,"object":id?,"time":t?}"#,
            follow,
        ),
        super::spec("paint.unfollow", "Stop Paint Strokes Following", r#"{"clip":id?,"effect":index|"paint"?,"ids":[n]}"#, unfollow),
        super::spec(
            "paint.setTrackKey",
            "Correct a Paint Track",
            r#"{"clip":id?,"effect":index|"paint"?,"track":n,"time":mediaTicks?,"offset":[dx,dy]?,"corners":[[x,y],[x,y],[x,y],[x,y]]?}"#,
            set_key,
        ),
    ]
}

/// Forget the tracks no stroke follows any more.
pub(super) fn drop_unused(data: &mut PaintData) {
    let PaintData { strokes, tracks, .. } = data;
    tracks.retain(|t| strokes.iter().any(|s| s.follow == Some(t.id)));
}

fn ids_of(p: &Value, cmd: &str) -> Result<Vec<u64>> {
    p.get("ids")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .and_then(|a| a.iter().map(Value::as_u64).collect())
        .ok_or_else(|| bad(cmd, "`ids` must be a non-empty array of stroke ids"))
}

fn usable(q: &[[f32; 2]; 4]) -> bool {
    q.iter().flatten().all(|v| v.is_finite() && v.abs() <= MAX_COORD)
}

/// The frames of the plane jobs or of the tracked object: media time to corners, clip pixels.
fn moments(s: &Session, p: &Value, clip: cfa4_project::ClipId, cmd: &str) -> Result<BTreeMap<Tick, [[f32; 2]; 4]>> {
    let item = s.active_sequence().and_then(|q| q.find_item(clip)).map(|(_, it)| it.item).ok_or_else(|| bad(cmd, "no such clip"))?;
    let narrow = |q: [cfa4_geom::Vec2; 4]| q.map(|c| [c.x as f32, c.y as f32]);
    let mut out = BTreeMap::new();
    match (p.get("plane"), p.get("object")) {
        (Some(v), None) => {
            let jobs: Vec<u64> = match v {
                Value::Array(a) => a.iter().map(Value::as_u64).collect::<Option<_>>(),
                v => v.as_u64().map(|j| vec![j]),
            }
            .filter(|j| !j.is_empty())
            .ok_or_else(|| bad(cmd, "`plane` is a job number or a list of them"))?;
            for job in jobs {
                let j = s.plane_tracks.iter().find(|j| j.job == job).ok_or_else(|| bad(cmd, format!("no plane track {job}")))?;
                let same = s.active_sequence().and_then(|q| q.find_item(j.clip)).is_some_and(|(_, it)| it.item == item);
                if !same {
                    return Err(bad(cmd, "the plane was tracked on another picture"));
                }
                out.extend(j.moments().into_iter().map(|(t, q)| (t, narrow(q))));
            }
        }
        (None, Some(_)) => {
            let id = u64_p(p, "object").ok_or_else(|| bad(cmd, "`object` is an object id"))?;
            let track = s.project.objects.get(&item).and_then(|v| v.iter().find(|t| t.id.0 == id));
            let track = track.ok_or_else(|| bad(cmd, format!("the clip's media has no object {id}")))?;
            out.extend(track.samples().iter().map(|x| {
                let b = &x.bbox;
                let q = [[b.x, b.y], [b.x + b.w, b.y], [b.x + b.w, b.y + b.h], [b.x, b.y + b.h]];
                (x.time, q.map(|[x, y]| [x as f32, y as f32]))
            }));
        }
        _ => return Err(bad(cmd, "need `plane` (jobs of tracking.plane) or `object` (an object id)")),
    }
    out.retain(|_, q| usable(q));
    if out.is_empty() {
        return Err(bad(cmd, "the track has no frames yet"));
    }
    if out.len() > MAX_TRACK_KEYS {
        return Err(bad(cmd, "the track is too long"));
    }
    Ok(out)
}

/// Source time of one frame of the clip's media.
fn frame_step(s: &Session, clip: cfa4_project::ClipId) -> Option<Tick> {
    let q = s.active_sequence()?;
    let (_, it) = q.find_item(clip)?;
    let rate = s.project.item(it.item).map(|i| i.frame_rate()).unwrap_or(q.settings.frame_rate);
    Some(rate.frame_duration())
}

/// The effect's strokes, for the commands that need the effect to exist.
fn data_of<'a>(it: &'a mut TrackItem, p: &Value, cmd: &str) -> Result<&'a mut PaintData> {
    let i = effect_index(&it.effects, p, cmd)?.ok_or_else(|| bad(cmd, "the clip has no Paint effect"))?;
    let data = it.effects.get_mut(i).and_then(|e| e.paint.as_mut()).ok_or_else(|| bad(cmd, "the Paint effect has no strokes"))?;
    Ok(Arc::make_mut(data))
}

fn follow(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.follow";
    let ids = ids_of(p, CMD)?;
    let clip = super::target_clip(s, p, CMD)?;
    let frames = moments(s, p, clip, CMD)?;
    let step = frame_step(s, clip).ok_or_else(|| bad(CMD, "no such clip"))?;
    // the media time the strokes were drawn on: the current frame, or `time` (timeline)
    let at = time_p(s, p, "").unwrap_or(s.playhead());
    let mut p = p.clone();
    if let Some(o) = p.as_object_mut() {
        o.insert("clip".into(), json!(clip.0));
    }
    let keys: Vec<TrackKey> = frames.into_iter().map(|(t, quad)| TrackKey { t, quad }).collect();
    let n = keys.len();
    let track = edit_clip(s, &p, CMD, "Make Paint Strokes Follow a Track", |it, _| {
        let drawn = it.effect_time_at(at.clamp(it.start, it.end() - Tick(1)));
        let data = data_of(it, &p, CMD)?;
        let id = data.tracks.iter().map(|t| t.id).max().unwrap_or(0).checked_add(1).ok_or_else(|| bad(CMD, "no free track id"))?;
        let mut track = PaintTrack { id, step, reference: [[0.0; 2]; 4], keys };
        track.reference = track.quad_at(drawn).ok_or_else(|| bad(CMD, "the track does not cover the current frame"))?;
        for want in &ids {
            let stroke = data.strokes.iter_mut().find(|s| s.id == *want).ok_or_else(|| bad(CMD, format!("no stroke {want}")))?;
            if stroke.clone.is_some_and(|c| matches!(c.time, CloneTime::Offset(_))) {
                return Err(bad(CMD, "a stroke with a source frame offset cannot follow a track"));
            }
            Arc::make_mut(stroke).follow = Some(id);
        }
        data.tracks.push(Arc::new(track));
        drop_unused(data);
        if data.tracks.len() > MAX_TRACKS {
            return Err(bad(CMD, format!("a Paint effect has at most {MAX_TRACKS} tracks")));
        }
        Ok(id)
    })?;
    Ok(json!({"track": track, "keys": n}))
}

fn unfollow(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.unfollow";
    let ids = ids_of(p, CMD)?;
    edit_clip(s, p, CMD, "Stop Paint Strokes Following", |it, _| {
        let data = data_of(it, p, CMD)?;
        for want in &ids {
            let stroke = data.strokes.iter_mut().find(|s| s.id == *want).ok_or_else(|| bad(CMD, format!("no stroke {want}")))?;
            Arc::make_mut(stroke).follow = None;
        }
        drop_unused(data);
        Ok(json!({"tracks": data.tracks.len()}))
    })
}

fn pair(v: &Value) -> Option<[f32; 2]> {
    super::position(v)
}

fn set_key(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "paint.setTrackKey";
    let track = u64_p(p, "track").and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad(CMD, "need the `track` id"))?;
    let time = match p.get("time") {
        None => None,
        Some(v) => Some(Tick(v.as_i64().ok_or_else(|| bad(CMD, "`time` must be media ticks"))?)),
    };
    let offset = p.get("offset").map(|v| pair(v).ok_or_else(|| bad(CMD, "`offset` must be [dx, dy]"))).transpose()?;
    let corners: Option<[[f32; 2]; 4]> = match p.get("corners") {
        None => None,
        Some(v) => Some(
            v.as_array()
                .filter(|a| a.len() == 4)
                .and_then(|a| Some([pair(a.first()?)?, pair(a.get(1)?)?, pair(a.get(2)?)?, pair(a.get(3)?)?]))
                .ok_or_else(|| bad(CMD, "`corners` must be four [x, y]"))?,
        ),
    };
    if offset.is_some() == corners.is_some() {
        return Err(bad(CMD, "give `offset` or `corners`"));
    }
    if p.get("clip").is_some() && clip_p(p, "clip").is_none() {
        return Err(bad(CMD, "`clip` must be a clip id"));
    }
    edit_clip(s, p, CMD, "Correct a Paint Track", |it, now| {
        let t = time.unwrap_or(now.start);
        let data = data_of(it, p, CMD)?;
        let tr = data.tracks.iter_mut().find(|x| x.id == track).ok_or_else(|| bad(CMD, format!("no track {track}")))?;
        let tr = Arc::make_mut(tr);
        let quad = match (corners, offset) {
            (Some(q), _) => q,
            (None, Some([dx, dy])) => {
                // in an untracked span, from the nearest known position
                let nearest = tr.keys.iter().min_by_key(|k| k.t.0.saturating_sub(t.0).saturating_abs());
                let q = tr.quad_at(t).or(nearest.map(|k| k.quad)).ok_or_else(|| bad(CMD, "the track has no frames"))?;
                q.map(|[x, y]| [x + dx, y + dy])
            }
            (None, None) => return Err(bad(CMD, "give `offset` or `corners`")),
        };
        if !usable(&quad) {
            return Err(bad(CMD, "the corners are out of range"));
        }
        // the key of this frame is replaced
        let half = tr.step.0.max(1) / 2;
        tr.keys.retain(|k| k.t.0.saturating_sub(t.0).saturating_abs() > half);
        if tr.keys.len() >= MAX_TRACK_KEYS {
            return Err(bad(CMD, "the track is too long"));
        }
        let i = tr.keys.partition_point(|k| k.t < t);
        tr.keys.insert(i, TrackKey { t, quad });
        Ok(json!({"track": track, "time": t.0, "keys": tr.keys.len()}))
    })
}

/// For `paint.list`: every track with the sequence frames of the clip it does not cover, as
/// `[first, last]` frame numbers of the sequence.
pub(super) fn status(q: &Sequence, it: &TrackItem, p: &Value, cmd: &str) -> Result<Vec<Value>> {
    let data = effect_index(&it.effects, p, cmd)?.and_then(|i| it.effects.get(i)).and_then(|e: &EffectInstance| e.paint.as_deref());
    let Some(data) = data else { return Ok(Vec::new()) };
    let frame = q.settings.frame_rate.frame_duration().0.max(1);
    let first = it.start.0 / frame;
    let count = (it.duration.0 / frame).clamp(0, MAX_SCAN);
    Ok(data
        .tracks
        .iter()
        .take(MAX_TRACKS)
        .map(|tr| {
            let mut gaps: Vec<[i64; 2]> = Vec::new();
            for n in first..first.saturating_add(count) {
                let t = it.effect_time_at(Tick(n.saturating_mul(frame)));
                if tr.quad_at(t).is_some() {
                    continue;
                }
                if let Some(g) = gaps.last_mut().filter(|g| g[1] + 1 == n) {
                    g[1] = n;
                } else if gaps.len() < MAX_GAPS {
                    gaps.push([n, n]);
                } else {
                    break;
                }
            }
            json!({"id": tr.id, "keys": tr.keys.len(), "missing": gaps})
        })
        .collect())
}
