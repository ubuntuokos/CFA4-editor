//! `ingest.verify`: the writer-side BLAKE3 digest is recomputed from the file.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::Session;

#[derive(Default)]
struct MemoryFiles(Mutex<BTreeMap<String, Vec<u8>>>);

impl crate::Services for MemoryFiles {
    fn read_file(&self, path: &str) -> std::io::Result<Vec<u8>> {
        self.0.lock().unwrap().get(path).cloned().ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(path.to_owned(), bytes.to_vec());
        Ok(())
    }
}

fn result(v: Value) -> Value {
    v.get("result").cloned().unwrap_or(v)
}

fn session_with(data: &[u8]) -> (Session, Value) {
    let files = Arc::new(MemoryFiles::default());
    files.write_file_for_test("/rec/take.mkv", data);
    let mut w = cfa4_ingest::HashingWriter::new(Vec::new());
    w.write_all(data).unwrap();
    let (_buf, d) = w.finish().unwrap();
    (Session::new(files), json!({"hex": d.hex, "bytes": d.bytes, "algorithm": "blake3"}))
}

impl MemoryFiles {
    fn write_file_for_test(&self, p: &str, b: &[u8]) {
        self.0.lock().unwrap().insert(p.to_owned(), b.to_vec());
    }
}

#[test]
fn verify_matches_then_detects_change() {
    let data: Vec<u8> = (0..2_500_000u32).map(|i| (i % 253) as u8).collect();
    let (mut s, digest) = session_with(&data);
    let r = result(s.execute("ingest.verify", json!({"path": "/rec/take.mkv", "digest": digest})).unwrap());
    assert_eq!(r["verdict"], "match");
    assert_eq!(r["ok"], true);
    assert_eq!(r["expected"]["digestSource"], "writer");
    assert_eq!(r["actual"]["digestSource"], "verify");

    let mut changed = data.clone();
    changed[1_234_567] ^= 0xFF;
    let (mut s2, _) = session_with(&changed);
    let r = result(s2.execute("ingest.verify", json!({"path": "/rec/take.mkv", "digest": digest})).unwrap());
    assert_eq!(r["verdict"], "mismatch");
    assert_eq!(r["ok"], false);

    let (mut s3, _) = session_with(&data[..data.len() - 10]);
    let r = result(s3.execute("ingest.verify", json!({"path": "/rec/take.mkv", "digest": digest})).unwrap());
    assert_eq!(r["verdict"], "lengthDiffers");
}

#[test]
fn bad_params_and_missing_file_are_errors_not_panics() {
    let (mut s, digest) = session_with(b"abc");
    assert!(s.execute("ingest.verify", json!({})).is_err());
    assert!(s.execute("ingest.verify", json!({"path": "/rec/take.mkv"})).is_err());
    assert!(s.execute("ingest.verify", json!({"path": "/rec/take.mkv", "digest": {"hex": "zz", "bytes": 3}})).is_err());
    assert!(s.execute("ingest.verify", json!({"path": "/rec/take.mkv", "digest": {"hex": "0".repeat(64), "bytes": 3, "algorithm": "md5"}})).is_err());
    assert!(s.execute("ingest.verify", json!({"path": "/rec/none.mkv", "digest": digest})).is_err());
}

#[test]
fn verify_is_a_query_and_leaves_the_project_alone() {
    let (mut s, digest) = session_with(b"abc");
    let before = s.project.clone();
    s.execute("ingest.verify", json!({"path": "/rec/take.mkv", "digest": digest})).unwrap();
    assert_eq!(serde_json::to_value(&before).unwrap(), serde_json::to_value(&s.project).unwrap());
}

// ---- IN-1: `ingest.start`, `stop`, `status`, `recover`, `quarantine`, `release` (synthetic backend) ----

fn plain_session() -> Session {
    Session::new(Arc::new(MemoryFiles::default()))
}

fn start(s: &mut Session, extra: Value) -> Value {
    let mut p = json!({"target": "take1.mkv", "audioTracks": 2});
    if let (Some(p), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        p.extend(e.clone());
    }
    result(s.execute("ingest.start", p).unwrap())
}

