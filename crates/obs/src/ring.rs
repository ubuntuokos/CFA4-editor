//! The frame ring lives in `cfa4-io-core` (CFA4-DECKLINK-READY-001 V2.1); this module re-exports
//! it, so `cfa4_obs::ring` is unchanged for the host, the engine and the tests, and adds the one
//! function that knows the studio's [`VideoSettings`].

use crate::{Result, VideoSettings};
use std::path::{Path, PathBuf};

pub use cfa4_io_core::frame::bgra_to_rgba;
pub use cfa4_io_core::ring::{
    Extras, FLAG_BOTTOM_FIELD_FIRST, FLAG_INTERLACED, HEADER, MAGIC, MAX_FILE, RingError, RingFrame, RingReader, RingWriter, SLOT_HEADER, SLOTS, VERSION,
    create_chunks, create_format, create_sized, default_dir, remove,
};

/// The sound of a feed: signed 32-bit stereo at this rate…
pub const SOUND_RATE: u32 = 48_000;
/// …in chunks of this many sample frames (20 ms).
pub const SOUND_CHUNK: usize = 960;
const SOUND_SLOTS: u32 = 16;

/// Creates a ring for the sound of a playing file (S3) in `dir`.
pub fn create_sound(dir: &Path) -> Result<PathBuf> {
    Ok(create_chunks(dir, (SOUND_CHUNK * 2 * 4) as u64, SOUND_SLOTS)?)
}

/// Creates a ring for the studio's program frames (BGRA, no sound) in `dir`: a new private file,
/// never reused. Returns its path; the caller removes the file when done ([`remove`]).
pub fn create(dir: &Path, video: &VideoSettings) -> Result<PathBuf> {
    video.validate()?;
    Ok(create_sized(dir, video.width, video.height)?)
}
