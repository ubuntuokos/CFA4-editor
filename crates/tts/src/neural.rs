//! The neural voices (feature `kokoro`): a script goes through the text front end
//! (`cfa4-tts-text`: normalizer, CMUdict + letter-to-sound, chunks of at most 400 phonemes
//! and pause markers), each chunk through Kokoro-82M, pauses become exact silence, and the vocal
//! pitch is applied afterwards with the pitch shifter from `cfa4-audio-dsp` (Kokoro has no
//! pitch control). Pace is Kokoro's speed. The model, the dictionary and voice packs are loaded
//! once per package directory and shared.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use cfa4_audio_dsp::AudioEffect;
use cfa4_tts_text::{Chunk, Lang, Lexicon, Overrides};
use std::ops::Range;

use crate::catalog;
use crate::kokoro::{KOKORO_RATE, Kokoro, VoicePack};
use crate::script::strip_cues;
use crate::timing::{self, Piece};
use crate::{Audio, MAX_SECONDS, Params, TtsError, Voice, VoiceInfo, check_text};

/// Silence between sentences, ms.
const SENTENCE_GAP_MS: u32 = 120;

struct Loaded {
    dir: PathBuf,
    model: Arc<Kokoro>,
    lexicon: Arc<Lexicon>,
    packs: HashMap<&'static str, Arc<VoicePack>>,
}

fn cache() -> &'static Mutex<Option<Loaded>> {
    static C: OnceLock<Mutex<Option<Loaded>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// A neural voice ready to speak.
pub struct NeuralVoice {
    info: VoiceInfo,
    model: Arc<Kokoro>,
    lexicon: Arc<Lexicon>,
    pack: Arc<VoicePack>,
}

/// Load (or reuse) the package in `models_dir` and the voice `id`.
pub fn load(id: &str, models_dir: &Path) -> Result<NeuralVoice, TtsError> {
    let v = catalog::find(id).ok_or_else(|| TtsError::UnknownVoice(id.to_string()))?;
    if !catalog::installed(models_dir) {
        return Err(TtsError::NotInstalled);
    }
    let dir = catalog::package_dir(models_dir);
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    if guard.as_ref().is_none_or(|l| l.dir != dir) {
        let model = Arc::new(Kokoro::load(&dir)?);
        let bytes = std::fs::read(dir.join("cmudict.dict")).map_err(|e| TtsError::Model(format!("cmudict.dict: {e}")))?;
        let lexicon = Arc::new(Lexicon::parse_cmudict(&bytes).map_err(|e| TtsError::Model(format!("cmudict.dict: {e}")))?);
        *guard = Some(Loaded { dir: dir.clone(), model, lexicon, packs: HashMap::new() });
    }
    let loaded = guard.as_mut().ok_or_else(|| TtsError::Model("voice package not loaded".into()))?;
    let pack = match loaded.packs.get(v.file) {
        Some(p) => p.clone(),
        None => {
            let p = Arc::new(VoicePack::load(&dir.join(v.file))?);
            loaded.packs.insert(v.file, p.clone());
            p
        }
    };
    Ok(NeuralVoice { info: VoiceInfo { installed: true, ..v.info }, model: loaded.model.clone(), lexicon: loaded.lexicon.clone(), pack })
}

impl Voice for NeuralVoice {
    fn info(&self) -> VoiceInfo {
        self.info
    }