#[test]
fn start_status_stop_runs_the_session_to_finalized() {
    let mut s = plain_session();
    let r = start(&mut s, json!({"inject": {"frames": 50, "dropped": 2}}));
    assert_eq!(r["ok"], true);
    assert_eq!(r["state"], "Recording");
    let id = r["id"].as_u64().unwrap();

    let st = result(s.execute("ingest.status", json!({"id": id})).unwrap());
    assert_eq!(st["state"], "Recording");
    assert_eq!(st["target"], "take1.mkv");

    let r = result(s.execute("ingest.stop", json!({"id": id})).unwrap());
    assert_eq!(r["ok"], true);
    assert_eq!(r["state"], "Finalized");
    assert_eq!(r["report"]["frames"], 50);
    assert_eq!(r["report"]["dropped"], 2);
    assert_eq!(r["events"], json!(["ingest.recording.started", "ingest.recording.started", "ingest.recording.stopped", "ingest.media.finalized"]));

    let all = result(s.execute("ingest.status", json!({})).unwrap());
    assert_eq!(all["recordings"].as_array().unwrap().len(), 1);
}

#[test]
fn invalid_input_is_an_error_not_a_panic() {
    let mut s = plain_session();
    assert!(s.execute("ingest.start", json!({})).is_err(), "no target");
    assert!(s.execute("ingest.start", json!({"target": "a.mkv", "backend": "decklink"})).is_err());
    assert!(s.execute("ingest.start", json!({"target": "a.mkv", "container": "avi"})).is_err());
    assert!(s.execute("ingest.start", json!({"target": "a.mkv", "videoTracks": 0})).is_err(), "the core refuses a job without video");
    assert!(s.execute("ingest.start", json!({"target": "a.mkv", "videoTracks": 1_000_000})).is_err());
    assert!(s.execute("ingest.start", json!({"target": ""})).is_err());
    assert!(s.execute("ingest.stop", json!({"id": 99})).is_err());
    assert!(s.execute("ingest.stop", json!({})).is_err());
    assert!(s.execute("ingest.status", json!({"id": 99})).is_err());
    assert!(result(s.execute("ingest.status", json!({})).unwrap())["recordings"].as_array().unwrap().is_empty(), "a refused job leaves nothing behind");
}

#[test]
fn illegal_transitions_are_refused_and_change_nothing() {
    let mut s = plain_session();
    let id = start(&mut s, json!({}))["id"].as_u64().unwrap();
    for cmd in ["ingest.recover", "ingest.release"] {
        assert!(s.execute(cmd, json!({"id": id, "reason": "x"})).is_err(), "{cmd} on a running recording");
    }
    assert!(s.execute("ingest.quarantine", json!({"id": id, "reason": "x"})).is_err());
    s.execute("ingest.stop", json!({"id": id})).unwrap();
    assert!(s.execute("ingest.stop", json!({"id": id})).is_err(), "stopped twice");
    assert_eq!(result(s.execute("ingest.status", json!({"id": id})).unwrap())["state"], "Finalized");
}

#[test]
fn failed_start_is_reported_and_failed_stop_leaves_it_recoverable() {
    let mut s = plain_session();
    let r = start(&mut s, json!({"inject": {"failStart": true}}));
    assert_eq!(r["ok"], false);
    assert_eq!(r["state"], "Interrupted");

    let id = start(&mut s, json!({"inject": {"failStop": true}}))["id"].as_u64().unwrap();
    let r = result(s.execute("ingest.stop", json!({"id": id})).unwrap());
    assert_eq!(r["ok"], false);
    assert_eq!(r["state"], "Recoverable");
}

#[test]
fn recover_quarantine_and_release_keep_the_reasons() {
    let mut s = plain_session();
    let id = start(&mut s, json!({"inject": {"failStop": true}}))["id"].as_u64().unwrap();
    s.execute("ingest.stop", json!({"id": id})).unwrap();

    assert!(s.execute("ingest.quarantine", json!({"id": id})).is_err(), "a reason is required");
    assert!(s.execute("ingest.quarantine", json!({"id": id, "reason": "  "})).is_err());
    let r = result(s.execute("ingest.quarantine", json!({"id": id, "reason": "suspect tail"})).unwrap());
    assert_eq!(r["state"], "Quarantined");
    assert!(s.execute("ingest.recover", json!({"id": id})).is_err(), "a quarantined recording is not recovered directly");
    assert!(s.execute_human_from_gui("ingest.release", json!({"id": id})).is_err(), "release needs a reason too");
    let r = result(s.execute_human_from_gui("ingest.release", json!({"id": id, "reason": "checked by the editor"})).unwrap());
    assert_eq!(r["state"], "Recoverable");
    assert_eq!(
        r["notes"],
        json!([{"event": "ingest.media.quarantined", "reason": "suspect tail"}, {"event": "ingest.media.released", "reason": "checked by the editor"}])
    );

    let r = result(s.execute("ingest.recover", json!({"id": id})).unwrap());
    assert_eq!(r["ok"], true);
    assert_eq!(r["state"], "Recovered");
}

