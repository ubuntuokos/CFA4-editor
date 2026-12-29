//! Running the slices of a render on several local workers (KDN-14, slice S2a of
//! `CFA4-KDENLIVE-EXECUTION-PLAN-001` chapter 8C).
//!
//! The slicer (`cfa4-smart-edit`, S1) cuts an export plan into runs of whole segments. This module
//! runs such slices on a bounded pool and gives the outputs back **in slice order**, whatever order
//! the workers finished in. It does not know how a worker renders: a [`SliceWorker`] is a trait, so
//! the process worker with the render-contract handshake (S2b) and a fake worker in a test are
//! interchangeable. Nothing here touches a file, a process or the network.
//!
//! Rules (never-crash, R2):
//! - a worker that panics is a failed attempt, not a crash of the pool (R2.5, `catch_unwind`);
//! - a failed slice is run again from its own start up to [`RunPolicy::max_attempts`] times
//!   (a slice is the unit of a lease; the finished slices are not run again);
//! - a [`WorkerFailure::Fatal`] failure is not retried, and the first failure stops the pool from
//!   taking more slices;
//! - the worker count and the attempt count are bounded; lock poisoning is not fatal.

use std::collections::VecDeque;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

/// The most workers one run uses.
pub const MAX_WORKERS: usize = 64;
/// The most attempts one slice gets.
pub const MAX_ATTEMPTS: u32 = 8;
/// The most slices one run takes (the slicer's own limit is 4096).
pub const MAX_JOBS: usize = 4096;

/// One slice to run: `segment_count` consecutive segments of the plan from `first_segment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceJob {
    /// Position of the slice in the output; the report is in this order.
    pub index: u32,
    pub first_segment: u32,
    pub segment_count: u32,
}

/// What a worker made of one slice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceOutput {
    /// The file with the rendered slice; the muxer (S3) joins these.
    pub path: PathBuf,
    /// Output pictures in the file.
    pub frames: u64,
}

/// Why a worker did not make a slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerFailure {
    /// A try on the same slice can succeed (a killed worker, a lost connection, a full disk that cleared).
    Retryable(String),
    /// A try cannot succeed (the project is gone, the codec is refused): the run stops.
    Fatal(String),
}

/// A renderer of slices. It is called from several threads at once, so it is `Sync`.
pub trait SliceWorker: Sync {
    /// Render `job`. `attempt` counts from 1. A worker should return soon after `cancel` is set.
    fn run(&self, job: &SliceJob, attempt: u32, cancel: &AtomicBool) -> Result<SliceOutput, WorkerFailure>;
}

/// How the pool runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPolicy {
    /// Workers at once, 1 to [`MAX_WORKERS`].
    pub workers: usize,
    /// Attempts per slice, 1 to [`MAX_ATTEMPTS`].
    pub max_attempts: u32,
}

/// The result of a complete run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    /// One output per job, in the order of the jobs given.
    pub outputs: Vec<SliceOutput>,
    /// Attempts each slice took (1 = first try), in the same order.
    pub attempts: Vec<u32>,
}

/// Why a run did not complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    /// `workers` or `max_attempts` out of range.
    BadPolicy,
    /// No job.
    NoJobs,
    /// More than [`MAX_JOBS`] jobs.
    TooManyJobs { asked: usize, max: usize },
    /// Two jobs with the same `index`, or an index that does not fit the position order.
    BadIndex { index: u32 },
    /// A slice failed for good (fatal, or out of attempts). The lowest failing slice is reported.
    SliceFailed { index: u32, attempts: u32, message: String },
    /// The cancel flag was set before every slice was done.
    Cancelled,
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::BadPolicy => write!(f, "workers must be 1 to {MAX_WORKERS} and attempts 1 to {MAX_ATTEMPTS}"),
            RunError::NoJobs => write!(f, "no slice to run"),
            RunError::TooManyJobs { asked, max } => write!(f, "{asked} slices asked, at most {max}"),
            RunError::BadIndex { index } => write!(f, "slice index {index} is repeated"),
            RunError::SliceFailed { index, attempts, message } => write!(f, "slice {index} failed after {attempts} attempt(s): {message}"),
            RunError::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for RunError {}

