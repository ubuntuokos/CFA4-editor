// SPDX-License-Identifier: GPL-3.0-or-later
//! The denoise launcher against fake programs (a few lines of shell per scenario): no real
//! `oidnDenoise`, no GPU; the real program is a physical test (deferred-physical-tests.md).

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use crate::Reject;
use crate::denoise::{self, Device, Quality, Request, parse_pfm_header};
use crate::outcome::Kind;
use crate::run::RunOptions;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("cfa4-denoise-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(fs::canonicalize(d).unwrap())
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A 2x1 colour PFM: header, then 2*1*3 floats.
fn pfm(w: u32, h: u32, channels: u32) -> Vec<u8> {
    let magic = if channels == 3 { "PF" } else { "Pf" };
    let mut v = format!("{magic}\n{w} {h}\n-1.0\n").into_bytes();
    v.extend(std::iter::repeat_n(0u8, (w * h * channels * 4) as usize));
    v
}

fn write_program(dir: &Dir, name: &str, body: &str) -> String {
    let p = dir.0.join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p.display().to_string()
}

/// Finds `-o <file>` and the colour image after `--hdr`/`--ldr`.
const PARSE: &str = r#"out=""; col=""
while [ $# -gt 0 ]; do
  case "$1" in -o) out="$2"; shift;; --hdr|--ldr) col="$2"; shift;; esac
  shift
done"#;

fn request(d: &Dir, program: &str) -> Request {
    fs::write(d.0.join("color.pfm"), pfm(2, 1, 3)).unwrap();
    Request {
        program: program.into(),
        color: d.path("color.pfm"),
        albedo: None,
        normal: None,
        output: d.path("out.pfm"),
        work_dir: d.0.display().to_string(),
        read_roots: vec![],
        weights: None,
        weights_sha256: None,
        hdr: true,
        device: Device::Cpu,
        quality: Quality::Balanced,
        threads: None,
        max_memory_mb: None,
        timeout_seconds: 20,
    }
}

fn unconfined() -> RunOptions {
    RunOptions { allow_unconfined: true, ..RunOptions::default() }
}

#[test]
fn pfm_headers_are_strict_and_bounded() {
    let ok = parse_pfm_header(b"PF\n4 3\n-1.0\nxxxx").unwrap();
    assert_eq!((ok.width, ok.height, ok.channels, ok.data_offset), (4, 3, 3, 12));
    assert_eq!(ok.data_len(), Some(4 * 3 * 3 * 4));
    assert_eq!(parse_pfm_header(b"Pf 1 1 1.0 ").unwrap().channels, 1);
    for (name, bytes) in [
        ("magic", &b"P6\n1 1\n-1\n"[..]),
        ("zero width", b"PF\n0 1\n-1\n"),
        ("huge width", b"PF\n99999999999999999999 1\n-1\n"),
        ("over the side limit", b"PF\n16385 1\n-1\n"),
        ("negative", b"PF\n-4 3\n-1\n"),
        ("zero scale", b"PF\n1 1\n0\n"),
        ("nan scale", b"PF\n1 1\nNaN\n"),
        ("no scale", b"PF\n1 1"),
        ("no whitespace after scale", b"PF\n1 1\n-1"),
        ("too much pixel data", b"PF\n16384 16384\n-1\n"),
        ("empty", b""),
    ] {
        assert!(parse_pfm_header(bytes).is_err(), "{name}");
    }
}

#[test]
fn a_valid_request_gives_a_closed_argument_list() {
    let d = Dir::new("plan");
    let prog = write_program(&d, "oidn", "exit 0");
    fs::write(d.0.join("alb.pfm"), pfm(2, 1, 3)).unwrap();
    fs::write(d.0.join("nrm.pfm"), pfm(2, 1, 3)).unwrap();
    fs::write(d.0.join("w.tza"), b"weights").unwrap();
    let mut r = request(&d, &prog);
    (r.albedo, r.normal, r.weights) = (Some(d.path("alb.pfm")), Some(d.path("nrm.pfm")), Some(d.path("w.tza")));
    (r.device, r.quality, r.threads, r.max_memory_mb) = (Device::Cuda, Quality::High, Some(4), Some(2048));
    let p = denoise::plan(&r).unwrap();
    let a = &p.args;
    for pair in [["-d", "cuda"], ["-q", "high"], ["--threads", "4"], ["--maxmem", "2048"]] {
        assert!(a.windows(2).any(|w| w[0] == pair[0] && w[1] == pair[1]), "{pair:?} in {a:?}");
    }
    assert!(a.iter().any(|x| x == "--hdr") && a.iter().any(|x| x == "--alb") && a.iter().any(|x| x == "--nrm") && a.iter().any(|x| x == "-w"));
    assert_eq!(a.last().map(String::as_str), p.staging.to_str(), "the output is the hidden staging name");
    assert!(p.staging.file_name().unwrap().to_string_lossy().starts_with(".cfa4-mediaops-"));
    assert_eq!(p.inputs.len(), 4);
    assert!(p.env.iter().all(|(k, _)| ["HOME", "TMPDIR", "LC_ALL", "PATH"].contains(&k.as_str())), "a clean environment");
    assert!(!d.0.join("out.pfm").exists(), "building a plan runs nothing");
}

