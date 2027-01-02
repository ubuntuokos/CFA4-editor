//! Deterministic, AI-free procedural generators (AC-03, AC-22).
//!
//! Each generator writes a mono `f32` buffer of the requested length. The same seed, parameters
//! and sample rate always produce the same samples. Output is sanitised: no NaN, no Inf.

use serde::{Deserialize, Serialize};

use crate::dsp::{HighPass, OnePole, exp_decay, sine};
use crate::error::DesignError;
use crate::pcm::{check_rate, duration_frames, sanitize_sample};
use crate::rng::Rng;
use cfa4_time::Tick;

/// Foley: short impact (hit, slam, knock).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImpactParams {
    /// Body pitch in Hz.
    pub pitch_hz: f32,
    /// Noise brightness 0–1.
    pub brightness: f32,
}

impl Default for ImpactParams {
    fn default() -> Self {
        Self { pitch_hz: 140.0, brightness: 0.55 }
    }
}

/// Foley: a footstep (heel then toe).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootstepParams {
    /// 0 = soft surface, 1 = hard surface.
    pub hardness: f32,
}

impl Default for FootstepParams {
    fn default() -> Self {
        Self { hardness: 0.6 }
    }
}

/// Foley: cloth / fabric rustle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClothParams {
    pub density: f32,
}

impl Default for ClothParams {
    fn default() -> Self {
        Self { density: 0.5 }
    }
}

/// Nature: wind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindParams {
    pub intensity: f32,
}

impl Default for WindParams {
    fn default() -> Self {
        Self { intensity: 0.55 }
    }
}

/// Nature: rain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RainParams {
    pub density: f32,
}

impl Default for RainParams {
    fn default() -> Self {
        Self { density: 0.5 }
    }
}

/// Nature: stream / water.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaterParams {
    pub flow: f32,
}

impl Default for WaterParams {
    fn default() -> Self {
        Self { flow: 0.5 }
    }
}

/// Machine / vehicle: engine with a linear RPM ramp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineParams {
    pub rpm_start: f32,
    pub rpm_end: f32,
    pub cylinders: u8,
    pub load: f32,
}

impl Default for EngineParams {
    fn default() -> Self {
        Self { rpm_start: 900.0, rpm_end: 2400.0, cylinders: 4, load: 0.5 }
    }
}

/// Machine: mechanical hum / fan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HumParams {
    /// Mains frequency, typically 50 or 60.
    pub mains_hz: f32,
    pub fan_hz: f32,
}

impl Default for HumParams {
    fn default() -> Self {
        Self { mains_hz: 50.0, fan_hz: 18.0 }
    }
}

/// The eight AI-free generators required by M5.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProceduralKind {
    Impact(ImpactParams),
    Footstep(FootstepParams),
    ClothRustle(ClothParams),
    Wind(WindParams),
    Rain(RainParams),
    Water(WaterParams),
    EngineRpm(EngineParams),
    MechanicalHum(HumParams),
}

impl ProceduralKind {
    pub fn category(&self) -> crate::catalog::SfxCategory {
        match self {
            Self::Impact(_) | Self::Footstep(_) | Self::ClothRustle(_) => crate::catalog::SfxCategory::Foley,
            Self::Wind(_) | Self::Rain(_) | Self::Water(_) => crate::catalog::SfxCategory::Nature,
            Self::EngineRpm(_) => crate::catalog::SfxCategory::Vehicle,
            Self::MechanicalHum(_) => crate::catalog::SfxCategory::Machine,
        }
    }

    pub fn tag(&self) -> &'static str {
        match self {
            Self::Impact(_) => "impact",
            Self::Footstep(_) => "footstep",
            Self::ClothRustle(_) => "cloth",
            Self::Wind(_) => "wind",
            Self::Rain(_) => "rain",
            Self::Water(_) => "water",
            Self::EngineRpm(_) => "engine",
            Self::MechanicalHum(_) => "hum",
        }
    }
}

fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

fn clamp01(v: f32) -> f32 {
    finite_or(v, 0.5).clamp(0.0, 1.0)
}

/// One adjustable parameter of a generator: the range its renderer accepts and its default.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ParamSpec {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// A whole number (the cylinder count).
    pub integer: bool,
}

