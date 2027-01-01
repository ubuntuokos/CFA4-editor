//! The lines between the process side and the worker: JSON, one object per line.
//!
//! The handshake lines are the render-contracts `WorkerMessage` (`hello`, `helloAck`, `reject`);
//! the slice lines are [`SliceMessage`] (`sliceRun`, `sliceDone`, `sliceFailed`). Time is
//! `cfa4_time::Tick`, never f64 seconds (R5.10).

use std::io::{self, BufRead, Read};

use cfa4_render_contracts::WorkerMessage;
use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// The longest line either side accepts, in bytes.
pub const MAX_LINE: usize = 64 * 1024;

/// One slice job and its answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum SliceMessage {
    /// Process side to worker: render `[start, end)` of the active sequence into `output`.
    SliceRun(SliceRun),
    /// Worker to process side: the file is complete and has `frames` pictures.
    SliceDone { job: String, frames: u64 },
    /// Worker to process side: the slice was not made. `retryable` says whether a new try can work.
    SliceFailed { job: String, message: String, retryable: bool },
}

/// The job itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceRun {
    pub job: String,
    pub start: Tick,
    pub end: Tick,
    pub output: String,
}

/// A line that cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    /// The line is longer than [`MAX_LINE`].
    TooLong,
    /// The line is not a known message.
    Malformed(String),
    /// The stream ended inside a line.
    Truncated,
    /// Reading failed.
    Io(String),
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProtocolError::TooLong => write!(f, "line longer than {MAX_LINE} bytes"),
            ProtocolError::Malformed(e) => write!(f, "malformed line: {e}"),
            ProtocolError::Truncated => write!(f, "stream ended inside a line"),
            ProtocolError::Io(e) => write!(f, "read failed: {e}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

/// Read one line of at most [`MAX_LINE`] bytes. `Ok(None)` is a clean end of the stream.
pub fn read_line<R: BufRead>(r: &mut R) -> Result<Option<String>, ProtocolError> {
    let mut buf = Vec::new();
    let n = r.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf).map_err(|e: io::Error| ProtocolError::Io(e.to_string()))?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
    } else if buf.len() > MAX_LINE {
        return Err(ProtocolError::TooLong);
    } else {
        return Err(ProtocolError::Truncated);
    }
    if buf.len() > MAX_LINE {
        return Err(ProtocolError::TooLong);
    }
    String::from_utf8(buf).map(Some).map_err(|e| ProtocolError::Malformed(e.to_string()))
}

/// A handshake line.
pub fn parse_worker(line: &str) -> Result<WorkerMessage, ProtocolError> {
    serde_json::from_str(line).map_err(|e| ProtocolError::Malformed(e.to_string()))
}

/// A slice line.
pub fn parse_slice(line: &str) -> Result<SliceMessage, ProtocolError> {
    serde_json::from_str(line).map_err(|e| ProtocolError::Malformed(e.to_string()))
}

/// A message as one line with its newline.
pub fn line<T: Serialize>(m: &T) -> Result<String, ProtocolError> {
    let mut s = serde_json::to_string(m).map_err(|e| ProtocolError::Malformed(e.to_string()))?;
    if s.len() > MAX_LINE {
        return Err(ProtocolError::TooLong);
    }
    s.push('\n');
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_up_to_its_newline_and_the_end_is_clean() {
        let mut r = std::io::Cursor::new(b"abc\r\ndef\n".to_vec());
        assert_eq!(read_line(&mut r), Ok(Some("abc".into())));
        assert_eq!(read_line(&mut r), Ok(Some("def".into())));
        assert_eq!(read_line(&mut r), Ok(None));
    }

    #[test]
    fn a_line_without_a_newline_or_over_the_limit_is_refused() {
        assert_eq!(read_line(&mut std::io::Cursor::new(b"abc".to_vec())), Err(ProtocolError::Truncated));
        let long = vec![b'a'; MAX_LINE + 10];
        assert_eq!(read_line(&mut std::io::Cursor::new(long)), Err(ProtocolError::TooLong));
        let mut exact = vec![b'a'; MAX_LINE];
        exact.push(b'\n');
        assert!(matches!(read_line(&mut std::io::Cursor::new(exact)), Ok(Some(s)) if s.len() == MAX_LINE));
        let mut over = vec![b'a'; MAX_LINE + 1];
        over.push(b'\n');
        assert_eq!(read_line(&mut std::io::Cursor::new(over)), Err(ProtocolError::TooLong));
        assert!(matches!(read_line(&mut std::io::Cursor::new(vec![0xff, 0xfe, b'\n'])), Err(ProtocolError::Malformed(_))));
    }

    #[test]
    fn a_slice_message_round_trips_in_one_line() {
        let m = SliceMessage::SliceRun(SliceRun { job: "j".into(), start: Tick(5), end: Tick(9), output: "/tmp/x".into() });
        let l = line(&m).unwrap();
        assert!(l.ends_with('\n') && l.matches('\n').count() == 1);
        assert_eq!(parse_slice(l.trim_end()), Ok(m));
        assert!(parse_slice("{\"type\":\"sliceDone\",\"job\":1}").is_err());
    }
}
