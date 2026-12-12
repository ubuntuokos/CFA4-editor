//! The second opinion (plan `MEDIA-QC-FFMPEG-KERESZTELLENORZES`, section X1).
//!
//! QC measures with CFA4's own demuxers and decoders. A file both of them misread the same way
//! passes every own check, so a *second, independent* engine reads the file too and the two
//! readings are compared (`crosscheck.*`). This crate (layer L3) knows no particular engine: it
//! defines the [`CrossCheck`] trait and a registration point; the media backend crate (L5, see
//! ADR 0005) implements the trait and the application registers it at start-up, like the media
//! fallback. QC and the engine never name FFmpeg.
//!
//! The second engine only *reads*: it reports what it found ([`ForeignFacts`]); the verdicts come
//! from this crate. The loudness it reports is the CFA4 meter run on the samples the second
//! engine decoded, so a difference between the two numbers is a difference between the decoders.
//!
//! Never a false PASS: no engine, a refused or failing engine, a cancelled run or a file the
//! engine cannot open leave the results NOT_RUN (or, for a file only it cannot open, a finding).

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use cfa4_media::SharedReader;

/// Kind of a stream the second engine found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForeignKind {
    Video,
    Audio,
    Subtitle,
    Other,
}

/// One stream as the second engine reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignStream {
    pub kind: ForeignKind,
    /// The engine's own codec name (`h264`, `aac`, …); compared through [`same_codec`].
    pub codec: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
}

/// What the second engine found in a file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ForeignFacts {
    /// Streams in file order.
    pub streams: Vec<ForeignStream>,
    pub duration_ms: Option<f64>,
    /// Pictures the second engine decoded from the first video stream.
    pub video_frames: Option<u64>,
    /// Integrated loudness (LUFS) of the first audio stream decoded by the second engine and
    /// measured with CFA4's own meter; −∞ when nothing passed the gate.
    pub integrated_lufs: Option<f64>,
}

/// A second, independent reader of media files.
pub trait CrossCheck: Send + Sync + std::fmt::Debug {
    /// What the report shows as the tool version (`tools.ffmpeg`).
    fn version(&self) -> String;
    /// Why this engine cannot be used right now (switched off, refused build): every `crosscheck.*`
    /// result is then NOT_RUN with this text, and the file is not read. `None`: ready.
    fn unavailable(&self) -> Option<String> {
        None
    }
    /// Read the file. `path` is the path the report shows (an engine that opens files by path
    /// uses it; `reader` is the same file for engines that read from memory). `Err` is why this
    /// engine could not read the file at all; the run then reports that, never a PASS.
    fn analyse(&self, path: &str, reader: SharedReader, cancel: &AtomicBool) -> Result<ForeignFacts, String>;
}

static REGISTERED: Mutex<Option<Arc<dyn CrossCheck>>> = Mutex::new(None);

/// Register the second engine (the applications call this once at start-up, next to the media
/// backend registration). A later call replaces the earlier one.
pub fn register(engine: Arc<dyn CrossCheck>) {
    *REGISTERED.lock().unwrap_or_else(PoisonError::into_inner) = Some(engine);
}

/// The registered second engine, if any.
pub fn registered() -> Option<Arc<dyn CrossCheck>> {
    REGISTERED.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// What the evaluation knows about the second engine in this run.
#[derive(Debug, Clone, PartialEq)]
pub enum Foreign {
    /// No second reading: the reason is the NOT_RUN text of every `crosscheck.*` result.
    Absent(String),
    /// The engine could not read the file: a finding for `crosscheck.streams`, NOT_RUN for the rest.
    Unreadable {
        version: String,
        error: String,
    },
    Facts {
        version: String,
        facts: ForeignFacts,
    },
}

impl Foreign {
    /// The reason used when nothing was configured.
    pub const NOT_CONFIGURED: &'static str = "no second media engine is registered in this build (see ADR 0005)";

    pub fn none() -> Foreign {
        Foreign::Absent(Self::NOT_CONFIGURED.into())
    }
}

/// Canonical form of a codec name, so `H.264`, `avc1` and `h264` compare equal. Unknown names are
/// compared as written (letters and digits, lower case); a difference then is reported.
pub fn canonical_codec(name: &str) -> String {
    // `H.264 (High)`: the profile in brackets is no part of the codec
    let base = name.split('(').next().unwrap_or(name);
    let s: String = base.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    let canon = match s.as_str() {
        "h264" | "avc" | "avc1" | "avc3" | "mpeg4avc" | "mpeg4part10" => "h264",
        "h265" | "hevc" | "hvc1" | "hev1" => "hevc",
        "av1" | "av01" => "av1",
        "aac" | "aaclc" | "mp4a" | "mpeg4aac" | "aachc" => "aac",
        "mp3" | "mpa" | "mpeg1layer3" | "mpegaudio" | "mpeg1audio" => "mp3",
        "ac3" | "a52" => "ac3",
        "eac3" | "ec3" => "eac3",
        "mpeg2video" | "mpeg2" | "mp2v" => "mpeg2",
        "mpeg4" | "mp4v" | "mpeg4part2" | "mpeg4asp" => "mpeg4",
        "prores" | "apch" | "apcn" | "apcs" | "apco" | "ap4h" | "ap4x" => "prores",
        "dnxhd" | "dnxhr" | "dnx" => "dnxhd",
        "vorbis" => "vorbis",
        other if other.starts_with("pcm") || other.starts_with("lpcm") || matches!(other, "sowt" | "twos" | "in24" | "in32" | "fl32" | "fl64" | "raw") => "pcm",
        other => other,
    };
    canon.to_string()
}

/// Whether two engines mean the same codec.
pub fn same_codec(a: &str, b: &str) -> bool {
    canonical_codec(a) == canonical_codec(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_names_map_across_engines() {
        assert!(same_codec("H.264", "h264"));
        assert!(same_codec("H.264 (High)", "h264"));
        assert!(same_codec("avc1", "H.264"));
        assert!(same_codec("HEVC", "hvc1"));
        assert!(same_codec("AAC-LC", "aac"));
        assert!(same_codec("pcm_s16le", "PCM"));
        assert!(!same_codec("H.264", "hevc"));
        assert!(!same_codec("aac", "mp3"));
    }

    #[test]
    fn registration_replaces() {
        #[derive(Debug)]
        struct E(&'static str);
        impl CrossCheck for E {
            fn version(&self) -> String {
                self.0.into()
            }
            fn analyse(&self, _: &str, _: SharedReader, _: &AtomicBool) -> Result<ForeignFacts, String> {
                Ok(ForeignFacts::default())
            }
        }
        register(Arc::new(E("a")));
        register(Arc::new(E("b")));
        assert_eq!(registered().map(|e| e.version()).as_deref(), Some("b"));
    }
}
