//! `camera.ctrl.*`, `camera.track.*`, `camera.mark.*` (CFA4-CAMERA-APPS-001).
//!
//! CA3 implements the CAM-MARK base commands. CA2 (`camera.ctrl.*` mutations), CA4
//! (viewfinder, shots, checks, storyboard, export) and CA5 (`camera.track.*` mutations)
//! stay registered and return the CA1 English error until those phases land.

use cfa4_camera_apps::mark::{MarkCamera, MarkElement, MarkElementKind, MarkMarker, MarkMarkerKind, MarkPathKey, MarkViewport};
use cfa4_camera_apps::{CA1_NOT_IMPLEMENTED, CameraEntity, CameraId};
use cfa4_camera_core::validate_entity;
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, f64_p, str_p, u64_p};
use crate::{Result, Session};

macro_rules! query {
    ($id:literal, $params:literal, $run:expr) => {
        CommandSpec { id: $id, label: $id, menu: &[], shortcut: None, params: $params, enabled: always, run: $run, journal: false }
    };
}

macro_rules! later {
    ($id:literal) => {
        CommandSpec {
            id: $id,
            label: $id,
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: |_s, _p| Err(bad($id, CA1_NOT_IMPLEMENTED)),
            journal: true,
        }
    };
}

macro_rules! mutate {
    ($id:literal, $params:literal, $run:expr) => {
        CommandSpec { id: $id, label: $id, menu: &[], shortcut: None, params: $params, enabled: always, run: $run, journal: true }
    };
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        later!("camera.ctrl.track.start"),
        later!("camera.ctrl.track.stop"),
        query!("camera.ctrl.track.list", "{}", ctrl_track_list),
        later!("camera.ctrl.track.clear"),
        later!("camera.ctrl.script.run"),
        later!("camera.ctrl.script.stop"),
        later!("camera.ctrl.binding.set"),
        query!("camera.ctrl.binding.list", "{}", ctrl_binding_list),
        later!("camera.track.solve.start"),
        query!("camera.track.solve.status", "{}", track_status),
        later!("camera.track.solve.stop"),
        query!("camera.track.result.get", "{}", track_result_get),
        query!("camera.track.result.list", "{}", track_result_list),
        later!("camera.track.export"),
        mutate!("camera.mark.plan.add", r#"{"name":s,"grid_m":n,"width_m":n,"height_m":n}"#, mark_plan_add),
        query!("camera.mark.plan.get", "{}", mark_plan_get),
        mutate!("camera.mark.element.add", r#"{"kind":s,"plan_id":n,"x_m":n,"y_m":n}"#, mark_element_add),
        mutate!("camera.mark.element.set", r#"{"id":n}"#, mark_element_set),
        mutate!("camera.mark.element.remove", r#"{"id":n}"#, mark_element_remove),
        mutate!("camera.mark.camera.add", r#"{"plan_id":n,"x_m":n,"y_m":n,"focal_length_mm":n}"#, mark_camera_add),
        mutate!("camera.mark.camera.set", r#"{"id":n}"#, mark_camera_set),
        query!("camera.mark.viewfinder.preview", "{}", mark_viewfinder_preview),
        query!("camera.mark.shot.list", "{}", mark_shot_list),
        later!("camera.mark.shot.add"),
        later!("camera.mark.shot.set"),
        later!("camera.mark.shot.remove"),
        later!("camera.mark.checks.run"),
        later!("camera.mark.storyboard.add"),
        later!("camera.mark.export.pdf"),
        later!("camera.mark.export.csv"),
        later!("camera.mark.export.video"),
        mutate!("camera.mark.import.json", r#"{"json":s,"merge":b}"#, mark_import_json),
    ]
}

fn ctrl_track_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_ctrl;
    section.validate().map_err(|e| bad("camera.ctrl.track.list", e.to_string()))?;
    Ok(json!({ "tracks": section.tracks, "boxes": section.boxes, "source": section.source }))
}

fn ctrl_binding_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_ctrl;
    section.validate().map_err(|e| bad("camera.ctrl.binding.list", e.to_string()))?;
    Ok(json!({ "bindings": section.bindings }))
}

fn track_status(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_track;
    section.validate().map_err(|e| bad("camera.track.solve.status", e.to_string()))?;
    Ok(json!({
        "state": "idle",
        "input": section.input,
        "motion": section.motion,
        "calibration": section.calibration,
    }))
}

fn track_result_get(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_track;
    section.validate().map_err(|e| bad("camera.track.result.get", e.to_string()))?;
    if section.result_ref.is_empty() {
        return Ok(json!({ "result": null }));
    }
    Ok(json!({
        "result": {
            "ref": section.result_ref,
            "reprojection_rms": section.reprojection_rms,
            "provenance": section.provenance,
        }
    }))
}

fn track_result_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_track;
    section.validate().map_err(|e| bad("camera.track.result.list", e.to_string()))?;
    if section.result_ref.is_empty() {
        return Ok(json!({ "results": [] }));
    }
    Ok(json!({ "results": [{ "ref": section.result_ref }] }))
}

fn mark_shot_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_mark;
    section.validate().map_err(|e| bad("camera.mark.shot.list", e.to_string()))?;
    Ok(json!({ "shots": section.shots, "display_unit": section.display_unit }))
}

fn mark_viewfinder_preview(s: &mut Session, _p: &Value) -> Result<Value> {
    let section = &s.project.camera_mark;
    section.validate().map_err(|e| bad("camera.mark.viewfinder.preview", e.to_string()))?;
    Ok(json!({ "preview": null, "cameras": section.cameras.len() }))
}

fn mark_plan_get(s: &mut Session, _p: &Value) -> Result<Value> {
    s.project.camera_mark.snapshot().map_err(|e| bad("camera.mark.plan.get", e.to_string()))
}

/// Allocate ids without holding a mutable borrow of the whole project.
struct IdAlloc {
    next: u64,
}

impl IdAlloc {
    fn from_proj(proj: &cfa4_project::Project) -> Self {
        Self { next: proj.next_id }
    }

    fn alloc(&mut self) -> u64 {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        id
    }

    fn commit(self, proj: &mut cfa4_project::Project) {
        proj.next_id = self.next;
    }
}

fn mark_plan_add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.mark.plan.add";
    let name = str_p(p, "name").unwrap_or("").to_string();
    let grid = f64_p(p, "grid_m");
    let width = f64_p(p, "width_m");
    let height = f64_p(p, "height_m");
    let unit = str_p(p, "display_unit").map(parse_unit).transpose().map_err(|e| bad(C, e))?;
    let viewport = parse_viewport(p).map_err(|e| bad(C, e))?;
    let fit = bool_p(p, "fit");
    let zoom_factor = f64_p(p, "zoom_factor");
    let id = s.edit(C, |proj, _| {
        let mut ids = IdAlloc::from_proj(proj);
        let mut alloc = || ids.alloc();
        let id = if name.is_empty()
            && grid.is_none()
            && width.is_none()
            && height.is_none()
            && unit.is_none()
            && viewport.is_none()
            && fit.is_none()
            && zoom_factor.is_none()
        {
            proj.camera_mark.add_plan(String::new(), None, None, None, &mut alloc).map_err(|e| bad(C, e.to_string()))?
        } else if !name.is_empty() || grid.is_some() || width.is_some() || height.is_some() || proj.camera_mark.plans.is_empty() {
            proj.camera_mark.add_plan(name, grid, width, height, &mut alloc).map_err(|e| bad(C, e.to_string()))?
        } else {
            proj.camera_mark.active_plan
        };
        if let Some(u) = unit {
            proj.camera_mark.set_display_unit(u);
        }
        if let Some(v) = viewport {
            proj.camera_mark.set_viewport(v).map_err(|e| bad(C, e.to_string()))?;
        }
        if let Some(factor) = zoom_factor {
            let next = cfa4_camera_apps::mark::zoom_viewport(&proj.camera_mark.viewport, factor).map_err(|e| bad(C, e.to_string()))?;
            proj.camera_mark.set_viewport(next).map_err(|e| bad(C, e.to_string()))?;
        }
        if fit == Some(true) {
            let plan = proj
                .camera_mark
                .plans
                .iter()
                .find(|pl| pl.id == proj.camera_mark.active_plan)
                .cloned()
                .or_else(|| proj.camera_mark.plans.first().cloned())
                .ok_or_else(|| bad(C, "no camera_mark plan to fit"))?;
            let view_w = f64_p(p, "view_w").unwrap_or(800.0);
            let view_h = f64_p(p, "view_h").unwrap_or(600.0);
            let fitted = cfa4_camera_apps::mark::fit_viewport(&plan, view_w, view_h).map_err(|e| bad(C, e.to_string()))?;
            proj.camera_mark.set_viewport(fitted).map_err(|e| bad(C, e.to_string()))?;
        }
        proj.camera_mark.validate().map_err(|e| bad(C, e.to_string()))?;
        ids.commit(proj);
        Ok(id)
    })?;
    Ok(json!({ "id": id }))
}

fn mark_element_add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.mark.element.add";
    let mut element = parse_element(p).map_err(|e| bad(C, e))?;
    if let Some(kind) = str_p(p, "kind") {
        element.kind = MarkElementKind::parse(kind).map_err(|e| bad(C, e.to_string()))?;
    }
    let id = s.edit(C, |proj, _| {
        let mut ids = IdAlloc::from_proj(proj);
        let mut alloc = || ids.alloc();
        if proj.camera_mark.library.is_empty() {
            let _ = proj.camera_mark.add_plan(String::new(), None, None, None, &mut alloc);
        }
        let id = proj.camera_mark.add_element(element, &mut alloc).map_err(|e| bad(C, e.to_string()))?;
        ids.commit(proj);
        Ok(id)
    })?;
    Ok(json!({ "id": id }))
}

