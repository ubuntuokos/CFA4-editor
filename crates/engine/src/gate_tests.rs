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
fn the_persons_decisions_are_human_only_and_work_through_the_gui_path() {
    let mut s = demo();
    for id in ["gate.review", "gate.promote", "gate.notApplicable"] {
        let e = s.execute(id, json!({})).unwrap_err();
        assert!(matches!(e, crate::EngineError::HumanOnlyRefused(_)), "{id}: {e}");
    }
    // a refused call changed nothing
    assert_eq!(state(&s.execute("gate.get", json!({})).unwrap(), "STORY"), "NOT_STARTED");
    let run_human = |s: &mut Session, id: &str, p: Value| {
        let ch = s.issue_human_challenge(id, &p).unwrap();
        s.execute_human(id, p, &ch.challenge)
    };
    s.execute("gate.run", json!({"rule": "ref.present", "verdict": "PASS"})).unwrap();
    run_human(&mut s, "gate.notApplicable", json!({"stage": "STORY", "justification": "a loop has no story"})).unwrap();
    assert!(run_human(&mut s, "gate.notApplicable", json!({"stage": "CHARACTER", "justification": " "})).is_err());
    run_human(&mut s, "gate.notApplicable", json!({"stage": "CHARACTER", "justification": "no character"})).unwrap();
    assert_eq!(state(&s.execute("gate.get", json!({})).unwrap(), "STORY"), "NOT_APPLICABLE");
    // the review needs the machine part done first; a pass then makes a stage that waits for a person pass
    assert!(run_human(&mut s, "gate.review", json!({"stage": "AUDIO", "reviewer": "István", "pass": true})).is_err());
    run_human(&mut s, "gate.promote", json!({"rule": "keyframes.contact_sheet"})).unwrap();
    assert!(run_human(&mut s, "gate.promote", json!({"rule": "nope"})).is_err());
    assert!(run_human(&mut s, "gate.review", json!({"stage": "REF", "reviewer": " ", "pass": true})).is_err());
}

#[test]
fn gate_measure_records_runs_for_reached_stages_and_skips_the_rest() {
    let mut s = demo();
    let r = s.execute("gate.measure", json!({})).unwrap();
    let rows = r["results"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    // CLIPS and KEYFRAMES are not reached on a fresh production
    assert!(rows.iter().all(|x| x.get("skipped").is_some()), "{r}");
    assert!(s.execute("gate.measure", json!({"rule": "final.look"})).is_err());
    assert!(r["shots"].as_u64().is_some());
}
