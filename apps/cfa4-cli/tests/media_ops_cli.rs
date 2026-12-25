// SPDX-License-Identifier: GPL-3.0-or-later
//! `cfa4-cli media-ops`: the exit codes of the plan (0 = done, 1 = failed and rolled back, 2 = refused, nothing ran;
//! AC-02, AC-15) at the process level, against a fake skill (CFA4-FFMPEG-SKILL-PLAN-001, F6).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};

const FAKE_SKILL: &str = r#"
import json, sys
args = sys.argv[1:]
mode = open(args[0]).read().strip()
out = next((a.split("=", 1)[1] for a in args if a.startswith("--output=")), None)
open(out, "w").write("partial")
if mode == "ok":
    print(json.dumps({"status": "completed"}))
else:
    print(json.dumps({"status": "failed", "error": {"kind": "ffmpeg", "message": "boom"}}))
    sys.exit(1)
"#;

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cfa4-cli-media-ops-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["work", "media", "skill/scripts", "bin"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("skill/scripts/loudness.py"), FAKE_SKILL).unwrap();
        Fixture { root }
    }
    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cfa4-cli"))
            .args(["media-ops"])
            .args(args)
            .env("CFA4_FFMPEG_SKILL_DIR", self.root.join("skill"))
            .env("CFA4_FFMPEG_BIN", self.root.join("bin"))
            .env_remove("CFA4_MEDIA_OPS_LAUNCHER")
            .output()
            .unwrap()
    }
    fn request(&self, extra: Value) -> String {
        let mut v = json!({"operation": "loudness", "inputs": [self.root.join("media/in.mov")], "output": self.root.join("work/out.mov"), "readRoots": [self.root.join("media")], "workDir": self.root.join("work")});
        if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        v.to_string()
    }
    fn work_is_empty(&self) -> bool {
        std::fs::read_dir(self.root.join("work")).unwrap().next().is_none()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn json_of(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

fn exists(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

#[test]
fn a_refused_request_exits_2_names_a_stable_kind_and_runs_nothing() {
    let f = Fixture::new("refused");
    std::fs::write(f.root.join("media/in.mov"), "ok").unwrap();
    let cases: Vec<(String, &str)> = vec![
        (f.request(json!({"operation": "proxy"})), "unknown_operation"),
        (f.request(json!({"operation": "render"})), "unknown_operation"),
        (f.request(json!({"params": {"transcribe": true}})), "unknown_param"),
        (f.request(json!({"params": {"lufs": "-23,0"}})), "bad_param"),
        (f.request(json!({"inputs": ["in.mov"]})), "path_rejected"),
        (f.request(json!({"inputs": ["https://example.com/a.mov"]})), "path_rejected"),
        (f.request(json!({"inputs": [f.root.join("media/../media/in.mov")]})), "path_rejected"),
        (f.request(json!({"timeoutSeconds": 0})), "limit"),
        (f.request(json!({"surprise": 1})), "malformed_request"),
        ("not json".into(), "malformed_request"),
    ];
    for (req, kind) in cases {
        for sub in ["plan", "run"] {
            let out = f.cli(&[sub, "--unconfined", &req]);
            assert_eq!(out.status.code(), Some(2), "{sub} {req}: {}", String::from_utf8_lossy(&out.stdout));
            let v = json_of(&out);
            assert_eq!(v["status"], "rejected", "{req}");
            assert_eq!(v["error"]["kind"], kind, "{req}: {v}");
            assert!(f.work_is_empty(), "{req}: a refused request creates nothing");
        }
    }
}

#[test]
fn without_a_confining_launcher_the_adapter_does_not_start() {
    let f = Fixture::new("conf");
    std::fs::write(f.root.join("media/in.mov"), "ok").unwrap();
    // no `--unconfined` and no launcher beside the test binary's program or in the environment
    let out = f.cli(&["run", &f.request(json!({}))]);
    let exe_dir_has_launcher = Path::new(env!("CARGO_BIN_EXE_cfa4-cli")).with_file_name("cfa4-media-ops-launch").is_file();
    if exe_dir_has_launcher {
        eprintln!("skipped: a launcher sits beside cfa4-cli here");
        return;
    }
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(json_of(&out)["error"]["kind"], "limit");
    assert!(f.work_is_empty());
}

#[test]
fn a_completed_run_exits_0_and_a_failed_one_exits_1_and_is_rolled_back() {
    let f = Fixture::new("exit");
    std::fs::write(f.root.join("media/in.mov"), "ok").unwrap();
    let out = f.cli(&["run", "--unconfined", &f.request(json!({}))]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    assert_eq!(json_of(&out)["status"], "done");
    assert!(f.root.join("work/out.mov").is_file() && f.root.join("work/out.mov.provenance.json").is_file());

    std::fs::write(f.root.join("media/in.mov"), "fail").unwrap();
    let before: Vec<_> = std::fs::read_dir(f.root.join("work")).unwrap().map(|e| e.unwrap().file_name()).collect();
    let out = f.cli(&["run", "--unconfined", &f.request(json!({"output": f.root.join("work/second.mov")}))]);
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stdout));
    let v = json_of(&out);
    assert_eq!(v["status"], "failed");
    assert_eq!(v["report"]["outcome"]["kind"], "failed");
    assert!(!exists(&f.root.join("work/second.mov")), "a failed run leaves no output (AC-15)");
    let after: Vec<_> = std::fs::read_dir(f.root.join("work")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(before.len(), after.len(), "no staging file or private directory is left: {after:?}");
}
