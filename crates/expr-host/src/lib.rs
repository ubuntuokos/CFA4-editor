//! Host side of the expression worker (CFA4-VFX-001 VFX-4: the confined worker the `cfa4-expr` README asks for).
//!
//! Expressions are text from a project file, so a hostile project can write one that eats memory or
//! never ends. `cfa4-expr` bounds the work it does with VM instruction budgets; this crate adds the
//! limits only a process boundary can give: an address-space limit (`prlimit --as`), a wall-clock
//! timeout, bounded output, and Landlock and seccomp (the worker confines itself, see
//! `cfa4-expr-worker`). A worker that is missing, crashes, hangs or prints garbage becomes an
//! [`Error`]; nothing here panics on worker output (docs/rules/never-crash.md §0). No `unsafe`.
//!
//! The wall clock only decides whether a worker is killed. It never changes the result of an
//! evaluation that finishes: determinism stays with the instruction budgets of `cfa4-expr`.
//!
//! The worker reads other properties through the same [`Host`] trait as the in-process engine: its
//! reads travel to the caller, who answers from the project.

pub mod wire;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use cfa4_expr::{Evaluation, Value};
use wire::{EvalRequest, FromWorker, ToWorker, WireKeys, WireValue};

/// Environment variable naming the worker executable.
pub const WORKER_ENV: &str = "CFA4_EXPR_WORKER";
/// Where an installed CFA4 keeps the worker.
pub const INSTALLED_WORKER: &str = "/opt/cfa4/bin/cfa4-expr-worker";
/// The longest line read from the worker.
pub const MAX_LINE: u64 = 4 * 1024 * 1024;
/// The most property reads one evaluation may ask of the host.
pub const MAX_READS: usize = 200_000;
/// Default time limit of one evaluation.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// Default address-space limit of the worker (`RLIMIT_AS`, MiB): the JavaScript engine reserves
/// address space it does not use.
pub const DEFAULT_MEMORY_MB: u32 = 2048;
/// The lowest limit [`Worker::with_memory_limit_mb`] accepts (below this the worker cannot start).
pub const MIN_MEMORY_MB: u32 = 256;
/// util-linux `prlimit`, which sets the address-space limit before it executes the worker.
const PRLIMIT: &str = "/usr/bin/prlimit";

/// Why an evaluation failed. Always a value, never a panic.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No worker executable (not built or not installed).
    #[error("the expression worker is not available")]
    Unavailable,
    /// The worker could not be started.
    #[error("cannot start the expression worker: {0}")]
    Spawn(String),
    /// The worker died, closed its output or broke the protocol.
    #[error("the expression worker failed: {0}")]
    WorkerDied(String),
    /// The evaluation ran past its time limit and the worker was killed.
    #[error("the expression worker timed out")]
    Timeout,
    /// The worker printed an over-long line or asked for too many reads, and was killed.
    #[error("the expression worker produced too much output")]
    OutputTooLarge,
    /// The expression itself failed (a message in AE's style): the worker is still usable.
    #[error("{0}")]
    Expression(String),
}

/// A running worker process.
struct Live {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<Result<FromWorker, Error>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// An expression worker: starts the process on first use and reuses it for the next evaluations;
/// after any failure the process is killed and a fresh one starts next time.
pub struct Worker {
    exe: PathBuf,
    mem_mb: u32,
    timeout: Duration,
    unconfined: bool,
    live: Option<Live>,
}

impl Worker {
    /// A worker at `exe`.
    pub fn new(exe: impl Into<PathBuf>) -> Worker {
        Worker { exe: exe.into(), mem_mb: DEFAULT_MEMORY_MB, timeout: DEFAULT_TIMEOUT, unconfined: false, live: None }
    }

    /// The installed worker, or the one named by [`WORKER_ENV`].
    pub fn locate() -> Option<Worker> {
        let p = std::env::var_os(WORKER_ENV).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(INSTALLED_WORKER));
        p.is_file().then(|| Worker::new(p))
    }

    /// Another time limit for one evaluation.
    pub fn with_timeout(mut self, t: Duration) -> Worker {
        self.timeout = t;
        self
    }

    /// Another address-space limit, in MiB (at least [`MIN_MEMORY_MB`]).
    pub fn with_memory_limit_mb(mut self, mb: u32) -> Worker {
        self.mem_mb = mb.max(MIN_MEMORY_MB);
        self
    }

    /// Run the worker without Landlock and seccomp. For tests on machines without them; CFA4 itself
    /// never calls this.
    pub fn without_confinement_for_tests(mut self) -> Worker {
        self.unconfined = true;
        self
    }

