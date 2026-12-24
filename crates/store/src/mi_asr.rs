//! Recognised speech as transcript lines (CFA4-MEDIA-INTELLIGENCE-001 F2).
//!
//! The grouping of words into single-language, single-speaker lines is `cfa4_mi::asr` (pure
//! logic); this module writes the lines to a `building` generation through [`MiText`]. A recogniser
//! is a machine, so every line is `AI_GENERATED` and travels with that class: it is never shown as
//! verified (AC-09). The line's `lang` is the language the recogniser found for those words.

use cfa4_mi::Provenance;
use cfa4_mi::asr::AsrLines;

use crate::mi_text::{MiText, TranscriptLine};
use crate::{Store, StoreError};

/// Lines go to the database in batches of this size.
const BATCH: usize = 1_000;

/// The store lines of grouped recogniser output (all `AI_GENERATED`).
pub fn transcript_lines(lines: &AsrLines) -> Vec<TranscriptLine> {
    lines
        .lines
        .iter()
        .map(|l| TranscriptLine { anchor: l.anchor, text: l.text.clone(), lang: Some(l.lang.clone()), speaker: l.speaker, provenance: Provenance::AiGenerated })
        .collect()
}

/// Write recogniser lines to the `building` generation; returns the lines written.
pub async fn import_asr(store: &Store, asset_id: &str, generation: u64, lines: &AsrLines) -> Result<usize, StoreError> {
    let text = MiText::new(store.clone());
    let mut written = 0;
    for batch in transcript_lines(lines).chunks(BATCH) {
        written += text.put_transcript(asset_id, generation, batch).await?;
    }
    Ok(written)
}

#[cfg(test)]
mod tests;
