// SPDX-License-Identifier: GPL-3.0-or-later
//! Colour looks in the Creative Looks folder (CFA4-SHADERS-001 H5): Duotone, Gradient Map and
//! Night Vision, all GPU-capable [`FxOp`]s.
//!
//! CFA4's own code. The ideas come from vfx-js (Duotone, MIT), pyeffects (Pop Art gradient map,
//! MIT) and UnityVisualizations (night vision, Apache-2.0), reviewed in the shader repo reviews;
//! no code was taken from them. Like Tint, the looks work on the display-encoded brightness and
//! treat their colours as display-encoded.

use cfa4_color::{linear_to_srgb, luma709};

use crate::effects::{FxCtx, color, dec, enc, f, noise_frame_seed};
use crate::gpufx::{FxOp, pcg3d};
use crate::image::Image;
use cfa4_project::EffectInstance;

fn fin(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

fn rgb(e: &EffectInstance, id: &str, cx: &FxCtx<'_>) -> [f32; 3] {
    let c = color(e, id, cx);
    [fin(c[0], 0.0), fin(c[1], 0.0), fin(c[2], 0.0)]
}

fn pct(e: &EffectInstance, id: &str, cx: &FxCtx<'_>, max: f32) -> f32 {
    (fin(f(e, id, cx), 0.0) / 100.0).clamp(0.0, max)
}

/// Evaluate one of the colour looks (None: not one of them).
pub(crate) fn eval(e: &EffectInstance, cx: &FxCtx<'_>) -> Option<FxOp> {
    Some(match e.effect.as_str() {
        "duotone" => {
            let signed = |id: &str| (fin(f(e, id, cx), 0.0) / 100.0).clamp(-1.0, 1.0);
            FxOp::Duotone {
                sh: rgb(e, "shadow_color", cx),
                hi: rgb(e, "highlight_color", cx),
                // -100 flattens to mid grey, +100 doubles the contrast
                k: 1.0 + signed("contrast"),
                // balance moves the middle of the ramp: +100 brightens (gamma 1/4), -100 darkens (4)
                g: 4f32.powf(-signed("balance")),
                blend: pct(e, "blend", cx, 1.0),
            }
        }
        "gradient_map" => FxOp::GradientMap {
            sh: rgb(e, "shadow_color", cx),
            mid: rgb(e, "midtone_color", cx),
            hi: rgb(e, "highlight_color", cx),
            m: pct(e, "midpoint", cx, 1.0).clamp(0.01, 0.99),
            blend: pct(e, "blend", cx, 1.0),
        },
        "night_vision" => {
            let t = noise_frame_seed(cx);
            FxOp::NightVision {
                tint: rgb(e, "color", cx),
                gain: pct(e, "gain", cx, 8.0),
                noise: pct(e, "noise", cx, 1.0),
                vignette: pct(e, "vignette", cx, 1.0),
                seed: (t ^ (t >> 32)) as u32,
            }
        }
        _ => return None,
    })
}

/// The display-encoded brightness of a straight linear colour (Tint's ramp position).
fn level(c: [f32; 3]) -> f32 {
    linear_to_srgb(luma709(c[0], c[1], c[2]).max(0.0))
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Duotone: brightness (contrast `k` about the middle, then gamma `g`) ramps from `sh` to `hi`.
pub fn duotone(img: &mut Image, sh: [f32; 3], hi: [f32; 3], k: f32, g: f32, blend: f32) {
    if blend >= 1.0 || ![k, g, blend].iter().chain(&sh).chain(&hi).all(|v| v.is_finite()) {
        return;
    }
    img.map_rgb(|c, _, _| {
        let t = ((level(c) - 0.5) * k + 0.5).clamp(0.0, 1.0).powf(g);
        let e = enc(c);
        dec(mix3(mix3(sh, hi, t), e, blend))
    });
}

/// Gradient Map: brightness picks a colour on the shadow → midtone → highlight ramp, with the
/// midtone at `m`.
pub fn gradient_map(img: &mut Image, sh: [f32; 3], mid: [f32; 3], hi: [f32; 3], m: f32, blend: f32) {
    if blend >= 1.0 || ![m, blend].iter().chain(&sh).chain(&mid).chain(&hi).all(|v| v.is_finite()) || m <= 0.0 || m >= 1.0 {
        return;
    }
    img.map_rgb(|c, _, _| {
        let t = level(c).clamp(0.0, 1.0);
        let g = if t < m { mix3(sh, mid, t / m) } else { mix3(mid, hi, (t - m) / (1.0 - m)) };
        dec(mix3(g, enc(c), blend))
    });
}

/// Night Vision's per-pixel noise in -0.5..0.5 (`fx.wgsl` mirrors it).
pub fn night_noise(x: usize, y: usize, seed: u32) -> f32 {
    (pcg3d(x as u32, y as u32, seed) >> 8) as f32 * (1.0 / 16_777_216.0) - 0.5
}

/// Night Vision: amplified brightness with noise, darkened towards the corners, in `tint`.
pub fn night_vision(img: &mut Image, tint: [f32; 3], gain: f32, noise: f32, vignette: f32, seed: u32) {
    if ![gain, noise, vignette].iter().chain(&tint).all(|v| v.is_finite()) {
        return;
    }
    let (w, h) = (img.w as f32, img.h as f32);
    img.map_rgb(|c, x, y| {
        let mut v = level(c) * gain + night_noise(x, y, seed) * noise;
        let dx = (x as f32 + 0.5) / w * 2.0 - 1.0;
        let dy = (y as f32 + 0.5) / h * 2.0 - 1.0;
        v *= 1.0 - vignette * ((dx * dx + dy * dy) * 0.5).min(1.0);
        let v = v.max(0.0);
        dec([tint[0] * v, tint[1] * v, tint[2] * v])
    });
}

#[cfg(test)]
mod tests;