    fn start(&self) -> Result<Live, Error> {
        if !self.exe.is_file() {
            return Err(Error::Unavailable);
        }
        let limit = u64::from(self.mem_mb).saturating_mul(1024 * 1024);
        let mut cmd = Command::new(PRLIMIT);
        cmd.arg(format!("--as={limit}")).arg("--").arg(&self.exe);
        if self.unconfined {
            cmd.arg("--unconfined");
        }
        // an emptied environment: no inherited `LD_PRELOAD` or `LD_LIBRARY_PATH`
        cmd.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| Error::Spawn(e.to_string()))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Spawn("no pipes".into()));
        };
        let (tx, lines) = channel();
        // A reader thread turns the blocking pipe into messages the caller can wait on with a timeout.
        std::thread::spawn(move || read_lines(stdout, &tx));
        Ok(Live { child, stdin, lines })
    }

    /// Evaluate `e` in the worker; `e.host` answers its property reads. The in-process
    /// [`cfa4_expr::evaluate`] gives the same result for an expression that succeeds.
    pub fn evaluate(&mut self, e: &Evaluation<'_>) -> Result<Value, Error> {
        if self.live.is_none() {
            self.live = Some(self.start()?);
        }
        let result = match self.live.as_mut() {
            Some(live) => run(live, e, self.timeout),
            None => Err(Error::Unavailable),
        };
        // An expression error leaves the worker fine; every other failure may not.
        if !matches!(result, Ok(_) | Err(Error::Expression(_))) {
            self.live = None;
        }
        result
    }
}

fn read_lines(stdout: ChildStdout, tx: &std::sync::mpsc::Sender<Result<FromWorker, Error>>) {
    let mut r = BufReader::new(stdout);
    loop {
        let mut buf = Vec::new();
        match r.by_ref().take(MAX_LINE + 1).read_until(b'\n', &mut buf) {
            Ok(0) => {
                let _ = tx.send(Err(Error::WorkerDied("the worker closed its output".into())));
                return;
            }
            Ok(n) if n as u64 > MAX_LINE => {
                let _ = tx.send(Err(Error::OutputTooLarge));
                return;
            }
            Ok(_) => {}
            Err(e) => {
                let _ = tx.send(Err(Error::WorkerDied(e.to_string())));
                return;
            }
        }
        let msg = serde_json::from_slice::<FromWorker>(&buf).map_err(|e| Error::WorkerDied(format!("bad answer: {e}")));
        let stop = msg.is_err();
        if tx.send(msg).is_err() || stop {
            return;
        }
    }
}

fn send(live: &mut Live, m: &ToWorker) -> Result<(), Error> {
    let line = serde_json::to_string(m).map_err(|e| Error::WorkerDied(format!("cannot encode the request: {e}")))?;
    writeln!(live.stdin, "{line}").and_then(|()| live.stdin.flush()).map_err(|e| Error::WorkerDied(e.to_string()))
}

fn run(live: &mut Live, e: &Evaluation<'_>, timeout: Duration) -> Result<Value, Error> {
    let req = EvalRequest {
        text: e.text.to_string(),
        tick: e.time.0,
        value: WireValue::from(&e.value),
        property: e.property.to_string(),
        property_uid: e.property_uid,
        layer_index: e.layer_index,
        frame_duration: e.frame_duration,
    };
    send(live, &ToWorker::Eval(Box::new(req)))?;
    let deadline = Instant::now() + timeout;
    let mut reads = 0usize;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let msg = match live.lines.recv_timeout(left) {
            Ok(m) => m?,
            Err(RecvTimeoutError::Timeout) => return Err(Error::Timeout),
            Err(RecvTimeoutError::Disconnected) => return Err(Error::WorkerDied("the worker stopped".into())),
        };
        match msg {
            FromWorker::Done { value } => return Ok(value.into()),
            FromWorker::Error { message } => return Err(Error::Expression(message)),
            FromWorker::KeyInfo { path } => {
                reads += 1;
                if reads > MAX_READS {
                    return Err(Error::OutputTooLarge);
                }
                let keys = e.host.key_info(&path).as_ref().map(WireKeys::from);
                send(live, &ToWorker::Keys { keys })?;
            }
            FromWorker::ValueAt { path, time } => {
                reads += 1;
                if reads > MAX_READS {
                    return Err(Error::OutputTooLarge);
                }
                let value = e.host.value_at(&path, time).as_ref().map(WireValue::from);
                send(live, &ToWorker::Value { value })?;
            }
        }
    }
}
