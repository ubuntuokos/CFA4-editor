//! Streaming mixer analysis: the stereo phase-correlation meter and the spectrum analyzer of what
//! is being played. Both keep state across blocks, so the reading does not depend on how the
//! stream is cut. Non-finite samples read as silence.

use crate::fft::Fft;

/// Integration time of the correlation meter (seconds).
const CORRELATION_TAU_S: f64 = 0.3;
/// Mean square below this (−90 dBFS) has no meaningful correlation.
const CORRELATION_FLOOR: f64 = 1e-9;

/// FFT size of the spectrum analyzer.
pub const SPECTRUM_FFT: usize = 4096;
/// Number of logarithmic bands it returns.
pub const SPECTRUM_BANDS: usize = 64;
/// Lowest band edge (Hz).
pub const SPECTRUM_MIN_HZ: f32 = 20.0;
/// Highest band edge (Hz), unless Nyquist is lower.
pub const SPECTRUM_MAX_HZ: f32 = 20_000.0;
/// Level of an empty band (dBFS).
pub const SPECTRUM_FLOOR_DB: f32 = -120.0;

fn clean(x: f32) -> f64 {
    if x.is_finite() { f64::from(x.clamp(-1e6, 1e6)) } else { 0.0 }
}

/// Phase correlation of a stereo pair: +1 mono, 0 unrelated, −1 out of phase.
#[derive(Clone, Debug)]
pub struct CorrelationMeter {
    keep: f64,
    ll: f64,
    rr: f64,
    lr: f64,
}

impl CorrelationMeter {
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate >= 1.0 { sample_rate } else { 48_000.0 };
        CorrelationMeter { keep: (-1.0 / (CORRELATION_TAU_S * sr)).exp(), ll: 0.0, rr: 0.0, lr: 0.0 }
    }

    /// Add a block; the shorter slice sets its length.
    pub fn process(&mut self, left: &[f32], right: &[f32]) {
        let a = 1.0 - self.keep;
        for (&l, &r) in left.iter().zip(right) {
            let (l, r) = (clean(l), clean(r));
            self.ll = self.keep * self.ll + a * l * l;
            self.rr = self.keep * self.rr + a * r * r;
            self.lr = self.keep * self.lr + a * l * r;
        }
    }

    /// The correlation now; `None` when either channel is (close to) silent.
    pub fn value(&self) -> Option<f32> {
        if self.ll < CORRELATION_FLOOR || self.rr < CORRELATION_FLOOR {
            return None;
        }
        Some((self.lr / (self.ll * self.rr).sqrt()).clamp(-1.0, 1.0) as f32)
    }
}

