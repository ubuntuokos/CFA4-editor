//! `objects.createFromBox`, `objects.list`, `objects.remove` (Object Mask plan, OM-A5a): the
//! object tracks of a media item. A track starts from one box the user drew; `objects.track`
//! (OM-A5b) follows it, `Mask.source` (OM-A2) makes an effect mask use it. No model is involved.
//!
//! Every number is hostile: the box must be finite, at least one pixel on a side, within ±1e7 and
//! touch the picture; times are ticks; text is length-capped; an item holds at most
//! [`MAX_OBJECTS_PER_ITEM`] tracks.

use cfa4_geom::Rect;
use cfa4_project::ItemId;
use cfa4_project::object::{MAX_TEXT, ObjectId, ObjectSample, ObjectSource, ObjectTrack};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, clip_p, item_p};
use crate::{EngineError, Result, Session};

/// Object tracks one media item can hold.
pub const MAX_OBJECTS_PER_ITEM: usize = 4096;
/// Largest coordinate or side of a box (source pixels).
const MAX_COORD: f64 = 1.0e7;

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "objects.createFromBox",
            label: "Create Object from Box",
            menu: &[],
            shortcut: None,
            params: r#"{"item":n?,"clip":n?,"box":[x,y,w,h]|{"x","y","w","h"},"mediaTime":ticks?,"label":s?,"class":s?}"#,
            enabled: always,
            run: create_from_box,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "objects.list",
            label: "List Objects",
            menu: &[],
            shortcut: None,
            params: r#"{"item":n?,"clip":n?}"#,
            enabled: always,
            run: list,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "objects.remove",
            label: "Remove Object",
            menu: &[],
            shortcut: None,
            params: r#"{"id":n}"#,
            enabled: always,
            run: remove,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

/// The media item named by `item`, or the item of `clip` (else the first selected clip).
fn target_item(s: &Session, p: &Value, cmd: &str) -> Result<(ItemId, Option<Tick>)> {
    if p.get("item").is_some() {
        let it = item_p(p, "item").filter(|_| p["item"].as_u64().is_some()).ok_or_else(|| bad(cmd, "`item` is an item id"))?;
        s.project.item(it).ok_or_else(|| bad(cmd, format!("no item {}", it.0)))?;
        return Ok((it, None));
    }
    let clip = match p.get("clip") {
        Some(v) => v.as_u64().map(cfa4_project::ClipId).or_else(|| clip_p(p, "clip")).ok_or_else(|| bad(cmd, "`clip` is a clip id"))?,
        None => {
            let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
            s.state.selection.iter().copied().find(|c| seq.find_item(*c).is_some()).ok_or_else(|| bad(cmd, "pass `item` or `clip`, or select a clip"))?
        }
    };
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, ti) = seq.find_item(clip).ok_or_else(|| bad(cmd, format!("no clip {}", clip.0)))?;
    Ok((ti.item, Some(ti.source_in)))
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

fn box_p(p: &Value, cmd: &str) -> Result<Rect> {
    let wrong = || bad(cmd, "`box` is [x, y, w, h] or {x, y, w, h} in source pixels");
    let v = p.get("box").ok_or_else(wrong)?;
    let (x, y, w, h) = match v {
        Value::Array(a) if a.len() == 4 => (num(&a[0]), num(&a[1]), num(&a[2]), num(&a[3])),
        Value::Object(_) => (v.get("x").and_then(num), v.get("y").and_then(num), v.get("w").and_then(num), v.get("h").and_then(num)),
        _ => return Err(wrong()),
    };
    let (Some(x), Some(y), Some(w), Some(h)) = (x, y, w, h) else { return Err(wrong()) };
    if w < 1.0 || h < 1.0 {
        return Err(bad(cmd, "the box must be at least 1 × 1 pixel"));
    }
    if x.abs() > MAX_COORD || y.abs() > MAX_COORD || w > MAX_COORD || h > MAX_COORD {
        return Err(bad(cmd, "the box is out of range"));
    }
    Ok(Rect::new(x, y, w, h))
}

fn text_p(p: &Value, k: &str, cmd: &str) -> Result<Option<String>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) if t.len() <= MAX_TEXT && !t.chars().any(char::is_control) => Ok(Some(t.trim().to_string()).filter(|t| !t.is_empty())),
        Some(_) => Err(bad(cmd, format!("`{k}` is text of at most {MAX_TEXT} bytes without control characters"))),
    }
}

