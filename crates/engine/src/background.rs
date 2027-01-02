//! Background jobs through the CFA4 task queue (ACS-6): every heavy job asks [`crate::task_host`]
//! for its resources before its thread starts (the export queue asks for its own items). A guard
//! test below fails when a module starts a thread of its own that is not on its list.
//!
//! A job is listed (`jobs.list`) from the moment it is asked for. When the machine has no room for
//! it, it waits with its reason in its status line and starts from [`pump`] (called with the
//! other per-frame work, [`crate::Session::poll_persistence`]) once it fits; cancelling it while
//! it waits ends it at once. When its thread finishes, its reservation is released. Blocking
//! (`wait`) and single-threaded (wasm32) runs do not come here: the caller runs them at once.

use std::sync::atomic::Ordering;

use cfa4_tasks::Priority;
use cfa4_tasks::manager::Class;

use crate::task_host::{Admission, Outcome};
use crate::{EngineError, Result, Session};

type Run = Box<dyn FnOnce() + Send + 'static>;

/// A job waiting for its resources.
struct Waiting {
    job: u64,
    task: String,
    name: String,
    /// The job's status line before it had to wait; put back when it starts.
    status: String,
    run: Run,
}

/// The jobs this module started or holds back.
#[derive(Default)]
pub struct Background {
    waiting: Vec<Waiting>,
    /// (job, task) of the jobs whose thread runs.
    running: Vec<(u64, String)>,
}

impl Background {
    /// Jobs still waiting for resources.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// What a job asks of the machine.
#[derive(Clone, Copy, Debug)]
pub struct Need {
    pub class: Class,
    pub ram_bytes: u64,
    pub cpu_milli: u64,
    /// Queued behind everything else (CG4 automatic previews).
    pub low: bool,
}

impl Need {
    pub const fn new(class: Class, ram_mib: u64, cpus: u64) -> Need {
        Need { class, ram_bytes: ram_mib.saturating_mul(1 << 20), cpu_milli: cpus.saturating_mul(1000), low: false }
    }

    pub const fn background(ram_mib: u64, cpus: u64) -> Need {
        Need::new(Class::Background, ram_mib, cpus)
    }

