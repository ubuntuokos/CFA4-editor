//! Caps on a catalogue folder (R2.4: every number from a file is hostile).

/// The `sfx.json` manifest.
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
/// Entries in one catalogue.
pub const MAX_ENTRIES: usize = 5000;
/// One sound file.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Tags on one entry, and the length of a tag, a name, a source.
pub const MAX_TAGS: usize = 24;
pub const MAX_TEXT: usize = 300;
/// Results of one search.
pub const MAX_RESULTS: usize = 200;
/// Allowed file extensions (lower case).
pub const AUDIO_EXTENSIONS: &[&str] = &["wav", "flac", "ogg", "opus", "mp3", "m4a", "aif", "aiff"];
