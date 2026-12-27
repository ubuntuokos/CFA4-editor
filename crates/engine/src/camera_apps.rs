//! `camera.ctrl.*`, `camera.track.*`, `camera.mark.*` (CFA4-CAMERA-APPS-001 CA1).
//!
//! Query commands return the skeleton project sections. Mutating commands are registered so
//! dispatch works; they return an English error until later phases fill them in.

use cfa4_camera_apps::CA1_NOT_IMPLEMENTED;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{Result, Session};

macro_rules! query {
    ($id:literal, $label:literal, $run:expr) => {
        CommandSpec { id: $id, label: $label, menu: &[], shortcut: None, params: "{}", enabled: always, run: $run, journal: false }
    };
}

macro_rules! later {
    ($id:literal, $label:literal) => {
        CommandSpec {
            id: $id,
            label: $label,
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
        later!("camera.ctrl.track.start", "Start Object Tracking"),
        later!("camera.ctrl.track.stop", "Stop Object Tracking"),
        query!("camera.ctrl.track.list", "List Object Tracks", ctrl_track_list),
        later!("camera.ctrl.track.clear", "Clear Object Tracks"),
        later!("camera.ctrl.script.run", "Run Object Tracking Script"),
        later!("camera.ctrl.script.stop", "Stop Object Tracking Script"),
        later!("camera.ctrl.binding.set", "Set Object Tracking Binding"),
        query!("camera.ctrl.binding.list", "List Object Tracking Bindings", ctrl_binding_list),
        later!("camera.track.solve.start", "Start Camera Track Solve"),
        query!("camera.track.solve.status", "Camera Track Solve Status", track_status),
        later!("camera.track.solve.stop", "Stop Camera Track Solve"),
        query!("camera.track.result.get", "Get Camera Track Result", track_result_get),
        query!("camera.track.result.list", "List Camera Track Results", track_result_list),
        later!("camera.track.export", "Export Camera Track"),
        later!("camera.mark.plan.add", "Add Camera Mark Plan"),
        later!("camera.mark.element.add", "Add Camera Mark Element"),
        later!("camera.mark.element.set", "Set Camera Mark Element"),
        later!("camera.mark.element.remove", "Remove Camera Mark Element"),
        later!("camera.mark.camera.add", "Add Camera Mark Camera"),
        later!("camera.mark.camera.set", "Set Camera Mark Camera"),
        query!("camera.mark.viewfinder.preview", "Preview Camera Mark Viewfinder", mark_viewfinder_preview),
        query!("camera.mark.shot.list", "List Camera Mark Shots", mark_shot_list),
        later!("camera.mark.shot.add", "Add Camera Mark Shot"),
        later!("camera.mark.shot.set", "Set Camera Mark Shot"),
        later!("camera.mark.shot.remove", "Remove Camera Mark Shot"),
        later!("camera.mark.checks.run", "Run Camera Mark Checks"),
        later!("camera.mark.storyboard.add", "Add Camera Mark Storyboard"),
        later!("camera.mark.export.pdf", "Export Camera Marks PDF"),
        later!("camera.mark.export.csv", "Export Camera Marks CSV"),
        later!("camera.mark.export.video", "Export Camera Marks Video"),
        later!("camera.mark.import.json", "Import Camera Marks JSON"),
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