fn mark_element_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.mark.element.set";
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    let patch = parse_element(p).map_err(|e| bad(C, e))?;
    s.edit(C, |proj, _| {
        let current = proj.camera_mark.elements.iter().find(|e| e.id == id).cloned().ok_or_else(|| bad(C, "unknown camera_mark element id"))?;
        let mut merged = current;
        if p.get("kind").is_some() {
            merged.kind = patch.kind;
        }
        if p.get("plan_id").is_some() {
            merged.plan_id = patch.plan_id;
        }
        if p.get("name").is_some() {
            merged.name = patch.name;
        }
        if p.get("x_m").is_some() {
            merged.x_m = patch.x_m;
        }
        if p.get("y_m").is_some() {
            merged.y_m = patch.y_m;
        }
        if p.get("x2_m").is_some() {
            merged.x2_m = patch.x2_m;
        }
        if p.get("y2_m").is_some() {
            merged.y2_m = patch.y2_m;
        }
        if p.get("width_m").is_some() {
            merged.width_m = patch.width_m;
        }
        if p.get("height_m").is_some() {
            merged.height_m = patch.height_m;
        }
        if p.get("rotation_deg").is_some() {
            merged.rotation_deg = patch.rotation_deg;
        }
        if p.get("text").is_some() {
            merged.text = patch.text;
        }
        if p.get("library_id").is_some() {
            merged.library_id = patch.library_id;
        }
        proj.camera_mark.set_element(id, &merged).map_err(|e| bad(C, e.to_string()))
    })?;
    Ok(json!({ "id": id }))
}