/// What is shared between the workers of one run.
struct Shared {
    /// Positions (into the job list) still to run, with the attempt each is on.
    queue: Mutex<VecDeque<(usize, u32)>>,
    /// One result per position.
    done: Mutex<Vec<Option<(SliceOutput, u32)>>>,
    /// The failures seen: (position, attempts, message).
    failed: Mutex<Vec<(usize, u32, String)>>,
    /// Set by the first final failure: nobody takes another slice.
    stop: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "worker panicked".to_string()
    }
}

/// One attempt, with a panic turned into a retryable failure (R2.5).
fn attempt(worker: &dyn SliceWorker, job: &SliceJob, n: u32, cancel: &AtomicBool) -> Result<SliceOutput, WorkerFailure> {
    match catch_unwind(AssertUnwindSafe(|| worker.run(job, n, cancel))) {
        Ok(r) => r,
        Err(p) => Err(WorkerFailure::Retryable(format!("worker panicked: {}", panic_text(p.as_ref())))),
    }
}

fn work(worker: &dyn SliceWorker, jobs: &[SliceJob], max_attempts: u32, shared: &Shared, cancel: &AtomicBool) {
    loop {
        if shared.stop.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
            return;
        }
        let Some((pos, n)) = lock(&shared.queue).pop_front() else { return };
        let Some(job) = jobs.get(pos) else { return };
        match attempt(worker, job, n, cancel) {
            Ok(out) => {
                if let Some(slot) = lock(&shared.done).get_mut(pos) {
                    *slot = Some((out, n));
                }
            }
            Err(_) if cancel.load(Ordering::SeqCst) => return,
            Err(WorkerFailure::Retryable(msg)) if n < max_attempts => {
                // The same slice again, from its own start, at the front so it is not starved.
                lock(&shared.queue).push_front((pos, n + 1));
                log::warn!("slice {} attempt {n} failed, trying again: {msg}", job.index);
            }
            Err(WorkerFailure::Retryable(msg) | WorkerFailure::Fatal(msg)) => {
                lock(&shared.failed).push((pos, n, msg));
                shared.stop.store(true, Ordering::SeqCst);
                return;
            }
        }
    }
}

/// Run `jobs` on up to `policy.workers` threads and give the outputs back in the order of `jobs`.
pub fn run_slices(worker: &dyn SliceWorker, jobs: &[SliceJob], policy: &RunPolicy, cancel: &AtomicBool) -> Result<RunReport, RunError> {
    if policy.workers == 0 || policy.workers > MAX_WORKERS || policy.max_attempts == 0 || policy.max_attempts > MAX_ATTEMPTS {
        return Err(RunError::BadPolicy);
    }
    if jobs.is_empty() {
        return Err(RunError::NoJobs);
    }
    if jobs.len() > MAX_JOBS {
        return Err(RunError::TooManyJobs { asked: jobs.len(), max: MAX_JOBS });
    }
    let mut seen = std::collections::HashSet::with_capacity(jobs.len());
    for j in jobs {
        if !seen.insert(j.index) {
            return Err(RunError::BadIndex { index: j.index });
        }
    }

    let shared = Shared {
        queue: Mutex::new((0..jobs.len()).map(|p| (p, 1)).collect()),
        done: Mutex::new(vec![None; jobs.len()]),
        failed: Mutex::new(Vec::new()),
        stop: AtomicBool::new(false),
    };
    let threads = policy.workers.min(jobs.len());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| work(worker, jobs, policy.max_attempts, &shared, cancel));
        }
    });

    let failed = std::mem::take(&mut *lock(&shared.failed));
    if let Some((pos, attempts, message)) = failed.into_iter().min_by_key(|(p, _, _)| *p) {
        let index = jobs.get(pos).map_or(0, |j| j.index);
        return Err(RunError::SliceFailed { index, attempts, message });
    }
    let done = std::mem::take(&mut *lock(&shared.done));
    let mut outputs = Vec::with_capacity(done.len());
    let mut attempts = Vec::with_capacity(done.len());
    for slot in done {
        match slot {
            Some((out, n)) => {
                outputs.push(out);
                attempts.push(n);
            }
            None => return Err(RunError::Cancelled),
        }
    }
    Ok(RunReport { outputs, attempts })
}
