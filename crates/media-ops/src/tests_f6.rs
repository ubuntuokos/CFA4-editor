// SPDX-License-Identifier: GPL-3.0-or-later
//! The regression and security set of plan phase F6, against a fake skill (no FFmpeg): FFMPEG-SKILL AC-11 (resource limits),
//! AC-12 (the host is not harmed, a clean environment) and AC-14 (a complete and true provenance sidecar). The parts that
//! need the real skill and FFmpeg are in `apps/cfa4-cli/tests/media_ops_f6.rs`.

use std::path::Path;

use serde_json::Value;

use crate::Reject;
use crate::outcome::Kind;
use crate::run::{memory_limit_for, sha256_hex};
use crate::tests_i18n::{Env, spawn_worker};

fn input(env: &Env, mode: &str) -> std::path::PathBuf {
    let p = env.media().join("in.mov");
    std::fs::write(&p, format!("{mode}\n")).unwrap();
    p
}

// ---------------------------------------------------------------------------------------------------------------
// AC-11: resource limits
// ---------------------------------------------------------------------------------------------------------------

/// The CPUs this process may run on (`Cpus_allowed_list`, e.g. `0-3,8`).
fn allowed_cpus() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let list = status.lines().find_map(|l| l.strip_prefix("Cpus_allowed_list:")).unwrap().trim();
    list.split(',')
        .map(|part| match part.split_once('-') {
            Some((a, b)) => b.parse::<usize>().unwrap() - a.parse::<usize>().unwrap() + 1,
            None => 1,
        })
        .sum()
}

#[test]
fn ac11_the_child_may_use_at_most_eight_of_the_cpus_it_is_allowed() {
    let env = Env::new("cpus");
    let report = env.go(&input(&env, "cpus"), "out.mov", "c1").unwrap();
    assert!(report.outcome.completed, "{:?} {}", report.outcome, report.stderr_tail);
    let child = report.outcome.result.as_ref().and_then(|r| r["cpus"].as_u64()).unwrap();
    assert_eq!(child, allowed_cpus().min(8) as u64, "min(8, the CPUs this process may use)");
}

#[test]
fn ac11_the_memory_budget_is_three_quarters_of_the_smaller_of_ram_and_cgroup() {
    const GB: u64 = 1 << 30;
    assert_eq!(memory_limit_for(16 * GB, None), 12 * GB, "the 16 GB test profile");
    assert_eq!(memory_limit_for(32 * GB, None), 24 * GB, "the 32 GB test profile");
    assert_eq!(memory_limit_for(32 * GB, Some(16 * GB)), 12 * GB, "a smaller cgroup limit wins");
    assert_eq!(memory_limit_for(16 * GB, Some(64 * GB)), 12 * GB, "a larger cgroup limit changes nothing");
    assert!(memory_limit_for(u64::MAX, None) > 0, "no overflow at the largest value (it saturates)");
}

// ---------------------------------------------------------------------------------------------------------------
// AC-12: the host is not harmed
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn ac12_nothing_of_a_hostile_parent_environment_reaches_the_child() {
    let scratch = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cfa4-media-ops-ac12-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let hostile = [
        ("PYTHONPATH", "/nonexistent-pythonpath"),
        ("PYTHONSTARTUP", "/nonexistent-startup.py"),
        ("PYTHONHOME", "/nonexistent-home"),
        ("PYTHONSAFEPATH", "0"),
        ("FFREPORT", "file=/tmp/cfa4-ac12-ffreport.log"),
        ("LD_LIBRARY_PATH", "/nonexistent-lib"),
        ("HTTP_PROXY", "http://127.0.0.1:9"),
        ("HTTPS_PROXY", "http://127.0.0.1:9"),
        ("ALL_PROXY", "http://127.0.0.1:9"),
        ("NO_PROXY", ""),
        ("XDG_DATA_HOME", "/nonexistent-xdg"),
    ];
    let doc = spawn_worker("C", &hostile, &scratch.join("o.json"), None);
    let vars = doc["fake"]["result"]["env"].as_object().unwrap();
    let mut keys: Vec<&str> = vars.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["HOME", "LANG", "LC_ALL", "PATH", "PYTHONDONTWRITEBYTECODE", "PYTHONNOUSERSITE", "TMPDIR"], "only the plan's seven variables");
    assert_eq!(vars["PYTHONDONTWRITEBYTECODE"], "1");
    assert_eq!(vars["PYTHONNOUSERSITE"], "1");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Names and sizes of the top level of a directory (a cheap fingerprint of "nothing was written here").
fn listing(dir: &Path) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(Result::ok).map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().map(|m| m.len()).unwrap_or(0))).collect())
        .unwrap_or_default();
    v.sort();
    v
}