fn mark_element_remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.mark.element.remove";
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    s.edit(C, |proj, _| proj.camera_mark.remove_element(id).map_err(|e| bad(C, e.to_string())))?;
    Ok(json!({ "id": id }))
}

fn mark_camera_add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.mark.camera.add";
    if let Some(kind) = str_p(p, "kind") {
        if kind == "actor" || kind == "equipment" {
            return mark_marker_add(s, p, C);
        }
        if kind != "camera" {
            return Err(bad(C, format!("unknown camera_mark camera kind {kind}")));
        }
    }
    let camera = parse_camera(p).map_err(|e| bad(C, e))?;
    let id = s.edit(C, |proj, _| {
        let mut ids = IdAlloc::from_proj(proj);
        let mut alloc = || ids.alloc();
        let mut camera = camera;
        let mark_id = proj.camera_mark.add_camera(camera.clone(), &mut alloc).map_err(|e| bad(C, e.to_string()))?;
        camera.id = mark_id;
        let entity_id = link_camera_entity(proj, &camera, &mut alloc).map_err(|e| bad(C, e))?;
        if let Some(slot) = proj.camera_mark.cameras.iter_mut().find(|c| c.id == mark_id) {
            slot.camera_id = entity_id;
        }
        ids.commit(proj);
        Ok(mark_id)
    })?;
    Ok(json!({ "id": id }))
}