#[test]
fn bad_requests_are_refused_before_anything_runs() {
    let d = Dir::new("reject");
    let prog = write_program(&d, "oidn", "exit 0");
    let base = request(&d, &prog);
    fs::write(d.0.join("big.pfm"), pfm(3, 1, 3)).unwrap();
    fs::write(d.0.join("liar.pfm"), b"PF\n2 1\n-1\nshort").unwrap();
    fs::write(d.0.join("color.exr"), b"x").unwrap();
    fs::write(d.0.join("w.bin"), b"x").unwrap();
    fs::write(d.0.join("-dash.pfm"), pfm(2, 1, 3)).unwrap();
    fs::write(d.0.join("plain"), b"not executable").unwrap();
    let other = Dir::new("reject-other");
    fs::write(other.0.join("secret.pfm"), pfm(2, 1, 3)).unwrap();
    let mut cases: Vec<(&str, Request)> = Vec::new();
    let mut with = |name: &'static str, f: &dyn Fn(&mut Request)| {
        let mut r = base.clone();
        f(&mut r);
        cases.push((name, r));
    };
    with("normal without albedo", &|r| r.normal = Some(d.path("color.pfm")));
    with("another size", &|r| r.albedo = Some(d.path("big.pfm")));
    with("a header that lies about the size", &|r| r.color = d.path("liar.pfm"));
    with("not a pfm", &|r| r.color = d.path("color.exr"));
    with("weights with another extension", &|r| r.weights = Some(d.path("w.bin")));
    with("a name that reads as an option", &|r| r.color = d.path("-dash.pfm"));
    with("an input outside the roots", &|r| r.color = other.path("secret.pfm"));
    with("an output in another folder", &|r| r.output = other.path("out.pfm"));
    with("an output that exists", &|r| r.output = d.path("color.pfm"));
    with("an output with another extension", &|r| r.output = d.path("out.exr"));
    with("a program that is not executable", &|r| r.program = d.path("plain"));
    with("a relative program", &|r| r.program = "oidnDenoise".into());
    with("zero time", &|r| r.timeout_seconds = 0);
    with("a day of time", &|r| r.timeout_seconds = 86_400);
    with("zero threads", &|r| r.threads = Some(0));
    with("zero memory", &|r| r.max_memory_mb = Some(0));
    with("a URL", &|r| r.color = "https://example.com/a.pfm".into());
    with("dot-dot", &|r| r.color = format!("{}/../color.pfm", d.0.display()));
    for (name, r) in cases {
        assert!(denoise::plan(&r).is_err(), "{name} must be refused");
    }
    assert!(matches!(denoise::plan(&Request { timeout_seconds: 0, ..base }), Err(Reject::Limit(_))));
}

#[test]
fn weights_must_match_the_hash_the_model_manager_verified() {
    use sha2::{Digest as _, Sha256};
    let d = Dir::new("weights-hash");
    let prog = write_program(&d, "oidn", "exit 0");
    fs::write(d.0.join("w.tza"), b"weights").unwrap();
    let good: String = Sha256::digest(b"weights").iter().map(|b| format!("{b:02x}")).collect();
    let mut r = request(&d, &prog);
    r.weights = Some(d.path("w.tza"));
    r.weights_sha256 = Some(good.clone());
    assert!(denoise::plan(&r).is_ok(), "the verified hash passes");
    r.weights_sha256 = Some(good.to_uppercase());
    assert!(denoise::plan(&r).is_ok(), "hex case does not matter");
    for (name, bad) in [("another hash", "0".repeat(64)), ("too short", "abc".into()), ("not hex", "g".repeat(64))] {
        r.weights_sha256 = Some(bad);
        assert!(denoise::plan(&r).is_err(), "{name}");
    }
    fs::write(d.0.join("w.tza"), b"tampered").unwrap();
    r.weights_sha256 = Some(good.clone());
    assert!(denoise::plan(&r).is_err(), "a file changed after verification is refused");
    r.weights = None;
    assert!(denoise::plan(&r).is_err(), "a hash without a file is refused");
    r.weights_sha256 = None;
    assert!(denoise::plan(&r).is_ok(), "no hash: a path the user typed still works");
}