const fn param(name: &'static str, min: f32, max: f32, default: f32) -> ParamSpec {
    ParamSpec { name, min, max, default, integer: false }
}

/// Every generator (its serde `kind` tag) with its parameters, for commands and the user interface.
/// The ranges are the ones the renderers below clamp to.
pub const GENERATORS: &[(&str, &[ParamSpec])] = &[
    ("impact", &[param("pitch_hz", 40.0, 800.0, 140.0), param("brightness", 0.0, 1.0, 0.55)]),
    ("footstep", &[param("hardness", 0.0, 1.0, 0.6)]),
    ("cloth_rustle", &[param("density", 0.0, 1.0, 0.5)]),
    ("wind", &[param("intensity", 0.0, 1.0, 0.55)]),
    ("rain", &[param("density", 0.0, 1.0, 0.5)]),
    ("water", &[param("flow", 0.0, 1.0, 0.5)]),
    (
        "engine_rpm",
        &[
            param("rpm_start", 200.0, 8_000.0, 900.0),
            param("rpm_end", 200.0, 8_000.0, 2_400.0),
            ParamSpec { name: "cylinders", min: 1.0, max: 12.0, default: 4.0, integer: true },
            param("load", 0.0, 1.0, 0.5),
        ],
    ),
    ("mechanical_hum", &[param("mains_hz", 40.0, 70.0, 50.0), param("fan_hz", 4.0, 80.0, 18.0)]),
];

/// Render `kind` into a mono buffer of `frames` samples.
pub fn render_mono(kind: &ProceduralKind, sample_rate: u32, frames: usize, seed: u64) -> Result<Vec<f32>, DesignError> {
    check_rate(sample_rate)?;
    if frames == 0 {
        return Err(DesignError::BadDuration);
    }
    let mut rng = Rng::new(seed);
    let mut out = vec![0.0f32; frames];
    match kind {
        ProceduralKind::Impact(p) => render_impact(&mut out, sample_rate, p, &mut rng),
        ProceduralKind::Footstep(p) => render_footstep(&mut out, sample_rate, p, &mut rng),
        ProceduralKind::ClothRustle(p) => render_cloth(&mut out, sample_rate, p, &mut rng),
        ProceduralKind::Wind(p) => render_wind(&mut out, sample_rate, p, &mut rng),
        ProceduralKind::Rain(p) => render_rain(&mut out, sample_rate, p, &mut rng),
        ProceduralKind::Water(p) => render_water(&mut out, sample_rate, p, &mut rng),
        ProceduralKind::EngineRpm(p) => render_engine(&mut out, sample_rate, p, &mut rng),
        ProceduralKind::MechanicalHum(p) => render_hum(&mut out, sample_rate, p, &mut rng),
    }
    for s in &mut out {
        *s = sanitize_sample(*s);
    }
    Ok(out)
}

/// Render `kind` for `duration` at `sample_rate`.
pub fn render_duration(kind: &ProceduralKind, sample_rate: u32, duration: Tick, seed: u64) -> Result<Vec<f32>, DesignError> {
    let frames = duration_frames(duration, sample_rate)?;
    render_mono(kind, sample_rate, frames, seed)
}

fn render_impact(out: &mut [f32], sr: u32, p: &ImpactParams, rng: &mut Rng) {
    let pitch = finite_or(p.pitch_hz, 140.0).clamp(40.0, 800.0);
    let bright = clamp01(p.brightness);
    let mut lp = OnePole::lowpass(sr, 400.0 + bright * 6_000.0);
    let mut phase = 0.0f32;
    let step = 2.0 * std::f32::consts::PI * pitch / sr.max(1) as f32;
    for (i, s) in out.iter_mut().enumerate() {
        let env = exp_decay(i, sr, 0.035 + (1.0 - bright) * 0.04);
        let click = if i < (sr as usize / 400).max(2) { rng.signed() * 0.9 } else { 0.0 };
        let body = sine(phase) * 0.55;
        phase += step;
        let noise = lp.process(rng.signed()) * (0.35 + bright * 0.5);
        *s = (click + body + noise) * env;
    }
}

