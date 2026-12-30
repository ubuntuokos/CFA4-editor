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

use crate::catalog;
use crate::kokoro::{KOKORO_RATE, Kokoro, VoicePack};
use crate::script::Segment;
use crate::timing::{self, Spoken};
use crate::{Audio, MAX_PACE, MAX_SECONDS, MIN_PACE, Params, TtsError, Voice, VoiceInfo, check_text, script};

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
        let model = Kokoro::load(&dir)?;
        #[cfg(feature = "kokoro-burn")]
        model.attach_gpu(&dir);
        let model = Arc::new(model);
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
        // say and cue markers are silent (check_text has validated them)
        let (text, says) = script::strip_says(text).map_err(TtsError::Invalid)?;
        let (text, cue_marks) = script::strip_cues(&text).map_err(TtsError::Invalid)?;
        let text = text.as_str();
        let overrides = Overrides(says.into_iter().collect());
        // each run of speech between [pace] markers is phonemized and spoken at its own pace
        let mut chunks = Vec::new();
        for (at, run, local) in pace_runs(text) {
            let pace = params.pace * local;
            if !(MIN_PACE..=MAX_PACE).contains(&pace) {
                return Err(TtsError::Invalid(format!("the pace times a [pace] marker must be between {MIN_PACE} and {MAX_PACE}")));
            }
            let found = cfa4_tts_text::phonemize_spans(run, Lang::EnUs, &self.lexicon, &overrides).map_err(|e| TtsError::Invalid(e.to_string()))?;
            for (chunk, mut words) in found {
                for w in &mut words {
                    w.source = w.source.start + at..w.source.end + at;
                }
                chunks.push((chunk, words, pace));
            }
        }
        let rate = KOKORO_RATE;
        let max = (MAX_SECONDS * f64::from(rate)) as usize;
        let mut out: Vec<f32> = Vec::new();
        let mut spoke = false;
        let mut spoken = Vec::new();
        for (i, (c, words, pace)) in chunks.iter().enumerate() {
            match c {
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
                    let s = self.model.speak_timed(p, &self.pack, *pace, i as u64 + 1)?;
                    let base = out.len();
                    spoken.extend(words.iter().map(|w| {
                        let r = self.model.span(p, &s, w.chars.clone());
                        Spoken { source: w.source.clone(), samples: base + r.start..base + r.end }
                    }));
                    out.extend_from_slice(&s.samples);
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
        let mut words = timing::align(text, &spoken);
        timing::snap_to_sound(&mut words, &out, rate);
        let cues = timing::place_cues(text, &cue_marks, &words, out.len());
        Ok(Audio { samples: out, sample_rate: rate, words, cues })
    }
}

/// The script cut at its `[pace x]` markers: `(byte offset, text, local pace)`.
fn pace_runs(text: &str) -> Vec<(usize, &str, f64)> {
    let mut out = Vec::new();
    let (mut start, mut from, mut pace) = (0usize, 0usize, 1.0f64);
    while let Some(open) = text.get(from..).and_then(|t| t.find('[')).map(|i| from + i) {
        let marker = text.get(open..).and_then(|t| t.find(']').and_then(|c| t.get(..=c)));
        match marker.map(|m| (m.len(), script::parse(m))) {
            Some((len, segments)) if matches!(segments.as_slice(), [Segment::Pace { .. }]) => {
                if let Some(run) = text.get(start..open).filter(|r| !r.trim().is_empty()) {
                    out.push((start, run, pace));
                }
                if let [Segment::Pace { milli }] = segments.as_slice() {
                    pace = f64::from(*milli) / 1000.0;
                }
                start = open + len;
                from = start;
            }
            _ => from = open + 1,
        }
    }
    if let Some(run) = text.get(start..).filter(|r| !r.trim().is_empty()) {
        out.push((start, run, pace));
    }
    out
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
