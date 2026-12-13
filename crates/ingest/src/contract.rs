//! The shared recording contract (LIVE-STUDIO annex X) and the read-only extent view.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// Container a backend writes. MXF is native-backend only (plan 2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Container {
    Mkv,
    Mp4,
    FragmentedMp4,
    Mov,
    Mxf,
}

/// What to record. `target` is the staged file name handed out by File Services.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordJob {
    pub target: String,
    pub container: Container,
    pub video_tracks: u32,
    pub audio_tracks: u32,
    pub start_timecode: Option<Tick>,
}

/// Opaque handle of a running recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RecordHandle(pub u64);

/// Result of a finished recording; `lost` makes metadata loss visible (no silent loss).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordReport {
    pub frames: u64,
    pub dropped: u64,
    pub preserved: Vec<String>,
    pub lost: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    #[error("invalid job: {0}")]
    InvalidJob(String),
    #[error("unknown recording handle")]
    UnknownHandle,
    #[error("source lost")]
    SourceLost,
    #[error("backend: {0}")]
    Backend(String),
}

/// A recording backend (libobs, DeckLink, synthetic).
pub trait Recorder: Send {
    fn start(&mut self, job: &RecordJob) -> Result<RecordHandle, RecordError>;
    fn marker(&mut self, h: RecordHandle, at: Tick, label: &str) -> Result<(), RecordError>;
    fn stop(&mut self, h: RecordHandle) -> Result<RecordReport, RecordError>;
}

/// How much of a growing file is safely readable. Only grows; only up to the durably written
/// (fragment closed and fsynced) boundary. The recorder updates it, the editor only reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtentView {
    available: Tick,
    frames: u64,
}

impl ExtentView {
    pub fn available(&self) -> Tick {
        self.available
    }
    pub fn frames(&self) -> u64 {
        self.frames
    }
    /// True when a read at `t` is inside the durable range; otherwise the caller must return a
    /// controlled "not yet" result, never a fake picture.
    pub fn covers(&self, t: Tick) -> bool {
        t >= Tick::ZERO && t < self.available
    }
    /// Advance the durable boundary. A smaller value is ignored (monotonic).
    pub(crate) fn advance(&mut self, available: Tick, frames: u64) {
        if available > self.available {
            self.available = available;
        }
        if frames > self.frames {
            self.frames = frames;
        }
    }
}

/// The extent as one writer (the recorder) and many readers (the editor) share it. Cloning shares
/// the same boundary. A poisoned lock is not fatal: the value is still a valid boundary.
#[derive(Clone, Debug, Default)]
pub struct SharedExtent(std::sync::Arc<std::sync::Mutex<ExtentView>>);

impl SharedExtent {
    pub fn new() -> Self {
        Self::default()
    }
    /// The boundary now.
    pub fn view(&self) -> ExtentView {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// Advance the durable boundary (monotonic: a smaller value is ignored).
    pub fn publish(&self, available: Tick, frames: u64) {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).advance(available, frames);
    }
}
