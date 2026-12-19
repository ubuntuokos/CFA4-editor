// SPDX-License-Identifier: GPL-3.0-or-later
//! Adaptive Sharpen (CFA4-SHADERS-001 SP2): contrast-adaptive sharpening in Blur & Sharpen, for
//! upscaled footage, where plain sharpening rings and clips.
//!
//! CFA4's own code after the public idea of AMD's contrast-adaptive sharpening (as described for
//! the MIT `meridian-shaders` pack; no code was taken): each channel is sharpened with its four
//! neighbours, less where the neighbourhood already spans much of the range, so edges neither
//! ring nor clip. `Limit` keeps the result inside the neighbourhood's own range. It works on the
//! display-encoded straight colour, like Sharpen's look; `packaging/mpv-shaders/
//! cfa4-adaptive-sharpen.glsl` is the same filter for playback.

use cfa4_project::EffectInstance;
use rayon::prelude::*;

use crate::effects::{FxCtx, dec, enc, f};
use crate::gpufx::FxOp;
use crate::image::Image;

/// Evaluate Adaptive Sharpen.
pub(crate) fn eval(e: &EffectInstance, cx: &FxCtx<'_>) -> Option<FxOp> {
    if e.effect != "adaptive_sharpen" {
        return None;
    }
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    Some(FxOp::AdaptiveSharpen { amount: (fin(f(e, "amount", cx)) / 100.0).clamp(0.0, 4.0), limit: (fin(f(e, "limit", cx)) / 100.0).clamp(0.0, 1.0) })
}

/// One display-encoded channel: centre `c`, neighbours `n`, `s`, `e`, `w` (`fx.wgsl` mirrors it).
pub fn channel(c: f32, n: f32, s: f32, e: f32, w: f32, amount: f32, limit: f32) -> f32 {
    let lo = c.min(n).min(s).min(e).min(w);
    let hi = c.max(n).max(s).max(e).max(w);
    // headroom before clipping, relative to the brightest tap: 0 at a hard edge, 1 in flat areas
    let amp = (lo.min(1.0 - hi) / hi.max(1e-4)).clamp(0.0, 1.0).sqrt();
    let k = -0.2 * amp;
    let sharp = (c + (n + s + e + w) * k) / (1.0 + 4.0 * k);
    let o = c + (sharp - c) * amount;
    let o = o + (o.clamp(lo, hi) - o) * limit;
    o.clamp(0.0, 1.0)
}

/// Adaptive Sharpen over an image (premultiplied linear, alpha kept).
pub fn apply(img: &mut Image, amount: f32, limit: f32) {
    if img.w == 0 || img.h == 0 || !(amount.is_finite() && limit.is_finite()) || amount <= 0.0 {
        return;
    }
    let src = img.clone();
    let w = img.w;
    let tap = |x: isize, y: isize| enc(Image::unpremul(src.get_clamped(x, y)));
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let y = y as isize;
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let a = p[3];
            if a <= 1e-6 {
                continue;
            }
            let x = x as isize;
            let c = enc([p[0] / a, p[1] / a, p[2] / a]);
            let (n, s, e, wv) = (tap(x, y - 1), tap(x, y + 1), tap(x + 1, y), tap(x - 1, y));
            let o = [0usize, 1, 2].map(|i| channel(c[i], n[i], s[i], e[i], wv[i], amount, limit));
            let d = dec(o);
            p[0] = d[0] * a;
            p[1] = d[1] * a;
            p[2] = d[2] * a;
        }
    });
}

#[cfg(test)]
mod tests;
