//! Tests of the slice runner (KDN-14, S2a): outputs in slice order whatever the finishing order,
//! a killed or panicking worker is run again from the slice's start, a fatal failure stops the
//! pool, and the pool never runs more workers than asked.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::slice_run::{MAX_ATTEMPTS, MAX_JOBS, MAX_WORKERS, RunError, RunPolicy, SliceJob, SliceOutput, SliceWorker, WorkerFailure, run_slices};

fn jobs(n: u32) -> Vec<SliceJob> {
    (0..n).map(|i| SliceJob { index: i, first_segment: i * 3, segment_count: 3 }).collect()
}

fn out(job: &SliceJob) -> SliceOutput {
    SliceOutput { path: PathBuf::from(format!("slice-{}.mp4", job.index)), frames: u64::from(job.segment_count) * 10 }
}

fn policy(workers: usize, max_attempts: u32) -> RunPolicy {
    RunPolicy { workers, max_attempts }
}

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

/// A worker whose behaviour per (slice, attempt) is scripted.
struct Scripted {
    script: Box<dyn Fn(&SliceJob, u32) -> Result<SliceOutput, WorkerFailure> + Sync>,
    calls: Mutex<HashMap<u32, Vec<u32>>>,
}

impl Scripted {
    fn new(f: impl Fn(&SliceJob, u32) -> Result<SliceOutput, WorkerFailure> + Sync + 'static) -> Scripted {
        Scripted { script: Box::new(f), calls: Mutex::new(HashMap::new()) }
    }
    fn attempts_of(&self, index: u32) -> Vec<u32> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).get(&index).cloned().unwrap_or_default()
    }
}

impl SliceWorker for Scripted {
    fn run(&self, job: &SliceJob, attempt: u32, _cancel: &AtomicBool) -> Result<SliceOutput, WorkerFailure> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).entry(job.index).or_default().push(attempt);
        (self.script)(job, attempt)
    }
}

#[test]
fn outputs_come_back_in_slice_order_whatever_the_finishing_order() {
    // The first slices are the slowest, so they finish last.
    let w = Scripted::new(|job, _| {
        std::thread::sleep(Duration::from_millis(u64::from(8 - job.index.min(8)) * 5));
        Ok(out(job))
    });
    let j = jobs(8);
    let r = run_slices(&w, &j, &policy(4, 1), &no_cancel()).unwrap();
    let paths: Vec<String> = r.outputs.iter().map(|o| o.path.to_string_lossy().into_owned()).collect();
    let want: Vec<String> = (0..8).map(|i| format!("slice-{i}.mp4")).collect();
    assert_eq!(paths, want);
    assert!(r.attempts.iter().all(|&a| a == 1));
}

#[test]
fn a_killed_worker_is_run_again_from_the_slice_start_and_the_others_are_not() {
    let w = Scripted::new(|job, attempt| if job.index == 2 && attempt < 3 { Err(WorkerFailure::Retryable("worker killed".into())) } else { Ok(out(job)) });
    let j = jobs(5);
    let r = run_slices(&w, &j, &policy(2, 3), &no_cancel()).unwrap();
    assert_eq!(r.attempts, vec![1, 1, 3, 1, 1]);
    assert_eq!(w.attempts_of(2), vec![1, 2, 3]);
    assert_eq!(w.attempts_of(0), vec![1], "a finished slice is not run again");
    assert_eq!(r.outputs[2], out(&j[2]));
}

#[test]
fn a_panicking_worker_is_a_failed_attempt_not_a_crash() {
    let w = Scripted::new(|job, attempt| {
        if job.index == 1 && attempt == 1 {
            #[allow(clippy::panic)]
            {
                panic!("renderer died");
            }
        }
        Ok(out(job))
    });
    let r = run_slices(&w, &jobs(3), &policy(3, 2), &no_cancel()).unwrap();
    assert_eq!(r.attempts, vec![1, 2, 1]);
}

#[test]
fn a_slice_out_of_attempts_fails_the_run_with_its_index_and_count() {
    let w = Scripted::new(|job, _| if job.index == 1 { Err(WorkerFailure::Retryable("disk full".into())) } else { Ok(out(job)) });
    let e = run_slices(&w, &jobs(4), &policy(2, 3), &no_cancel()).unwrap_err();
    assert_eq!(e, RunError::SliceFailed { index: 1, attempts: 3, message: "disk full".into() });
    assert_eq!(w.attempts_of(1), vec![1, 2, 3]);
}

