//! Imported subtitles as transcript lines (CFA4-MEDIA-INTELLIGENCE-001 F1).
//!
//! A subtitle file next to a film (SRT, WebVTT, TTML, SCC…) is text a person or a broadcaster
//! wrote, so its lines enter the `mi` schema as `SOURCE_DERIVED`, not as machine output. The
//! parsing is `cfa4-captions` (it already survives hostile files); this module only turns its
//! cues into [`TranscriptLine`]s (exact `Tick` ranges, markup removed so the word search does not
//! find `font` or `i`) and writes them to a `building` generation through [`MiText`].
//!
//! The file is untrusted: an unknown format, a cue with an impossible time range or a cue with no
//! text left after the markup is removed is skipped and counted, never a panic.

use cfa4_captions::{Cue, Format};
use cfa4_mi::{Provenance, TimeAnchor};

use crate::mi_text::{MiText, TranscriptLine};
use crate::{Store, StoreError};

/// A subtitle file larger than this is refused (a feature film's SRT is well under 1 MiB).
pub const MAX_SUBTITLE_BYTES: usize = 32 * 1024 * 1024;
/// Lines go to the database in batches of this size.
const BATCH: usize = 1_000;

/// What the importer made of one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtitleLines {
    pub lines: Vec<TranscriptLine>,
    /// Cues that did not become a line (no text, impossible range).
    pub skipped: usize,
}

/// Remove `<…>` and `{…}` markup and collapse white space. A `<` that is never closed stays.
fn plain_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut close: Option<char> = None;
    let mut pending = String::new();
    for c in raw.chars() {
        match close {
            Some(end) => {
                pending.push(c);
                if c == end {
                    close = None;
                    pending.clear();
                    out.push(' ');
                }
            }
            None => match c {
                '<' => {
                    close = Some('>');
                    pending.push(c);
                }
                '{' => {
                    close = Some('}');
                    pending.push(c);
                }
                _ => out.push(c),
            },
        }
    }
    out.push_str(&pending);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn line_of(cue: &Cue, lang: Option<&str>) -> Option<TranscriptLine> {
    let text = plain_text(&cue.text);
    if text.is_empty() {
        return None;
    }
    let anchor = TimeAnchor::new(cue.start, cue.end).ok()?;
    Some(TranscriptLine { anchor, text, lang: lang.map(str::to_owned), speaker: None, provenance: Provenance::SourceDerived })
}

/// Parse `bytes` (format from the content, `ext` as a hint) into transcript lines.
pub fn lines_from_subtitles(bytes: &[u8], ext: Option<&str>, lang: Option<&str>) -> Result<SubtitleLines, StoreError> {
    let bad = |detail: String| StoreError::Query { detail };
    if bytes.len() > MAX_SUBTITLE_BYTES {
        return Err(bad("the subtitle file is too large".into()));
    }
    let format: Format = cfa4_captions::detect(bytes, ext).ok_or_else(|| bad("not a known subtitle format".into()))?;
    let mut doc = cfa4_captions::parse(bytes, format).map_err(|e| bad(format!("subtitle file: {e}")))?;
    doc.normalize();
    let total = doc.cues.len();
    let lines: Vec<TranscriptLine> = doc.cues.iter().filter_map(|c| line_of(c, lang)).collect();
    Ok(SubtitleLines { skipped: total - lines.len(), lines })
}

/// Write the subtitle lines of `bytes` to the `building` generation; returns the lines written.
pub async fn import_subtitles(
    store: &Store,
    asset_id: &str,
    generation: u64,
    bytes: &[u8],
    ext: Option<&str>,
    lang: Option<&str>,
) -> Result<usize, StoreError> {
    let parsed = lines_from_subtitles(bytes, ext, lang)?;
    let text = MiText::new(store.clone());
    let mut written = 0;
    for batch in parsed.lines.chunks(BATCH) {
        written += text.put_transcript(asset_id, generation, batch).await?;
    }
    Ok(written)
}

#[cfg(test)]
mod tests;
