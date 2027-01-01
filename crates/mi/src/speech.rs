//! The transcript stage of an index task (layer L2): from the words a speech recogniser found to
//! the transcript lines of one media file (`mi.segment`, kind `speech`, class `AI_GENERATED`).
//!
//! The recogniser itself (a Whisper model in the separate speech worker, `cfa4-speech`) lives above
//! this crate; the application implements [`SpeechRecognizer`] with it (an adapter, as for the
//! shots). This module checks what the recogniser says, because it comes from a model run over a
//! hostile file, and groups the words into single-language, single-speaker lines
//! ([`crate::asr::group_words`]). A recogniser that is not installed (no worker, no model) is
//! [`MiError::Unavailable`]: the stage is then not run, and the index states that it has no
//! transcript, instead of failing.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::MiError;
use crate::asr::{AsrLines, AsrWord, Limits, group_words};

/// What a recogniser found in one media file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recognised {
    /// ISO 639-1 code of the language most of the speech is in (the fallback of words that carry
    /// none).
    pub language: String,
    /// The words in time order; `Tick`s relative to the start of the media.
    pub words: Vec<AsrWord>,
}

/// Recognises the speech of a media file; the application implements it with the speech worker.
pub trait SpeechRecognizer: Send + Sync {
    /// The words of `path` (an empty result for a file without audio or speech).
    ///
    /// `cancel` is polled by long recognisers; one that stops early returns [`MiError::Cancelled`].
    /// A recogniser that is not installed returns [`MiError::Unavailable`].
    fn recognise(&self, path: &str, cancel: &AtomicBool) -> Result<Recognised, MiError>;
}

/// The transcript lines of `path`.
pub fn transcript_stage(recogniser: &dyn SpeechRecognizer, path: &str, limits: &Limits, cancel: &AtomicBool) -> Result<AsrLines, MiError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(MiError::Cancelled);
    }
    let found = recogniser.recognise(path, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(MiError::Cancelled);
    }
    let language = found.language.trim();
    let language = if (2..=35).contains(&language.len()) { language } else { "und" };
    group_words(&found.words, language, limits)
}

#[cfg(test)]
mod tests;