#[test]
fn ac12_a_run_leaves_only_the_outputs_and_the_host_untouched() {
    let env = Env::new("host");
    let infile = input(&env, "home");
    let before_input = std::fs::read(&infile).unwrap();
    let real_home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let home_before = real_home.as_deref().map(listing);
    let skill_before = listing(&env.rt.skill_dir.join("scripts"));

    let report = env.go(&infile, "out.mov", "h1").unwrap();
    assert!(report.outcome.completed, "{:?} {}", report.outcome, report.stderr_tail);
    let result = report.outcome.result.clone().unwrap();
    // the skill's HOME and TMPDIR are private and sit under the work directory; its working directory too
    for key in ["home", "tmp", "cwd"] {
        let p = result[key].as_str().unwrap();
        assert!(p.starts_with(&env.work().display().to_string()), "{key} = {p}");
    }

    assert_eq!(
        env.work_names(),
        [b"out.mov".to_vec(), b"out.mov.provenance.json".to_vec()],
        "the private directory is gone; only the output and its provenance remain"
    );
    assert_eq!(std::fs::read(&infile).unwrap(), before_input, "the source is byte for byte the same (AC-03)");
    assert_eq!(real_home.as_deref().map(listing), home_before, "the user's own HOME was not written to");
    assert_eq!(listing(&env.rt.skill_dir.join("scripts")), skill_before, "no byte code (`__pycache__`) next to the skill's scripts");
    assert!(!env.rt.skill_dir.join("scripts/__pycache__").exists());
}

#[test]
fn ac12_the_adapter_does_not_start_with_a_system_ffmpeg() {
    let mut env = Env::new("sys");
    let infile = input(&env, "ok");
    env.rt.ffmpeg_bin = "/usr/bin".into();
    let err = env.go(&infile, "out.mov", "s1").unwrap_err();
    assert!(matches!(&err, Reject::Limit(m) if m.starts_with("ffmpeg_is_system")), "{err:?}");
    assert!(env.work_names().is_empty(), "nothing was created");
}

// ---------------------------------------------------------------------------------------------------------------
// AC-14: the provenance sidecar
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn ac14_the_sidecar_is_complete_and_true() {
    let env = Env::new("prov");
    let infile = input(&env, "ok");
    let report = env.go(&infile, "out.mov", "p1").unwrap();
    assert!(report.outcome.completed, "{:?}", report.outcome);
    assert_eq!(report.committed, [env.work().join("out.mov").display().to_string()], "`committed` lists the outputs, not the sidecar");
    assert_eq!(env.work_names(), [b"out.mov".to_vec(), b"out.mov.provenance.json".to_vec()], "no staging name is left");

    let prov: Value = serde_json::from_slice(&std::fs::read(env.work().join("out.mov.provenance.json")).unwrap()).unwrap();
    let mut keys: Vec<&str> = prov.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["doctorWarnings", "durationMs", "ffmpeg", "ffmpegPath", "ffprobe", "inputs", "operation", "outputs", "paramsSha256", "skillCommit", "skillVersion"],
        "exactly the planned fields, and no free text from the skill"
    );
    assert_eq!(prov["operation"], "loudness");
    assert_eq!(prov["skillVersion"], "2.22.1");
    assert_eq!(prov["skillCommit"], "8b6c30528d70b262d8211c6ad0cf88b0de93d8c2");
    assert!(prov["ffmpeg"].as_str().unwrap().starts_with("ffmpeg version"));
    assert!(
        prov["ffmpegPath"].as_str().unwrap().starts_with(&env.rt.ffmpeg_bin.display().to_string()),
        "the CFA4 FFmpeg, not the system's: {}",
        prov["ffmpegPath"]
    );
    assert!(prov["doctorWarnings"].is_array() && prov["doctorWarnings"].as_array().unwrap().iter().all(Value::is_string));
    assert!(prov["durationMs"].is_u64());
    assert_eq!(prov["paramsSha256"].as_str().unwrap().len(), 64);

    // every input and output: path, size and the full SHA-256 agree with the disk
    for (list, path) in [("inputs", &infile), ("outputs", &env.work().join("out.mov"))] {
        let rows = prov[list].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{list}");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(rows[0]["path"], path.display().to_string(), "{list}");
        assert_eq!(rows[0]["size"], bytes.len() as u64, "{list}");
        assert_eq!(rows[0]["sha256"], sha256_hex(&bytes), "{list}");
    }
}

#[test]
fn ac14_an_existing_sidecar_is_never_replaced_and_the_run_fails_without_outputs() {
    let env = Env::new("prov-exists");
    let infile = input(&env, "ok");
    std::fs::write(env.work().join("out.mov.provenance.json"), "old").unwrap();
    let report = env.go(&infile, "out.mov", "p2").unwrap();
    assert!(!report.outcome.completed);
    assert_eq!(report.outcome.kind, Some(Kind::Failed), "{:?}", report.outcome);
    assert!(report.committed.is_empty());
    assert_eq!(std::fs::read_to_string(env.work().join("out.mov.provenance.json")).unwrap(), "old");
    assert_eq!(env.work_names(), [b"out.mov.provenance.json".to_vec()], "no output and no staging file is left (AC-15)");
}

#[test]
fn ac14_a_sidecar_that_cannot_be_written_fails_the_run_without_outputs() {
    let env = Env::new("prov-unwritable");
    let infile = input(&env, "ok");
    // the staging name of the sidecar is taken by a directory, so it cannot be written
    let staging = env.work().join(".cfa4-mediaops-p3-out.mov.provenance-staging");
    std::fs::create_dir(&staging).unwrap();
    let report = env.go(&infile, "out.mov", "p3").unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::Failed), "{:?}", report.outcome);
    assert!(report.committed.is_empty() && report.provenance.outputs.is_empty());
    assert!(!env.work().join("out.mov").exists(), "no output without its provenance (AC-15)");
    std::fs::remove_dir(&staging).unwrap();
    assert!(env.work_names().is_empty(), "{:?}", env.work_names());
}
