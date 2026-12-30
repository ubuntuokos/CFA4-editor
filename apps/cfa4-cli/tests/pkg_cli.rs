//! `cfa4-cli pkg validate` (TV-F2 PV-4): the command line runs the engine command `pkg.validate`
//! and turns its answer into the exit codes of the plan: 0 PASS, 1 WARN, 2 FAIL. A package that
//! could not be fully checked is never a 0. An error (bad profile, missing folder) is exit 1 with
//! a message, as for every subcommand.

use std::path::PathBuf;
use std::process::{Command, Output};

/// A scratch directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("cfa4-pkg-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Scratch(d)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A profile with one required rule: no file of the package may be empty.
const PROFILE: &str = r#"{"format":"cfa4-pkg-profile/1","id":"cli-test","version":1,"title":"CLI test","rules":[{"rule":"PKG.STRUCT.003","required":true}]}"#;

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cfa4-cli")).args(args).output().unwrap()
}

#[test]
fn exit_codes_follow_the_verdict() {
    let s = Scratch::new("codes");
    std::fs::create_dir_all(s.0.join("pkg")).unwrap();
    std::fs::write(s.0.join("profile.json"), PROFILE).unwrap();
    std::fs::write(s.0.join("pkg/a.txt"), b"content").unwrap();
    let (pkg, profile) = (s.path("pkg"), s.path("profile.json"));

    let ok = cli(&["pkg", "validate", &pkg, "--profile", &profile]);
    assert_eq!(ok.status.code(), Some(0), "{}", String::from_utf8_lossy(&ok.stderr));
    let report: serde_json::Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(report["schema"], "cfa4-pkg-report/1");
    assert_eq!(report["overall"], "PASS");

    std::fs::write(s.0.join("pkg/empty.txt"), b"").unwrap();
    let bad = cli(&["pkg", "validate", &pkg, "--profile", &profile]);
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn the_report_is_saved_and_a_summary_printed() {
    let s = Scratch::new("save");
    std::fs::create_dir_all(s.0.join("pkg")).unwrap();
    std::fs::write(s.0.join("profile.json"), PROFILE).unwrap();
    std::fs::write(s.0.join("pkg/a.txt"), b"content").unwrap();
    let (pkg, profile, out) = (s.path("pkg"), s.path("profile.json"), s.path("report.json"));
    let r = cli(&["pkg", "validate", &pkg, "--profile", &profile, "--report", &out]);
    assert_eq!(r.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&r.stdout).contains("Pass"), "{}", String::from_utf8_lossy(&r.stdout));
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(saved["overall"], "PASS");
    // a report inside the package would change the package: refused, nothing written
    let inside = s.path("pkg/report.json");
    let r = cli(&["pkg", "validate", &pkg, "--profile", &profile, "--report", &inside]);
    assert_eq!(r.status.code(), Some(1));
    assert!(!s.0.join("pkg/report.json").exists());
}

#[test]
fn errors_are_exit_one_and_missing_arguments_are_usage() {
    let s = Scratch::new("errors");
    std::fs::create_dir_all(s.0.join("pkg")).unwrap();
    let pkg = s.path("pkg");
    assert_eq!(cli(&["pkg", "validate", &pkg, "--profile", "no-such-profile"]).status.code(), Some(1));
    assert_eq!(cli(&["pkg", "validate", &s.path("missing")]).status.code(), Some(1));
    assert_eq!(cli(&["pkg", "validate"]).status.code(), Some(2), "usage error");
}