fn mark_marker_add(s: &mut Session, p: &Value, cmd: &str) -> Result<Value> {
    let kind = MarkMarkerKind::parse(str_p(p, "kind").unwrap_or("actor")).map_err(|e| bad(cmd, e.to_string()))?;
    let marker = MarkMarker {
        id: 0,
        plan_id: u64_p(p, "plan_id").unwrap_or(0),
        kind,
        name: str_p(p, "name").unwrap_or("").to_string(),
        x_m: f64_p(p, "x_m").unwrap_or(0.0),
        y_m: f64_p(p, "y_m").unwrap_or(0.0),
    };
    let id = s.edit(cmd, |proj, _| {
        let mut ids = IdAlloc::from_proj(proj);
        let mut alloc = || ids.alloc();
        let id = proj.camera_mark.add_marker(marker, &mut alloc).map_err(|e| bad(cmd, e.to_string()))?;
        ids.commit(proj);
        Ok(id)
    })?;
    Ok(json!({ "id": id, "kind": str_p(p, "kind").unwrap_or("actor") }))
}

fn mark_camera_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.mark.camera.set";
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    s.edit(C, |proj, _| {
        if let Some(marker) = proj.camera_mark.markers.iter().find(|m| m.id == id).cloned() {
            let mut next = marker;
            if let Some(name) = str_p(p, "name") {
                next.name = name.to_string();
            }
            if let Some(x) = f64_p(p, "x_m") {
                next.x_m = x;
            }
            if let Some(y) = f64_p(p, "y_m") {
                next.y_m = y;
            }
            if let Some(plan_id) = u64_p(p, "plan_id") {
                next.plan_id = plan_id;
            }
            if ![next.x_m, next.y_m].iter().all(|v| v.is_finite()) {
                return Err(bad(C, "camera_mark marker position is not finite"));
            }
            if let Some(slot) = proj.camera_mark.markers.iter_mut().find(|m| m.id == id) {
                *slot = next;
            }
            return Ok(());
        }
        let current = proj.camera_mark.cameras.iter().find(|c| c.id == id).cloned().ok_or_else(|| bad(C, "unknown camera_mark camera id"))?;
        let mut merged = current;
        if let Some(name) = str_p(p, "name") {
            merged.name = name.to_string();
        }
        if let Some(plan_id) = u64_p(p, "plan_id") {
            merged.plan_id = plan_id;
        }
        if let Some(v) = f64_p(p, "focal_length_mm") {
            merged.focal_length_mm = v;
        }
        if let Some(v) = f64_p(p, "sensor_width_mm") {
            merged.sensor_width_mm = v;
        }
        if let Some(v) = f64_p(p, "sensor_height_mm") {
            merged.sensor_height_mm = v;
        }
        if let Some(v) = f64_p(p, "x_m") {
            merged.x_m = v;
        }
        if let Some(v) = f64_p(p, "y_m") {
            merged.y_m = v;
        }
        if let Some(v) = f64_p(p, "z_m") {
            merged.z_m = v;
        }
        if let Some(v) = f64_p(p, "heading_deg") {
            merged.heading_deg = v;
        }
        if let Some(v) = f64_p(p, "pitch_deg") {
            merged.pitch_deg = v;
        }
        if let Some(v) = u64_p(p, "camera_id") {
            merged.camera_id = v;
        }
        if let Some(path) = p.get("path") {
            merged.path = parse_path(path).map_err(|e| bad(C, e))?;
        }
        if p.get("key").is_some() {
            let key = parse_path_key(p.get("key").unwrap_or(&Value::Null)).map_err(|e| bad(C, e))?;
            merged.path.retain(|k| k.time != key.time);
            merged.path.push(key);
            merged.path.sort_by_key(|k| k.time.0);
        }
        proj.camera_mark.set_camera(id, &merged).map_err(|e| bad(C, e.to_string()))?;
        let mut ids = IdAlloc::from_proj(proj);
        let mut alloc = || ids.alloc();
        let entity_id = link_camera_entity(proj, &merged, &mut alloc).map_err(|e| bad(C, e))?;
        if let Some(slot) = proj.camera_mark.cameras.iter_mut().find(|c| c.id == id) {
            slot.camera_id = entity_id;
        }
        ids.commit(proj);
        Ok(())
    })?;
    Ok(json!({ "id": id }))
}

