//! DECKLINK-001 F3.4.4: the AFD of a recorded clip as read-only clip metadata.
//!
//! A DeckLink recording leaves `<media>.afd.json` beside the media file (`cfa4-afd-track/1`,
//! written by `cfa4-ingest-capture`). Importing the media reads that side file and stores the
//! short, language-independent summary (`10 · 16:9`, `10/8/10 · 16:9`) under the clip metadata key
//! [`AFD_KEY`]. The field is read-only (`project_panel::READONLY_KEYS`): the Metadata panel lists
//! it as not editable and `metadata.set` refuses it. A clip without a side file, or with one that
//! carries no packet, gets no field; old projects are unchanged. The picture is never altered by
//! the AFD (DECKLINK-001 12.4).

use crate::Session;

/// The clip metadata key of the AFD summary.
pub const AFD_KEY: &str = "AFD";

/// The side file of a media file: the same name with the extension `afd.json` (the rule of the
/// recorder, `cfa4-ingest-capture`).
pub fn side_file(media: &str) -> std::path::PathBuf {
    std::path::Path::new(media).with_extension("afd.json")
}

/// The AFD summary of `media`'s side file. `None` when there is no side file, it cannot be read
/// (missing, too large, wrong schema, damaged), or no frame carried an AFD packet. Never panics:
/// the file is hostile input (R2.4).
pub fn summary_for(s: &Session, media: &str) -> Option<String> {
    let path = side_file(media);
    let bytes = s.services.read_file_bounded(&path.to_string_lossy(), cfa4_afd::track::MAX_JSON_BYTES as u64).ok()?;
    let (track, _rate) = cfa4_afd::AfdTrack::from_json(&bytes).ok()?;
    let summary = track.summary();
    (!summary.is_empty()).then_some(summary)
}
