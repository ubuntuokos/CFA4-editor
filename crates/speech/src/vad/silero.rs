//! The Silero VAD model's record and the window-to-speech rule (V1-B, `docs/venturi-parity.md` V1).
//!
//! The inference runs in the AI worker process (CFA4-AI_modules, AI-MOVE phase 4); this module
//! keeps only what the host shows before the one-time licence acceptance and download.
//!
//! The model (Silero VAD, the build without `If` nodes (`silero_vad_op18_ifless.onnx`), MIT, about 2.8 MB) is **not** part of CFA4 and is never committed or
//! embedded: the user downloads it on first use, after the licence has been shown and accepted
//! once (the owner's rule: CFA4 distributes applications, never models). It lives in the model
//! store like the Whisper models (`<models dir>/silero-vad/`), pinned to a release tag and checked
//! against its SHA-256 before every load. The worker reads 512
//! samples (32 ms) at a time at 16 kHz.
//!
//! Silero VAD: <https://github.com/snakers4/silero-vad>, MIT licence, © 2020-present Silero Team.

use std::path::Path;

use crate::models::{self, ModelFile, ModelInfo};

/// Samples per model window at 16 kHz (32 ms).
pub const WINDOW: usize = 512;

const FILE: ModelFile = ModelFile {
    name: "silero_vad_op18_ifless.onnx",
    url: "https://github.com/snakers4/silero-vad/raw/v6.2.3/src/silero_vad/data/silero_vad_op18_ifless.onnx",
    sha256: "7671cd04b004e9076da0d4a7b1a5aec36adf161c39230c1cb94a4fd5db6bbd28",
    size: 2_845_718,
};

static FILES: [ModelFile; 1] = [FILE];

/// The Silero VAD model record: what the host shows (size, source, licence) before the one-time
/// acceptance and the download. The model manager (CFA4-MODEL-MANAGER-001) takes this record as
/// the model's catalogue entry; until it exists the store is `<data dir>/models`.
pub static MODEL: ModelInfo = ModelInfo {
    id: "silero-vad",
    name: "Silero VAD (without If nodes)",
    multilingual: true,
    description: "Voice activity detection: separates speech from clicks and room noise in any language.",
    license: "MIT (Silero VAD, model and code)",
    license_url: "https://github.com/snakers4/silero-vad/blob/master/LICENSE",
    author: "Silero Team",
    source: "https://github.com/snakers4/silero-vad",
    files: &FILES,
};

/// The model is downloaded and its file matches the pinned size and SHA-256.
pub fn installed(models_dir: &Path) -> bool {
    models::installed(models_dir, &MODEL)
}

/// Probability above which a window starts speech, and below which it ends (hysteresis).
const START: f32 = 0.5;
const END: f32 = 0.35;

/// Windows to voiced flags with hysteresis: speech starts at a probability of 0.5 and lasts while
/// it stays at 0.35 or above, so a dip inside a word does not cut it. NaN counts as no speech.
pub fn voiced(probabilities: &[f32]) -> Vec<bool> {
    let mut on = false;
    probabilities
        .iter()
        .map(|&p| {
            on = if on { p >= END } else { p >= START };
            on
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_is_pinned_and_not_embedded() {
        assert!(MODEL.files.iter().all(|f| f.url.starts_with("https://github.com/snakers4/silero-vad/raw/v") && f.sha256.len() == 64));
        assert!(MODEL.license.starts_with("MIT"));
        assert_eq!(MODEL.size(), 2_845_718);
    }

    #[test]
    fn hysteresis_keeps_a_dip_inside_speech() {
        let v = voiced(&[0.1, 0.6, 0.4, 0.2, 0.4, 0.6, f32::NAN, 0.3]);
        assert_eq!(v, [false, true, true, false, false, true, false, false]);
    }
}
