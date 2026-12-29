//! The process side: one worker process per slice attempt.

use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use cfa4_render_contracts::{CONTRACT_VERSION, WorkerKind, WorkerMessage, negotiate};
use cfa4_tasks::{SliceJob, SliceOutput, SliceWorker, WorkerFailure};
use cfa4_time::Tick;

use crate::protocol::{SliceMessage, SliceRun, line, parse_slice, parse_worker, read_line};

/// The time range one slice covers in the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliceRange {
    pub start: Tick,
    pub end: Tick,
}

/// Runs each slice in its own worker process.
#[derive(Clone, Debug)]
pub struct ProcessWorker {
    /// Absolute path of the worker program (no shell, no `PATH` search).
    pub program: PathBuf,
    /// Separate arguments, passed as they are.
    pub args: Vec<String>,
    /// Where the slice files go.
    pub output_dir: PathBuf,
    /// File extension of a slice file, without the dot.
    pub extension: String,
    /// The time range of each slice, by `SliceJob::index`.
    pub ranges: Vec<SliceRange>,
    /// The longest one attempt may take, handshake included.
    pub timeout: Duration,
}

/// Kills and waits for the child however the attempt ends.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

enum Event {
    Line(String),
    End,
    Bad(String),
}

impl ProcessWorker {
    fn spawn(&self) -> Result<Guard, WorkerFailure> {
        if !self.program.is_absolute() {
            return Err(WorkerFailure::Fatal("the worker program must be an absolute path".into()));
        }
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args).env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(path) = std::env::var_os("PATH") {
            cmd.env("PATH", path);
        }
        cmd.spawn().map(Guard).map_err(|e| WorkerFailure::Retryable(format!("cannot start the worker: {e}")))
    }
}

fn wait_for(rx: &mpsc::Receiver<Event>, deadline: Instant, cancel: &AtomicBool) -> Result<Event, WorkerFailure> {
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(WorkerFailure::Retryable("cancelled".into()));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(WorkerFailure::Retryable("the worker did not answer in time".into()));
        }
        match rx.recv_timeout((deadline - now).min(Duration::from_millis(50))) {
            Ok(e) => return Ok(e),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(Event::End),
        }
    }
}

impl SliceWorker for ProcessWorker {
    fn run(&self, job: &SliceJob, attempt: u32, cancel: &AtomicBool) -> Result<SliceOutput, WorkerFailure> {
        let range = self.ranges.get(job.index as usize).ok_or_else(|| WorkerFailure::Fatal(format!("no time range for slice {}", job.index)))?;
        let path = self.output_dir.join(format!("slice-{:05}.{}", job.index, self.extension));
        let id = format!("slice-{}-{attempt}", job.index);
        let deadline = Instant::now() + self.timeout;

        let mut child = self.spawn()?;
        let mut stdin = child.0.stdin.take().ok_or_else(|| WorkerFailure::Retryable("no stdin".into()))?;
        let stdout = child.0.stdout.take().ok_or_else(|| WorkerFailure::Retryable("no stdout".into()))?;
        let (tx, rx) = mpsc::channel();
        // The reader ends when the process dies (its stdout closes) or the receiver is gone.
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            loop {
                let ev = match read_line(&mut r) {
                    Ok(Some(l)) => Event::Line(l),
                    Ok(None) => Event::End,
                    Err(e) => Event::Bad(e.to_string()),
                };
                let last = !matches!(ev, Event::Line(_));
                if tx.send(ev).is_err() || last {
                    return;
                }
            }
        });

        let send = |stdin: &mut std::process::ChildStdin, l: String| {
            stdin.write_all(l.as_bytes()).and_then(|()| stdin.flush()).map_err(|e| WorkerFailure::Retryable(format!("the worker is gone: {e}")))
        };

        let hello =
            line(&WorkerMessage::Hello { version: CONTRACT_VERSION, kind: WorkerKind::RenderWorker }).map_err(|e| WorkerFailure::Fatal(e.to_string()))?;
        send(&mut stdin, hello)?;
        match wait_for(&rx, deadline, cancel)? {
            Event::Line(l) => match parse_worker(&l) {
                Ok(WorkerMessage::HelloAck { version }) => {
                    negotiate(CONTRACT_VERSION, version).map_err(|e| WorkerFailure::Fatal(e.to_string()))?;
                }
                Ok(WorkerMessage::Reject { reason }) => return Err(WorkerFailure::Fatal(format!("the worker refused the handshake: {reason}"))),
                Ok(_) | Err(_) => return Err(WorkerFailure::Retryable("the worker answered the handshake with something else".into())),
            },
            Event::End => return Err(WorkerFailure::Retryable("the worker ended before the handshake".into())),
            Event::Bad(e) => return Err(WorkerFailure::Retryable(format!("bad handshake line: {e}"))),
        }

        let run = SliceRun { job: id.clone(), start: range.start, end: range.end, output: path.to_string_lossy().into_owned() };
        send(&mut stdin, line(&SliceMessage::SliceRun(run)).map_err(|e| WorkerFailure::Fatal(e.to_string()))?)?;
        loop {
            match wait_for(&rx, deadline, cancel)? {
                Event::Line(l) => match parse_slice(&l) {
                    Ok(SliceMessage::SliceDone { job: j, frames }) if j == id => return Ok(SliceOutput { path, frames }),
                    Ok(SliceMessage::SliceFailed { job: j, message, retryable }) if j == id => {
                        return Err(if retryable { WorkerFailure::Retryable(message) } else { WorkerFailure::Fatal(message) });
                    }
                    // A line for another job, or one that is not an answer, is noise: ignore it.
                    Ok(_) => log::debug!("render-slices: ignored a line for another job"),
                    Err(e) => return Err(WorkerFailure::Retryable(format!("bad answer: {e}"))),
                },
                Event::End => return Err(WorkerFailure::Retryable("the worker ended without answering".into())),
                Event::Bad(e) => return Err(WorkerFailure::Retryable(format!("bad answer line: {e}"))),
            }
        }
    }
}
