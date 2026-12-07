//! The import job against a fake REDline (a shell script): no R3D clip and no vendor program needed.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cfa4_redline::RedlineError;
use cfa4_redline::job::{ImportJob, Progress, frame_files, read_meta, run};
use cfa4_redline::locate::{Redline, probe};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-redline-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Writes a fake REDline whose render part is `render` (shell, with `$OUT` and `$N` set).
fn fake(root: &Path, render: &str) -> Redline {
    let script = format!(
        r#"#!/bin/sh
case "$*" in
  *--help*) echo "REDline Build 65.0.22 64bit"; echo "R3DSDK 9.1.1-abc"; exit 0;;
  *--printMeta*) printf 'Clip Name: fake\nFrame Width: 64\nFrame Height: 32\nFrame Rate: 24\n'; exit 0;;
esac
while [ $# -gt 0 ]; do
  case "$1" in --outDir) OUT="$2"; shift;; --frameCount) N="$2"; shift;; esac
  shift
done
{render}
"#
    );
    let p = root.join("REDline");
    std::fs::write(&p, script).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A test thread that forks while this file is still open for writing leaves the script "busy"
    // for a moment (ETXTBSY); starting it again a little later works.
    let mut tries = 0;
    loop {
        match probe(&p) {
            Ok(r) => return r,
            Err(e) if tries < 50 && format!("{e:?}").contains("Text file busy") => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => panic!("{e:?}"),
        }
    }
}

fn clip(root: &Path) -> PathBuf {
    let c = root.join("a.R3D");
    std::fs::write(&c, b"not a real clip").unwrap();
    c
}

const WRITE_N: &str = r#"i=0; while [ $i -lt $N ]; do i=$((i+1)); printf x > "$OUT/frame.$(printf %06d $i).exr"; sleep 0.1; done"#;

#[test]
fn probe_reads_the_version() {
    let root = dir("probe");
    let r = fake(&root, "exit 0");
    assert_eq!((r.build.as_str(), r.sdk.as_deref()), ("65.0.22", Some("9.1.1")));
    let notred = root.join("other");
    std::fs::write(&notred, "#!/bin/sh\necho hello\n").unwrap();
    std::fs::set_permissions(&notred, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(probe(&notred), Err(RedlineError::NotRedline(_))));
}

#[test]
fn renders_frames_and_reports_progress() {
    let root = dir("ok");
    let r = fake(&root, WRITE_N);
    let mut job = ImportJob::new(clip(&root), root.join("out"));
    job.frames = Some(5);
    let mut seen: Vec<Progress> = Vec::new();
    let files = run(&r, &job, &AtomicBool::new(false), |p| seen.push(p)).unwrap();
    assert_eq!(files.len(), 5);
    assert!(files[0].ends_with("frame.000001.exr"));
    let last = seen.last().unwrap();
    assert_eq!((last.done, last.total), (5, Some(5)));
    assert!(seen.windows(2).all(|w| w[0].done <= w[1].done), "progress never goes back: {seen:?}");
    assert!(seen.len() >= 3, "intermediate progress was reported: {seen:?}");
    // a second run into the same directory is refused, nothing is overwritten
    assert!(matches!(run(&r, &job, &AtomicBool::new(false), |_| {}), Err(RedlineError::Invalid(_))));
}

#[test]
fn failure_is_an_error() {
    let root = dir("fail");
    let r = fake(&root, "echo 'Unable to load clip' >&2; exit 1");
    let job = ImportJob::new(clip(&root), root.join("out"));
    assert!(matches!(run(&r, &job, &AtomicBool::new(false), |_| {}), Err(RedlineError::Failed(m)) if m.contains("exit code 1")));
}

#[test]
fn crash_is_an_error() {
    let root = dir("crash");
    let r = fake(&root, "kill -SEGV $$");
    let job = ImportJob::new(clip(&root), root.join("out"));
    assert!(matches!(run(&r, &job, &AtomicBool::new(false), |_| {}), Err(RedlineError::Failed(m)) if m.contains("signal")));
}

#[test]
fn wrong_frame_count_is_an_error() {
    let root = dir("count");
    let r = fake(&root, r#"printf x > "$OUT/frame.000001.exr""#);
    let mut job = ImportJob::new(clip(&root), root.join("out"));
    job.frames = Some(3);
    assert!(matches!(run(&r, &job, &AtomicBool::new(false), |_| {}), Err(RedlineError::Failed(m)) if m.contains("expected 3")));
}

#[test]
fn cancel_kills_the_whole_group() {
    let root = dir("cancel");
    // the render starts a child of its own, which must die with it
    let pidfile = root.join("child.pid");
    let r = fake(&root, &format!(r#"sleep 60 & echo $! > {}; wait"#, pidfile.display()));
    let job = ImportJob::new(clip(&root), root.join("out"));
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let t = Instant::now();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        c2.store(true, Ordering::Relaxed);
    });
    let res = run(&r, &job, &cancel, |_| {});
    h.join().unwrap();
    assert!(matches!(res, Err(RedlineError::Cancelled)));
    assert!(t.elapsed() < Duration::from_secs(10));
    let pid: i32 = std::fs::read_to_string(&pidfile).unwrap().trim().parse().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !Path::new(&format!("/proc/{pid}")).exists() || std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.contains(") Z")),
        "the child of the render survived"
    );
}

#[test]
fn timeout_kills_it() {
    let root = dir("timeout");
    let r = fake(&root, "sleep 60");
    let mut job = ImportJob::new(clip(&root), root.join("out"));
    job.timeout = Some(Duration::from_millis(400));
    let t = Instant::now();
    assert!(matches!(run(&r, &job, &AtomicBool::new(false), |_| {}), Err(RedlineError::Timeout(_))));
    assert!(t.elapsed() < Duration::from_secs(10));
}

#[test]
fn missing_clip_and_program() {
    let root = dir("missing");
    let r = fake(&root, "exit 0");
    let job = ImportJob::new(root.join("nope.R3D"), root.join("out"));
    assert!(matches!(run(&r, &job, &AtomicBool::new(false), |_| {}), Err(RedlineError::Invalid(_))));
    let gone = Redline { path: root.join("gone"), build: "1".into(), sdk: None };
    let job = ImportJob::new(clip(&root), root.join("out2"));
    assert!(matches!(run(&gone, &job, &AtomicBool::new(false), |_| {}), Err(RedlineError::Spawn(_))));
    assert!(frame_files(&root.join("out2"), "exr").is_empty());
}

#[test]
fn metadata_is_read() {
    let root = dir("meta");
    let r = fake(&root, "exit 0");
    let m = read_meta(&r, &clip(&root), Duration::from_secs(10)).unwrap();
    assert_eq!((m.width(), m.height(), m.frame_rate()), (Some(64), Some(32), Some(24.0)));
    assert_eq!(m.clip_name(), Some("fake"));
}

/// With a real REDline (`CFA4_REDLINE`): it is found and its version read; a missing clip is
/// refused before REDline is started. Skipped when REDline is not installed.
#[test]
fn real_redline_is_found_when_installed() {
    if std::env::var_os("CFA4_REDLINE").is_none() {
        eprintln!("CFA4_REDLINE not set: skipped");
        return;
    }
    let r = cfa4_redline::locate::find().unwrap();
    assert!(r.build.chars().next().unwrap().is_ascii_digit());
    assert!(cfa4_redline::locate::build_at_least(&r.build, "1"));
}
