//! Bounded STFT magnitude spectrogram of a mono `f32` buffer.
//!
//! Read-only analysis for the Qt6 Spectrogram panel (ADR 0023). Hann window, [`crate::fft::Fft`],
//! magnitude in dB. Sizes and frame counts are clamped so hostile parameters cannot allocate
//! without bound.

use crate::fft::Fft;

/// Smallest FFT size (power of two).
pub const MIN_FFT: usize = 256;
/// Largest FFT size (power of two).
pub const MAX_FFT: usize = 2048;
/// Most time frames one spectrogram returns.
pub const MAX_FRAMES: usize = 128;

/// Magnitude spectrogram: `frames[t][bin]` in dB, `bins = fft_size/2 + 1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Spectrogram {
    pub sample_rate: u32,
    pub fft_size: usize,
    pub hop: usize,
    pub bins: usize,
    pub frames: Vec<Vec<f32>>,
}

fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32).collect()
}

fn clamp_fft(n: usize) -> usize {
    let mut v = n.clamp(MIN_FFT, MAX_FFT);
    if !v.is_power_of_two() {
        v = v.next_power_of_two().clamp(MIN_FFT, MAX_FFT);
    }
    v
}

/// STFT magnitudes of `samples` at `sample_rate`. Empty input yields an empty frame list.
pub fn spectrogram(samples: &[f32], sample_rate: u32, fft_size: usize, hop: usize) -> Spectrogram {
    let fft_size = clamp_fft(fft_size);
    let hop = hop.clamp(1, fft_size);
    let bins = fft_size / 2 + 1;
    let sample_rate = sample_rate.max(1);
    if samples.is_empty() {
        return Spectrogram { sample_rate, fft_size, hop, bins, frames: Vec::new() };
    }
    let window = hann(fft_size);
    let fft = Fft::new(fft_size);
    let mut frames = Vec::new();
    let mut pos = 0usize;
    while pos < samples.len() && frames.len() < MAX_FRAMES {
        let mut re = vec![0.0f32; fft_size];
        let mut im = vec![0.0f32; fft_size];
        for i in 0..fft_size {
            let x = samples.get(pos + i).copied().unwrap_or(0.0);
            re[i] = x * window.get(i).copied().unwrap_or(0.0);
        }
        fft.forward(&mut re, &mut im);
        let mut mag = vec![0.0f32; bins];
        for k in 0..bins {
            let p = re.get(k).copied().unwrap_or(0.0).hypot(im.get(k).copied().unwrap_or(0.0));
            mag[k] = 20.0 * p.max(1e-12).log10();
        }
        frames.push(mag);
        pos = pos.saturating_add(hop);
        if pos == 0 {
            break;
        }
    }
    Spectrogram { sample_rate, fft_size, hop, bins, frames }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_peaks_near_its_bin() {
        let sr = 48_000u32;
        let hz = 1_000.0f32;
        let n = 8_192usize;
        let samples: Vec<f32> = (0..n).map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / sr as f32).sin()).collect();
        let spec = spectrogram(&samples, sr, 1024, 256);
        assert_eq!(spec.bins, 513);
        assert!(!spec.frames.is_empty());
        let frame = &spec.frames[spec.frames.len() / 2];
        let (peak_bin, _) = frame.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap_or((0, &0.0));
        let peak_hz = peak_bin as f32 * sr as f32 / spec.fft_size as f32;
        assert!((peak_hz - hz).abs() < 80.0, "peak {peak_hz} Hz at bin {peak_bin}");
    }

    #[test]
    fn empty_and_hostile_sizes_stay_bounded() {
        let empty = spectrogram(&[], 0, 3, 0);
        assert!(empty.frames.is_empty());
        assert!(empty.fft_size.is_power_of_two());
        let long = vec![0.1f32; 200_000];
        let spec = spectrogram(&long, 48_000, 99_999, 1);
        assert!(spec.frames.len() <= MAX_FRAMES);
        assert!(spec.fft_size <= MAX_FFT);
        assert!(spec.frames.iter().all(|f| f.iter().all(|x| x.is_finite())));
    }
}
