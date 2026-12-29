//! The process side against the stand-in worker binary: handshake, a slice, a killed worker that is
//! run again from the slice start, a hung worker, a fatal refusal, a wrong version and a bad line.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use cfa4_render_slices::{ProcessWorker, SliceRange};
use cfa4_tasks::{RunError, RunPolicy, SliceJob, SliceWorker, WorkerFailure, run_slices};
use cfa4_time::Tick;

const STUB: &str = env!("CARGO_BIN_EXE_cfa4-slice-stub");

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-render-slices-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn worker(d: &std::path::Path, args: &[&str], slices: u32, timeout: Duration) -> ProcessWorker {
    ProcessWorker {
        program: PathBuf::from(STUB),
        args: args.iter().map(|s| (*s).to_string()).collect(),
        output_dir: d.to_path_buf(),
        extension: "txt".into(),
        ranges: (0..slices).map(|i| SliceRange { start: Tick(i64::from(i) * 10_000), end: Tick(i64::from(i) * 10_000 + 10_000) }).collect(),
        timeout,
    }
}

fn jobs(n: u32) -> Vec<SliceJob> {
    (0..n).map(|i| SliceJob { index: i, first_segment: i, segment_count: 1 }).collect()
}

fn policy(workers: usize, attempts: u32) -> RunPolicy {
    RunPolicy { workers, max_attempts: attempts }
}

#[test]
fn a_slice_is_rendered_by_a_separate_process_after_the_handshake() {
    let d = dir("ok");
    let w = worker(&d, &["ok"], 1, Duration::from_secs(20));
    let out = w.run(&jobs(1)[0], 1, &AtomicBool::new(false)).unwrap();
    assert_eq!(out.frames, 10);
    assert_eq!(std::fs::read_to_string(&out.path).unwrap(), "0..10000:10");
}

#[test]
fn many_slices_on_several_worker_processes_come_back_in_order() {
    let d = dir("many");
    let w = worker(&d, &["ok"], 6, Duration::from_secs(20));
    let r = run_slices(&w, &jobs(6), &policy(3, 1), &AtomicBool::new(false)).unwrap();
    for (i, o) in r.outputs.iter().enumerate() {
        assert_eq!(std::fs::read_to_string(&o.path).unwrap(), format!("{}..{}:10", i * 10_000, i * 10_000 + 10_000));
    }
}

#[test]
fn a_killed_worker_gives_a_retryable_failure_and_the_slice_runs_again_from_its_start() {
    let d = dir("die");
    let marker = d.join("marker");
    let w = worker(&d, &["die-once", marker.to_str().unwrap()], 3, Duration::from_secs(20));
    let r = run_slices(&w, &jobs(3), &policy(1, 3), &AtomicBool::new(false)).unwrap();
    // One slice died on its first try and was made on the second; the file is whole.
    assert_eq!(r.attempts.iter().sum::<u32>(), 4, "{:?}", r.attempts);
    for (i, o) in r.outputs.iter().enumerate() {
        assert_eq!(std::fs::read_to_string(&o.path).unwrap(), format!("{}..{}:10", i * 10_000, i * 10_000 + 10_000));
    }
}

#[test]
fn a_panicking_renderer_in_the_worker_is_a_retryable_failure() {
    let d = dir("panic");
    let marker = d.join("marker");
    let w = worker(&d, &["panic", marker.to_str().unwrap()], 2, Duration::from_secs(20));
    let r = run_slices(&w, &jobs(2), &policy(1, 2), &AtomicBool::new(false)).unwrap();
    assert_eq!(r.attempts.iter().sum::<u32>(), 3);
}