#[test]
fn a_run_without_confinement_is_refused() {
    let d = Dir::new("noconf");
    let prog = write_program(&d, "oidn", "exit 0");
    let p = denoise::plan(&request(&d, &prog)).unwrap();
    assert!(denoise::run(&p, &RunOptions::default()).is_err());
}

#[test]
fn a_good_run_commits_a_valid_output_and_cleans_up() {
    let d = Dir::new("ok");
    let prog = write_program(&d, "oidn", &format!("{PARSE}\ncp \"$col\" \"$out\""));
    let p = denoise::plan(&request(&d, &prog)).unwrap();
    let report = denoise::run(&p, &unconfined()).unwrap();
    assert!(report.outcome.completed, "{:?}", report.outcome);
    assert_eq!(report.committed.as_deref(), p.final_path.to_str());
    assert!(denoise::check_pfm(&p.final_path).is_ok());
    assert!(report.output.as_ref().is_some_and(|o| !o.sha256.is_empty()));
    assert!(!p.staging.exists() && !p.home.exists(), "no staging file and no private home is left");
}

#[test]
fn a_failing_program_leaves_nothing_behind() {
    let d = Dir::new("fail");
    let prog = write_program(&d, "oidn", &format!("{PARSE}\ncp \"$col\" \"$out\"\necho boom >&2\nexit 3"));
    let p = denoise::plan(&request(&d, &prog)).unwrap();
    let report = denoise::run(&p, &unconfined()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::Failed));
    assert!(report.stderr_tail.contains("boom"));
    assert!(!p.final_path.exists() && !p.staging.exists() && !p.home.exists());
}

#[test]
fn an_output_that_is_not_a_valid_image_is_not_committed() {
    let d = Dir::new("garbage");
    for (name, body) in [("garbage", "printf garbage > \"$out\""), ("nothing", "true"), ("wrong size", "printf 'PF\\n9 9\\n-1\\nabc' > \"$out\"")] {
        let prog = write_program(&d, "oidn", &format!("{PARSE}\n{body}"));
        let p = denoise::plan(&request(&d, &prog)).unwrap();
        let report = denoise::run(&p, &unconfined()).unwrap();
        assert_eq!(report.outcome.kind, Some(Kind::MalformedOutput), "{name}");
        assert!(!p.final_path.exists() && !p.staging.exists(), "{name}");
    }
}

#[test]
fn an_input_that_changes_during_the_run_is_not_committed() {
    let d = Dir::new("mutate");
    let prog = write_program(&d, "oidn", &format!("{PARSE}\ncp \"$col\" \"$out\"\nprintf x >> \"$col\""));
    let p = denoise::plan(&request(&d, &prog)).unwrap();
    let report = denoise::run(&p, &unconfined()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::SourceChanged));
    assert!(!p.final_path.exists());
}

#[test]
fn a_hanging_program_is_stopped_with_its_whole_group() {
    let d = Dir::new("hang");
    let pid_file = d.path("pid");
    let prog = write_program(&d, "oidn", &format!("sleep 60 &\necho $! > {pid_file}\nwait"));
    let mut r = request(&d, &prog);
    r.timeout_seconds = 1;
    let p = denoise::plan(&r).unwrap();
    let report = denoise::run(&p, &unconfined()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::Timeout));
    let pid = fs::read_to_string(&pid_file).unwrap_or_default();
    let pid = pid.trim();
    assert!(!pid.is_empty());
    // the kill is asynchronous: give the kernel a moment to end the child
    let gone = || !Path::new(&format!("/proc/{pid}")).exists() || fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.contains(") Z "));
    for _ in 0..100 {
        if gone() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(gone(), "the child must not survive");
    assert!(!p.home.exists());
}

#[test]
fn a_missing_program_is_a_missing_tool() {
    let d = Dir::new("missing");
    let prog = write_program(&d, "oidn", "exit 0");
    let p = denoise::plan(&request(&d, &prog)).unwrap();
    fs::remove_file(&p.program).unwrap();
    let report = denoise::run(&p, &unconfined()).unwrap();
    assert_eq!(report.outcome.kind, Some(Kind::MissingTool));
}