/// Magnitude spectrum of the last [`SPECTRUM_FFT`] samples in [`SPECTRUM_BANDS`] log bands. A
/// full-scale sine reads 0 dBFS in its band.
pub struct SpectrumAnalyzer {
    sample_rate: f32,
    ring: Vec<f32>,
    pos: usize,
    window: Vec<f32>,
    fft: Fft,
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 100.0 { sample_rate } else { 48_000.0 };
        let window = (0..SPECTRUM_FFT).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / SPECTRUM_FFT as f64).cos()) as f32).collect();
        SpectrumAnalyzer { sample_rate, ring: vec![0.0; SPECTRUM_FFT], pos: 0, window, fft: Fft::new(SPECTRUM_FFT) }
    }

    /// Upper edge of the last band (Hz).
    pub fn max_hz(&self) -> f32 {
        SPECTRUM_MAX_HZ.min(self.sample_rate / 2.0)
    }

    /// Append the mono sum of `channels` (their mean).
    pub fn push(&mut self, channels: &[&[f32]]) {
        let n = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        for i in 0..n {
            let sum: f64 = channels.iter().map(|c| c.get(i).copied().map_or(0.0, clean)).sum();
            if let Some(slot) = self.ring.get_mut(self.pos) {
                *slot = (sum / channels.len() as f64) as f32;
            }
            self.pos = (self.pos + 1) % SPECTRUM_FFT;
        }
    }

    /// Band levels (dBFS), low to high.
    pub fn bands(&self) -> Vec<f32> {
        let (old, new) = self.ring.split_at(self.pos.min(self.ring.len()));
        let mut re: Vec<f32> = new.iter().chain(old).zip(&self.window).map(|(x, w)| x * w).collect();
        re.resize(SPECTRUM_FFT, 0.0);
        let mut im = vec![0.0f32; SPECTRUM_FFT];
        self.fft.forward(&mut re, &mut im);
        // a sine of amplitude 1 peaks at Σw / 2
        let scale = 2.0 / self.window.iter().sum::<f32>();
        let bin_hz = self.sample_rate / SPECTRUM_FFT as f32;
        let ratio = (self.max_hz() / SPECTRUM_MIN_HZ).max(1.0);
        let edge = |k: usize| SPECTRUM_MIN_HZ * ratio.powf(k as f32 / SPECTRUM_BANDS as f32);
        let last = SPECTRUM_FFT / 2;
        (0..SPECTRUM_BANDS)
            .map(|k| {
                let lo = ((edge(k) / bin_hz).ceil() as usize).min(last);
                let hi = ((edge(k + 1) / bin_hz).ceil() as usize).min(last + 1);
                // a low band narrower than a bin takes the nearest one
                let (lo, hi) = if hi > lo { (lo, hi) } else { (((edge(k) * edge(k + 1)).sqrt() / bin_hz).round() as usize, 0) };
                let hi = hi.max(lo + 1);
                let peak = (lo..hi).filter_map(|b| Some(re.get(b)?.hypot(*im.get(b)?))).fold(0.0f32, f32::max);
                (20.0 * (peak * scale).max(1e-6).log10()).max(SPECTRUM_FLOOR_DB)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin()).collect()
    }

    #[test]
    fn correlation_reads_mono_inverted_and_unrelated() {
        let a = sine(997.0, 48_000);
        let inv: Vec<f32> = a.iter().map(|x| -x).collect();
        let quad: Vec<f32> = (0..48_000).map(|i| (std::f32::consts::TAU * 997.0 * i as f32 / 48_000.0).cos()).collect();
        for (r, want) in [(&a, 1.0f32), (&inv, -1.0), (&quad, 0.0)] {
            let mut m = CorrelationMeter::new(48_000.0);
            m.process(&a, r);
            let v = m.value().expect("signal");
            assert!((v - want).abs() < 0.02, "{v} vs {want}");
        }
    }

    #[test]
    fn silence_and_hostile_samples_have_no_correlation() {
        let mut m = CorrelationMeter::new(f64::NAN);
        m.process(&[f32::NAN, f32::INFINITY, 0.0], &[0.0, 0.0, 0.0]);
        assert_eq!(m.value(), None);
    }

    #[test]
    fn a_full_scale_tone_reads_zero_db_in_its_band_however_it_is_cut() {
        // the centre of FFT bin 85, so there is no scalloping loss
        let x = sine(85.0 * 48_000.0 / SPECTRUM_FFT as f32, 12_000);
        let mut a = SpectrumAnalyzer::new(48_000.0);
        a.push(&[&x]);
        let mut b = SpectrumAnalyzer::new(48_000.0);
        for c in x.chunks(481) {
            b.push(&[c, c]);
        }
        let (a, b) = (a.bands(), b.bands());
        assert_eq!(a.len(), SPECTRUM_BANDS);
        assert_eq!(a, b);
        let (k, peak) = a.iter().enumerate().max_by(|x, y| x.1.total_cmp(y.1)).expect("bands");
        let centre = 20.0 * 1000f32.powf((k as f32 + 0.5) / SPECTRUM_BANDS as f32);
        assert!((centre / 996.0 - 1.0).abs() < 0.12, "{centre}");
        assert!(peak.abs() < 0.1, "{peak}");
    }

    #[test]
    fn silence_reads_the_floor_and_a_low_rate_does_not_panic() {
        let mut a = SpectrumAnalyzer::new(0.0);
        a.push(&[]);
        assert!(a.bands().iter().all(|v| *v <= -119.0));
        assert!(SpectrumAnalyzer::new(100.0).bands().len() == SPECTRUM_BANDS);
    }
}