fn mark_import_json(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.mark.import.json";
    let merge = bool_p(p, "merge").unwrap_or(false);
    let raw = if let Some(text) = str_p(p, "json") {
        text.to_string()
    } else if let Some(obj) = p.get("document") {
        obj.to_string()
    } else if p.is_object() && (p.get("plans").is_some() || p.get("elements").is_some() || p.get("cameras").is_some() || p.get("viewport").is_some()) {
        p.to_string()
    } else {
        return Err(bad(C, "need `json`"));
    };
    s.edit(C, |proj, _| {
        proj.camera_mark.import_json(&raw, merge).map_err(|e| bad(C, e.to_string()))?;
        bump_next_id(proj);
        Ok(())
    })?;
    s.project.camera_mark.snapshot().map_err(|e| bad(C, e.to_string()))
}

fn parse_unit(name: &str) -> std::result::Result<cfa4_camera_apps::DisplayUnit, String> {
    match name {
        "metres" | "m" => Ok(cfa4_camera_apps::DisplayUnit::Metres),
        "feet" | "ft" => Ok(cfa4_camera_apps::DisplayUnit::Feet),
        other => Err(format!("unknown display unit {other}")),
    }
}

fn parse_viewport(p: &Value) -> std::result::Result<Option<MarkViewport>, String> {
    let Some(v) = p.get("viewport") else { return Ok(None) };
    let view: MarkViewport = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    Ok(Some(view))
}

fn parse_element(p: &Value) -> std::result::Result<MarkElement, String> {
    let kind = match str_p(p, "kind") {
        Some(k) => MarkElementKind::parse(k).map_err(|e| e.to_string())?,
        None => MarkElementKind::Wall,
    };
    Ok(MarkElement {
        id: 0,
        plan_id: u64_p(p, "plan_id").unwrap_or(0),
        kind,
        name: str_p(p, "name").unwrap_or("").to_string(),
        x_m: f64_p(p, "x_m").unwrap_or(0.0),
        y_m: f64_p(p, "y_m").unwrap_or(0.0),
        x2_m: f64_p(p, "x2_m").unwrap_or(0.0),
        y2_m: f64_p(p, "y2_m").unwrap_or(0.0),
        width_m: f64_p(p, "width_m").unwrap_or(0.0),
        height_m: f64_p(p, "height_m").unwrap_or(0.0),
        rotation_deg: f64_p(p, "rotation_deg").unwrap_or(0.0),
        text: str_p(p, "text").unwrap_or("").to_string(),
        library_id: u64_p(p, "library_id").unwrap_or(0),
    })
}