#[test]
fn a_hung_worker_is_killed_at_the_time_limit() {
    let d = dir("hang");
    let w = worker(&d, &["hang"], 1, Duration::from_millis(600));
    let t = Instant::now();
    let e = w.run(&jobs(1)[0], 1, &AtomicBool::new(false)).unwrap_err();
    assert!(matches!(e, WorkerFailure::Retryable(ref m) if m.contains("in time")), "{e:?}");
    assert!(t.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_cancel_kills_the_worker_at_once() {
    let d = dir("cancel");
    let w = worker(&d, &["hang"], 1, Duration::from_secs(60));
    let cancel = AtomicBool::new(true);
    let t = Instant::now();
    let e = w.run(&jobs(1)[0], 1, &cancel).unwrap_err();
    assert_eq!(e, WorkerFailure::Retryable("cancelled".into()));
    assert!(t.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_fatal_refusal_is_not_retried() {
    let d = dir("fatal");
    let w = worker(&d, &["fatal"], 2, Duration::from_secs(20));
    let e = run_slices(&w, &jobs(2), &policy(1, 4), &AtomicBool::new(false)).unwrap_err();
    assert!(matches!(e, RunError::SliceFailed { attempts: 1, .. }), "{e:?}");
}

#[test]
fn a_garbled_answer_is_a_retryable_failure() {
    let d = dir("garbage");
    let w = worker(&d, &["garbage"], 1, Duration::from_secs(20));
    let e = w.run(&jobs(1)[0], 1, &AtomicBool::new(false)).unwrap_err();
    assert!(matches!(e, WorkerFailure::Retryable(ref m) if m.contains("bad answer")), "{e:?}");
}

#[test]
fn a_relative_program_and_a_missing_range_are_refused_not_run() {
    let d = dir("refuse");
    let mut w = worker(&d, &["ok"], 1, Duration::from_secs(5));
    w.program = PathBuf::from("cfa4-slice-stub");
    assert!(matches!(w.run(&jobs(1)[0], 1, &AtomicBool::new(false)), Err(WorkerFailure::Fatal(_))));
    let w = worker(&d, &["ok"], 1, Duration::from_secs(5));
    assert!(matches!(w.run(&jobs(2)[1], 1, &AtomicBool::new(false)), Err(WorkerFailure::Fatal(_))));
}

fn talk(lines: &str) -> (String, i32) {
    let mut c = Command::new(STUB).arg("ok").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    // The worker may stop reading at a bad line, so a broken pipe here is expected.
    let _ = c.stdin.take().map(|mut s| s.write_all(lines.as_bytes()));
    let o = c.wait_with_output().unwrap();
    (String::from_utf8_lossy(&o.stdout).into_owned(), o.status.code().unwrap_or(-1))
}

#[test]
fn the_worker_rejects_a_wrong_version_and_a_wrong_first_line() {
    let (out, code) = talk("{\"type\":\"hello\",\"version\":{\"major\":9,\"minor\":0},\"kind\":\"renderWorker\"}\n");
    assert!(out.contains("\"reject\""), "{out}");
    assert_eq!(code, 2);
    let (out, code) = talk("{\"type\":\"sliceRun\",\"job\":\"x\",\"start\":0,\"end\":5,\"output\":\"/tmp/x\"}\n");
    assert!(out.contains("\"reject\""), "{out}");
    assert_eq!(code, 2);
}

#[test]
fn the_worker_survives_hostile_lines_without_a_panic() {
    let huge = "a".repeat(200_000);
    for bad in [huge.as_str(), "{", "[]", "{\"type\":\"sliceRun\"}", "\u{0}\u{0}"] {
        let (_, code) = talk(&format!("{{\"type\":\"hello\",\"version\":{{\"major\":0,\"minor\":2}},\"kind\":\"renderWorker\"}}\n{bad}\n"));
        assert_eq!(code, 2, "{bad:.20}");
    }
    // A reversed range is a refused job, not a crash, and the worker goes on to the clean end.
    let (out, code) = talk(
        "{\"type\":\"hello\",\"version\":{\"major\":0,\"minor\":2},\"kind\":\"renderWorker\"}\n{\"type\":\"sliceRun\",\"job\":\"j\",\"start\":9,\"end\":3,\"output\":\"/tmp/x\"}\n",
    );
    assert!(out.contains("\"sliceFailed\"") && out.contains("\"retryable\":false"), "{out}");
    assert_eq!(code, 0);
}
