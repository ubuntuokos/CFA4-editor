//! Creative workflow engine commands (P0 step 2).

use super::*;
use serde_json::json;

fn session() -> Session {
    Session::default()
}

#[test]
fn create_load_and_manual_step_without_ai_runtime() {
    let mut s = session();
    s.execute("creative.project.create", json!({"id": "p1", "title": "Pilot", "goal": "short"})).unwrap();
    s.execute("creative.workflow.addStep", json!({"id": "cut", "label": "Cut", "mode": "MANUAL"})).unwrap();
    s.execute("creative.execution.start", json!({"id": "e1"})).unwrap();
    s.execute("creative.step.start", json!({"id": "cut"})).unwrap();
    s.execute("creative.step.complete", json!({"id": "cut"})).unwrap();
    let state = s.execute("creative.workflow.state", json!({})).unwrap();
    assert_eq!(state["execution"]["steps"][0]["state"], "COMPLETED");
    let snap = s.execute("creative.project.snapshot", json!({})).unwrap();
    s.execute("creative.project.create", json!({"id": "p2", "title": "Other", "goal": "x"})).unwrap();
    s.execute("creative.project.load", json!({"snapshot": snap})).unwrap();
    let loaded = s.execute("creative.project.state", json!({})).unwrap();
    assert_eq!(loaded["id"], "p1");
}

#[test]
fn untrusted_skill_cannot_run() {
    let mut s = session();
    s.execute("creative.project.create", json!({"id": "p1", "title": "Pilot", "goal": "short"})).unwrap();
    s.execute("creative.skill.import", json!({"id": "sk", "name": "Ext", "license": "MIT", "origin": "UNKNOWN", "body": "x"})).unwrap();
    s.execute("creative.skill.review", json!({"id": "sk", "version": 1})).unwrap();
    let err = s.execute("creative.skill.run", json!({"id": "sk", "version": 1})).unwrap_err();
    assert!(err.to_string().contains("CREATIVE_SKILL_BLOCKED"), "{err}");
}

#[test]
fn canvas_preview_apply_and_undo() {
    let mut s = session();
    s.execute("creative.project.create", json!({"id": "p1", "title": "Pilot", "goal": "short"})).unwrap();
    s.execute("creative.canvas.insert", json!({"id": "frame-1", "kind": "STORYBOARD_FRAME", "payload": "wide"})).unwrap();
    s.execute("creative.canvas.link", json!({"from": "p1", "to": "frame-1"})).unwrap();
    let preview = s.execute("creative.canvas.preview", json!({"id": "p1", "plan": "recolor"})).unwrap();
    assert!(preview["affected"].as_array().unwrap().iter().any(|v| v == "frame-1"));
    s.execute("creative.canvas.apply", json!({"id": "frame-1", "payload": "close"})).unwrap();
    s.execute("creative.canvas.undo", json!({})).unwrap();
    let canvas = s.execute("creative.canvas.state", json!({})).unwrap();
    let frame = canvas["objects"].as_array().unwrap().iter().find(|o| o["id"] == "frame-1").unwrap();
    assert_eq!(frame["current"], 1);
}

#[test]
fn approval_commands_are_human_only() {
    let mut s = session();
    s.execute("creative.project.create", json!({"id": "p1", "title": "Pilot", "goal": "short"})).unwrap();
    let err = s.execute("creative.project.approve", json!({"confirmed": true})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    s.execute_human_from_gui("creative.project.approve", json!({"user": "istvan", "confirmed": true})).unwrap();
    let state = s.execute("creative.project.state", json!({})).unwrap();
    assert_eq!(state["state"], "APPROVED");
}

#[test]
fn traditional_edit_still_works_with_creative_session() {
    let mut s = session();
    s.execute("creative.project.create", json!({"id": "p1", "title": "Pilot", "goal": "short"})).unwrap();
    s.execute("file.newSequence", json!({"name": "Seq"})).unwrap();
}

#[test]
fn agent_cannot_download_or_accept_license() {
    let mut s = session();
    s.execute("creative.project.create", json!({"id": "p1", "title": "Pilot", "goal": "short"})).unwrap();
    let err = s.execute("creative.model.download", json!({"actor": "agent"})).unwrap_err();
    assert!(err.to_string().contains("CREATIVE_MODEL_DOWNLOAD"), "{err}");
    let err = s.execute("creative.model.acceptLicense", json!({})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
}

#[test]
fn the_built_in_graphics_guide_is_text_and_not_available_until_released() {
    let mut s = session();
    s.execute("creative.project.create", json!({"id": "p1", "title": "Pilot", "goal": "short"})).unwrap();
    let r = s.execute("creative.skill.import", json!({"builtin": "graphics-scene"})).unwrap();
    let row = &r["skills"][0];
    assert_eq!((row["id"].as_str(), row["origin"].as_str(), row["blocked"].as_bool()), (Some("graphics-scene"), Some("BUILTIN"), Some(true)), "{r}");
    assert!(row["steps"].as_array().is_some_and(|v| v.iter().any(|x| x.as_str().is_some_and(|x| x.contains("graphics.frameSheet")))), "{r}");
    assert!(s.execute("creative.skill.import", json!({"builtin": "nope"})).is_err());
}
