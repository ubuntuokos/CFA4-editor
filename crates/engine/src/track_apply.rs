//! `tracking.applyToEffect` (CFA4-CLASSIC-TRACKERS-001, T5): write what a tracker found into an
//! effect's keyframes, in one undo step.
//!
//! The source is a plane track (`plane`: a job of `tracking.plane`, four corners per frame) or an
//! object track (`object`: the samples `objects.track` wrote, a box per frame, read as a quad).
//! The target is a clip (`clip`), where the keyframes go to:
//!
//! - `"to": "cornerPin"` (default for a plane): the target's **Corner Pin** effect (added when the
//!   clip has none) gets the four corners, so a picture placed on the clip sticks to the tracked
//!   surface. Corners are in the order they were given to the tracker: upper left, upper right,
//!   lower right, lower left.
//! - `"to": "motion"` (default for an object): the target's **Motion** `position` follows the
//!   centre of the tracked shape, `scale` (percent) follows its size relative to the first frame
//!   and `rotation` (degrees) the turn of its top edge relative to the first frame; `scale` and
//!   `rotation` can be switched off with `false`.
//!
//! Tracked pixels are the pixels of the clip the tracking was done on (`sourceClip`; a plane
//! track remembers it). They are placed in the sequence frame as that clip is shown at its
//! defaults: native size, centred. Keyframe times are the target's media times of the moments
//! the tracker saw (the target may be another clip, or the same one).

use cfa4_geom::Vec2;
use cfa4_project::{ClipId, ItemId, Param, ParamValue, TrackItem};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, clip_p, has_seq, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// Keyframes one command writes per parameter, at most.
const MAX_KEYS: usize = 100_000;

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "tracking.applyToEffect",
        label: "Apply Tracking to Effect",
        menu: &[],
        shortcut: None,
        params: r#"{"clip":id,"plane":job|"object":id,"sourceClip":id?,"to":"cornerPin"|"motion"?,"scale":bool?,"rotation":bool?}"#,
        enabled: has_seq,
        run: apply,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    }]
}

/// One moment of a track: source media time and the shape's four corners (clip pixels).
type Moment = (Tick, [Vec2; 4]);

fn quad_of_box(r: &cfa4_geom::Rect) -> [Vec2; 4] {
    [Vec2::new(r.x, r.y), Vec2::new(r.x + r.w, r.y), Vec2::new(r.x + r.w, r.y + r.h), Vec2::new(r.x, r.y + r.h)]
}

fn centroid(q: &[Vec2; 4]) -> Vec2 {
    Vec2::new(q.iter().map(|p| p.x).sum::<f64>() / 4.0, q.iter().map(|p| p.y).sum::<f64>() / 4.0)
}

fn area(q: &[Vec2; 4]) -> f64 {
    ((0..4).map(|i| q[i].x * q[(i + 1) % 4].y - q[(i + 1) % 4].x * q[i].y).sum::<f64>() * 0.5).abs()
}

/// Angle of the top edge (upper left → upper right), degrees.
fn top_angle(q: &[Vec2; 4]) -> f64 {
    (q[1].y - q[0].y).atan2(q[1].x - q[0].x).to_degrees()
}

/// The timeline time at which `clip` shows media time `mt` (linear in the clip's speed; the time
/// remap keyframes are not looked at, like [`TrackItem::source_time_at`]).
fn timeline_time_of(it: &TrackItem, mt: Tick) -> Option<Tick> {
    let m0 = it.source_time_at(it.start);
    let last = (it.duration - Tick(1)).max(Tick::ZERO);
    let m1 = it.source_time_at(it.start + last);
    if m1 == m0 {
        return Some(it.start);
    }
    let num = i128::from((mt - m0).0) * i128::from(last.0);
    let t = i128::from(it.start.0) + num / i128::from((m1 - m0).0);
    i64::try_from(t).ok().map(Tick)
}

fn vec_ok(p: &Vec2) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.x.abs() < 1.0e7 && p.y.abs() < 1.0e7
}

fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "tracking.applyToEffect";
    let target = clip_p(p, "clip").ok_or_else(|| bad(C, "need `clip` (the clip that gets the keyframes)"))?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (frame_w, frame_h) = (f64::from(seq.settings.width), f64::from(seq.settings.height));
    seq.find_item(target).ok_or_else(|| bad(C, "no such clip"))?;

    // where the tracking came from
    let (moments, source_clip): (Vec<Moment>, ClipId) = match (p.get("plane"), p.get("object")) {
        (Some(_), Some(_)) => return Err(bad(C, "pass `plane` or `object`, not both")),
        (Some(_), None) => {
            let job = u64_p(p, "plane").ok_or_else(|| bad(C, "`plane` is a job number"))?;
            let j = s.plane_tracks.iter().find(|j| j.job == job).ok_or_else(|| bad(C, format!("no plane track {job}")))?;
            (j.moments(), j.clip)
        }
        (None, Some(_)) => {
            let id = u64_p(p, "object").ok_or_else(|| bad(C, "`object` is an object id"))?;
            let (item, track) = s
                .project
                .objects
                .iter()
                .find_map(|(i, v)| v.iter().find(|t| t.id.0 == id).map(|t| (*i, t)))
                .ok_or_else(|| bad(C, format!("no object {id}")))?;
            let moments: Vec<Moment> = track.samples().iter().map(|x| (x.time, quad_of_box(&x.bbox))).collect();
            let clip = match clip_p(p, "sourceClip") {
                Some(c) => c,
                None => only_clip_showing(s, item).ok_or_else(|| bad(C, "pass `sourceClip`: the clip this object was tracked in"))?,
            };
            (moments, clip)
        }
        (None, None) => return Err(bad(C, "need `plane` (a job of tracking.plane) or `object` (an object id)")),
    };
    if moments.is_empty() {
        return Err(bad(C, "the track has no frames yet"));
    }
    if moments.len() > MAX_KEYS {
        return Err(bad(C, "the track is too long"));
    }
    if moments.iter().any(|(_, q)| !q.iter().all(vec_ok)) {
        return Err(bad(C, "the track holds a corner that is not a usable number"));
    }
    let to = str_p(p, "to").unwrap_or(if p.get("plane").is_some() { "cornerPin" } else { "motion" });
    if !matches!(to, "cornerPin" | "motion") {
        return Err(bad(C, format!("`to` is `{to}`: cornerPin or motion")));
    }
    let with_scale = bool_p(p, "scale").unwrap_or(true);
    let with_rotation = bool_p(p, "rotation").unwrap_or(true);

    // the tracked clip: its picture size places the tracked pixels in the frame
    let (_, src_it) = seq.find_item(source_clip).ok_or_else(|| bad(C, "the clip the track was made on is gone"))?;
    let src_it = src_it.clone();
    let (sw, sh) = cfa4_render::source_size(&s.project, src_it.item).ok_or_else(|| bad(C, "the tracked clip has no picture"))?;
    let offset = Vec2::new((frame_w - f64::from(sw)) * 0.5, (frame_h - f64::from(sh)) * 0.5);

    // (target media time, corners in frame pixels) in time order
    let (_, tgt_it) = seq.find_item(target).ok_or_else(|| bad(C, "no such clip"))?;
    let tgt_it = tgt_it.clone();
    let mut keys: Vec<(Tick, [Vec2; 4])> = Vec::with_capacity(moments.len());
    for (mt, q) in &moments {
        let t = timeline_time_of(&src_it, *mt).ok_or_else(|| bad(C, "a time of the track is out of range"))?;
        keys.push((tgt_it.source_time_at(t), q.map(|c| c + offset)));
    }
    keys.sort_by_key(|(t, _)| *t);
    keys.dedup_by_key(|(t, _)| *t);
    let (a0, r0) = (area(&keys[0].1), top_angle(&keys[0].1));

    let n = keys.len();
    s.edit_sequence("Apply Tracking", |q, _, _| {
        let (_, it) = q.find_item_mut(target).ok_or(cfa4_edit::EditError::NoItem(target))?;
        if to == "cornerPin" && !it.effects.iter().any(|e| e.effect == "corner_pin") {
            let def = cfa4_project::find_effect("corner_pin").ok_or_else(|| bad(C, "Corner Pin is not available"))?;
            it.effects.push(def.instance());
        }
        let id = if to == "cornerPin" { "corner_pin" } else { "motion" };
        let e = it.effects.iter_mut().find(|e| e.effect == id).ok_or_else(|| bad(C, format!("the clip has no {id} effect")))?;
        e.enabled = true;
        let mut put = |name: &str, t: Tick, v: ParamValue| -> Result<()> {
            if !e.params.contains_key(name)
                && let Some(d) = e.def().and_then(|d| d.param(name))
            {
                e.params.insert(name.to_string(), Param::new(d.default.clone()));
            }
            e.param_mut(name).ok_or_else(|| bad(C, format!("no param `{name}`")))?.put_keyframe(t, v);
            Ok(())
        };
        for (t, c) in &keys {
            if to == "cornerPin" {
                for (name, corner) in [("upper_left", c[0]), ("upper_right", c[1]), ("lower_right", c[2]), ("lower_left", c[3])] {
                    put(name, *t, ParamValue::Vec2(corner))?;
                }
            } else {
                put("position", *t, ParamValue::Vec2(centroid(c)))?;
                if with_scale && a0 > 1e-9 {
                    let pct = (area(c) / a0).sqrt() * 100.0;
                    put("scale", *t, ParamValue::Float(if pct.is_finite() { pct.clamp(0.0, 10_000.0) } else { 100.0 }))?;
                }
                if with_rotation {
                    let mut d = top_angle(c) - r0;
                    // the shortest way round, so a turn through 180° does not spin the clip
                    while d > 180.0 {
                        d -= 360.0;
                    }
                    while d < -180.0 {
                        d += 360.0;
                    }
                    put("rotation", *t, ParamValue::Float(d))?;
                }
            }
        }
        Ok(())
    })?;
    Ok(json!({"clip": target.0, "to": to, "keyframes": n, "sourceClip": source_clip.0}))
}

/// The one clip of the active sequence that shows `item`, when there is exactly one.
fn only_clip_showing(s: &Session, item: ItemId) -> Option<ClipId> {
    let seq = s.active_sequence()?;
    let mut found = seq.video_tracks.iter().flat_map(|t| t.items.iter()).filter(|c| c.item == item).map(|c| c.id);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}
