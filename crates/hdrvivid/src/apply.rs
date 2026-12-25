//! Applying a [`ToneCurve`] to a pixel (T/UWA 005.1-2022 sections 9.4 to 9.6): the gain from the
//! maxRGB mapping (formulas 79 to 81) and the colour correction (formulas 82 to 90). Pure, total
//! functions: a degenerate input gives a finite result, never a panic or a NaN.
//!
//! Input is a PQ-coded RGB triple in `0..=1`; the output is the linear light, as a fraction of
//! 10000 cd/m2 (the standard's `f_color`). The post-processing of 9.6 is the identity.

use crate::Body;
use crate::tonemap::{ToneCurve, pq_eotf};

/// Replaces a non-finite value with `0.0`.
fn fin(x: f64) -> f64 {
    if x.is_finite() { x } else { 0.0 }
}

/// The inverse of `pq_eotf` (ST 2084 inverse EOTF): linear light (fraction of 10000 cd/m2) to the
/// PQ-coded value in `0..=1`.
pub fn pq_oetf(y: f64) -> f64 {
    const M1: f64 = 2610.0 / 16384.0;
    const M2: f64 = 2523.0 / 4096.0 * 128.0;
    const C1: f64 = 3424.0 / 4096.0;
    const C2: f64 = 2413.0 / 4096.0 * 32.0;
    const C3: f64 = 2392.0 / 4096.0 * 32.0;
    if !y.is_finite() {
        return 0.0;
    }
    let p = y.clamp(0.0, 1.0).powf(M1);
    fin(((C1 + C2 * p) / (1.0 + C3 * p)).powf(M2)).clamp(0.0, 1.0)
}

/// The colour correction parameters (formulas 83, 84 and 86; `None` is `color_saturation_mapping_flag` 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorCorrection {
    /// `C0 = color_saturation_gain[0]`.
    pub c0: f64,
    /// `C1 = color_saturation_gain[1]` (its upper six bits), 0 when only one gain is transmitted.
    pub c1: f64,
    /// `M = 2^(gain[1] & 3)`.
    pub m: f64,
    /// `color_saturation_num`.
    pub num: usize,
    /// `SatR`, default 0.4.
    pub sat_r: f64,
    /// `TML`: the mastering display maximum in the PQ domain (`MaxDisplayPQ`).
    pub tml: f64,
    /// `RML`: `max_display_mastering_luminance` in the PQ domain.
    pub rml: f64,
}

impl ColorCorrection {
    /// From the frame's metadata, or `None` when the correction is off or there is no gain.
    pub fn from_body(body: &Body, tml: f64, rml: f64) -> Option<Self> {
        let g = body.color_saturation_gains.as_deref()?;
        let at = |i: usize| g.get(i).copied();
        let c0 = f64::from(at(0)?) / 128.0;
        let (c1, m) = match at(1) {
            Some(v) => (f64::from(v & 0xFC) / 128.0, f64::from(1u32 << (v & 0x3))),
            None => (0.0, 1.0),
        };
        Some(Self { c0, c1, m, num: g.len(), sat_r: 0.4, tml, rml })
    }
}

/// Formulas 80 and 81: the tone mapped linear RGB of the PQ-coded pixel `f`, and the maxRGB pair
/// `(f_max, f_max_tm)` used by the colour correction.
fn dynamic_range(curve: &ToneCurve, f: [f64; 3]) -> ([f64; 3], f64, f64) {
    let f = f.map(|v| fin(v).clamp(0.0, 1.0));
    let f_max = f[0].max(f[1]).max(f[2]);
    let f_max_tm = curve.eval(f_max).clamp(0.0, 1.0);
    let lin_max = pq_eotf(f_max);
    let k = if lin_max > 0.0 { fin(pq_eotf(f_max_tm) / lin_max) } else { 0.0 };
    (f.map(|v| fin(pq_eotf(v) * k)), f_max, f_max_tm)
}

/// The dynamic range conversion of 9.4 alone (no colour correction): linear light out.
pub fn tone_map(curve: &ToneCurve, f: [f64; 3]) -> [f64; 3] {
    dynamic_range(curve, f).0
}

/// The full HDR display tone mapping of one pixel (9.4, 9.5, 9.6).
pub fn tone_map_pixel(curve: &ToneCurve, cc: Option<&ColorCorrection>, f: [f64; 3]) -> [f64; 3] {
    let (tm, f_max, f_max_tm) = dynamic_range(curve, f);
    let Some(cc) = cc else { return tm };
    // Formulas 85 and 86: the tone mapped pixel as a PQ-coded BT.2020 Y'CbCr.
    let pq = tm.map(pq_oetf);
    let y = 0.2627 * pq[0] + 0.6780 * pq[1] + 0.0593 * pq[2];
    let cb = -0.1396 * pq[0] - 0.3604 * pq[1] + 0.5000 * pq[2];
    let cr = 0.5000 * pq[0] - 0.4598 * pq[1] - 0.0402 * pq[2];
    let sca = saturation_scale(curve, cc, f_max, f_max_tm);
    let (cb, cr) = (cb * sca, cr * sca);
    // Formula 89 and 90.
    let r = y + 1.4746 * cr;
    let g = y - 0.1645 * cb - 0.5713 * cr;
    let b = y + 1.8814 * cb - 0.0001 * cr;
    [r, g, b].map(|v| fin(pq_eotf(v.clamp(0.0, 1.0))))
}

/// The colour adjustment coefficient `S_ca` (formulas 86 and 87), in `0..=1`.
fn saturation_scale(curve: &ToneCurve, cc: &ColorCorrection, f_max: f64, f_max_tm: f64) -> f64 {
    if f_max > cc.tml && cc.num >= 2 {
        let tml_tm = curve.eval(cc.tml).clamp(0.0, 1.0);
        let b = if cc.tml > 0.0 { fin((tml_tm / cc.tml).powf(cc.c0)) } else { 1.0 };
        let b = b.clamp(0.8, 1.0);
        let a = if cc.rml > 0.0 { cc.tml / cc.rml } else { 0.0 };
        let top = b - cc.c1 * cc.sat_r;
        let sca = if f_max < cc.rml {
            let den = cc.rml - a * cc.rml;
            let r = if den > 0.0 { ((f_max - a * cc.rml) / den).clamp(0.0, 1.0) } else { 1.0 };
            b - cc.c1 * cc.sat_r * r.powf(cc.m)
        } else {
            top
        };
        fin(sca).clamp(0.0, 1.0)
    } else if f_max > 0.0 {
        fin((f_max_tm / f_max).powf(cc.c0)).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// A 1D lookup of the dynamic range curve over 12-bit PQ codes (`f_max_tm` for each code), for the
/// hot path of a frame: the gain `K` of formula 80 still needs the per-pixel maxRGB.
pub fn curve_lut(curve: &ToneCurve) -> Vec<f32> {
    (0..4096u32).map(|i| curve.eval(f64::from(i) / 4095.0).clamp(0.0, 1.0) as f32).collect()
}