    fn synthesize(&self, text: &str, params: &Params) -> Result<Audio, TtsError> {
        check_text(text)?;
        params.check()?;
        let (text, cues) = strip_cues(text).map_err(TtsError::Invalid)?;
        let chunks = cfa4_tts_text::phonemize_timed(&text, Lang::EnUs, &self.lexicon, &Overrides::default()).map_err(|e| TtsError::Invalid(e.to_string()))?;
        let mut pieces: Vec<Piece> = Vec::new();
        let mut markers: Vec<Range<usize>> = Vec::new();
        let rate = KOKORO_RATE;
        let max = (MAX_SECONDS * f64::from(rate)) as usize;
        let mut out: Vec<f32> = Vec::new();
        let mut spoke = false;
        for (i, c) in chunks.iter().enumerate() {
            markers.extend(c.marker.clone());
            match &c.chunk {
                Chunk::Pause { millis } => {
                    let n = (u64::from(*millis) * u64::from(rate) / 1000) as usize;
                    out.resize(out.len().saturating_add(n), 0.0);
                }
                Chunk::Phonemes(p) => {
                    if self.model.ids(p).is_empty() {
                        continue;
                    }
                    if spoke {
                        out.resize(out.len().saturating_add((SENTENCE_GAP_MS * rate / 1000) as usize), 0.0);
                    }
                    let (s, ranges) = self.model.speak_timed(p, &self.pack, params.pace, i as u64 + 1)?;
                    let base = out.len() as u64;
                    for w in &c.words {
                        let spoken = ranges.get(w.phonemes.clone()).unwrap_or_default();
                        if let (Some(a), Some(b)) = (spoken.iter().find(|r| !r.is_empty()), spoken.iter().rfind(|r| !r.is_empty())) {
                            pieces.push(Piece { source: w.source.clone(), start: base + a.start as u64, end: base + b.end as u64 });
                        }
                    }
                    out.extend_from_slice(&s);
                    spoke = true;
                }
            }
            if out.len() > max {
                return Err(TtsError::AudioTooLong);
            }
        }
        if !spoke {
            return Err(TtsError::Empty);
        }
        if params.semitones.abs() > 1e-6 {
            out = pitch_shift(out, params.semitones, rate);
        }
        // headroom: never clip
        let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
        if peak > 0.98 {
            let g = 0.98 / peak;
            out.iter_mut().for_each(|x| *x *= g);
        }
        let words = timing::words(&text, &markers, &pieces);
        let cues = timing::cues(&text, &markers, &pieces, cues, out.len() as u64);
        Ok(Audio { samples: out, sample_rate: rate, words, cues })
    }
}

/// Shift pitch by `semitones` keeping the length (latency compensated).
fn pitch_shift(mut x: Vec<f32>, semitones: f64, rate: u32) -> Vec<f32> {
    let mut ps = cfa4_audio_dsp::effects::PitchShifter::new(rate as f32, 1);
    ps.set_param("semitones", semitones as f32);
    ps.reset();
    let lat = ps.latency();
    let n = x.len();
    x.resize(n + lat, 0.0);
    for block in x.chunks_mut(4096) {
        ps.process(&mut [block]);
    }
    x.drain(..lat.min(x.len()));
    x.truncate(n);
    x
}

/// With the real model (`CFA4_KOKORO_DIR`, as the tests of `crate::kokoro`); they skip otherwise.
#[cfg(test)]
mod tests {
    use super::*;

    fn voice() -> Option<NeuralVoice> {
        let dir = PathBuf::from(std::env::var_os("CFA4_KOKORO_DIR")?);
        let model = Arc::new(Kokoro::load(&dir).unwrap());
        let lexicon = Arc::new(Lexicon::parse_cmudict(&std::fs::read(dir.join("cmudict.dict")).unwrap()).unwrap());
        let pack = Arc::new(VoicePack::load(&dir.join("af_heart.pt")).unwrap());
        Some(NeuralVoice { info: catalog::find("af_heart")?.info, model, lexicon, pack })
    }

    #[test]
    fn times_every_written_word_and_cue() {
        let Some(v) = voice() else { return };
        let script = "Data goes in. [cue mid] It costs $5.50, about 3 % more. [pause 1s] Done. [cue end]";
        let a = v.synthesize(script, &Params::default()).unwrap();
        let texts: Vec<&str> = a.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["Data", "goes", "in.", "It", "costs", "$5.50,", "about", "3 %", "more.", "Done."]);
        let mut at = 0;
        for w in &a.words {
            println!("{:>6.3} {:>6.3} {}", w.start as f64 / 24_000.0, w.end as f64 / 24_000.0, w.text);
            assert!(w.start >= at && w.end > w.start, "{w:?}");
            at = w.end;
        }
        assert!(at <= a.samples.len() as u64);
        assert_eq!(a.cues[0].sample, a.words[3].start);
        assert_eq!(a.cues[1].sample, a.samples.len() as u64);
        // the pause is between "more." and "Done.", and is silent
        let (from, to) = (a.words[8].end as usize, a.words[9].start as usize);
        assert!(to - from >= 24_000, "{from}..{to}");
        // cue markers change nothing that is heard
        let plain = v.synthesize(&script.replace("[cue mid] ", "").replace(" [cue end]", ""), &Params::default()).unwrap();
        assert_eq!(a.samples, plain.samples);
        // the words are where the sound is: each has energy, the pause none
        let loud = |r: std::ops::Range<usize>| a.samples[r].iter().fold(0f32, |m, x| m.max(x.abs()));
        for w in &a.words {
            assert!(loud(w.start as usize..w.end as usize) > 0.02, "{w:?}");
        }
        assert_eq!(loud(from + 12_000..from + 24_000), 0.0);
    }
}