fn parse_camera(p: &Value) -> std::result::Result<MarkCamera, String> {
    let path = match p.get("path") {
        Some(v) => parse_path(v)?,
        None => Vec::new(),
    };
    Ok(MarkCamera {
        id: 0,
        plan_id: u64_p(p, "plan_id").unwrap_or(0),
        name: str_p(p, "name").unwrap_or("").to_string(),
        camera_id: u64_p(p, "camera_id").unwrap_or(0),
        focal_length_mm: f64_p(p, "focal_length_mm").unwrap_or(50.0),
        sensor_width_mm: f64_p(p, "sensor_width_mm").unwrap_or(36.0),
        sensor_height_mm: f64_p(p, "sensor_height_mm").unwrap_or(24.0),
        x_m: f64_p(p, "x_m").unwrap_or(0.0),
        y_m: f64_p(p, "y_m").unwrap_or(0.0),
        z_m: f64_p(p, "z_m").unwrap_or(1.5),
        heading_deg: f64_p(p, "heading_deg").unwrap_or(0.0),
        pitch_deg: f64_p(p, "pitch_deg").unwrap_or(0.0),
        path,
    })
}

fn parse_path(v: &Value) -> std::result::Result<Vec<MarkPathKey>, String> {
    let arr = v.as_array().ok_or_else(|| "path must be an array".to_string())?;
    arr.iter().map(parse_path_key).collect()
}

fn parse_path_key(v: &Value) -> std::result::Result<MarkPathKey, String> {
    if !v.is_object() {
        return Err("path key must be an object".into());
    }
    let time = v.get("time").and_then(Value::as_i64).or_else(|| v.get("time").and_then(Value::as_u64).map(|n| n as i64)).unwrap_or(0);
    Ok(MarkPathKey {
        time: Tick(time),
        x_m: v.get("x_m").and_then(Value::as_f64).unwrap_or(0.0),
        y_m: v.get("y_m").and_then(Value::as_f64).unwrap_or(0.0),
        z_m: v.get("z_m").and_then(Value::as_f64).unwrap_or(0.0),
        heading_deg: v.get("heading_deg").and_then(Value::as_f64).unwrap_or(0.0),
        focal_length_mm: v.get("focal_length_mm").and_then(Value::as_f64).unwrap_or(50.0),
    })
}

fn yaw_quat(heading_deg: f64) -> [f64; 4] {
    let half = heading_deg.to_radians() * 0.5;
    [half.cos(), 0.0, 0.0, half.sin()]
}

fn link_camera_entity(proj: &mut cfa4_project::Project, camera: &MarkCamera, alloc: &mut impl FnMut() -> u64) -> std::result::Result<u64, String> {
    let entity_id = if camera.camera_id != 0 {
        if !proj.camera.cameras.contains_key(&CameraId(camera.camera_id)) {
            return Err("unknown camera entity id".into());
        }
        camera.camera_id
    } else {
        alloc()
    };
    let mut entity = proj.camera.cameras.get(&CameraId(entity_id)).cloned().unwrap_or_else(|| CameraEntity::new(CameraId(entity_id)));
    entity.id = CameraId(entity_id);
    entity.identity.name = camera.name.clone();
    entity.intrinsics.focal_length_mm = camera.focal_length_mm;
    entity.intrinsics.sensor_width_mm = camera.sensor_width_mm;
    entity.intrinsics.sensor_height_mm = camera.sensor_height_mm;
    entity.extrinsics.position = [camera.x_m, camera.y_m, camera.z_m];
    entity.extrinsics.rotation = yaw_quat(camera.heading_deg);
    entity.motion.keyframes = camera
        .path
        .iter()
        .map(|k| cfa4_camera_core::MotionKeyframe {
            time: k.time,
            position: [k.x_m, k.y_m, k.z_m],
            rotation: yaw_quat(k.heading_deg),
            focal_length_mm: Some(k.focal_length_mm),
        })
        .collect();
    validate_entity(&entity).map_err(|e| e.to_string())?;
    proj.camera.cameras.insert(CameraId(entity_id), entity);
    if proj.camera.active_camera.is_none() {
        proj.camera.active_camera = Some(CameraId(entity_id));
    }
    Ok(entity_id)
}

fn bump_next_id(proj: &mut cfa4_project::Project) {
    let max = proj.max_id();
    if max >= proj.next_id {
        proj.next_id = max.saturating_add(1);
    }
}
