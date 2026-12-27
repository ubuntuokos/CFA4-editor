//! Recognised words become transcript lines (CFA4-MEDIA-INTELLIGENCE-001 F2, "ASR → átirat-index").
//!
//! Pure grouping, no I/O: the caller maps its recogniser output to [`AsrWord`] (exact `Tick`
//! ranges, an optional speaker number and an optional language per word) and gets [`AsrLine`]s
//! back, each with one language and one speaker. A line ends where the **language** changes, the
//! **speaker** changes, the **pause** to the next word is long, or the line gets too long in time
//! or in words, or a word starts before its line did (out of order); so one film that mixes Hungarian and English yields lines that carry their own
//! `lang` (the index stays language independent, FINAL 2.0 §7). Machine lines are never shown as
//! verified: the provenance is the writer's business ([`crate::Provenance::AiGenerated`]).
//!
//! Every value is hostile: reversed or overflowing ranges, empty text and absurd sizes are skipped
//! or refused, never a panic.

use cfa4_time::Tick;

use crate::anchor::TimeAnchor;
use crate::error::MiError;

/// The most words one call takes (bounded allocation).
pub const MAX_WORDS: usize = 5_000_000;

/// One recognised word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsrWord {
    pub text: String,
    pub start: Tick,
    pub end: Tick,
    pub speaker: Option<u32>,
    /// ISO 639-1 code of this word; `None` = the transcript's language.
    pub language: Option<String>,
}

/// Where a line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// A silence this long between two words ends the line.
    pub max_pause: Tick,
    /// A line longer than this in media time ends before the next word.
    pub max_duration: Tick,
    /// A line of more words than this ends.
    pub max_words: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_pause: Tick(254_016_000_000 * 3 / 2), max_duration: Tick(254_016_000_000 * 15), max_words: 40 }
    }
}

/// One line: a single language and speaker, its text and its exact range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsrLine {
    pub anchor: TimeAnchor,
    pub text: String,
    pub lang: String,
    pub speaker: Option<u32>,
    pub words: usize,
}

/// What the grouping made of the words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsrLines {
    pub lines: Vec<AsrLine>,
    /// Words that could not be placed (no text, impossible range).
    pub skipped: usize,
}

struct Open {
    start: Tick,
    end: Tick,
    text: String,
    lang: String,
    speaker: Option<u32>,
    words: usize,
}

fn close(open: Open, out: &mut Vec<AsrLine>, skipped: &mut usize) {
    match TimeAnchor::new(open.start, open.end) {
        Ok(anchor) => out.push(AsrLine { anchor, text: open.text, lang: open.lang, speaker: open.speaker, words: open.words }),
        Err(_) => *skipped = skipped.saturating_add(open.words),
    }
}

/// Group `words` (in time order) into lines. `fallback_lang` is the transcript's language for
/// words that name none.
pub fn group_words(words: &[AsrWord], fallback_lang: &str, limits: &Limits) -> Result<AsrLines, MiError> {
    if words.len() > MAX_WORDS {
        return Err(MiError::InvalidRequest("too many words".into()));
    }
    if limits.max_words == 0 || limits.max_pause.0 < 0 || limits.max_duration.0 <= 0 {
        return Err(MiError::InvalidRequest("the line limits must be positive".into()));
    }
    let (mut lines, mut skipped) = (Vec::new(), 0usize);
    let mut open: Option<Open> = None;
    for w in words {
        let text = w.text.split_whitespace().collect::<Vec<_>>().join(" ");
        // a word that ends before it starts (or with an overflowing range) is not placed
        if text.is_empty() || w.end < w.start || w.start.0 < 0 {
            skipped += 1;
            continue;
        }
        let lang = w.language.as_deref().map(str::trim).filter(|l| !l.is_empty()).unwrap_or(fallback_lang).to_ascii_lowercase();
        let ends_line = open.as_ref().is_some_and(|o| {
            o.lang != lang
                || w.start < o.start
                || o.speaker != w.speaker
                || o.words >= limits.max_words
                || w.start.0.saturating_sub(o.end.0) > limits.max_pause.0
                || w.end.0.saturating_sub(o.start.0) > limits.max_duration.0
        });
        if ends_line && let Some(o) = open.take() {
            close(o, &mut lines, &mut skipped);
        }
        match open.as_mut() {
            Some(o) => {
                o.text.push(' ');
                o.text.push_str(&text);
                o.end = o.end.max(w.end);
                o.words += 1;
            }
            None => open = Some(Open { start: w.start, end: w.end.max(w.start), text, lang, speaker: w.speaker, words: 1 }),
        }
    }
    if let Some(o) = open {
        close(o, &mut lines, &mut skipped);
    }
    Ok(AsrLines { lines, skipped })
}

#[cfg(test)]
mod tests;
