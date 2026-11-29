//! The second opinion: another decoding engine (FFmpeg, through `cfa4-ffmpeg`) reads the same
//! file, and QC compares its facts with its own.
//!
//! `cfa4-qc` (L3) knows no engine by name: it defines the [`CrossCheck`] trait and a registration
//! point, and an upper layer (`cfa4-ffmpeg`, L5) implements and registers it, the way the media
//! fallback is registered (ADR 0005). No engine registered, or one that cannot read the file,
//! means the `crosscheck.*` checks report NOT_RUN with the reason: never PASS.
//!
//! What the engine reports is raw facts; the judging (bounds, verdict) is the profile's, as for
//! every other check.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};

/// What a stream of the second engine is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefStreamKind {
    Video { width: u32, height: u32 },
    Audio { channels: u32, sample_rate: u32 },
    Subtitle,
    Other,
}

/// One stream the second engine found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefStream {
    pub kind: RefStreamKind,
    /// The engine's codec name (`h264`, `aac`…).
    pub codec: String,
}

/// What the second engine says about a file.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceFacts {
    /// Engine and version for the report (`FFmpeg 9.1`).
    pub version: String,
    pub streams: Vec<RefStream>,
    pub duration_ms: Option<f64>,
    /// Pictures the engine decoded (`None` when it did not decode).
    pub video_frames: Option<u64>,
    /// Integrated loudness (LUFS) of the engine's decoded first audio stream, measured with
    /// CFA4's own meter, so the difference is the decoders' (`None` when not decoded).
    pub audio_lufs: Option<f64>,
}

/// A second decoding engine.
pub trait CrossCheck: Send + Sync + std::fmt::Debug {
    /// Read `path`. `decode`: also decode (frames, loudness); off: only what the file says.
    /// `Err` is the reason the engine could not (not compiled in, switched off, refused the file).
    fn analyse(&self, path: &Path, decode: bool, cancel: &AtomicBool) -> Result<ReferenceFacts, String>;
}

/// The cross-check result in [`crate::inspect::Facts`].
#[derive(Debug, Clone, PartialEq)]
pub enum Crosscheck {
    /// No second opinion, and why.
    Unavailable(String),
    Done(ReferenceFacts),
}

impl Default for Crosscheck {
    fn default() -> Self {
        Crosscheck::Unavailable(NONE_REGISTERED.into())
    }
}

pub(crate) const NONE_REGISTERED: &str = "no second decoding engine is registered (FFmpeg: not compiled in or not registered)";

static REGISTERED: RwLock<Option<Arc<dyn CrossCheck>>> = RwLock::new(None);

/// Register the engine QC uses for the `crosscheck.*` checks (replaces an earlier one).
pub fn register(engine: Arc<dyn CrossCheck>) {
    if let Ok(mut slot) = REGISTERED.write() {
        *slot = Some(engine);
    }
}

/// Remove the registered engine.
pub fn unregister() {
    if let Ok(mut slot) = REGISTERED.write() {
        *slot = None;
    }
}

/// The registered engine.
pub fn registered() -> Option<Arc<dyn CrossCheck>> {
    REGISTERED.read().ok().and_then(|slot| slot.clone())
}

/// Ask the engine (the caller's, else the registered one) about `path`.
pub(crate) fn run(engine: Option<Arc<dyn CrossCheck>>, path: Option<&Path>, decode: bool, cancel: &AtomicBool) -> Crosscheck {
    let Some(engine) = engine.or_else(registered) else { return Crosscheck::default() };
    let Some(path) = path else { return Crosscheck::Unavailable("the file has no path on disk for the second engine".into()) };
    let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.analyse(path, decode, cancel)));
    match asked {
        Ok(Ok(f)) => Crosscheck::Done(f),
        Ok(Err(reason)) => Crosscheck::Unavailable(reason),
        Err(_) => Crosscheck::Unavailable("the second engine crashed on this file".into()),
    }
}

/// A codec name reduced to a family both engines' names map to; `None` when not known, so two
/// unlike spellings of an unknown codec are not reported as a mismatch.
pub fn codec_family(name: &str) -> Option<&'static str> {
    let n: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    const TABLE: &[(&str, &str)] = &[
        ("h264", "h264"),
        ("avc", "h264"),
        ("h265", "hevc"),
        ("hevc", "hevc"),
        ("av1", "av1"),
        ("vp9", "vp9"),
        ("vp8", "vp8"),
        ("mpeg2", "mpeg2"),
        ("prores", "prores"),
        ("dnxh", "dnxhd"),
        ("dnx", "dnxhd"),
        ("aac", "aac"),
        ("ac3", "ac3"),
        ("opus", "opus"),
        ("flac", "flac"),
        ("vorbis", "vorbis"),
        ("pcm", "pcm"),
    ];
    TABLE.iter().find(|(k, _)| n.contains(k)).map(|(_, f)| *f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_names_map_to_families() {
        assert_eq!(codec_family("H.264"), codec_family("h264"));
        assert_eq!(codec_family("AAC-LC"), Some("aac"));
        assert_eq!(codec_family("mpeg2video"), codec_family("MPEG-2"));
        assert_eq!(codec_family("pcm_s16le"), Some("pcm"));
        assert_eq!(codec_family("something-new"), None);
        assert_ne!(codec_family("h264"), codec_family("hevc"));
    }
}
