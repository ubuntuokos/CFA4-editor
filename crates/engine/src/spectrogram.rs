//! Spectrogram of the active sequence mix (ADR 0023). Read-only: `audio.spectrogram` never
//! changes the project. The time window is `cfa4_time::Tick` (AC-05, R5.10).

use cfa4_audio_dsp::spectrogram::{self, MAX_FFT, MAX_FRAMES, MIN_FFT};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{EngineError, Result, Session};

const MAX_DURATION: Tick = Tick(2 * TICKS_PER_SECOND);
const DEFAULT_DURATION: Tick = Tick(TICKS_PER_SECOND);
const DEFAULT_FFT: usize = 1024;
const DEFAULT_HOP: usize = 256;

fn duration_p(p: &Value) -> Result<Tick> {
    let cmd = "audio.spectrogram";
    if p.get("seconds").is_some() {
        return Err(bad(cmd, "`duration` is a tick count"));
    }
    let duration = match p.get("duration") {
        None | Some(Value::Null) => DEFAULT_DURATION,
        Some(v) => {
            let ticks = v.as_i64().ok_or_else(|| bad(cmd, "`duration` must be a whole number of ticks"))?;
            Tick(ticks)
        }
    };
    if duration <= Tick::ZERO {
        return Err(bad(cmd, "`duration` must be a positive number of ticks"));
    }
    Ok(duration.min(MAX_DURATION))
}

fn inspect(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "audio.spectrogram";
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let sr = seq.settings.sample_rate.max(1);
    let duration = duration_p(p)?;
    let fft_size = match p.get("fftSize") {
        None | Some(Value::Null) => DEFAULT_FFT,
        Some(v) => v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, "`fftSize` must be an integer"))?,
    };
    if !(MIN_FFT..=MAX_FFT).contains(&fft_size) || !fft_size.is_power_of_two() {
        return Err(bad(cmd, format!("`fftSize` must be a power of two in {MIN_FFT}..={MAX_FFT}")));
    }
    let hop = match p.get("hop") {
        None | Some(Value::Null) => DEFAULT_HOP.min(fft_size),
        Some(v) => v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, "`hop` must be an integer"))?,
    };
    if hop == 0 || hop > fft_size {
        return Err(bad(cmd, "`hop` must be in 1..=fftSize"));
    }
    let samples = duration.to_rational_round(1, i64::from(sr)).max(1);
    let frames = usize::try_from(samples).map_err(|_| bad(cmd, "`duration` is too large for this sample rate"))?;
    let start = s.playhead().to_units_floor(i64::from(sr)).max(0);
    let provider = s.media.provider(s.project.clone(), s.services.clone());
    let mix = cfa4_render::audio::mix_sequence(&s.project, seq, start, frames, &provider);
    let mono: Vec<f32> = if mix.channels.is_empty() {
        vec![0.0; frames]
    } else if mix.channels.len() == 1 {
        mix.channels[0].clone()
    } else {
        let n = mix.frames();
        (0..n)
            .map(|i| {
                let mut acc = 0.0f32;
                let mut c = 0usize;
                for ch in &mix.channels {
                    if let Some(&v) = ch.get(i) {
                        acc += v;
                        c += 1;
                    }
                }
                if c == 0 { 0.0 } else { acc / c as f32 }
            })
            .collect()
    };
    let spec = spectrogram::spectrogram(&mono, sr, fft_size, hop);
    let peak = spec.frames.iter().flatten().copied().fold(f32::NEG_INFINITY, f32::max);
    Ok(json!({
        "sampleRate": spec.sample_rate,
        "fftSize": spec.fft_size,
        "hop": spec.hop,
        "bins": spec.bins,
        "frames": spec.frames,
        "frameCount": spec.frames.len(),
        "maxFrames": MAX_FRAMES,
        "duration": duration.0,
        "peakDb": if peak.is_finite() { peak } else { -120.0 },
        "start": start,
    }))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "audio.spectrogram",
        label: "Spectrogram",
        menu: &[],
        shortcut: None,
        params: r#"{"duration":ticks?,"fftSize":n?,"hop":n?}"#,
        enabled: always,
        run: inspect,
        journal: false,
    }]
}
