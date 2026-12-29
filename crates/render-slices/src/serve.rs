//! The worker side: handshake, then slice jobs until the stream ends.

use std::io::{BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};

use cfa4_render_contracts::{CONTRACT_VERSION, WorkerMessage, negotiate};

use crate::protocol::{ProtocolError, SliceMessage, SliceRun, line, parse_slice, parse_worker, read_line};

/// Why the worker stopped before the stream ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServeError {
    /// The first line was not `hello`, or the version is not ours; a `reject` was sent.
    Handshake(String),
    /// A line could not be read or understood.
    Protocol(ProtocolError),
    /// The output could not be written (the process side is gone).
    Write(String),
}

impl std::fmt::Display for ServeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServeError::Handshake(e) => write!(f, "handshake refused: {e}"),
            ServeError::Protocol(e) => write!(f, "{e}"),
            ServeError::Write(e) => write!(f, "write failed: {e}"),
        }
    }
}

impl std::error::Error for ServeError {}

fn send<W: Write, T: serde::Serialize>(w: &mut W, m: &T) -> Result<(), ServeError> {
    let l = line(m).map_err(ServeError::Protocol)?;
    w.write_all(l.as_bytes()).and_then(|()| w.flush()).map_err(|e| ServeError::Write(e.to_string()))
}

/// What a renderer says about a slice it could not make.
pub type RenderResult = Result<u64, (String, bool)>;

/// Serve one process side: answer the handshake, then run every `sliceRun` through `render` (frames
/// on success; message and "can a new try work" on failure). A panic in `render` is a retryable
/// failure of that slice (R2.5). Returns `Ok` at a clean end of the input.
pub fn serve<R: BufRead, W: Write>(mut input: R, mut output: W, render: &mut dyn FnMut(&SliceRun) -> RenderResult) -> Result<(), ServeError> {
    let first = read_line(&mut input).map_err(ServeError::Protocol)?;
    let Some(first) = first else { return Ok(()) };
    match parse_worker(&first) {
        Ok(WorkerMessage::Hello { version, .. }) => match negotiate(CONTRACT_VERSION, version) {
            Ok(agreed) => send(&mut output, &WorkerMessage::HelloAck { version: agreed })?,
            Err(e) => {
                let reason = e.to_string();
                send(&mut output, &WorkerMessage::Reject { reason: reason.clone() })?;
                return Err(ServeError::Handshake(reason));
            }
        },
        Ok(_) | Err(_) => {
            let reason = "the first line must be hello".to_string();
            send(&mut output, &WorkerMessage::Reject { reason: reason.clone() })?;
            return Err(ServeError::Handshake(reason));
        }
    }
    while let Some(l) = read_line(&mut input).map_err(ServeError::Protocol)? {
        let SliceMessage::SliceRun(job) = parse_slice(&l).map_err(ServeError::Protocol)? else {
            return Err(ServeError::Protocol(ProtocolError::Malformed("only sliceRun comes from the process side".into())));
        };
        let answer = if job.end <= job.start {
            SliceMessage::SliceFailed { job: job.job.clone(), message: "empty or reversed time range".into(), retryable: false }
        } else {
            match catch_unwind(AssertUnwindSafe(|| render(&job))) {
                Ok(Ok(frames)) => SliceMessage::SliceDone { job: job.job.clone(), frames },
                Ok(Err((message, retryable))) => SliceMessage::SliceFailed { job: job.job.clone(), message, retryable },
                Err(_) => SliceMessage::SliceFailed { job: job.job.clone(), message: "renderer panicked".into(), retryable: true },
            }
        };
        send(&mut output, &answer)?;
    }
    Ok(())
}
