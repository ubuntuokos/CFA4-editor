//! MP3 writing is not CFA4's own code: a backend registers it here (`cfa4-ffmpeg`, libmp3lame).
//! Without one MP3 is not offered; WAV and FLAC are always there.

use std::path::Path;
use std::sync::OnceLock;

/// A backend that writes MP3 files.
#[derive(Clone, Copy, Debug)]
pub struct Mp3Writer {
    /// Whether it can write now (compiled in, switched on, the encoder is there).
    pub available: fn() -> bool,
    /// Writes interleaved samples (1 or 2 channels; 32, 44.1 or 48 kHz) at a constant bit rate in
    /// kbit/s to the path, which ends in `.mp3`.
    pub write: fn(&[f32], u16, u32, u32, &Path) -> Result<(), String>,
}

static WRITER: OnceLock<Mp3Writer> = OnceLock::new();

/// Registers the MP3 backend; the first registration wins.
pub fn register_mp3_writer(writer: Mp3Writer) {
    let _ = WRITER.set(writer);
}

/// The MP3 backend, when one is registered and can write.
pub fn mp3_writer() -> Option<Mp3Writer> {
    WRITER.get().copied().filter(|w| (w.available)())
}
