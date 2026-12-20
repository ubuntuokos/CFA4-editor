//! `camera.*` (CFA4-CAMERA-INTELLIGENCE-001 F1): basic Camera Entity commands.

use cfa4_camera_core::{CameraEntity, CameraId, Checked};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, u64_p};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
    };
    vec![
        c("camera.list", "List Cameras", "{}", list, false),
        c("camera.get", "Get Camera", r#"{"id":n}"#, get, false),
        c("camera.set", "Set Camera", r#"{"camera":{}}"#, set, true),
        c("camera.delete", "Delete Camera", r#"{"id":n}"#, delete, true),
    ]
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    let cameras: Vec<Value> = s
        .project
        .camera
        .cameras
        .iter()
        .map(|(id, c)| json!({"id": id.0, "name": c.identity.name, "source_kind": format!("{:?}", c.identity.source)}))
        .collect();
    Ok(json!({"cameras": cameras}))
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u64_p(p, "id").ok_or_else(|| bad("camera.get", "need `id`"))?;
    let cam = s
        .project
        .camera
        .cameras
        .get(&CameraId(id))
        .ok_or_else(|| bad("camera.get", "unknown camera id"))?;
    let v = serde_json::to_value(cam).map_err(|e| bad("camera.get", e.to_string()))?;
    Ok(json!({"camera": v}))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.set";
    let raw = p.get("camera").ok_or_else(|| bad(C, "need `camera`"))?;
    let mut cam: CameraEntity =
        serde_json::from_value(raw.clone()).map_err(|e| bad(C, e.to_string()))?;
    if !cam.checked() {
        return Err(bad(C, "camera failed validation"));
    }
    let id = s.edit(C, |proj, _| {
        if cam.id.0 == 0 {
            let new_id = proj.alloc_id();
            cam.id = CameraId(new_id);
        }
        let id = cam.id;
        proj.camera.cameras.insert(id, cam.clone());
        // keep active camera sane
        if proj.camera.active_camera.is_none() {
            proj.camera.active_camera = Some(id);
        }
        Ok(id.0)
    })?;
    Ok(json!({"id": id}))
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.delete";
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    let cid = CameraId(id);
    s.edit(C, |proj, _| {
        if proj.camera.cameras.remove(&cid).is_none() {
            return Err(bad(C, "unknown camera id"));
        }
        if proj.camera.active_camera == Some(cid) {
            proj.camera.active_camera = None;
        }
        Ok(())
    })?;
    Ok(json!({}))
}