fn create_from_box(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "objects.createFromBox";
    let (item, clip_in) = target_item(s, p, C)?;
    let rect = box_p(p, C)?;
    let time = match p.get("mediaTime") {
        Some(v) => Tick(v.as_i64().ok_or_else(|| bad(C, "`mediaTime` is ticks"))?),
        None => clip_in.unwrap_or(Tick::ZERO),
    };
    if time < Tick::ZERO {
        return Err(bad(C, "`mediaTime` is before the start of the media"));
    }
    let pitem = s.project.item(item).ok_or_else(|| bad(C, "the item is gone"))?;
    if time > pitem.duration() {
        return Err(bad(C, "`mediaTime` is past the end of the media"));
    }
    let (sw, sh) = s.project.source_size(item).ok_or_else(|| bad(C, "the item has no picture"))?;
    if rect.x >= f64::from(sw) || rect.y >= f64::from(sh) || rect.x + rect.w <= 0.0 || rect.y + rect.h <= 0.0 {
        return Err(bad(C, format!("the box is outside the {sw} × {sh} picture")));
    }
    if s.project.objects.get(&item).is_some_and(|v| v.len() >= MAX_OBJECTS_PER_ITEM) {
        return Err(bad(C, format!("an item holds at most {MAX_OBJECTS_PER_ITEM} objects")));
    }
    let label = text_p(p, "label", C)?;
    let class = text_p(p, "class", C)?;
    let id = s.edit("Create Object", move |pr, _| {
        let id = ObjectId(pr.alloc_id());
        let list = pr.objects.entry(item).or_default();
        let label = label.unwrap_or_else(|| format!("Object {}", list.len() + 1));
        let mut t = ObjectTrack::new(id, label, ObjectSource::Manual);
        t.class = class;
        t.insert_sample(ObjectSample { time, bbox: rect, score: 1.0, mask: None }).map_err(|e| bad(C, e.to_string()))?;
        t.validate().map_err(|e| bad(C, e.to_string()))?;
        list.push(t);
        Ok(id)
    })?;
    Ok(json!({"id": id.0, "item": item.0, "mediaTime": time.0}))
}

fn track_json(item: ItemId, t: &ObjectTrack) -> Value {
    let range = t.time_range().map(|(a, b)| json!([a.0, b.0]));
    let first = t.samples().first().map(|x| json!({"x": x.bbox.x, "y": x.bbox.y, "w": x.bbox.w, "h": x.bbox.h}));
    json!({
        "id": t.id.0,
        "item": item.0,
        "label": t.label,
        "class": t.class,
        "source": serde_json::to_value(t.source).unwrap_or(Value::Null),
        "samples": t.samples().len(),
        "timeRange": range,
        "firstBox": first,
        "masks": t.samples().iter().filter(|x| x.mask.is_some()).count(),
    })
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    let only = if p.get("item").is_some() || p.get("clip").is_some() { Some(target_item(s, p, "objects.list")?.0) } else { None };
    let objects: Vec<Value> =
        s.project.objects.iter().filter(|(i, _)| only.is_none_or(|o| o == **i)).flat_map(|(i, v)| v.iter().map(move |t| track_json(*i, t))).collect();
    Ok(json!({"objects": objects}))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "objects.remove";
    let id = ObjectId(p.get("id").and_then(Value::as_u64).ok_or_else(|| bad(C, "need `id`"))?);
    if s.object_jobs.iter().any(|j| j.object == id) {
        return Err(bad(C, "this object is being tracked; cancel the job first"));
    }
    let item = s.project.objects.iter().find(|(_, v)| v.iter().any(|t| t.id == id)).map(|(i, _)| *i).ok_or_else(|| bad(C, format!("no object {}", id.0)))?;
    let used = s
        .project
        .sequences()
        .filter_map(|i| s.project.sequence(i.id))
        .any(|q| q.video_tracks.iter().flat_map(|t| &t.items).any(|c| c.effects.iter().any(|e| e.masks.iter().any(|m| m.source.object() == Some(id)))));
    s.edit("Remove Object", move |pr, _| {
        if let Some(v) = pr.objects.get_mut(&item) {
            v.retain(|t| t.id != id);
            if v.is_empty() {
                pr.objects.remove(&item);
            }
        }
        Ok(())
    })?;
    Ok(json!({"removed": id.0, "item": item.0, "wasUsedByMask": used}))
}
