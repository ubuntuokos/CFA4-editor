//! G2 scene-core commands (CFA4-THREEJS-PLAN-001): cameras, lights, nodes, Tick keyframes,
//! viewport state, snapshot/evaluate. One undo transaction per edit; a stale `revision` is refused.

use cfa4_project::scene3d::{
    AnimationTrack, Camera, CameraKind, Interp, Keyframe, Light, LightKind, MAX_KEYS, MAX_SCENE_ITEMS, MAX_TRACKS, Scene3d, SceneNode, Transform, ViewportState,
};
use cfa4_time::Tick;
use serde_json::{Map, Value, json};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::scene3d::{bump_scene, check_revision};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        c("scene3d.snapshot", "3D Scene Snapshot", r#"{"time":n?}"#, snapshot, false),
        c("scene3d.evaluate", "Evaluate 3D Scene", r#"{"time":n}"#, evaluate, false),
        c("scene3d.addCamera", "Add Virtual Camera", r#"{"name":str?,"kind":str?,"revision":n?}"#, add_camera, true),
        c("scene3d.setCamera", "Set Virtual Camera", r#"{"uuid":str,"revision":n?,...}"#, set_camera, true),
        c("scene3d.removeCamera", "Remove Virtual Camera", r#"{"uuid":str,"revision":n?}"#, remove_camera, true),
        c("scene3d.addLight", "Add 3D Light", r#"{"name":str?,"kind":str?,"revision":n?}"#, add_light, true),
        c("scene3d.setLight", "Set 3D Light", r#"{"uuid":str,"revision":n?,...}"#, set_light, true),
        c("scene3d.removeLight", "Remove 3D Light", r#"{"uuid":str,"revision":n?}"#, remove_light, true),
        c("scene3d.addNode", "Add 3D Scene Node", r#"{"name":str?,"assetUuid":str?,"revision":n?}"#, add_node, true),
        c("scene3d.setNode", "Set 3D Scene Node", r#"{"uuid":str,"revision":n?,...}"#, set_node, true),
        c("scene3d.removeNode", "Remove 3D Scene Node", r#"{"uuid":str,"revision":n?}"#, remove_node, true),
        c("scene3d.addTrack", "Add 3D Animation Track", r#"{"target":str,"property":str,"interpolation":str?,"revision":n?}"#, add_track, true),
        c("scene3d.setKeyframe", "Set 3D Keyframe", r#"{"track":str,"time":n,"value":any,"revision":n?}"#, set_keyframe, true),
        c("scene3d.removeKeyframe", "Remove 3D Keyframe", r#"{"track":str,"time":n,"revision":n?}"#, remove_keyframe, true),
        c("scene3d.setViewport", "Set 3D Viewport State", r#"{"revision":n?,...}"#, set_viewport, true),
        c("scene3d.setSelection", "Set 3D Selection", r#"{"selection":[str],"revision":n?}"#, set_selection, true),
    ]
}

fn tick_p(p: &Value, key: &str) -> Option<Tick> {
    p.get(key).and_then(|v| v.as_i64().or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))).map(Tick)
}

fn uuid_p<'a>(cmd: &str, p: &'a Value, key: &str) -> Result<&'a str> {
    str_p(p, key).filter(|s| !s.is_empty() && s.len() <= 64).ok_or_else(|| bad(cmd, format!("need `{key}`")))
}

fn snapshot(s: &mut Session, p: &Value) -> Result<Value> {
    let tick = tick_p(p, "time").unwrap_or(s.project.scene3d.viewport.time);
    Ok(json!({
        "revision": s.project.scene3d.revision,
        "coreVersion": s.project.scene3d.core_version,
        "time": tick.0,
        "scene": cfa4_project::scene3d::snapshot_value(&s.project.scene3d),
        "evaluated": s.project.scene3d.evaluate(tick),
        "viewport": s.project.scene3d.viewport,
    }))
}

fn evaluate(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.evaluate";
    let tick = tick_p(p, "time").ok_or_else(|| bad(C, "need `time` as Tick"))?;
    Ok(json!({"revision": s.project.scene3d.revision, "evaluated": s.project.scene3d.evaluate(tick)}))
}

fn parse_transform(cmd: &str, p: &Value, current: Transform) -> Result<Transform> {
    let mut t = current;
    if let Some(v) = p.get("translation") {
        t.translation = arr3(cmd, v, "translation")?;
    }
    if let Some(v) = p.get("rotation") {
        let q = arr4(cmd, v, "rotation")?;
        t.rotation = cfa4_project::scene3d::normalize_quat(q).ok_or_else(|| bad(cmd, "`rotation` must be a non-zero quaternion"))?;
    }
    if let Some(v) = p.get("scale") {
        t.scale = arr3(cmd, v, "scale")?;
    }
    if !t.is_finite() {
        return Err(bad(cmd, "transform values must be finite"));
    }
    Ok(t)
}

fn arr3(cmd: &str, v: &Value, key: &str) -> Result<[f64; 3]> {
    let a = v.as_array().filter(|a| a.len() == 3).ok_or_else(|| bad(cmd, format!("`{key}` is 3 numbers")))?;
    let mut o = [0.0; 3];
    for (slot, x) in o.iter_mut().zip(a) {
        *slot = x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| bad(cmd, format!("`{key}` holds finite numbers")))?;
    }
    Ok(o)
}
fn arr4(cmd: &str, v: &Value, key: &str) -> Result<[f64; 4]> {
    let a = v.as_array().filter(|a| a.len() == 4).ok_or_else(|| bad(cmd, format!("`{key}` is 4 numbers")))?;
    let mut o = [0.0; 4];
    for (slot, x) in o.iter_mut().zip(a) {
        *slot = x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| bad(cmd, format!("`{key}` holds finite numbers")))?;
    }
    Ok(o)
}

fn add_camera(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.addCamera";
    check_revision(s, C, p)?;
    if s.project.scene3d.cameras.len() >= MAX_SCENE_ITEMS {
        return Err(bad(C, "too many cameras"));
    }
    let name = str_p(p, "name").unwrap_or("Camera").to_string();
    let kind = match str_p(p, "kind") {
        None | Some("perspective") => CameraKind::Perspective,
        Some("orthographic") => CameraKind::Orthographic,
        Some(_) => return Err(bad(C, "`kind` is perspective or orthographic")),
    };
    let id = s.edit("Add Virtual Camera", |proj, _| {
        let id = proj.alloc_id();
        let uuid = uuid::Uuid::now_v7().to_string();
        let mut cam = Camera::new(id, uuid.clone(), name);
        cam.kind = kind;
        cam.validate().map_err(|e| bad(C, e))?;
        proj.scene3d.cameras.push(cam);
        bump_scene(proj);
        Ok((id, uuid))
    })?;
    Ok(json!({"id": id.0, "uuid": id.1, "revision": s.project.scene3d.revision}))
}

fn set_camera(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setCamera";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p, "uuid")?.to_string();
    let current = s.project.scene3d.camera_by_uuid(&uuid).cloned().ok_or_else(|| bad(C, format!("no camera {uuid}")))?;
    let mut next = current;
    if let Some(n) = str_p(p, "name") {
        next.name = n.to_string();
    }
    if let Some(k) = str_p(p, "kind") {
        next.kind = match k {
            "perspective" => CameraKind::Perspective,
            "orthographic" => CameraKind::Orthographic,
            _ => return Err(bad(C, "`kind` is perspective or orthographic")),
        };
    }
    let f = |key: &str, slot: &mut f64| -> Result<()> {
        if let Some(v) = p.get(key) {
            *slot = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(C, format!("`{key}` is a finite number")))?;
        }
        Ok(())
    };
    f("sensorWidthMm", &mut next.sensor_width_mm)?;
    f("sensorHeightMm", &mut next.sensor_height_mm)?;
    f("focalLengthMm", &mut next.focal_length_mm)?;
    f("aspect", &mut next.aspect)?;
    f("near", &mut next.near)?;
    f("far", &mut next.far)?;
    f("orthoHeight", &mut next.ortho_height)?;
    next.transform = parse_transform(C, p, next.transform)?;
    next.validate().map_err(|e| bad(C, e))?;
    s.edit("Set Virtual Camera", |proj, _| {
        if let Some(c) = proj.scene3d.cameras.iter_mut().find(|c| c.uuid == uuid) {
            *c = next;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

fn remove_camera(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.removeCamera";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p, "uuid")?.to_string();
    s.project.scene3d.camera_by_uuid(&uuid).ok_or_else(|| bad(C, format!("no camera {uuid}")))?;
    s.edit("Remove Virtual Camera", |proj, _| {
        proj.scene3d.cameras.retain(|c| c.uuid != uuid);
        proj.scene3d.tracks.retain(|t| t.target != uuid);
        if proj.scene3d.viewport.camera_uuid.as_deref() == Some(uuid.as_str()) {
            proj.scene3d.viewport.camera_uuid = None;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

fn add_light(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.addLight";
    check_revision(s, C, p)?;
    if s.project.scene3d.lights.len() >= MAX_SCENE_ITEMS {
        return Err(bad(C, "too many lights"));
    }
    let name = str_p(p, "name").unwrap_or("Light").to_string();
    let kind = match str_p(p, "kind") {
        None | Some("point") => LightKind::Point,
        Some("directional") => LightKind::Directional,
        Some("spot") => LightKind::Spot,
        Some(_) => return Err(bad(C, "`kind` is point, directional or spot")),
    };
    let id = s.edit("Add 3D Light", |proj, _| {
        let id = proj.alloc_id();
        let uuid = uuid::Uuid::now_v7().to_string();
        let mut light = Light::new(id, uuid.clone(), name);
        light.kind = kind;
        proj.scene3d.lights.push(light);
        bump_scene(proj);
        Ok((id, uuid))
    })?;
    Ok(json!({"id": id.0, "uuid": id.1, "revision": s.project.scene3d.revision}))
}

fn set_light(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setLight";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p, "uuid")?.to_string();
    let mut next = s.project.scene3d.light_by_uuid(&uuid).cloned().ok_or_else(|| bad(C, format!("no light {uuid}")))?;
    if let Some(n) = str_p(p, "name") {
        next.name = n.to_string();
    }
    if let Some(k) = str_p(p, "kind") {
        next.kind = match k {
            "point" => LightKind::Point,
            "directional" => LightKind::Directional,
            "spot" => LightKind::Spot,
            _ => return Err(bad(C, "`kind` is point, directional or spot")),
        };
    }
    if let Some(v) = p.get("intensity") {
        next.intensity = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(C, "`intensity` is a finite number"))?;
    }
    if let Some(v) = p.get("color") {
        next.color = arr3(C, v, "color")?;
    }
    if let Some(v) = p.get("range") {
        next.range = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(C, "`range` is a finite number"))?;
    }
    next.transform = parse_transform(C, p, next.transform)?;
    next.validate().map_err(|e| bad(C, e))?;
    s.edit("Set 3D Light", |proj, _| {
        if let Some(l) = proj.scene3d.lights.iter_mut().find(|l| l.uuid == uuid) {
            *l = next;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

fn remove_light(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.removeLight";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p, "uuid")?.to_string();
    s.project.scene3d.light_by_uuid(&uuid).ok_or_else(|| bad(C, format!("no light {uuid}")))?;
    s.edit("Remove 3D Light", |proj, _| {
        proj.scene3d.lights.retain(|l| l.uuid != uuid);
        proj.scene3d.tracks.retain(|t| t.target != uuid);
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

fn add_node(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.addNode";
    check_revision(s, C, p)?;
    if s.project.scene3d.nodes.len() >= MAX_SCENE_ITEMS {
        return Err(bad(C, "too many nodes"));
    }
    let name = str_p(p, "name").unwrap_or("Node").to_string();
    let asset_uuid = str_p(p, "assetUuid").map(str::to_string);
    if let Some(a) = &asset_uuid
        && !s.project.scene3d.assets.iter().any(|x| x.uuid == *a)
    {
        return Err(bad(C, "unknown assetUuid"));
    }
    let parent = str_p(p, "parent").map(str::to_string);
    if let Some(u) = &parent
        && s.project.scene3d.node_by_uuid(u).is_none()
    {
        return Err(bad(C, "unknown parent"));
    }
    let id = s.edit("Add 3D Scene Node", |proj, _| {
        let id = proj.alloc_id();
        let uuid = uuid::Uuid::now_v7().to_string();
        proj.scene3d.nodes.push(SceneNode {
            id,
            uuid: uuid.clone(),
            name,
            parent,
            asset_uuid,
            transform: Transform::default(),
            visible: true,
            extra: Map::new(),
        });
        bump_scene(proj);
        Ok((id, uuid))
    })?;
    Ok(json!({"id": id.0, "uuid": id.1, "revision": s.project.scene3d.revision}))
}

fn set_node(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setNode";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p, "uuid")?.to_string();
    let mut next = s.project.scene3d.node_by_uuid(&uuid).cloned().ok_or_else(|| bad(C, format!("no node {uuid}")))?;
    if let Some(n) = str_p(p, "name") {
        next.name = n.to_string();
    }
    if let Some(v) = p.get("visible") {
        next.visible = v.as_bool().ok_or_else(|| bad(C, "`visible` is a boolean"))?;
    }
    // `parent`: a node uuid, or null to take the node out of its group. The local transform is kept.
    if let Some(v) = p.get("parent") {
        next.parent = match v {
            Value::Null => None,
            Value::String(u) if u.is_empty() => None,
            Value::String(u) => {
                if s.project.scene3d.node_by_uuid(u).is_none() {
                    return Err(bad(C, "unknown parent"));
                }
                if is_under(&s.project.scene3d.nodes, u, &uuid) {
                    return Err(bad(C, "a node cannot be under itself"));
                }
                Some(u.clone())
            }
            _ => return Err(bad(C, "`parent` is a node uuid or null")),
        };
    }
    next.transform = parse_transform(C, p, next.transform)?;
    s.edit("Set 3D Scene Node", |proj, _| {
        if let Some(n) = proj.scene3d.nodes.iter_mut().find(|n| n.uuid == uuid) {
            *n = next;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

fn remove_node(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.removeNode";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p, "uuid")?.to_string();
    let removed = s.project.scene3d.node_by_uuid(&uuid).cloned().ok_or_else(|| bad(C, format!("no node {uuid}")))?;
    s.edit("Remove 3D Scene Node", |proj, _| {
        // the children move up and keep their place
        for n in proj.scene3d.nodes.iter_mut().filter(|n| n.parent.as_deref() == Some(uuid.as_str())) {
            n.transform = under(&removed.transform, &n.transform);
            n.parent = removed.parent.clone().filter(|p| *p != n.uuid);
        }
        proj.scene3d.nodes.retain(|n| n.uuid != uuid);
        proj.scene3d.tracks.retain(|t| t.target != uuid);
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

/// Whether `node` is `ancestor` or lies somewhere under it.
fn is_under(nodes: &[SceneNode], node: &str, ancestor: &str) -> bool {
    let mut at = Some(node);
    // a stored cycle ends at the node count
    for _ in 0..=nodes.len() {
        let Some(u) = at else { return false };
        if u == ancestor {
            return true;
        }
        at = nodes.iter().find(|n| n.uuid == u).and_then(|n| n.parent.as_deref());
    }
    true
}

/// `child`, given relative to `parent`, relative to the parent's parent. Exact while the parent is
/// scaled evenly or the child is not rotated.
fn under(parent: &Transform, child: &Transform) -> Transform {
    let [x, y, z, w] = parent.normalized_rotation().unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let [cx, cy, cz, cw] = child.normalized_rotation().unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let [vx, vy, vz] = [0, 1, 2].map(|i| parent.scale[i] * child.translation[i]);
    // v + 2w(q × v) + 2q × (q × v)
    let [ax, ay, az] = [y * vz - z * vy, z * vx - x * vz, x * vy - y * vx];
    let moved = [vx + 2.0 * (w * ax + y * az - z * ay), vy + 2.0 * (w * ay + z * ax - x * az), vz + 2.0 * (w * az + x * ay - y * ax)];
    let out = Transform {
        translation: [0, 1, 2].map(|i| parent.translation[i] + moved[i]),
        rotation: [w * cx + x * cw + y * cz - z * cy, w * cy - x * cz + y * cw + z * cx, w * cz + x * cy - y * cx + z * cw, w * cw - x * cx - y * cy - z * cz],
        scale: [0, 1, 2].map(|i| parent.scale[i] * child.scale[i]),
    };
    if out.is_finite() { out } else { *child }
}

fn add_track(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.addTrack";
    check_revision(s, C, p)?;
    if s.project.scene3d.tracks.len() >= MAX_TRACKS {
        return Err(bad(C, "too many tracks"));
    }
    let target = uuid_p(C, p, "target")?.to_string();
    let property = str_p(p, "property").ok_or_else(|| bad(C, "need `property`"))?.to_string();
    const PROPS: &[&str] = &["transform.translation", "transform.rotation", "transform.scale", "camera.focalLengthMm", "light.intensity"];
    if !PROPS.contains(&property.as_str()) {
        return Err(bad(C, "unknown property"));
    }
    let interpolation = match str_p(p, "interpolation") {
        None | Some("linear") => Interp::Linear,
        Some("step") => Interp::Step,
        Some(_) => return Err(bad(C, "`interpolation` is linear or step")),
    };
    let known = s.project.scene3d.camera_by_uuid(&target).is_some()
        || s.project.scene3d.light_by_uuid(&target).is_some()
        || s.project.scene3d.node_by_uuid(&target).is_some();
    if !known {
        return Err(bad(C, "unknown target"));
    }
    let id = s.edit("Add 3D Animation Track", |proj, _| {
        let id = proj.alloc_id();
        let uuid = uuid::Uuid::now_v7().to_string();
        proj.scene3d.tracks.push(AnimationTrack { id, uuid: uuid.clone(), target, property, interpolation, keys: Vec::new(), extra: Map::new() });
        bump_scene(proj);
        Ok((id, uuid))
    })?;
    Ok(json!({"id": id.0, "uuid": id.1, "revision": s.project.scene3d.revision}))
}

fn set_keyframe(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setKeyframe";
    check_revision(s, C, p)?;
    let track = uuid_p(C, p, "track")?.to_string();
    let tick = tick_p(p, "time").ok_or_else(|| bad(C, "need `time` as Tick"))?;
    let value = p.get("value").cloned().ok_or_else(|| bad(C, "need `value`"))?;
    let exists = s.project.scene3d.tracks.iter().any(|t| t.uuid == track);
    if !exists {
        return Err(bad(C, format!("no track {track}")));
    }
    s.edit("Set 3D Keyframe", |proj, _| {
        if let Some(t) = proj.scene3d.tracks.iter_mut().find(|t| t.uuid == track) {
            t.keys.retain(|k| k.tick != tick);
            if t.keys.len() >= MAX_KEYS {
                return Err(bad(C, "too many keyframes"));
            }
            t.keys.push(Keyframe { tick, value });
            t.keys.sort_by_key(|k| k.tick);
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"track": track, "time": tick.0, "revision": s.project.scene3d.revision}))
}

fn remove_keyframe(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.removeKeyframe";
    check_revision(s, C, p)?;
    let track = uuid_p(C, p, "track")?.to_string();
    let tick = tick_p(p, "time").ok_or_else(|| bad(C, "need `time` as Tick"))?;
    s.edit("Remove 3D Keyframe", |proj, _| {
        if let Some(t) = proj.scene3d.tracks.iter_mut().find(|t| t.uuid == track) {
            t.keys.retain(|k| k.tick != tick);
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"track": track, "time": tick.0, "revision": s.project.scene3d.revision}))
}

fn set_viewport(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setViewport";
    check_revision(s, C, p)?;
    let mut next = s.project.scene3d.viewport.clone();
    if let Some(u) = p.get("cameraUuid") {
        next.camera_uuid = if u.is_null() { None } else { Some(u.as_str().ok_or_else(|| bad(C, "`cameraUuid` is a string or null"))?.to_string()) };
    }
    if let Some(t) = tick_p(p, "time") {
        next.time = t;
    }
    if let Some(w) = u64_p(p, "width") {
        next.width = u32::try_from(w).unwrap_or(next.width);
    }
    if let Some(h) = u64_p(p, "height") {
        next.height = u32::try_from(h).unwrap_or(next.height);
    }
    s.edit("Set 3D Viewport State", |proj, _| {
        proj.scene3d.viewport = next;
        proj.scene3d.sanitize();
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"revision": s.project.scene3d.revision, "viewport": s.project.scene3d.viewport}))
}

fn set_selection(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setSelection";
    check_revision(s, C, p)?;
    let arr = p.get("selection").and_then(Value::as_array).ok_or_else(|| bad(C, "need `selection` as an array of uuids"))?;
    let mut selection = Vec::new();
    for v in arr {
        let u = v.as_str().filter(|s| !s.is_empty() && s.len() <= 64).ok_or_else(|| bad(C, "selection items are uuid strings"))?;
        selection.push(u.to_string());
    }
    s.edit("Set 3D Selection", |proj, _| {
        proj.scene3d.viewport.selection = selection;
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"revision": s.project.scene3d.revision, "selection": s.project.scene3d.viewport.selection}))
}

/// Apply a full snapshot onto a scene (renderer restart / T06). Hostile input is sanitised.
pub fn apply_snapshot(scene: &mut Scene3d, value: &Value) -> Result<()> {
    let mut next: Scene3d = serde_json::from_value(value.clone()).map_err(|e| crate::EngineError::Other(format!("snapshot: {e}")))?;
    next.sanitize();
    *scene = next;
    Ok(())
}

#[allow(dead_code)]
fn _keep_viewport_type(_: ViewportState) {}
