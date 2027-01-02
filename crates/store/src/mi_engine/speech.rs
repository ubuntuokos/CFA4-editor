//! The speech recogniser of the index (CFA4-MEDIA-INTELLIGENCE-001 F2): an adapter from the CFA4
//! speech worker (`cfa4-ai-workers`, the Whisper model runs in its own process from the
//! CFA4-AI_modules repository) to [`cfa4_mi::SpeechRecognizer`].
//!
//! The media file is opened with the CFA4 readers and its audio is mixed down to mono 16 kHz, the
//! input every [`cfa4_speech::Transcriber`] takes. Nothing is bundled or downloaded here (R4.7):
//! the model is the one the user installed in `<data dir>/models` (`whisper-base`), and without
//! the worker (`CFA4_SPEECH_WORKER`) or the model the recogniser is [`MiError::Unavailable`], so
//! the index simply has no transcript. The length of the audio is bounded.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_mi::asr::AsrWord;
use cfa4_mi::{MiError, Recognised, SpeechRecognizer};
use cfa4_speech::{Options, SAMPLE_RATE, Transcriber};

/// The longest audio that is recognised: four hours of mono 16 kHz `f32` samples are about 920 MB
/// (a longer file is refused instead of filling the memory).
pub const MAX_SECONDS: i64 = 4 * 3600;

/// Recognises speech with a [`Transcriber`] (in production the worker process).
pub struct WorkerRecogniser {
    transcriber: Arc<dyn Transcriber>,
}

impl WorkerRecogniser {
    /// With any transcriber (tests use `FixedTranscriber`).
    pub fn new(transcriber: Arc<dyn Transcriber>) -> Self {
        Self { transcriber }
    }

    /// The speech worker named by `CFA4_SPEECH_WORKER` with the user's installed model `model` in
    /// `models_dir`; `None` when there is no worker or the model is not in the catalogue or not
    /// installed (checked against its pinned size and SHA-256).
    pub fn from_env(models_dir: &Path, model: &str) -> Option<Self> {
        let info = cfa4_speech::models::find(model)?;
        if !cfa4_speech::models::installed(models_dir, info) {
            return None;
        }
        cfa4_ai_workers::WorkerTranscriber::from_env(models_dir.to_path_buf(), model).map(|w| Self::new(Arc::new(w)))
    }
}

/// [`cfa4_speech::models::models_dir_override`], else `<data dir>/models`: `CFA4_DATA_DIR`, else `$XDG_DATA_HOME/cfa4`, else `~/.local/share/cfa4`
/// (the same order the editor uses).
pub fn default_models_dir() -> Option<PathBuf> {
    if let Some(dir) = cfa4_speech::models::models_dir_override() {
        return Some(dir);
    }
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let data = env("CFA4_DATA_DIR").or_else(|| env("XDG_DATA_HOME").map(|d| d.join("cfa4"))).or_else(|| env("HOME").map(|h| h.join(".local/share/cfa4")))?;
    Some(data.join("models"))
}

impl SpeechRecognizer for WorkerRecogniser {
    fn recognise(&self, path: &str, cancel: &AtomicBool) -> Result<Recognised, MiError> {
        let source = cfa4_media::open_path(Path::new(path), &[]).map_err(|e| MiError::Unavailable(format!("{path}: {e}")))?;
        let info = source.info();
        if !info.has_audio() {
            return Ok(Recognised::default());
        }
        let seconds = info.duration.to_units_floor(1);
        if seconds > MAX_SECONDS {
            return Err(MiError::BadFacts("the audio is too long to transcribe"));
        }
        let len = usize::try_from(info.duration.to_units_floor(i64::from(SAMPLE_RATE)).max(0)).map_err(|_| MiError::BadFacts("the audio is too long"))?;
        let buffer = source.audio(0, len, SAMPLE_RATE).map_err(|e| MiError::Unavailable(format!("{path}: reading the audio: {e}")))?;
        let audio = cfa4_speech::downmix(&buffer.channels);
        if cancel.load(Ordering::Relaxed) {
            return Err(MiError::Cancelled);
        }
        let mut keep_going = |_: f32, _: &str| !cancel.load(Ordering::Relaxed);
        let transcript = match self.transcriber.transcribe(&audio, &Options::default(), &mut keep_going) {
            Ok(t) => t,
            Err(cfa4_speech::SpeechError::Cancelled) => return Err(MiError::Cancelled),
            // a missing worker or model, or a worker that failed, is not a fault of the file: the
            // index then has no transcript, and says so
            Err(e) => return Err(MiError::Unavailable(format!("speech recognition: {e}"))),
        };
        let words = transcript
            .words
            .iter()
            .map(|w| AsrWord { text: w.text.clone(), start: w.start, end: w.end, speaker: w.speaker, language: w.language.clone() })
            .collect();
        Ok(Recognised { language: transcript.language.clone(), words })
    }
}

#[cfg(test)]
mod tests;