fn render_footstep(out: &mut [f32], sr: u32, p: &FootstepParams, rng: &mut Rng) {
    let hard = clamp01(p.hardness);
    let heel = ImpactParams { pitch_hz: 90.0 + hard * 80.0, brightness: 0.3 + hard * 0.6 };
    let toe = ImpactParams { pitch_hz: 130.0 + hard * 90.0, brightness: 0.25 + hard * 0.5 };
    let mut a = vec![0.0; out.len()];
    let mut b = vec![0.0; out.len()];
    render_impact(&mut a, sr, &heel, rng);
    render_impact(&mut b, sr, &toe, rng);
    let delay = ((sr as f32) * (0.07 + (1.0 - hard) * 0.04)) as usize;
    for (i, s) in out.iter_mut().enumerate() {
        let t = b.get(i.saturating_sub(delay)).copied().unwrap_or(0.0);
        *s = a.get(i).copied().unwrap_or(0.0) * 0.85 + t * 0.55;
    }
}

fn render_cloth(out: &mut [f32], sr: u32, p: &ClothParams, rng: &mut Rng) {
    let density = clamp01(p.density);
    let mut hp = HighPass::new(sr, 800.0);
    let mut lp = OnePole::lowpass(sr, 4_500.0 + density * 3_000.0);
    let mut walk = 0.4f32;
    for s in out.iter_mut() {
        walk = (walk + rng.signed() * 0.02).clamp(0.05, 1.0);
        let n = lp.process(hp.process(rng.signed()));
        *s = n * walk * (0.25 + density * 0.5);
    }
}

fn render_wind(out: &mut [f32], sr: u32, p: &WindParams, rng: &mut Rng) {
    let intensity = clamp01(p.intensity);
    let mut lp = OnePole::lowpass(sr, 350.0 + intensity * 900.0);
    let mut pink = 0.0f32;
    let mut gust = 0.3f32;
    let lfo_step = 2.0 * std::f32::consts::PI * (0.07 + intensity * 0.08) / sr.max(1) as f32;
    let mut phase = 0.0f32;
    for s in out.iter_mut() {
        pink = lp.process(pink * 0.97 + rng.signed() * 0.15);
        gust = (gust + rng.signed() * 0.004).clamp(0.1, 1.0);
        let lfo = 0.65 + 0.35 * sine(phase);
        phase += lfo_step;
        *s = pink * gust * lfo * (0.3 + intensity * 0.6);
    }
}

fn render_rain(out: &mut [f32], sr: u32, p: &RainParams, rng: &mut Rng) {
    let density = clamp01(p.density);
    let mut lp = OnePole::lowpass(sr, 6_000.0);
    let drop_p = 0.002 + density * 0.012;
    let mut drop_env = 0.0f32;
    let mut drop_hp = HighPass::new(sr, 1_500.0);
    for s in out.iter_mut() {
        let hiss = lp.process(rng.signed()) * (0.04 + density * 0.06);
        if rng.next_f32() < drop_p {
            drop_env = 0.4 + rng.next_f32() * 0.6;
        }
        let drop = drop_hp.process(rng.signed()) * drop_env;
        drop_env *= 0.92;
        *s = hiss + drop * 0.45;
    }
}

fn render_water(out: &mut [f32], sr: u32, p: &WaterParams, rng: &mut Rng) {
    let flow = clamp01(p.flow);
    let mut lp = OnePole::lowpass(sr, 700.0 + flow * 1_400.0);
    let mut bubble_env = 0.0f32;
    let mut phase = 0.0f32;
    let mut freq = 600.0f32;
    for s in out.iter_mut() {
        let stream = lp.process(rng.signed()) * (0.2 + flow * 0.35);
        if rng.next_f32() < 0.0015 + flow * 0.004 {
            bubble_env = 0.3 + rng.next_f32() * 0.5;
            freq = 400.0 + rng.next_f32() * 1_400.0;
        }
        let bub = sine(phase) * bubble_env;
        phase += 2.0 * std::f32::consts::PI * freq / sr.max(1) as f32;
        bubble_env *= 0.96;
        *s = stream + bub * 0.25;
    }
}

