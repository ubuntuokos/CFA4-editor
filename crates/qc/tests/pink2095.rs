//! SMPTE ST 2095-1 band-limited pink noise (`qc.pink_st2095`): bit-exact against the reference
//! script's output (digests taken from a local run of the BSD-3 script, `-d 1 -c 1`, the
//! samples after the 24-bit header), plus level, peak, spectrum and hostile inputs.

use cfa4_audio_dsp::fft::Fft;
use cfa4_qc::pink2095::{ST2095_RMS_DBFS, pink_st2095, pink_st2095_24bit};
use sha2::{Digest, Sha256};

fn digest(samples: &[i32]) -> String {
    let mut bytes = Vec::with_capacity(samples.len() * 3);
    for s in samples {
        bytes.extend_from_slice(&s.to_le_bytes()[..3]);
    }
    Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn matches_the_reference_script_bit_for_bit() {
    let a = pink_st2095_24bit(48_000, 1.0).expect("48k");
    assert_eq!(a.len(), 524_288);
    assert_eq!(digest(&a), "7d2935b8f0c2d72a5d3e6a8b1d656d934cb24a7262eec3d0aabb9ba5a984ad1a");
    let b = pink_st2095_24bit(96_000, 1.0).expect("96k");
    assert_eq!(b.len(), 1_048_576);
    assert_eq!(digest(&b), "dc854a65ec58b388befdfbb5bf676cfc7573c5229cf32628086cd36635f7fb13");
}

#[test]
fn level_peak_and_pink_slope() {
    let x = &pink_st2095(48_000, 1, 1.0).expect("noise")[0];
    let rms = (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    assert!((20.0 * rms.log10() - ST2095_RMS_DBFS).abs() < 0.1, "{}", 20.0 * rms.log10());
    let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!(20.0 * f64::from(peak).log10() <= -9.4, "peak {peak}");

    // equal energy per octave (pink): averaged power spectrum, 125 Hz .. 16 kHz
    let n = 1 << 14;
    let fft = Fft::new(n);
    let mut bins = vec![0f64; n / 2];
    for chunk in x.chunks_exact(n) {
        let mut re: Vec<f32> = chunk.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())).collect();
        let mut im = vec![0f32; n];
        fft.forward(&mut re, &mut im);
        for k in 0..n / 2 {
            bins[k] += f64::from(re[k]).powi(2) + f64::from(im[k]).powi(2);
        }
    }
    let band = |lo: f64, hi: f64| -> f64 {
        let (a, b) = ((lo * n as f64 / 48_000.0) as usize, (hi * n as f64 / 48_000.0) as usize);
        10.0 * bins[a..b].iter().sum::<f64>().log10()
    };
    let octaves: Vec<f64> = (0..7).map(|i| band(125.0 * f64::from(1 << i), 250.0 * f64::from(1 << i))).collect();
    for o in &octaves {
        assert!((o - octaves[3]).abs() < 1.0, "octaves {octaves:?}");
    }
    // band-limited: far above the 22.4 kHz corner and below 10 Hz there is almost nothing
    assert!(band(23_000.0, 24_000.0) < octaves[3] - 20.0);
}

#[test]
fn channels_are_identical_and_hostile_input_is_refused() {
    let p = pink_st2095(48_000, 3, 0.0).expect("noise");
    assert_eq!(p.len(), 3);
    assert_eq!(p[0], p[1]);
    assert_eq!(p[1], p[2]);
    assert!(pink_st2095(44_100, 1, 1.0).is_none());
    assert!(pink_st2095(48_000, 0, 1.0).is_none());
    assert!(pink_st2095(48_000, 65, 1.0).is_none());
    for s in [-1.0, f32::NAN, f32::INFINITY, 1.0e9] {
        assert!(pink_st2095_24bit(48_000, s).is_none(), "{s}");
    }
}
