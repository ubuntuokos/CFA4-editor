// SPDX-License-Identifier: GPL-3.0-or-later
//! A SOFA file (AES69, `SimpleFreeFieldHRIR`) read with the pure-Rust `sofar` crate and turned into
//! a `.maudhrtf` set: the measurements are sampled on rings 5 degrees apart (azimuth spacing of
//! the rings shrinking towards the poles), every response is made minimum-phase (cepstral method)
//! with its onset delay kept apart, and the smallest delay of the whole set is taken off so the
//! set adds no latency. The file may be hostile: every size is capped and a panic in the reader
//! becomes an error.

use std::f32::consts::PI;
use std::panic::{AssertUnwindSafe, catch_unwind};

use cfa4_audio_dsp::fft::Fft;
use sofar::reader::{Filter, Sofar};

use crate::file::{HrtfParts, write};
use crate::{Error, Result};

/// Degrees between rings, and between azimuths on the equator.
const STEP: f32 = 5.0;
/// Taps kept per minimum-phase response.
const MAX_TAPS: usize = 256;
/// Taps over which the end of a response is faded out.
const FADE: usize = 16;
/// Longest SOFA response read, and the largest file taken (bytes).
const MAX_FILTER: usize = 4096;
const MAX_BYTES: usize = 256 << 20;
/// A response starts where it first rises past this share of its peak.
const ONSET: f32 = 0.1;

/// The text a loaded set carries.
#[derive(Clone, Copy, Debug)]
pub struct SofaInfo<'a> {
    pub name: &'a str,
    pub license: &'a str,
}

/// The rings and, per ring, the azimuth count.
fn rings() -> Vec<(f32, u32)> {
    let count = (180.0 / STEP) as i32;
    (0..=count)
        .map(|i| {
            let elevation = -90.0 + i as f32 * STEP;
            let azimuths = if elevation.abs() >= 90.0 { 1 } else { ((360.0 / STEP) * elevation.to_radians().cos()).round().max(1.0) as u32 };
            (elevation, azimuths)
        })
        .collect()
}

/// The time of the first rise past [`ONSET`] of the peak, in samples, linearly interpolated.
fn onset(h: &[f32]) -> f32 {
    let peak = h.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak <= 0.0 {
        return 0.0;
    }
    let level = ONSET * peak;
    let Some(i) = h.iter().position(|v| v.abs() >= level) else { return 0.0 };
    if i == 0 {
        return 0.0;
    }
    let (a, b) = (h[i - 1].abs(), h[i].abs());
    i as f32 - 1.0 + if b > a { (level - a) / (b - a) } else { 1.0 }
}

/// The minimum-phase response with the magnitude of `h`, `taps` long, ends faded.
fn minimum_phase(h: &[f32], fft: &Fft, taps: usize) -> Vec<f32> {
    let n = fft.len();
    let mut re = vec![0.0f32; n];
    let mut im = vec![0.0f32; n];
    for (r, v) in re.iter_mut().zip(h) {
        *r = if v.is_finite() { *v } else { 0.0 };
    }
    fft.forward(&mut re, &mut im);
    let peak = re.iter().zip(&im).fold(0.0f32, |m, (r, i)| m.max(r.hypot(*i)));
    let floor = (peak * 1e-5).max(1e-12);
    for (r, i) in re.iter_mut().zip(im.iter_mut()) {
        *r = r.hypot(*i).max(floor).ln();
        *i = 0.0;
    }
    fft.inverse(&mut re, &mut im);
    // the real cepstrum, folded onto positive quefrencies
    let scale = 1.0 / n as f32;
    let mut c = vec![0.0f32; n];
    c[0] = re[0] * scale;
    for k in 1..n / 2 {
        c[k] = 2.0 * re[k] * scale;
    }
    c[n / 2] = re[n / 2] * scale;
    let mut cim = vec![0.0f32; n];
    fft.forward(&mut c, &mut cim);
    for (r, i) in c.iter_mut().zip(cim.iter_mut()) {
        let magnitude = r.exp();
        let (s, co) = i.sin_cos();
        *r = magnitude * co;
        *i = magnitude * s;
    }
    fft.inverse(&mut c, &mut cim);
    let mut out: Vec<f32> = c.iter().take(taps).map(|v| v * scale).collect();
    let fade = FADE.min(out.len());
    let start = out.len() - fade;
    for (j, v) in out[start..].iter_mut().enumerate() {
        *v *= 0.5 + 0.5 * (PI * (j + 1) as f32 / fade as f32).cos();
    }
    out
}

/// Converts the SOFA file `bytes` into `.maudhrtf` bytes.
pub fn sofa_to_maudhrtf(bytes: &[u8], info: SofaInfo<'_>) -> Result<Vec<u8>> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::Invalid("SOFA file too large"));
    }
    let opened = catch_unwind(AssertUnwindSafe(|| Sofar::open_data(bytes)));
    let sofa = match opened {
        Ok(Ok(s)) => s,
        Ok(Err(_)) | Err(_) => return Err(Error::Format("not a readable SOFA file")),
    };
    let rate = sofa.sample_rate();
    let filter_len = sofa.filter_len();
    if !(8_000.0..=384_000.0).contains(&rate) || !(8..=MAX_FILTER).contains(&filter_len) {
        return Err(Error::Format("SOFA sample rate or response length out of range"));
    }
    let lookup = sofa.lookup();
    let distance = [lookup.radius_min, lookup.radius_max].iter().sum::<f32>() / 2.0;
    let distance = if distance.is_finite() { distance.clamp(0.05, 100.0) } else { 1.0 };
    let taps = filter_len.min(MAX_TAPS);
    let n = (4 * filter_len).next_power_of_two().max(1024);
    let fft = Fft::new(n);
    let rings = rings();
    let mut delays = Vec::new();
    let mut responses = Vec::new();
    let mut filter = Filter::new(filter_len);
    for (elevation, count) in &rings {
        for a in 0..*count {
            let azimuth = (a as f32 * 360.0 / *count as f32).to_radians();
            let el = elevation.to_radians();
            let (x, y, z) = (distance * el.cos() * azimuth.cos(), distance * el.cos() * azimuth.sin(), distance * el.sin());
            let queried = catch_unwind(AssertUnwindSafe(|| sofa.filter(x, y, z, &mut filter)));
            if queried.is_err() {
                return Err(Error::Format("SOFA lookup failed"));
            }
            for (ir, data_delay) in [(&filter.left, filter.ldelay), (&filter.right, filter.rdelay)] {
                let delay = if data_delay.is_finite() { data_delay * rate } else { 0.0 } + onset(ir);
                delays.push(delay.max(0.0));
                responses.extend(minimum_phase(ir, &fft, taps));
            }
        }
    }
    let lowest = delays.iter().copied().fold(f32::INFINITY, f32::min);
    for d in &mut delays {
        *d -= lowest;
    }
    write(&HrtfParts {
        sample_rate: rate.round() as u32,
        taps: taps as u32,
        distance,
        name: info.name,
        license: info.license,
        rings: &rings,
        delays: &delays,
        responses: &responses,
    })
}
