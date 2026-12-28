//! `pkg.validate`: the command checks a package folder and gives the same answer to every entry
//! point (the CLI runs this very command).

use std::io::Write;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::Session;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("cfa4-pkg-cmd-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn put(&self, name: &str, data: &[u8]) {
        std::fs::write(self.0.join(name), data).unwrap();
    }
    fn path(&self) -> String {
        self.0.display().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn blake3_hex(data: &[u8]) -> String {
    let mut w = cfa4_ingest::HashingWriter::new(Vec::new());
    w.write_all(data).unwrap();
    w.finish().unwrap().1.hex
}

fn result(v: Value) -> Value {
    v.get("result").cloned().unwrap_or(v)
}

/// A package the basic profile passes: one file and its BLAKE3 manifest.
fn good(tag: &str) -> Dir {
    let d = Dir::new(tag);
    d.put("master.mxf", b"the master essence");
    d.put("MANIFEST.blake3", format!("{}  master.mxf\n", blake3_hex(b"the master essence")).as_bytes());
    d
}

#[test]
fn a_good_package_passes_with_exit_code_zero() {
    let d = good("good");
    let r = result(Session::default().execute("pkg.validate", json!({"root": d.path()})).unwrap());
    assert_eq!(r["overall"], "PASS", "{}", r["summary"]);
    assert_eq!(r["verdict"], "PASS");
    assert_eq!(r["exitCode"], 0);
    assert_eq!(r["report"]["schema"], "cfa4-pkg-report/1");
    assert_eq!(r["report"]["profile"]["id"], "broadcast-delivery-basic");
}

#[test]
fn a_changed_file_fails_with_exit_code_two() {
    let d = good("bad");
    d.put("master.mxf", b"another essence!!");
    let r = result(Session::default().execute("pkg.validate", json!({"root": d.path()})).unwrap());
    assert_eq!(r["overall"], "FAIL");
    assert_eq!(r["exitCode"], 2);
    assert!(r["summary"].as_str().unwrap().contains("PKG.INTEG.003"), "{}", r["summary"]);
}

#[test]
fn a_package_that_was_not_fully_checked_is_never_a_pass() {
    // no manifest: the integrity rules cannot run
    let d = Dir::new("incomplete");
    d.put("master.mxf", b"x");
    let r = result(Session::default().execute("pkg.validate", json!({"root": d.path()})).unwrap());
    assert_ne!(r["overall"], "PASS");
    assert_eq!(r["exitCode"], 2);
}

#[test]
fn the_report_is_saved_outside_the_package_and_never_inside_it() {
    let d = good("save");
    let out = Dir::new("save-out");
    let file = format!("{}/report.json", out.path());
    let r = result(Session::default().execute("pkg.validate", json!({"root": d.path(), "out": file})).unwrap());
    assert_eq!(r["savedTo"], json!(file));
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved["overall"], "PASS");
    assert_eq!(saved, r["report"]);
    // inside the package (also through `..`) is refused, and nothing is written there
    for inside in [format!("{}/report.json", d.path()), format!("{}/../{}/report.json", d.path(), d.0.file_name().unwrap().to_string_lossy())] {
        assert!(Session::default().execute("pkg.validate", json!({"root": d.path(), "out": inside})).is_err());
    }
    assert!(!d.0.join("report.json").exists());
}

#[test]
fn bad_parameters_are_errors_not_panics() {
    let d = good("params");
    let mut s = Session::default();
    assert!(s.execute("pkg.validate", json!({})).is_err());
    assert!(s.execute("pkg.validate", json!({"root": d.path(), "profile": "no-such-profile"})).is_err());
    assert!(s.execute("pkg.validate", json!({"root": d.path(), "profile": "/no/such/profile.json"})).is_err());
    assert!(s.execute("pkg.validate", json!({"root": "/no/such/folder"})).is_err());
    assert!(s.execute("pkg.validate", json!({"root": d.path().to_string() + "/master.mxf"})).is_err(), "a file is not a package");
}

#[test]
fn a_profile_file_is_read() {
    let d = good("profile-file");
    let prof = Dir::new("profile-file-p");
    let mut p = cfa4_pkg_validate::PackageProfile::builtin("broadcast-delivery-basic").unwrap();
    p.id = "custom".into();
    prof.put("custom.json", p.to_json().as_bytes());
    let r = result(Session::default().execute("pkg.validate", json!({"root": d.path(), "profile": format!("{}/custom.json", prof.path())})).unwrap());
    assert_eq!(r["report"]["profile"]["id"], "custom");
}

#[test]
fn the_command_is_registered_under_one_id() {
    let list = result(Session::default().execute("command.list", json!({})).unwrap());
    let entries: Vec<&Value> = list.as_array().unwrap().iter().filter(|c| c["id"] == "pkg.validate").collect();
    assert_eq!(entries.len(), 1);
    // it only reads the package: no undo, no project change
    assert_eq!(entries[0]["readOnly"], true, "{}", entries[0]);
}
