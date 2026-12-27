//! E1: `plan.prepare` / `plan.commit` / `plan.discard` — one undo step, revision conflict, save/reload,
//! source-media hash unchanged.

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::Session;
use crate::media_test_util::{make_movie, session_with, tmp_dir};
use cfa4_media::DemoScene;

fn hash_file(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    let mut h = Sha256::new();
    h.update(&bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

#[test]
fn prepare_does_not_change_the_live_project() {
    let mut s = demo();
    let before = s.project.clone();
    let rev = s.revision;
    let r = s.execute("plan.prepare", json!({"plan": [{"id": "markers.add", "params": {"seconds": 1.0, "name": "E1"}}], "baseRevision": rev})).unwrap();
    assert!(r["token"].as_str().is_some_and(|t| t.starts_with("e1-")), "{r}");
    assert_eq!(r["diff"]["projectChanged"], true);
    assert_eq!(*s.project, *before);
    assert_eq!(s.revision, rev);
}

#[test]
fn commit_is_one_undo_step_and_redo_reapplies() {
    let mut s = demo();
    let before = s.project.clone();
    let undo_before = s.history.undo.len();
    let rev = s.revision;
    let token =
        s.execute("plan.prepare", json!({"plan": [{"id": "markers.add", "params": {"seconds": 1.0, "name": "E1"}}], "baseRevision": rev})).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();
    let committed = s.execute("plan.commit", json!({"token": token})).unwrap();
    assert_eq!(committed["revision"], s.revision);
    assert_ne!(*s.project, *before);
    assert_eq!(s.history.undo.len(), undo_before + 1, "one undo step");
    let after = s.project.clone();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(cfa4_format::encode(&s.project, false), cfa4_format::encode(&before, false));
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(*s.project, *after);
}

#[test]
fn stale_revision_is_plan_revision_conflict_and_applies_nothing() {
    let mut s = demo();
    let rev = s.revision;
    let token =
        s.execute("plan.prepare", json!({"plan": [{"id": "markers.add", "params": {"seconds": 1.0, "name": "E1"}}], "baseRevision": rev})).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();
    s.execute("markers.add", json!({"seconds": 2.0, "name": "user"})).unwrap();
    let mid = s.project.clone();
    let err = s.execute("plan.commit", json!({"token": token})).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("PLAN_REVISION_CONFLICT"), "{text}");
    assert_eq!(*s.project, *mid, "the plan was not applied");
}

#[test]
fn prepare_with_a_stale_base_revision_is_plan_revision_conflict() {
    let mut s = demo();
    let before = s.project.clone();
    let err = s.execute("plan.prepare", json!({"plan": [{"id": "markers.add", "params": {"seconds": 1.0}}], "baseRevision": 0})).unwrap_err();
    assert!(err.to_string().contains("PLAN_REVISION_CONFLICT"), "{err}");
    assert_eq!(*s.project, *before);
}

#[test]
fn discard_drops_the_token_and_leaves_the_project() {
    let mut s = demo();
    let before = s.project.clone();
    let rev = s.revision;
    let token =
        s.execute("plan.prepare", json!({"plan": [{"id": "markers.add", "params": {"seconds": 1.0, "name": "E1"}}], "baseRevision": rev})).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();
    s.execute("plan.discard", json!({"token": token.clone()})).unwrap();
    assert_eq!(*s.project, *before);
    let err = s.execute("plan.commit", json!({"token": token})).unwrap_err();
    assert!(err.to_string().contains("no prepared plan"), "{err}");
}

#[test]
fn a_failed_step_leaves_the_document_identical() {
    let mut s = demo();
    let before = cfa4_format::encode(&s.project, false);
    let rev = s.revision;
    let err = s
        .execute(
            "plan.prepare",
            json!({
                "plan": [
                    {"id": "markers.add", "params": {"seconds": 1.0, "name": "ok"}},
                    {"id": "no.such.command", "params": {}},
                    {"id": "markers.add", "params": {"seconds": 2.0, "name": "never"}}
                ],
                "baseRevision": rev
            }),
        )
        .unwrap_err();
    assert!(err.to_string().contains("no.such.command") || err.to_string().contains("unknown"), "{err}");
    assert_eq!(cfa4_format::encode(&s.project, false), before);
    assert_eq!(s.revision, rev);
}

#[test]
fn commit_survives_save_and_reload_and_keeps_the_source_hash() {
    let d = tmp_dir("e1-plan");
    let movie = d.join("src.mov");
    make_movie(&movie, DemoScene::Aurora, 320, 180, 12);
    let before_hash = hash_file(&movie);
    let (mut s, _, _) = session_with(&[movie.as_path()]);
    let rev = s.revision;
    let token =
        s.execute("plan.prepare", json!({"plan": [{"id": "markers.add", "params": {"seconds": 0.0, "name": "E1"}}], "baseRevision": rev})).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();
    s.execute("plan.commit", json!({"token": token})).unwrap();
    assert_eq!(hash_file(&movie), before_hash, "source media hash unchanged");
    let path = d.join("p.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": path})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": path})).unwrap();
    assert_eq!(cfa4_format::encode(&t.project, false), cfa4_format::encode(&s.project, false));
    let _ = std::fs::remove_dir_all(&d);
}