#[test]
fn a_fatal_failure_is_not_retried() {
    let w = Scripted::new(|job, _| if job.index == 0 { Err(WorkerFailure::Fatal("codec refused".into())) } else { Ok(out(job)) });
    let e = run_slices(&w, &jobs(3), &policy(1, 5), &no_cancel()).unwrap_err();
    assert_eq!(e, RunError::SliceFailed { index: 0, attempts: 1, message: "codec refused".into() });
    assert_eq!(w.attempts_of(0), vec![1]);
    assert!(w.attempts_of(2).is_empty(), "with one worker nothing after the failure is started");
}

#[test]
fn the_pool_never_runs_more_workers_than_asked() {
    struct Counting {
        now: AtomicUsize,
        peak: AtomicUsize,
    }
    impl SliceWorker for Counting {
        fn run(&self, job: &SliceJob, _a: u32, _c: &AtomicBool) -> Result<SliceOutput, WorkerFailure> {
            let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(n, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(15));
            self.now.fetch_sub(1, Ordering::SeqCst);
            Ok(out(job))
        }
    }
    let w = Counting { now: AtomicUsize::new(0), peak: AtomicUsize::new(0) };
    run_slices(&w, &jobs(12), &policy(3, 1), &no_cancel()).unwrap();
    let peak = w.peak.load(Ordering::SeqCst);
    assert!((1..=3).contains(&peak), "peak {peak}");
}

#[test]
fn a_cancel_before_the_start_gives_cancelled_and_runs_nothing() {
    let started = AtomicU32::new(0);
    struct Count<'a>(&'a AtomicU32);
    impl SliceWorker for Count<'_> {
        fn run(&self, job: &SliceJob, _a: u32, _c: &AtomicBool) -> Result<SliceOutput, WorkerFailure> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(out(job))
        }
    }
    let cancel = AtomicBool::new(true);
    let e = run_slices(&Count(&started), &jobs(4), &policy(2, 1), &cancel).unwrap_err();
    assert_eq!(e, RunError::Cancelled);
    assert_eq!(started.load(Ordering::SeqCst), 0);
}

#[test]
fn a_cancel_during_the_run_stops_the_pool_taking_more_slices() {
    struct Stops;
    impl SliceWorker for Stops {
        fn run(&self, job: &SliceJob, _a: u32, cancel: &AtomicBool) -> Result<SliceOutput, WorkerFailure> {
            if job.index == 1 {
                cancel.store(true, Ordering::SeqCst);
                return Err(WorkerFailure::Retryable("stopped".into()));
            }
            Ok(out(job))
        }
    }
    let cancel = no_cancel();
    let e = run_slices(&Stops, &jobs(6), &policy(1, 3), &cancel).unwrap_err();
    assert_eq!(e, RunError::Cancelled);
}

#[test]
fn bad_requests_are_refused_not_clamped() {
    let w = Scripted::new(|job, _| Ok(out(job)));
    let c = no_cancel();
    assert_eq!(run_slices(&w, &jobs(2), &policy(0, 1), &c), Err(RunError::BadPolicy));
    assert_eq!(run_slices(&w, &jobs(2), &policy(MAX_WORKERS + 1, 1), &c), Err(RunError::BadPolicy));
    assert_eq!(run_slices(&w, &jobs(2), &policy(1, 0), &c), Err(RunError::BadPolicy));
    assert_eq!(run_slices(&w, &jobs(2), &policy(1, MAX_ATTEMPTS + 1), &c), Err(RunError::BadPolicy));
    assert_eq!(run_slices(&w, &[], &policy(1, 1), &c), Err(RunError::NoJobs));
    let many: Vec<SliceJob> = (0..=MAX_JOBS as u32).map(|i| SliceJob { index: i, first_segment: i, segment_count: 1 }).collect();
    assert_eq!(run_slices(&w, &many, &policy(1, 1), &c), Err(RunError::TooManyJobs { asked: MAX_JOBS + 1, max: MAX_JOBS }));
    let dup = vec![SliceJob { index: 7, first_segment: 0, segment_count: 1 }, SliceJob { index: 7, first_segment: 1, segment_count: 1 }];
    assert_eq!(run_slices(&w, &dup, &policy(1, 1), &c), Err(RunError::BadIndex { index: 7 }));
}

#[test]
fn many_slices_on_many_workers_finish_and_cover_every_job_once() {
    let w = Scripted::new(|job, _| Ok(out(job)));
    let n = 500;
    let r = run_slices(&w, &jobs(n), &policy(16, 2), &no_cancel()).unwrap();
    assert_eq!(r.outputs.len(), n as usize);
    for i in 0..n {
        assert_eq!(w.attempts_of(i), vec![1], "slice {i} ran exactly once");
    }
}

#[test]
fn errors_have_readable_text() {
    let e = RunError::SliceFailed { index: 4, attempts: 2, message: "gone".into() };
    assert_eq!(e.to_string(), "slice 4 failed after 2 attempt(s): gone");
}
