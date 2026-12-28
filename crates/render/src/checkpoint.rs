//! Resume checkpoint with a corruption check (F3-3 of CFA4-RENDER-INTEGRATION-PLAN-001).
//!
//! A long render saves a [`Checkpoint`] now and then: which graph and settings it renders, how
//! many frames are finished, how many bytes of output they took. After a crash or a stop the
//! next run asks [`resume_decision`] where to continue. The rule is deliberately strict:
//!
//! * the file must decode, with a valid BLAKE3 checksum over everything before it;
//! * the render graph root hash ([`crate::graph::GraphHash`]) and the settings hash must equal
//!   the current ones, so an edited project or changed export settings never continue from stale
//!   frames;
//! * the numbers must make sense for the current job (frames done within the frame count).
//!
//! Anything else means "start from the beginning" ([`Resume::Restart`]); a damaged checkpoint is
//! never an error that stops the render and never a reason to trust it. Writes are atomic
//! (temp file, `fsync`, rename), so a SIGKILL in the middle leaves the previous checkpoint
//! intact, or none.
//!
//! The checkpoint does not verify the partial output file itself; the caller compares
//! `output_bytes` with the real file length before continuing, and restarts on a mismatch.
//! Like [`crate::graph`] and [`crate::scheduler`], it is not connected to the renderer yet.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::graph::GraphHash;

const MAGIC: &[u8] = b"CFA4CKPT1\n";
/// Checkpoint format version inside the payload.
pub const VERSION: u32 = 1;
/// A real checkpoint is a few hundred bytes; anything bigger is refused unread.
pub const MAX_BYTES: u64 = 64 * 1024;

/// What a render needs to continue after an interruption.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub version: u32,
    /// Root hash of the render graph that produced the finished frames.
    pub graph_root: GraphHash,
    /// Hash of the export settings (codec, size, frame rate, colour, audio layout).
    pub settings: GraphHash,
    /// Total frames of the job.
    pub frame_count: u64,
    /// Frames finished and flushed; the next frame to render has this index.
    pub frames_done: u64,
    /// Bytes of output those frames occupy.
    pub output_bytes: u64,
}

impl Checkpoint {
    pub fn new(graph_root: GraphHash, settings: GraphHash, frame_count: u64, frames_done: u64, output_bytes: u64) -> Self {
        Checkpoint { version: VERSION, graph_root, settings, frame_count, frames_done, output_bytes }
    }
}

/// Why a checkpoint could not be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckpointError {
    Io(String),
    TooLarge,
    BadMagic,
    Truncated,
    ChecksumMismatch,
    Malformed(String),
    UnsupportedVersion(u32),
}

impl fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckpointError::Io(e) => write!(f, "checkpoint I/O error: {e}"),
            CheckpointError::TooLarge => write!(f, "checkpoint file is too large"),
            CheckpointError::BadMagic => write!(f, "not a checkpoint file"),
            CheckpointError::Truncated => write!(f, "checkpoint file is cut short"),
            CheckpointError::ChecksumMismatch => write!(f, "checkpoint checksum does not match"),
            CheckpointError::Malformed(e) => write!(f, "checkpoint content is invalid: {e}"),
            CheckpointError::UnsupportedVersion(v) => write!(f, "unsupported checkpoint version {v}"),
        }
    }
}

impl std::error::Error for CheckpointError {}

/// File bytes: magic, JSON payload, newline, 64 hex characters of BLAKE3 over all before them.
pub fn encode(cp: &Checkpoint) -> Result<Vec<u8>, CheckpointError> {
    let payload = serde_json::to_vec(cp).map_err(|e| CheckpointError::Malformed(e.to_string()))?;
    let mut out = Vec::with_capacity(MAGIC.len() + payload.len() + 66);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&payload);
    out.push(b'\n');
    let sum = blake3::hash(&out);
    out.extend_from_slice(sum.to_hex().as_bytes());
    Ok(out)
}

