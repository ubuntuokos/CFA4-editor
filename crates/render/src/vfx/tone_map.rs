// SPDX-License-Identifier: GPL-3.0-or-later
//! Tone Map (CFA4-SHADERS-001 SP1): HDR → SDR tone mapping as a clip effect in Color Correction,
//! with a choice of curve, the counterpart of the Cinema Shader Pack's HDR-to-SDR variants.
//!
//! CFA4's own code. The curves are public: ITU-R BT.2390 (the same EETF as
//! `cfa4_color::transform::bt2390_eetf`, here in f32 so the GPU matches it), Krzysztof Narkowicz's 2015
//! rational fit of the ACES filmic curve, and an extended Reinhard curve that reaches white at the
//! source peak ("Soft Filmic"; the idea of a soft, hue-keeping filmic look comes from the MIT
//! `lumora` shader pack, no code was taken). It works on straight linear working values, where
//! 1.0 is reference white (`cfa4_color::REFERENCE_WHITE_NITS`, 203 cd/m²).

use cfa4_color::{REFERENCE_WHITE_NITS, luma709, pq_eotf, pq_inverse_eotf};
use cfa4_project::EffectInstance;

use crate::effects::{FxCtx, choice, f};
use crate::gpufx::FxOp;
use crate::image::Image;

/// Reference white in cd/m² as f32.
const REF: f32 = REFERENCE_WHITE_NITS as f32;
/// Input values are capped here (in reference-white units) before the curves.
const LIMIT: f32 = 1.0e6;

/// The tone curve and its constants, as the GPU step gets them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToneParams {
    /// 0 BT.2390, 1 ACES Filmic, 2 Soft Filmic.
    pub curve: u32,
    /// Linear gain before the curve (2^exposure).
    pub gain: f32,
    /// Source peak in reference-white units (≥ 1).
    pub white: f32,
    /// BT.2390: PQ of the source peak, and the knee start / target maximum relative to it.
    pub smax: f32,
    pub ks: f32,
    pub max_lum: f32,
    /// 0 = per channel, 1 = on max(R,G,B) as a ratio (hue kept).
    pub hue: f32,
    /// Highlight desaturation, 0..1.
    pub desat: f32,
}

impl ToneParams {
    pub fn new(curve: u32, exposure: f32, peak_nits: f32, hue: f32, desat: f32) -> Self {
        let peak = if peak_nits.is_finite() { peak_nits.clamp(REF, 10_000.0) } else { 1000.0 };
        let smax = pq_inverse_eotf(peak / 10_000.0);
        let max_lum = pq_inverse_eotf(REF / 10_000.0) / smax;
        let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
        ToneParams {
            curve: curve.min(2),
            gain: 2f32.powf(fin(exposure, 0.0).clamp(-8.0, 8.0)),
            white: peak / REF,
            smax,
            ks: 1.5 * max_lum - 0.5,
            max_lum,
            hue: fin(hue, 1.0).clamp(0.0, 1.0),
            desat: fin(desat, 0.0).clamp(0.0, 1.0),
        }
    }

    pub fn is_finite(&self) -> bool {
        [self.gain, self.white, self.smax, self.ks, self.max_lum, self.hue, self.desat].iter().all(|v| v.is_finite()) && self.smax > 0.0
    }
}

/// Evaluate Tone Map.
pub(crate) fn eval(e: &EffectInstance, cx: &FxCtx<'_>) -> Option<FxOp> {
    if e.effect != "tone_map" {
        return None;
    }
    Some(FxOp::ToneMap(ToneParams::new(
        choice(e, "curve"),
        f(e, "exposure", cx),
        f(e, "source_peak", cx),
        f(e, "hue_preservation", cx) / 100.0,
        f(e, "highlight_desaturation", cx) / 100.0,
    )))
}

/// BT.2390 EETF on a value in reference-white units, to reference white (`fx.wgsl` mirrors it).
fn bt2390(v: f32, t: &ToneParams) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let e1 = (pq_inverse_eotf((v * REF / 10_000.0).min(1.0)) / t.smax).min(1.0);
    let e2 = if e1 < t.ks {
        e1
    } else {
        let s = (e1 - t.ks) / (1.0 - t.ks);
        let (s2, s3) = (s * s, s * s * s);
        (2.0 * s3 - 3.0 * s2 + 1.0) * t.ks + (s3 - 2.0 * s2 + s) * (1.0 - t.ks) + (-2.0 * s3 + 3.0 * s2) * t.max_lum
    };
    (pq_eotf(e2 * t.smax) * 10_000.0 / REF).min(1.0)
}

/// The tone curve on one value (≥ 0) in reference-white units; the result is in 0..1.
pub fn curve(v: f32, t: &ToneParams) -> f32 {
    // capped far above any source peak, so infinities cannot turn the curves into NaN
    let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, LIMIT) };
    match t.curve {
        0 => bt2390(v, t),
        1 => {
            // Narkowicz 2015, with his 0.6 pre-scale so reference white lands near 0.67
            let x = v * 0.6;
            ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
        }
        _ => {
            let w2 = t.white * t.white;
            (v * (1.0 + v / w2) / (1.0 + v)).min(1.0)
        }
    }
}

/// Tone Map on one straight linear colour (`fx.wgsl` mirrors it).
pub fn map(c: [f32; 3], t: &ToneParams) -> [f32; 3] {
    let x = c.map(|v| (v.max(0.0) * t.gain).min(LIMIT));
    let per = [curve(x[0], t), curve(x[1], t), curve(x[2], t)];
    let m = x[0].max(x[1]).max(x[2]);
    let ratio = if m > 1e-6 {
        let k = curve(m, t) / m;
        [x[0] * k, x[1] * k, x[2] * k]
    } else {
        per
    };
    let mut y = [0usize, 1, 2].map(|i| per[i] + (ratio[i] - per[i]) * t.hue);
    if t.desat > 0.0 {
        let l = luma709(y[0], y[1], y[2]);
        let s = ((l - 0.5) * 2.0).clamp(0.0, 1.0);
        let k = t.desat * s * s;
        for v in &mut y {
            *v += (l - *v) * k;
        }
    }
    [y[0].clamp(0.0, 1.0), y[1].clamp(0.0, 1.0), y[2].clamp(0.0, 1.0)]
}

/// Tone Map over an image.
pub fn apply(img: &mut Image, t: &ToneParams) {
    if !t.is_finite() {
        return;
    }
    img.map_rgb(|c, _, _| map(c, t));
}

#[cfg(test)]
mod tests;
