// SPDX-License-Identifier: GPL-3.0-or-later
//! The runner against a fake skill (a few lines of Python per scenario): AC-03, AC-10, AC-15 without FFmpeg.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;

use crate::outcome::Kind;
use crate::plan;
use crate::request::Request;
use crate::run::{RunOptions, run};
use crate::runtime::Runtime;

/// The scenario is the text of the input file.
const FAKE_SKILL: &str = r#"
import json, os, subprocess, sys, time
args = sys.argv[1:]
src = args[0]
mode = open(src).read().strip()
out = next((a.split("=", 1)[1] for a in args if a.startswith("--output=")), None)
if out:
    open(out, "w").write("partial")
if mode == "ok":
    print(json.dumps({"status": "completed", "output": out}))
elif mode == "fail":
    print(json.dumps({"status": "failed", "error": {"kind": "ffmpeg", "message": "boom"}}))
    sys.exit(1)
elif mode == "mutate":
    open(src, "a").write(" changed")
    print(json.dumps({"status": "completed"}))
elif mode == "race":
    open(out.replace(".cfa4-mediaops-", "X").rsplit("/", 1)[0] + "/final.mov", "w").write("someone else")
    print(json.dumps({"status": "completed"}))
elif mode == "hang":
    child = subprocess.Popen(["/bin/sleep", "60"])
    open(os.path.dirname(src) + "/pid", "w").write(str(child.pid))
    time.sleep(60)
elif mode == "empty":
    open(out, "w").write("")
    print(json.dumps({"status": "completed"}))
"#;

struct Env {
    root: PathBuf,
    rt: Runtime,
}

impl Env {
    fn new(tag: &str) -> Env {
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cfa4-media-ops-run-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("work")).unwrap();
        std::fs::create_dir_all(root.join("media")).unwrap();
        let skill = root.join("skill");
        std::fs::create_dir_all(skill.join("scripts")).unwrap();
        for op in crate::catalog::OPERATIONS {
            std::fs::write(skill.join(op.script), FAKE_SKILL).unwrap();
        }
        let python = PathBuf::from("/usr/bin/python3");
        let rt = Runtime { skill_dir: skill, ffmpeg_bin: root.join("bin"), python, min_ffmpeg: (4, 2, 0) };
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("ffmpeg"), "#!/bin/sh\necho 'ffmpeg version 4.2'\n").unwrap();
        std::fs::set_permissions(bin.join("ffmpeg"), std::fs::Permissions::from_mode(0o755)).unwrap();
        Env { root, rt }
    }
    fn work(&self) -> PathBuf {
        self.root.join("work")
    }
    fn input(&self, mode: &str) -> PathBuf {
        let p = self.root.join("media/in.mov");
        std::fs::write(&p, mode).unwrap();
        p
    }
    fn plan(&self, input: &Path, timeout: u64, run_tag: &str) -> plan::Plan {
        let req = json!({"operation": "loudness", "inputs": [input], "output": self.work().join("final.mov"), "readRoots": [self.root.join("media")], "workDir": self.work(), "timeoutSeconds": timeout});
        plan::build(&Request::parse(&req.to_string()).unwrap(), &self.rt, run_tag).unwrap()
    }
    fn work_files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.work()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn dev() -> RunOptions {
    RunOptions { allow_unconfined: true, ..RunOptions::default() }
}

/// Real-skill runs go through the confining launcher when `CFA4_MEDIA_OPS_LAUNCHER` names it (the CI and
/// the reference machine do), otherwise unconfined (development).
fn real_opts() -> RunOptions {
    match std::env::var_os("CFA4_MEDIA_OPS_LAUNCHER") {
        Some(l) => RunOptions { launcher: Some(l.into()), ..RunOptions::default() },
        None => dev(),
    }
}

#[test]
fn it_does_not_start_without_confinement() {
    let env = Env::new("conf");
    let p = env.plan(&env.input("ok"), 30, "a1");
    assert!(run(&p, &env.rt, &RunOptions::default()).is_err());
    assert!(env.work_files().is_empty(), "nothing was created");
}

#[test]
fn a_completed_run_is_committed_with_provenance() {
    let env = Env::new("ok");
    let input = env.input("ok");
    let report = run(&env.plan(&input, 30, "a2"), &env.rt, &dev()).unwrap();
    assert!(report.outcome.completed, "{:?}", report.outcome);
    assert_eq!(std::fs::read_to_string(env.work().join("final.mov")).unwrap(), "partial");
    assert_eq!(env.work_files(), ["final.mov", "final.mov.provenance.json"], "no staging or private directory is left");
    let prov: serde_json::Value = serde_json::from_slice(&std::fs::read(env.work().join("final.mov.provenance.json")).unwrap()).unwrap();
    assert_eq!(prov["skillVersion"], "2.22.1");
    assert_eq!(prov["inputs"][0]["size"], 2);
    assert_eq!(prov["inputs"][0]["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(prov["outputs"][0]["sha256"].as_str().unwrap().len(), 64);
    assert!(prov["ffmpeg"].as_str().unwrap().starts_with("ffmpeg version"));
    assert_eq!(prov["paramsSha256"].as_str().unwrap().len(), 64);
}

#[test]
fn ac15_a_failed_run_leaves_no_output() {
    let env = Env::new("fail");
    let report = run(&env.plan(&env.input("fail"), 30, "a3"), &env.rt, &dev()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::Failed));
    assert_eq!(report.outcome.message, "boom");
    assert!(env.work_files().is_empty(), "{:?}", env.work_files());
}

#[test]
fn ac15_an_empty_output_is_not_committed() {
    let env = Env::new("empty");
    let report = run(&env.plan(&env.input("empty"), 30, "a4"), &env.rt, &dev()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::MalformedOutput));
    assert!(env.work_files().is_empty());
}

