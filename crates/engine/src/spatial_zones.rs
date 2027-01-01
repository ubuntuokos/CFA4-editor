//! `spatial.zone.set`, `spatial.zone.remove`, `spatial.zone.list`: the zones and lines on the
//! active sequence's picture (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-4). `spatial.analyze`
//! reports what tracked objects do at them. Zones are guides: they are never rendered or exported.

use cfa4_geom::Vec2;
use cfa4_project::zone::{MAX_ZONE_POINTS, MAX_ZONES, Zone, ZoneId, ZoneShape};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq};
use crate::{EngineError, Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "spatial.zone.set",
            label: "Set Zone",
            menu: &[],
            shortcut: None,
            params: r#"{"id":n? (change this one; else a new one),"name":s?,"area":[[x,y],…]?|"line":[[x,y],[x,y]]?} (sequence frame pixels)"#,
            enabled: has_seq,
            run: set,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "spatial.zone.remove",
            label: "Remove Zone",
            menu: &[],
            shortcut: None,
            params: r#"{"id":n}"#,
            enabled: has_seq,
            run: remove,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "spatial.zone.list",
            label: "List Zones",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: has_seq,
            run: list,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

pub(crate) fn zone_json(z: &Zone) -> Value {
    let pt = |p: &Vec2| json!([p.x, p.y]);
    match &z.shape {
        ZoneShape::Area { points } => json!({"id": z.id.0, "name": z.name, "area": points.iter().map(pt).collect::<Vec<_>>()}),
        ZoneShape::Line { from, to } => json!({"id": z.id.0, "name": z.name, "line": [pt(from), pt(to)]}),
    }
}

fn points_p(v: &Value, key: &str, cmd: &str) -> Result<Vec<Vec2>> {
    let wrong = || bad(cmd, format!("`{key}` is a list of [x, y] points in sequence frame pixels"));
    let list = v.as_array().filter(|l| l.len() <= MAX_ZONE_POINTS).ok_or_else(wrong)?;
    list.iter()
        .map(|p| match p.as_array().map(Vec::as_slice) {
            Some([x, y]) => Some(Vec2::new(x.as_f64()?, y.as_f64()?)),
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or_else(wrong)
}

fn shape_p(p: &Value, cmd: &str) -> Result<Option<ZoneShape>> {
    match (p.get("area"), p.get("line")) {
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err(bad(cmd, "pass `area` or `line`, not both")),
        (Some(v), None) => Ok(Some(ZoneShape::Area { points: points_p(v, "area", cmd)? })),
        (None, Some(v)) => match points_p(v, "line", cmd)?.as_slice() {
            [from, to] => Ok(Some(ZoneShape::Line { from: *from, to: *to })),
            _ => Err(bad(cmd, "`line` is two points")),
        },
    }
}

/// An id parameter: required when `required`, never of a wrong type.
fn id_p(p: &Value, cmd: &str) -> Result<Option<ZoneId>> {
    match p.get("id") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().map(|n| Some(ZoneId(n))).ok_or_else(|| bad(cmd, "`id` is a zone id")),
    }
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "spatial.zone.set";
    let shape = shape_p(p, C)?;
    let name = match p.get("name") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) => Some(n.trim().to_string()),
        Some(_) => return Err(bad(C, "`name` is text")),
    };
    let zones = &s.active_sequence().ok_or(EngineError::NoSequence)?.zones;
    let old = match id_p(p, C)? {
        Some(id) => Some(zones.iter().find(|z| z.id == id).cloned().ok_or_else(|| bad(C, format!("no zone {}", id.0)))?),
        None if zones.len() >= MAX_ZONES => return Err(bad(C, format!("a sequence holds at most {MAX_ZONES} zones"))),
        None => None,
    };
    let is_new = old.is_none();
    let mut zone = match old {
        Some(z) => z,
        None => {
            let shape = shape.clone().ok_or_else(|| bad(C, "a new zone needs `area` or `line`"))?;
            let kind = if matches!(shape, ZoneShape::Area { .. }) { "Zone" } else { "Line" };
            Zone { id: ZoneId(0), name: format!("{kind} {}", zones.len() + 1), shape }
        }
    };
    if let Some(n) = name {
        zone.name = n;
    }
    if let Some(sh) = shape {
        zone.shape = sh;
    }
    zone.validate().map_err(|e| bad(C, e.to_string()))?;
    let zone = s.edit_sequence(if is_new { "Add Zone" } else { "Change Zone" }, move |q, ctx, _| {
        if is_new {
            zone.id = ZoneId(ctx.alloc());
            q.zones.push(zone.clone());
        } else if let Some(z) = q.zones.iter_mut().find(|z| z.id == zone.id) {
            *z = zone.clone();
        }
        Ok(zone)
    })?;
    Ok(zone_json(&zone))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "spatial.zone.remove";
    let id = id_p(p, C)?.ok_or_else(|| bad(C, "need `id`"))?;
    if !s.active_sequence().ok_or(EngineError::NoSequence)?.zones.iter().any(|z| z.id == id) {
        return Err(bad(C, format!("no zone {}", id.0)));
    }
    s.edit_sequence("Remove Zone", move |q, _, _| {
        q.zones.retain(|z| z.id != id);
        Ok(())
    })?;
    Ok(json!({"removed": id.0}))
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    Ok(json!({"frame": [q.settings.width, q.settings.height], "zones": q.zones.iter().map(zone_json).collect::<Vec<_>>()}))
}
