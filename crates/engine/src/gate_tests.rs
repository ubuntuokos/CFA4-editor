//! F8: the `gate.*` commands.

use serde_json::{Value, json};

use crate::Session;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn state(v: &Value, stage: &str) -> String {
    v["stages"].as_array().unwrap().iter().find(|x| x["stage"] == stage).unwrap()["state"].as_str().unwrap().to_string()
}

#[test]
fn the_gate_state_is_stored_with_the_project_and_undoable() {
    let mut s = demo();
    let g = s.execute("gate.get", json!({})).unwrap();
    assert_eq!(state(&g, "REF"), "READY");
    s.execute("gate.run", json!({"rule": "ref.present", "verdict": "PASS"})).unwrap();
    let g = s.execute("gate.get", json!({})).unwrap();
    assert_eq!(state(&g, "REF"), "PASS");
    assert_eq!(state(&g, "STORY"), "REVIEW_PENDING");
    s.undo().unwrap();
    assert_eq!(state(&s.execute("gate.get", json!({})).unwrap(), "REF"), "READY");
}

#[test]
fn a_changed_artifact_voids_the_old_run_and_bad_input_is_refused() {
    let mut s = demo();
    let h1 = "a".repeat(64);
    let h2 = "b".repeat(64);
    s.execute("gate.run", json!({"rule": "ref.present", "verdict": "PASS"})).unwrap();
    s.execute("gate.setArtifact", json!({"stage": "REF", "id": "ref1", "sha256": h1})).unwrap();
    // set after the run: the run was made against no artefact, so it is stale now
    assert_eq!(state(&s.execute("gate.get", json!({})).unwrap(), "REF"), "READY");
    s.execute("gate.run", json!({"rule": "ref.present", "verdict": "PASS"})).unwrap();
    assert_eq!(state(&s.execute("gate.get", json!({})).unwrap(), "REF"), "PASS");
    let r = s.execute("gate.setArtifact", json!({"stage": "REF", "id": "ref1", "sha256": h2})).unwrap();
    assert_eq!(r["revision"], 2);
    assert_eq!(state(&s.execute("gate.get", json!({})).unwrap(), "REF"), "READY");
    assert!(s.execute("gate.setArtifact", json!({"stage": "REF", "id": "x", "sha256": "zz"})).is_err());
    assert!(s.execute("gate.setArtifact", json!({"stage": "NOPE", "id": "x", "sha256": h1})).is_err());
    assert!(s.execute("gate.run", json!({"rule": "nope", "verdict": "PASS"})).is_err());
    assert!(s.execute("gate.run", json!({"rule": "ref.present", "verdict": "MAYBE"})).is_err());
}

#[test]
fn missing_media_waits_and_the_beat_grid_is_checked() {
    let mut s = demo();
    s.execute("gate.mediaMissing", json!({"stage": "REF"})).unwrap();
    let g = s.execute("gate.get", json!({})).unwrap();
    assert_eq!(state(&g, "REF"), "WAITING_FOR_MEDIA");
    assert_eq!(g["approval"]["ready"], false);
    assert!(s.execute("gate.beatGrid", json!({"beats": [5, 5]})).is_err());
    assert_eq!(s.execute("gate.beatGrid", json!({"beats": [0, 10, 20]})).unwrap()["beats"], 3);
}

#[test]
fn no_gate_command_is_human_only_yet_and_none_can_review() {
    let mut s = demo();
    for id in ["gate.review", "gate.promote", "gate.notApplicable"] {
        assert!(s.execute(id, json!({})).is_err(), "{id} must not exist yet");
    }
}
