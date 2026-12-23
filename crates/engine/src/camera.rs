//! `camera.*` (CFA4-CAMERA-INTELLIGENCE-001 F1/F5): Camera Entity commands and tracking exchange.

use cfa4_camera_core::exchange::MAX_DOCUMENT_BYTES;
use cfa4_camera_core::{
    CameraEntity, CameraId, ExchangeFormat, export_document, format_catalog, import_document, roundtrip, validate_entity, validate_project,
};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, u64_p};
use crate::{EngineError, Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        c("camera.list", "List Cameras", "{}", list, false),
        c("camera.get", "Get Camera", r#"{"id":n}"#, get, false),
        c("camera.set", "Set Camera", r#"{"camera":{}}"#, set, true),
        c("camera.delete", "Delete Camera", r#"{"id":n}"#, delete, true),
        c("camera.exchange.formats", "List Camera Exchange Formats", "{}", exchange_formats, false),
        c("camera.exchange.export", "Export Camera Tracking", r#"{"format":str,"path":str?,"document":bool?}"#, exchange_export, false),
        c("camera.exchange.import", "Import Camera Tracking", r#"{"format":str,"path":str?,"document":str?,"replace":bool?}"#, exchange_import, true),
        c("camera.exchange.roundtrip", "Round-trip Camera Tracking", r#"{"format":str}"#, exchange_roundtrip, false),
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
    let cam = s.project.camera.cameras.get(&CameraId(id)).ok_or_else(|| bad("camera.get", "unknown camera id"))?;
    let v = serde_json::to_value(cam).map_err(|e| bad("camera.get", e.to_string()))?;
    Ok(json!({"camera": v}))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.set";
    let raw = p.get("camera").ok_or_else(|| bad(C, "need `camera`"))?;
    let mut cam: CameraEntity = serde_json::from_value(raw.clone()).map_err(|e| bad(C, e.to_string()))?;
    validate_entity(&cam).map_err(|e| bad(C, e.to_string()))?;
    let id = s.edit(C, |proj, _| {
        if cam.id.0 == 0 {
            cam.id = CameraId(proj.alloc_id());
        } else if cam.id.0 >= proj.next_id {
            proj.next_id = cam.id.0.saturating_add(1);
        }
        let id = cam.id;
        let base_rev = proj.camera.cameras.get(&id).map(|c| c.provenance.revision).unwrap_or(cam.provenance.revision);
        cam.provenance.revision = base_rev.saturating_add(1);
        proj.camera.cameras.insert(id, cam.clone());
        if proj.camera.active_camera.is_none() {
            proj.camera.active_camera = Some(id);
        }
        validate_project(&proj.camera).map_err(|e| bad(C, e.to_string()))?;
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
        for rig in &mut proj.camera.rigs {
            rig.cameras.retain(|id| *id != cid);
            if rig.reference_camera == Some(cid) {
                rig.reference_camera = rig.cameras.first().copied();
            }
        }
        proj.camera.rigs.retain(|rig| !rig.cameras.is_empty());
        validate_project(&proj.camera).map_err(|e| bad(C, e.to_string()))?;
        Ok(())
    })?;
    Ok(json!({}))
}

fn parse_format(cmd: &str, p: &Value) -> Result<ExchangeFormat> {
    let name = str_p(p, "format").ok_or_else(|| bad(cmd, "need `format`"))?;
    ExchangeFormat::parse(name).ok_or_else(|| bad(cmd, format!("unknown exchange format {name:?}")))
}

fn report_json(report: &cfa4_camera_core::ExchangeReport) -> Result<Value> {
    serde_json::to_value(report).map_err(|e| EngineError::Other(e.to_string()))
}

fn exchange_formats(_s: &mut Session, _p: &Value) -> Result<Value> {
    let formats: Vec<Value> =
        format_catalog().into_iter().map(|(fmt, ready, reason)| json!({"format": fmt.name(), "implemented": ready, "reason": reason})).collect();
    Ok(json!({"formats": formats}))
}

fn exchange_export(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.exchange.export";
    let format = parse_format(C, p)?;
    let exported = export_document(format, &s.project.camera).map_err(|e| bad(C, e.to_string()))?;
    if let (Some(path), Some(doc)) = (str_p(p, "path"), exported.document.as_ref()) {
        if doc.len() > MAX_DOCUMENT_BYTES {
            return Err(bad(C, "export exceeds the size limit"));
        }
        s.services.write_file(path, doc.as_bytes()).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    }
    let include_doc = bool_p(p, "document").unwrap_or(true);
    Ok(json!({
        "exported": exported.exported,
        "format": format.name(),
        "document": if include_doc { exported.document } else { None },
        "report": report_json(&exported.report)?,
    }))
}

fn read_exchange_text(s: &Session, cmd: &str, p: &Value) -> Result<String> {
    if let Some(doc) = str_p(p, "document") {
        if doc.len() > MAX_DOCUMENT_BYTES {
            return Err(bad(cmd, "document exceeds the size limit"));
        }
        return Ok(doc.to_string());
    }
    let path = str_p(p, "path").ok_or_else(|| bad(cmd, "need `path` or `document`"))?;
    let size = s.services.file_size(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    if size > MAX_DOCUMENT_BYTES as u64 {
        return Err(bad(cmd, "file exceeds the size limit"));
    }
    let bytes = s.services.read_file(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(bad(cmd, "file exceeds the size limit"));
    }
    String::from_utf8(bytes).map_err(|_| bad(cmd, "exchange document is not UTF-8"))
}

fn exchange_import(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.exchange.import";
    let format = parse_format(C, p)?;
    if !format.is_implemented() {
        let imported = import_document(format, "").map_err(|e| bad(C, e.to_string()))?;
        return Ok(json!({
            "imported": false,
            "format": format.name(),
            "cameras": [],
            "report": report_json(&imported.report)?,
        }));
    }
    let text = read_exchange_text(s, C, p)?;
    let imported = import_document(format, &text).map_err(|e| bad(C, e.to_string()))?;
    if !imported.imported {
        return Ok(json!({
            "imported": false,
            "format": format.name(),
            "cameras": [],
            "report": report_json(&imported.report)?,
        }));
    }
    let replace = bool_p(p, "replace").unwrap_or(false);
    let ids: Vec<u64> = imported.project.cameras.keys().map(|id| id.0).collect();
    s.edit(C, |proj, _| {
        if replace {
            proj.camera.cameras.clear();
            proj.camera.active_camera = None;
        }
        for (id, mut cam) in imported.project.cameras.clone() {
            if id.0 >= proj.next_id {
                proj.next_id = id.0.saturating_add(1);
            }
            let base_rev = proj.camera.cameras.get(&id).map(|c| c.provenance.revision).unwrap_or(cam.provenance.revision);
            cam.provenance.revision = base_rev.saturating_add(1);
            proj.camera.cameras.insert(id, cam);
        }
        if let Some(active) = imported.project.active_camera {
            proj.camera.active_camera = Some(active);
        } else if proj.camera.active_camera.is_none() {
            proj.camera.active_camera = proj.camera.cameras.keys().next().copied();
        }
        validate_project(&proj.camera).map_err(|e| bad(C, e.to_string()))?;
        Ok(())
    })?;
    Ok(json!({
        "imported": true,
        "format": format.name(),
        "cameras": ids,
        "report": report_json(&imported.report)?,
    }))
}

fn exchange_roundtrip(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.exchange.roundtrip";
    let format = parse_format(C, p)?;
    let (back, report) = roundtrip(format, &s.project.camera).map_err(|e| bad(C, e.to_string()))?;
    let identical = format.is_implemented() && back == s.project.camera;
    Ok(json!({
        "format": format.name(),
        "identical": identical,
        "implemented": format.is_implemented(),
        "report": report_json(&report)?,
    }))
}
