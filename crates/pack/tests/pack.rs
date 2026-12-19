//! The archive is hostile input: every refusal leaves nothing behind.

use std::io::Write;
use std::path::PathBuf;

use cfa4_pack::{Limits, extract, sha256_hex};

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-pack-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A zip with the given (name, mode, bytes) entries, names written as given (no clean-up).
fn zip_of(entries: &[(&str, u32, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, mode, data) in entries {
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).unix_permissions(*mode);
        w.start_file(*name, o).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn refused(z: &[u8], tag: &str, code: &str) {
    let t = dir(tag);
    let e = extract(z, &t, None, Limits::default()).unwrap_err();
    assert_eq!(e.code, code, "{e}");
    assert!(!t.exists(), "a refused archive leaves nothing at the target");
}

#[test]
fn a_plain_pack_unpacks_with_default_permissions() {
    let z = zip_of(&[("a.json", 0o100_755, b"{}"), ("sub/b.json", 0o104_755, b"[]")]);
    let t = dir("ok");
    let out = extract(&z, &t, Some(&sha256_hex(&z)), Limits::default()).unwrap();
    assert_eq!(out.files, ["a.json", "sub/b.json"]);
    assert_eq!(std::fs::read(t.join("sub/b.json")).unwrap(), b"[]");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::metadata(t.join("a.json")).unwrap().permissions().mode();
        assert_eq!(m & 0o111, 0, "no executable bit survives");
    }
    let _ = std::fs::remove_dir_all(&t);
}

#[test]
fn escaping_and_odd_names_are_refused() {
    for (i, name) in ["../x", "a/../../x", "/etc/x", "a\\b", "C:/x", "a//b", "./x", "a\u{0}b"].iter().enumerate() {
        refused(&zip_of(&[(name, 0o100_644, b"x")]), &format!("path{i}"), "PACK_PATH");
    }
}

#[test]
fn links_and_special_files_are_refused() {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    w.add_symlink("l", "/etc/passwd", zip::write::SimpleFileOptions::default()).unwrap();
    refused(&w.finish().unwrap().into_inner(), "link", "PACK_LINK");
}

#[test]
fn duplicates_and_file_folder_clashes_are_refused() {
    refused(&zip_of(&[("A.json", 0o100_644, b"1"), ("a.JSON", 0o100_644, b"2")]), "dup", "PACK_DUPLICATE");
    refused(&zip_of(&[("a", 0o100_644, b"1"), ("a/b", 0o100_644, b"2")]), "clash", "PACK_DUPLICATE");
}

#[test]
fn size_count_depth_and_target_limits_hold() {
    let z = zip_of(&[("big", 0o100_644, &[0u8; 5000])]);
    let t = dir("file");
    let e = extract(&z, &t, None, Limits { max_file: 1000, ..Limits::default() }).unwrap_err();
    assert_eq!(e.code, "PACK_SIZE");
    assert!(!t.exists());
    let t = dir("total");
    let two = zip_of(&[("a", 0o100_644, &[0u8; 800]), ("b", 0o100_644, &[0u8; 800])]);
    assert_eq!(extract(&two, &t, None, Limits { max_total: 1000, ..Limits::default() }).unwrap_err().code, "PACK_SIZE");
    assert!(!t.exists());
    let t = dir("count");
    assert_eq!(extract(&two, &t, None, Limits { max_entries: 1, ..Limits::default() }).unwrap_err().code, "PACK_SIZE");
    let t = dir("depth");
    let deep = zip_of(&[("a/b/c/d.json", 0o100_644, b"x")]);
    assert_eq!(extract(&deep, &t, None, Limits { max_depth: 2, ..Limits::default() }).unwrap_err().code, "PACK_PATH");
    // a target that exists is never touched
    let t = dir("exists");
    std::fs::create_dir_all(&t).unwrap();
    std::fs::write(t.join("keep"), b"mine").unwrap();
    assert_eq!(extract(&two, &t, None, Limits::default()).unwrap_err().code, "PACK_TARGET");
    assert_eq!(std::fs::read(t.join("keep")).unwrap(), b"mine");
    let _ = std::fs::remove_dir_all(&t);
}

#[test]
fn the_hash_and_the_format_are_checked() {
    let z = zip_of(&[("a", 0o100_644, b"x")]);
    let t = dir("hash");
    assert_eq!(extract(&z, &t, Some(&"0".repeat(64)), Limits::default()).unwrap_err().code, "PACK_HASH");
    assert!(!t.exists());
    assert_eq!(extract(b"not a zip", &t, None, Limits::default()).unwrap_err().code, "PACK_FORMAT");
    assert_eq!(extract(&z, &t, None, Limits { max_archive: 4, ..Limits::default() }).unwrap_err().code, "PACK_SIZE");
}
