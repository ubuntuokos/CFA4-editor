//! `camera.ctrl.*`, `camera.track.*`, `camera.mark.*` (CFA4-CAMERA-APPS-001 CA1).
//!
//! Query commands return the skeleton project sections. Mutating commands are registered so
//! dispatch works; they return an English error until later phases fill them in.

use cfa4_camera_apps::CA1_NOT_IMPLEMENTED;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{Result, Session};

macro_rules! query {
    ($id:literal, $run:expr) => {
        CommandSpec { id: $id, label: $id, menu: &[], shortcut: None, params: "{}", enabled: always, run: $run, journal: false }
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

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        later!("camera.ctrl.track.start"),
        later!("camera.ctrl.track.stop"),
        query!("camera.ctrl.track.list", ctrl_track_list),
        later!("camera.ctrl.track.clear"),
        later!("camera.ctrl.script.run"),
        later!("camera.ctrl.script.stop"),
        later!("camera.ctrl.binding.set"),
        query!("camera.ctrl.binding.list", ctrl_binding_list),
        later!("camera.track.solve.start"),
        query!("camera.track.solve.status", track_status),
        later!("camera.track.solve.stop"),
        query!("camera.track.result.get", track_result_get),
        query!("camera.track.result.list", track_result_list),
        later!("camera.track.export"),
        later!("camera.mark.plan.add"),
        later!("camera.mark.element.add"),
        later!("camera.mark.element.set"),
        later!("camera.mark.element.remove"),
        later!("camera.mark.camera.add"),
        later!("camera.mark.camera.set"),
        query!("camera.mark.viewfinder.preview", mark_viewfinder_preview),
        query!("camera.mark.shot.list", mark_shot_list),
        later!("camera.mark.shot.add"),
        later!("camera.mark.shot.set"),
        later!("camera.mark.shot.remove"),
        later!("camera.mark.checks.run"),
        later!("camera.mark.storyboard.add"),
        later!("camera.mark.export.pdf"),
        later!("camera.mark.export.csv"),
        later!("camera.mark.export.video"),
        later!("camera.mark.import.json"),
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
