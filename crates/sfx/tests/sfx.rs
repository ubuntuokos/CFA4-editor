use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use cfa4_sfx::{Library, SfxError, parse_manifest, safe_relative};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

static N: AtomicU32 = AtomicU32::new(0);

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-sfx-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn entry(id: &str, file: &str, bytes: &[u8]) -> Value {
    json!({"id": id, "name": format!("Sound {id}"), "tags": ["whoosh", "air"], "file": file, "sha256": hex(bytes),
           "license": {"spdx": "CC0-1.0", "source": "https://example.org/x"}})
}

fn write(dir: &Path, entries: Vec<Value>) {
    std::fs::write(dir.join("sfx.json"), json!({"schema_version": 1, "name": "Test", "entries": entries}).to_string()).unwrap();
}

#[test]
fn a_good_catalogue_loads_and_is_searchable() {
    let d = tmp();
    std::fs::write(d.join("a.wav"), b"aaa").unwrap();
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::write(d.join("sub/b.ogg"), b"bbb").unwrap();
    write(&d, vec![entry("whoosh-1", "a.wav", b"aaa"), entry("hit-2", "sub/b.ogg", b"bbb")]);
    let (lib, rej) = Library::read(&d).unwrap();
    assert!(rej.is_empty());
    assert_eq!(lib.entries.len(), 2);
    assert_eq!(lib.search("WHOOSH", None, 10).0.len(), 2);
    assert_eq!(lib.search("hit", None, 10).0.len(), 1);
    assert_eq!(lib.search("", Some("AIR"), 1).0.len(), 1);
    assert_eq!(lib.search("", Some("AIR"), 1).1, 2);
    assert!(lib.get("hit-2").is_some());
}

#[test]
fn a_changed_or_missing_file_rejects_only_that_entry() {
    let d = tmp();
    std::fs::write(d.join("a.wav"), b"changed").unwrap();
    write(&d, vec![entry("a", "a.wav", b"aaa"), entry("gone", "gone.wav", b"x")]);
    let (lib, rej) = Library::read(&d).unwrap();
    assert!(lib.entries.is_empty());
    assert_eq!(rej.len(), 2);
    assert!(rej.iter().any(|r| r.id == "a" && r.reason.contains("sha256")));
    assert!(rej.iter().any(|r| r.id == "gone" && r.reason.contains("missing")));
}

#[test]
fn unsafe_entries_are_refused() {
    for bad in ["../x.wav", "/etc/x.wav", "a\\b.wav", "a//b.wav", "./a.wav", ""] {
        assert!(!safe_relative(bad), "{bad}");
    }
    let m = json!({"schema_version": 1, "entries": [
        entry("up", "../x.wav", b"x"), entry("txt", "a.txt", b"x"), entry("Bad Id", "a.wav", b"x"),
        {"id": "nohash", "name": "n", "file": "a.wav", "sha256": "abc", "license": {"spdx": "CC0-1.0", "source": "s"}},
        {"id": "nosrc", "name": "n", "file": "a.wav", "sha256": hex(b"x"), "license": {"spdx": "CC0-1.0", "source": " "}},
        entry("dup", "a.wav", b"x"), entry("dup", "a.wav", b"x")]});
    let (_, ok, rej) = parse_manifest(&m.to_string()).unwrap();
    assert_eq!(ok.len(), 1);
    assert_eq!(rej.len(), 6);
}

#[cfg(unix)]
#[test]
fn a_symlink_is_refused() {
    let d = tmp();
    std::fs::write(d.join("real.wav"), b"aaa").unwrap();
    std::os::unix::fs::symlink(d.join("real.wav"), d.join("link.wav")).unwrap();
    write(&d, vec![entry("l", "link.wav", b"aaa")]);
    let (lib, rej) = Library::read(&d).unwrap();
    assert!(lib.entries.is_empty());
    assert!(rej[0].reason.contains("symbolic link"));
    let link = tmp().join("dirlink");
    std::os::unix::fs::symlink(&d, &link).unwrap();
    assert_eq!(Library::read(&link).err(), Some(SfxError::Symlink));
}

#[test]
fn a_bad_manifest_is_an_error_not_a_panic() {
    let d = tmp();
    assert!(Library::read(&d).is_err());
    std::fs::write(d.join("sfx.json"), "{not json").unwrap();
    assert!(Library::read(&d).is_err());
    std::fs::write(d.join("sfx.json"), r#"{"schema_version": 9, "entries": []}"#).unwrap();
    assert!(Library::read(&d).is_err());
}