/// The inverse of [`encode`]. Every damaged input is an error, never a panic.
pub fn decode(bytes: &[u8]) -> Result<Checkpoint, CheckpointError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(CheckpointError::TooLarge);
    }
    if !bytes.starts_with(MAGIC) {
        return Err(if bytes.len() < MAGIC.len() && MAGIC.starts_with(bytes) { CheckpointError::Truncated } else { CheckpointError::BadMagic });
    }
    // payload, newline, 64 hex characters
    let Some(body_len) = bytes.len().checked_sub(64) else { return Err(CheckpointError::Truncated) };
    if body_len <= MAGIC.len() {
        return Err(CheckpointError::Truncated);
    }
    let (body, hex) = bytes.split_at(body_len);
    if body.last() != Some(&b'\n') {
        return Err(CheckpointError::Truncated);
    }
    if blake3::hash(body).to_hex().as_bytes() != hex {
        return Err(CheckpointError::ChecksumMismatch);
    }
    let payload = body.get(MAGIC.len()..body.len() - 1).ok_or(CheckpointError::Truncated)?;
    let cp: Checkpoint = serde_json::from_slice(payload).map_err(|e| CheckpointError::Malformed(e.to_string()))?;
    if cp.version != VERSION {
        return Err(CheckpointError::UnsupportedVersion(cp.version));
    }
    if cp.frames_done > cp.frame_count {
        return Err(CheckpointError::Malformed("frames_done is larger than frame_count".into()));
    }
    Ok(cp)
}

/// Write atomically: a temp file next to `path`, `fsync`, rename, then `fsync` of the directory.
pub fn save(path: &Path, cp: &Checkpoint) -> Result<(), CheckpointError> {
    let bytes = encode(cp)?;
    let io = |e: io::Error| CheckpointError::Io(e.to_string());
    let tmp = tmp_path(path);
    let result = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            // Best effort: not every file system lets a directory be synced.
            let _ = File::open(dir).and_then(|d| d.sync_all());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(io)
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

/// Read a checkpoint. A missing file is `Ok(None)`; a damaged one is an error.
pub fn load(path: &Path) -> Result<Option<Checkpoint>, CheckpointError> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(CheckpointError::Io(e.to_string())),
    };
    if meta.len() > MAX_BYTES {
        return Err(CheckpointError::TooLarge);
    }
    let bytes = fs::read(path).map_err(|e| CheckpointError::Io(e.to_string()))?;
    decode(&bytes).map(Some)
}

/// Why a render starts from the beginning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestartReason {
    NoCheckpoint,
    Corrupt(CheckpointError),
    GraphChanged,
    SettingsChanged,
    FrameCountChanged,
    /// Nothing usable was finished yet.
    NothingDone,
}

/// Where the next run starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resume {
    /// Continue at this frame index; `output_bytes` is what the partial output must measure.
    From {
        frame: u64,
        output_bytes: u64,
    },
    Restart(RestartReason),
    /// Every frame was finished already; only finishing the file is left.
    Complete {
        output_bytes: u64,
    },
}

/// Decide from a loaded checkpoint and the current job. Never fails: when in doubt, restart.
pub fn resume_decision(loaded: Result<Option<Checkpoint>, CheckpointError>, graph_root: GraphHash, settings: GraphHash, frame_count: u64) -> Resume {
    let cp = match loaded {
        Ok(Some(cp)) => cp,
        Ok(None) => return Resume::Restart(RestartReason::NoCheckpoint),
        Err(e) => return Resume::Restart(RestartReason::Corrupt(e)),
    };
    if cp.graph_root != graph_root {
        return Resume::Restart(RestartReason::GraphChanged);
    }
    if cp.settings != settings {
        return Resume::Restart(RestartReason::SettingsChanged);
    }
    if cp.frame_count != frame_count || cp.frames_done > frame_count {
        return Resume::Restart(RestartReason::FrameCountChanged);
    }
    if cp.frames_done == 0 {
        return Resume::Restart(RestartReason::NothingDone);
    }
    if cp.frames_done == frame_count {
        return Resume::Complete { output_bytes: cp.output_bytes };
    }
    Resume::From { frame: cp.frames_done, output_bytes: cp.output_bytes }
}

#[cfg(test)]
#[path = "checkpoint_tests.rs"]
mod tests;