    /// Work the user waits for in an open window: it goes before everything else.
    pub const fn interactive(ram_mib: u64, cpus: u64) -> Need {
        Need::new(Class::Interactive, ram_mib, cpus)
    }
}

/// Set job `job`'s status line and return the one it replaces.
fn set_status(s: &Session, job: u64, text: String) -> String {
    match s.jobs.iter().find(|j| j.id == job) {
        Some(j) => std::mem::replace(&mut *j.progress.status.lock().unwrap_or_else(|e| e.into_inner()), text),
        None => String::new(),
    }
}

fn fail(s: &Session, job: u64, message: String) {
    if let Some(j) = s.jobs.iter().find(|j| j.id == job) {
        *j.progress.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(message.clone());
        j.progress.finished.store(true, Ordering::Relaxed);
        *j.result.lock().unwrap_or_else(|e| e.into_inner()) = Some(Err(message));
    }
}

fn spawn(s: &mut Session, job: u64, task: String, name: &str, run: Run) -> Result<()> {
    match std::thread::Builder::new().name(name.into()).spawn(run) {
        Ok(_) => {
            s.background.running.push((job, task));
            Ok(())
        }
        Err(e) => {
            s.tasks.fail(&task, &e.to_string());
            fail(s, job, e.to_string());
            Err(EngineError::Other(e.to_string()))
        }
    }
}

/// Start job `job` (already in `s.jobs`) on a thread named `name` once the task queue gives it
/// `need`; until then it waits. `run` is the guarded job body.
pub fn start(s: &mut Session, job: u64, need: Need, name: &str, run: impl FnOnce() + Send + 'static) -> Result<()> {
    // finished jobs give their resources up first, also in a host with no per-frame loop
    pump(s);
    let task = s.tasks.new_id("job");
    let label = s.jobs.iter().find(|j| j.id == job).map_or_else(|| name.to_owned(), |j| j.label.clone());
    s.tasks.set_label(&task, &label);
    let priority = if need.low { Priority::Low } else { Priority::Normal };
    match s.tasks.admit_with(&task, priority, |h| h.fit(need.class, need.ram_bytes, need.cpu_milli)) {
        Admission::Start => spawn(s, job, task, name, Box::new(run)),
        Admission::Wait(reasons) => {
            let status = set_status(s, job, format!("Waiting: {}", reasons.join("; ")));
            s.background.waiting.push(Waiting { job, task, name: name.into(), status, run: Box::new(run) });
            Ok(())
        }
        Admission::Refused(reason) => {
            s.tasks.fail(&task, &reason);
            fail(s, job, format!("no resources for this job: {reason}"));
            Ok(())
        }
    }
}

/// Release the resources of finished jobs and start the waiting ones that fit now.
pub fn pump(s: &mut Session) {
    let running = std::mem::take(&mut s.background.running);
    for (job, task) in running {
        let result = s.jobs.iter().find(|j| j.id == job).map(|j| j.result.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let outcome = match result {
            Some(None) => {
                s.background.running.push((job, task));
                continue;
            }
            Some(Some(Ok(_))) => Outcome::Succeeded,
            Some(Some(Err(e))) if e == "cancelled" => Outcome::Cancelled,
            Some(Some(Err(e))) => {
                s.tasks.fail(&task, &e);
                continue;
            }
            None => Outcome::Failed,
        };
        s.tasks.end(&task, outcome);
    }
    let waiting = std::mem::take(&mut s.background.waiting);
    for w in waiting {
        let cancelled = s.jobs.iter().find(|j| j.id == w.job).is_none_or(|j| j.progress.cancel.load(Ordering::Relaxed));
        if cancelled {
            s.tasks.end(&w.task, Outcome::Cancelled);
            fail(s, w.job, "cancelled".into());
            continue;
        }
        match s.tasks.admit(&w.task, |h| h.fit(Class::Background, 0, 0)) {
            Admission::Start => {
                set_status(s, w.job, w.status);
                // a failed start is recorded on the job by `spawn`
                if let Err(e) = spawn(s, w.job, w.task, &w.name, w.run) {
                    log::warn!("job {}: {e}", w.job);
                }
            }
            Admission::Wait(reasons) => {
                set_status(s, w.job, format!("Waiting: {}", reasons.join("; ")));
                s.background.waiting.push(w);
            }
            Admission::Refused(reason) => {
                s.tasks.fail(&w.task, &reason);
                fail(s, w.job, format!("no resources for this job: {reason}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64};

    use cfa4_tasks::{Current, Nominal, Snapshot};

    use super::*;
    use crate::task_host::TaskHost;

    const GIB: u64 = 1 << 30;

    fn session(free: Arc<AtomicU64>) -> Session {
        Session {
            tasks: TaskHost::new(Arc::new(move || Snapshot {
                nominal: Nominal { ram_physical_bytes: Some(16 * GIB), cpus_online: Some(8), ..Nominal::default() },
                current: Current { ram_available_bytes: Some(free.load(Ordering::Relaxed)), ..Current::default() },
                notes: vec![],
            })),
            ..Session::default()
        }
    }

    fn job(s: &mut Session, id: u64) -> crate::Job {
        let job = crate::Job { id, label: format!("job {id}"), progress: Default::default(), result: Default::default() };
        s.jobs.push(job.clone());
        job
    }

    fn body(job: &crate::Job, ran: &Arc<AtomicBool>) -> impl FnOnce() + Send + 'static {
        let (res, ran) = (job.result.clone(), ran.clone());
        move || {
            ran.store(true, Ordering::Relaxed);
            *res.lock().unwrap_or_else(|e| e.into_inner()) = Some(Err("done in test".into()));
        }
    }

    fn settle(s: &mut Session, job: &crate::Job) {
        let t0 = web_time::Instant::now();
        while job.result.lock().unwrap().is_none() || !s.background.running.is_empty() {
            assert!(t0.elapsed() < std::time::Duration::from_secs(10));
            pump(s);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn a_job_waits_for_memory_then_runs_and_releases_it() {
        let free = Arc::new(AtomicU64::new(GIB));
        let mut s = session(free.clone());
        let j = job(&mut s, 1);
        let ran = Arc::new(AtomicBool::new(false));
        start(&mut s, 1, Need::background(512, 1), "test-job", body(&j, &ran)).unwrap();
        assert_eq!(s.background.waiting(), 1);
        assert!(j.progress.status.lock().unwrap().starts_with("Waiting: "), "{}", j.progress.status.lock().unwrap());
        pump(&mut s);
        assert!(!ran.load(Ordering::Relaxed), "still no room");
        free.store(12 * GIB, Ordering::Relaxed);
        s.tasks.resample();
        settle(&mut s, &j);
        assert!(ran.load(Ordering::Relaxed));
        assert_eq!((s.background.waiting(), s.tasks.held()), (0, 0));
    }

    #[test]
    fn asking_for_the_job_list_starts_a_waiting_job() {
        let free = Arc::new(AtomicU64::new(GIB));
        let mut s = session(free.clone());
        let j = job(&mut s, 1);
        let ran = Arc::new(AtomicBool::new(false));
        start(&mut s, 1, Need::background(512, 1), "test-job", body(&j, &ran)).unwrap();
        free.store(12 * GIB, Ordering::Relaxed);
        s.tasks.resample();
        // no per-frame loop: only the command a headless client polls with
        let t0 = web_time::Instant::now();
        while j.result.lock().unwrap().is_none() {
            assert!(t0.elapsed() < std::time::Duration::from_secs(10));
            s.execute("jobs.list", serde_json::json!({})).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(ran.load(Ordering::Relaxed));
    }

    #[test]
    fn cancelling_a_waiting_job_ends_it_without_running_it() {
        let mut s = session(Arc::new(AtomicU64::new(GIB)));
        let j = job(&mut s, 1);
        let ran = Arc::new(AtomicBool::new(false));
        start(&mut s, 1, Need::background(512, 1), "test-job", body(&j, &ran)).unwrap();
        j.progress.cancel.store(true, Ordering::Relaxed);
        pump(&mut s);
        assert!(matches!(j.result.lock().unwrap().as_ref(), Some(Err(e)) if e == "cancelled"));
        assert!(!ran.load(Ordering::Relaxed));
        assert_eq!(s.tasks.tasks()[0].state, cfa4_tasks::State::Cancelled);
    }

    #[test]
    fn a_job_that_fits_starts_at_once() {
        let mut s = session(Arc::new(AtomicU64::new(12 * GIB)));
        let j = job(&mut s, 1);
        let ran = Arc::new(AtomicBool::new(false));
        start(&mut s, 1, Need::background(512, 1), "test-job", body(&j, &ran)).unwrap();
        assert_eq!(s.background.waiting(), 0);
        settle(&mut s, &j);
        assert!(ran.load(Ordering::Relaxed));
        assert_eq!(s.tasks.tasks()[0].state, cfa4_tasks::State::Failed, "the body reported an error");
    }
}

/// Test support: a machine with no free memory, for the modules that start jobs.
#[cfg(test)]
pub(crate) mod starved {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use cfa4_tasks::{Current, Nominal, Snapshot};
    use serde_json::{Value, json};

    use crate::Session;
    use crate::task_host::TaskHost;

    const GIB: u64 = 1 << 30;

    fn starve(s: &mut Session) -> Arc<AtomicU64> {
        let free = Arc::new(AtomicU64::new(0));
        let seen = free.clone();
        s.tasks = TaskHost::new(Arc::new(move || Snapshot {
            nominal: Nominal { ram_physical_bytes: Some(64 * GIB), cpus_online: Some(16), ..Nominal::default() },
            current: Current { ram_available_bytes: Some(seen.load(Ordering::Relaxed)), ..Current::default() },
            notes: vec![],
        }));
        free
    }

    /// The job `cmd` just asked for, with its status line and whether it has a result.
    fn state(s: &Session, job: u64) -> (String, bool) {
        let j = s.jobs.iter().find(|j| j.id == job).expect("the job is listed");
        (j.progress.status.lock().unwrap().clone(), j.result.lock().unwrap().is_some())
    }

    fn finish(s: &mut Session, job: u64) -> Value {
        for _ in 0..12_000 {
            s.poll_persistence();
            if state(s, job).1 {
                s.poll_persistence();
                return s.jobs.iter().find(|j| j.id == job).expect("listed").to_json()["result"].clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("job {job} did not finish: {}", state(s, job).0);
    }

    fn ask(s: &mut Session, cmd: &str, params: &Value) -> u64 {
        let r = s.execute(cmd, params.clone()).unwrap_or_else(|e| panic!("{cmd}: {e}"));
        let r = r.get("result").cloned().unwrap_or(r);
        let job = r["job"].as_u64().unwrap_or_else(|| panic!("{cmd}: no job in {r}"));
        let (status, done) = state(s, job);
        assert!(status.starts_with("Waiting: ") && !done, "{cmd} must wait for the queue: {status:?}");
        job
    }

    /// `cmd` waits while the machine is full, can be cancelled while it waits, and runs once
    /// there is room again. Returns the second job's id.
    pub(crate) fn waits_cancels_and_runs(s: &mut Session, cmd: &str, params: Value) -> u64 {
        let free = starve(s);
        let job = ask(s, cmd, &params);
        s.execute("jobs.cancel", json!({"job": job})).unwrap();
        assert_eq!(finish(s, job)["error"], "cancelled", "{cmd}");
        let job = ask(s, cmd, &params);
        free.store(60 * GIB, Ordering::Relaxed);
        s.tasks.resample();
        let result = finish(s, job);
        assert!(result.get("error").is_none_or(Value::is_null), "{cmd}: {result}");
        assert_eq!(s.tasks.held(), 0, "{cmd}: the reservation is released");
        job
    }
}

#[cfg(test)]
mod guard {
    use std::path::Path;

    /// Threads that are not queued jobs of their own, with the number of places per file.
    const ALLOWED: &[(&str, usize)] = &[
        ("ai_runtime.rs", 1),         // a synchronous request to the AI service
        ("autosave.rs", 1),           // saving never waits
        ("background.rs", 1),         // the queue's own start
        ("dcpomatic_export.rs", 2),   // an export queue item (already admitted) and its relay
        ("export_tools.rs", 1),       // an export queue item (already admitted)
        ("media_watch.rs", 1),        // a file watcher
        ("post_export.rs", 1),        // the pipe readers of the command after an admitted export
        ("redline.rs", 1),            // the cancel watcher inside the queued job
        ("stabilizer_analyze.rs", 1), // the cancel watcher inside the queued job
        ("user_luts.rs", 1),          // lists a LUT folder
    ];

    fn scan(dir: &Path, root: &Path, found: &mut Vec<(String, usize)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            if name.ends_with("tests") || name.ends_with("tests.rs") {
                continue;
            }
            if path.is_dir() {
                scan(&path, root, found);
            } else if name.ends_with(".rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                // unit tests sit at the end of a file
                let code = text.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
                let n = ["thread::Builder::new", "thread::spawn(", "thread::scope("].iter().map(|p| code.matches(p).count()).sum::<usize>();
                if n > 0 {
                    found.push((name, n));
                }
            }
        }
    }

    #[test]
    fn no_job_starts_a_thread_around_the_task_queue() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        scan(&root, &root, &mut found);
        found.sort();
        let allowed: Vec<(String, usize)> = ALLOWED.iter().map(|(f, n)| ((*f).to_owned(), *n)).collect();
        assert_eq!(found, allowed, "start heavy work with `crate::background::start` (CFA4-TASK-CONTROL-CENTER-001 T1)");
    }
}
