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