#[test]
fn recover_with_files_repairs_into_a_new_file_and_reports_the_unrecoverable() {
    let dir = std::env::temp_dir().join(format!("cfa4-ingest-cmd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("broken.mkv");
    std::fs::write(&input, b"this is not a recording").unwrap();
    let output = dir.join("fixed.mkv");

    let mut s = plain_session();
    let id = start(&mut s, json!({"inject": {"failStop": true}}))["id"].as_u64().unwrap();
    s.execute("ingest.stop", json!({"id": id})).unwrap();

    assert!(s.execute("ingest.recover", json!({"id": id, "input": input.to_str().unwrap()})).is_err(), "input without output");
    let r = result(s.execute("ingest.recover", json!({"id": id, "input": input.to_str().unwrap(), "output": output.to_str().unwrap()})).unwrap());
    assert_eq!(r["ok"], false, "garbage cannot be recovered");
    assert_eq!(r["state"], "Recoverable", "so the caller can quarantine it");
    assert_eq!(std::fs::read(&input).unwrap(), b"this is not a recording", "the input is never changed");
    assert!(!output.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_recording_table_is_bounded() {
    let mut s = plain_session();
    for _ in 0..64 {
        start(&mut s, json!({}));
    }
    assert!(s.execute("ingest.start", json!({"target": "x.mkv"})).is_err());
}

#[test]
fn state_commands_are_journaled_and_status_is_a_query() {
    for id in ["ingest.start", "ingest.stop", "ingest.recover", "ingest.quarantine", "ingest.release"] {
        let c = crate::commands::find(id).unwrap();
        assert!(c.journal && !c.meta().read_only, "{id}");
    }
    assert!(crate::commands::find("ingest.status").unwrap().meta().read_only);
    assert!(crate::commands::find("ingest.verify").unwrap().meta().read_only);
}

#[test]
fn release_is_human_only_and_the_shared_entry_point_changes_nothing() {
    let mut s = plain_session();
    let id = start(&mut s, json!({"inject": {"failStop": true}}))["id"].as_u64().unwrap();
    s.execute("ingest.stop", json!({"id": id})).unwrap();
    s.execute("ingest.quarantine", json!({"id": id, "reason": "suspect tail"})).unwrap();

    let err = s.execute("ingest.release", json!({"id": id, "reason": "an agent says so"})).unwrap_err();
    assert!(matches!(err, crate::EngineError::HumanOnlyRefused(_)), "{err}");
    let r = result(s.execute("ingest.status", json!({"id": id})).unwrap());
    assert_eq!(r["state"], "Quarantined", "the refused call changed nothing");
    let list = s.execute("command.list", json!({})).unwrap();
    assert!(list.as_array().unwrap().iter().any(|c| c["id"] == "ingest.release" && c["humanOnly"] == true));

    let r = result(s.execute_human_from_gui("ingest.release", json!({"id": id, "reason": "checked by the editor"})).unwrap());
    assert_eq!(r["state"], "Recoverable");
}

#[test]
fn start_follows_the_growing_file_and_stop_lets_go_of_it() {
    let mut s = plain_session();
    assert!(s.growing.is_empty());
    let r = start(&mut s, json!({"inject": {"frames": 10}}));
    assert_eq!(r["ok"], true);
    assert!(r["growing"].get("error").is_none(), "{r}");
    assert!(!s.growing.is_empty(), "the file being written is followed through the recorder's extent");
    let id = r["id"].as_u64().unwrap();
    let r = result(s.execute("ingest.stop", json!({"id": id})).unwrap());
    assert_eq!(r["ok"], true);
    assert!(s.growing.is_empty(), "a finished file is read as the plain file");
}

#[test]
fn a_failed_start_or_stop_never_leaves_a_file_followed() {
    let mut s = plain_session();
    let r = start(&mut s, json!({"inject": {"failStart": true}}));
    assert_eq!(r["ok"], false);
    assert!(s.growing.is_empty(), "a recording that never started follows nothing");

    let r = start(&mut s, json!({"inject": {"failStop": true}}));
    assert_eq!(r["ok"], true);
    assert!(!s.growing.is_empty());
    let id = r["id"].as_u64().unwrap();
    let r = result(s.execute("ingest.stop", json!({"id": id})).unwrap());
    assert_eq!(r["ok"], false, "the backend failed while closing");
    assert!(s.growing.is_empty(), "the recording is Recoverable: nothing writes the file any more");
}