fn render_engine(out: &mut [f32], sr: u32, p: &EngineParams, rng: &mut Rng) {
    let rpm0 = finite_or(p.rpm_start, 900.0).clamp(200.0, 8_000.0);
    let rpm1 = finite_or(p.rpm_end, 2_400.0).clamp(200.0, 8_000.0);
    let cyl = p.cylinders.clamp(1, 12) as f32;
    let load = clamp01(p.load);
    let mut phases = [0.0f32; 8];
    let mut lp = OnePole::lowpass(sr, 1_200.0 + load * 2_500.0);
    let n = out.len().max(1) as f32;
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f32 / n;
        let rpm = rpm0 + (rpm1 - rpm0) * t;
        let fire_hz = (rpm / 60.0) * (cyl / 2.0);
        let mut acc = 0.0f32;
        for (h, phase) in phases.iter_mut().enumerate() {
            let harm = (h + 1) as f32;
            let amp = (1.0 / harm) * (0.35 + load * 0.4);
            acc += sine(*phase) * amp;
            *phase += 2.0 * std::f32::consts::PI * fire_hz * harm / sr.max(1) as f32;
        }
        let noise = lp.process(rng.signed()) * (0.08 + load * 0.12);
        *s = acc * 0.22 + noise;
    }
}

fn render_hum(out: &mut [f32], sr: u32, p: &HumParams, rng: &mut Rng) {
    let mains = finite_or(p.mains_hz, 50.0).clamp(40.0, 70.0);
    let fan = finite_or(p.fan_hz, 18.0).clamp(4.0, 80.0);
    let mut p1 = 0.0f32;
    let mut p2 = 0.0f32;
    let mut p3 = 0.0f32;
    let mut pf = 0.0f32;
    let mut lp = OnePole::lowpass(sr, 2_000.0);
    let step = |hz: f32| 2.0 * std::f32::consts::PI * hz / sr.max(1) as f32;
    for s in out.iter_mut() {
        let hum = sine(p1) * 0.45 + sine(p2) * 0.18 + sine(p3) * 0.08;
        p1 += step(mains);
        p2 += step(mains * 2.0);
        p3 += step(mains * 3.0);
        let fan_am = 0.7 + 0.3 * sine(pf);
        pf += step(fan);
        let air = lp.process(rng.signed()) * 0.08;
        *s = (hum + air) * fan_am;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::DEFAULT_SAMPLE_RATE;

    fn kinds() -> Vec<ProceduralKind> {
        vec![
            ProceduralKind::Impact(ImpactParams::default()),
            ProceduralKind::Footstep(FootstepParams::default()),
            ProceduralKind::ClothRustle(ClothParams::default()),
            ProceduralKind::Wind(WindParams::default()),
            ProceduralKind::Rain(RainParams::default()),
            ProceduralKind::Water(WaterParams::default()),
            ProceduralKind::EngineRpm(EngineParams::default()),
            ProceduralKind::MechanicalHum(HumParams::default()),
        ]
    }

    #[test]
    fn the_parameter_table_builds_every_generator_with_its_defaults() {
        let built: Vec<ProceduralKind> = GENERATORS
            .iter()
            .map(|(kind, params)| {
                let mut v = serde_json::Map::new();
                v.insert("kind".into(), (*kind).into());
                for p in *params {
                    let d = if p.integer { serde_json::Value::from(p.default as u64) } else { serde_json::Value::from(p.default) };
                    v.insert(p.name.into(), d);
                }
                serde_json::from_value(serde_json::Value::Object(v)).unwrap()
            })
            .collect();
        assert_eq!(built, kinds());
    }

    #[test]
    fn every_generator_is_deterministic_finite_and_audible() {
        let frames = 2_048;
        for kind in kinds() {
            let a = render_mono(&kind, DEFAULT_SAMPLE_RATE, frames, 7).unwrap();
            let b = render_mono(&kind, DEFAULT_SAMPLE_RATE, frames, 7).unwrap();
            assert_eq!(a, b, "{kind:?}");
            let c = render_mono(&kind, DEFAULT_SAMPLE_RATE, frames, 8).unwrap();
            assert_ne!(a, c, "{kind:?} should change with seed");
            assert!(a.iter().all(|s| s.is_finite()), "{kind:?}");
            let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.001, "{kind:?} was silent");
        }
    }
}