#[test]
fn ac15_an_existing_file_is_never_replaced() {
    let env = Env::new("race");
    let report = run(&env.plan(&env.input("race"), 30, "a5"), &env.rt, &dev()).unwrap();
    assert!(!report.outcome.completed);
    assert_eq!(std::fs::read_to_string(env.work().join("final.mov")).unwrap(), "someone else");
    assert_eq!(env.work_files(), ["final.mov"]);
}

#[test]
fn ac03_a_source_that_changes_is_not_committed() {
    let env = Env::new("mutate");
    let report = run(&env.plan(&env.input("mutate"), 30, "a6"), &env.rt, &dev()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::SourceChanged));
    assert!(!report.outcome.completed && report.committed.is_empty());
    assert!(env.work_files().is_empty());
}

fn pid_gone(pid: u32) -> bool {
    // a zombie still has a /proc entry, so look at its state
    std::fs::read_to_string(format!("/proc/{pid}/stat")).map(|s| s.rsplit_once(')').is_some_and(|(_, r)| r.trim_start().starts_with('Z'))).unwrap_or(true)
}

#[test]
fn ac10_cancel_stops_the_whole_process_group() {
    let env = Env::new("cancel");
    let p = env.plan(&env.input("hang"), 300, "a7");
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1200));
        flag.store(true, Ordering::Relaxed);
    });
    let started = std::time::Instant::now();
    let report = run(&p, &env.rt, &RunOptions { cancel: Some(cancel), ..dev() }).unwrap();
    t.join().unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(env.work_files().is_empty(), "staging and private directory are removed: {:?}", env.work_files());
    let pid: u32 = std::fs::read_to_string(env.root.join("media/pid")).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    assert!(pid == 0 || pid_gone(pid), "the grandchild {pid} must be dead");
}

#[test]
fn ac10_the_time_limit_stops_the_group() {
    let env = Env::new("timeout");
    let report = run(&env.plan(&env.input("hang"), 1, "a8"), &env.rt, &dev()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::Timeout), "{:?} {}", report.outcome, report.stderr_tail);
    assert!(env.work_files().is_empty());
    let pid: u32 = std::fs::read_to_string(env.root.join("media/pid")).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    assert!(pid == 0 || pid_gone(pid));
}

#[test]
fn the_memory_budget_stops_the_group() {
    let env = Env::new("mem");
    let report = run(&env.plan(&env.input("hang"), 300, "a9"), &env.rt, &RunOptions { memory_limit_bytes: Some(1), ..dev() }).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::ResourceLimit));
    assert!(env.work_files().is_empty());
}

/// The real skill with CFA4's FFmpeg. Runs only when `CFA4_FFMPEG_SKILL_DIR` and `CFA4_FFMPEG_BIN` name them
/// (`scripts/dev/install-ffmpeg-skill.sh`, `scripts/dev/fetch-ffmpeg.sh`); otherwise it is skipped, like the font tests.
#[test]
fn real_skill_runs_probe_cut_loudness_and_export() {
    let (Some(skill), Some(bin)) = (std::env::var_os("CFA4_FFMPEG_SKILL_DIR"), std::env::var_os("CFA4_FFMPEG_BIN")) else {
        eprintln!("skipped: CFA4_FFMPEG_SKILL_DIR / CFA4_FFMPEG_BIN not set");
        return;
    };
    let rt = Runtime { skill_dir: skill.into(), ffmpeg_bin: bin.into(), python: "/usr/bin/python3".into(), min_ffmpeg: (4, 2, 0) };
    let env = Env::new("real");
    let input = env.root.join("media/clip.mkv");
    let made = std::process::Command::new(rt.ffmpeg_bin.join("ffmpeg"))
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=d=3:s=320x180:r=25",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=3",
            "-c:v",
            "ffv1",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&input)
        .status()
        .unwrap();
    assert!(made.success());
    let before = std::fs::read(&input).unwrap();
    let go = |op: &str, output: Option<&str>, params: serde_json::Value| {
        let mut req = json!({"operation": op, "inputs": [input], "readRoots": [env.root.join("media")], "workDir": env.work(), "params": params});
        if let Some(o) = output {
            req["output"] = json!(env.work().join(o));
        }
        let p = plan::build(&Request::parse(&req.to_string()).unwrap(), &rt, &format!("r{op}")).unwrap();
        run(&p, &rt, &real_opts()).unwrap()
    };

    let probe = go("probe", None, json!({}));
    assert!(probe.outcome.completed, "{:?} {}", probe.outcome, probe.stderr_tail);
    assert!(probe.provenance.ffmpeg.starts_with("ffmpeg version"));

    let cut = go("cut", Some("cut.mkv"), json!({"start": 0, "end": 1, "accurate": true}));
    assert!(cut.outcome.completed, "{:?} {}", cut.outcome, cut.stderr_tail);
    assert!(env.work().join("cut.mkv").is_file() && env.work().join("cut.mkv.provenance.json").is_file());

    let loud = go("loudness", None, json!({"measureOnly": true}));
    assert!(loud.outcome.completed, "{:?} {}", loud.outcome, loud.stderr_tail);

    let export = go("export", Some("pro.mov"), json!({}));
    assert!(export.outcome.completed, "{:?} {}", export.outcome, export.stderr_tail);

    assert_eq!(std::fs::read(&input).unwrap(), before, "the source is untouched");
    let names = env.work_files();
    assert!(names.iter().all(|n| !n.starts_with('.')), "no staging or private directory is left: {names:?}");
}
