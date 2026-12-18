// SPDX-License-Identifier: GPL-3.0-or-later
//! One-knob effects (CFA4-SHADERS-001 H4): Quick Glitch (Video Effects ▸ Glitch) and Kaleidoscope Mirror
//! (Video Effects ▸ Distort), both GPU-capable [`FxOp`]s.
//!
//! CFA4's own code. Glitch follows the idea of glitch-this (MIT; band shifts, channel shift and
//! scan lines in one effect), Kaleidoscope the mirror-wedge math of CFA4's own Kaleidoscope
//! transition (`transitions/grunge.rs`); no code was taken from glitch-this.

use rayon::prelude::*;

use super::{bv, fv};
use crate::effects::FxCtx;
use crate::gpufx::FxOp;
use crate::image::Image;
use crate::vfx::glitch::{state_at, stream_base};
use cfa4_project::EffectInstance;

/// Keeps the Glitch effect's random sequence apart from the other Glitch effects'.
pub const STREAM_QUICK_GLITCH: u32 = 0x6C17;

fn fin(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

fn pct(e: &EffectInstance, id: &str, cx: &FxCtx<'_>) -> f32 {
    (fin(fv(e, id, cx), 0.0) / 100.0).clamp(0.0, 1.0)
}

/// The time step for an effect that re-rolls `rate` times a second (0 = never).
fn step(cx: &FxCtx<'_>, rate: f32) -> u32 {
    let t = cx.seconds * f64::from(fin(rate, 0.0).max(0.0));
    if t.is_finite() && t > 0.0 { (t.floor() % 4.0e9) as u32 } else { 0 }
}

/// glitchESP's xorshift32 step (`fx.wgsl` `glitch_next`).
fn next(st: &mut u32) -> u32 {
    let mut x = *st;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *st = x;
    x
}

/// Evaluate Glitch or Kaleidoscope (None: neither).
pub(crate) fn eval(e: &EffectInstance, cx: &FxCtx<'_>, w: usize, h: usize) -> Option<FxOp> {
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    Some(match e.effect.as_str() {
        "quick_glitch" => {
            let amount = pct(e, "amount", cx);
            let seed = fin(fv(e, "seed", cx), 0.0).clamp(0.0, 1.0e6) as u32;
            let base = stream_base(seed, step(cx, fv(e, "rate", cx)), STREAM_QUICK_GLITCH);
            let h32 = h.clamp(1, 1 << 30) as u32;
            let lo = (h32 / 40).max(1);
            let hi = (h32 / 8).max(lo);
            let bh = lo + state_at(base, u32::MAX) % (hi - lo + 1);
            let maxs = (amount * 0.15 * wf).round() as i32;
            let mag = (pct(e, "channel", cx) * 0.02 * wf).round() as i32;
            let cs = if state_at(base, u32::MAX - 1) & 1 == 0 { mag } else { -mag };
            FxOp::QuickGlitch { base, bh, prob: amount, maxs, cs, scan: bv(e, "scanlines") }
        }
        "kaleidoscope_mirror" => {
            let v = e.param("center").map(|p| p.vec2_at(cx.t));
            let at = |c: Option<f64>, half: f32| match c {
                Some(c) if c.is_finite() => fin(c as f32 * cx.px_scale, half).clamp(-wf.max(hf), 2.0 * wf.max(hf)),
                _ => half,
            };
            let segments = fin(fv(e, "segments", cx), 6.0).round().clamp(2.0, 32.0);
            let zoom = (fin(fv(e, "zoom", cx), 100.0) / 100.0).clamp(0.25, 10.0);
            FxOp::Kaleidoscope {
                c: [at(v.map(|v| v.x), wf / 2.0), at(v.map(|v| v.y), hf / 2.0)],
                seg: std::f32::consts::TAU / segments,
                rot: fin(fv(e, "rotation", cx), 0.0).rem_euclid(360.0).to_radians(),
                inv_zoom: 1.0 / zoom,
            }
        }
        _ => return None,
    })
}

/// The Glitch effect's horizontal shift for one band.
pub fn glitch_band_shift(base: u32, band: u32, prob: f32, maxs: i32) -> i32 {
    let mut st = state_at(base, band);
    let r = (next(&mut st) >> 8) as f32 * (1.0 / 16_777_216.0);
    if r >= prob || maxs <= 0 {
        return 0;
    }
    let span = (maxs as u32).saturating_mul(2).saturating_add(1);
    -maxs + (next(&mut st) % span) as i32
}

/// Glitch: random horizontal band shifts (wrapping), a red/blue channel split of `cs` pixels
/// and, with `scan`, every other line at half brightness.
pub fn quick_glitch(img: &mut Image, base: u32, bh: u32, prob: f32, maxs: i32, cs: i32, scan: bool) {
    if (prob <= 0.0 || maxs <= 0) && cs == 0 && !scan {
        return;
    }
    let (w, h) = (img.w, img.h);
    if w == 0 || h == 0 || img.px.len() != w * h * 4 || w > i32::MAX as usize {
        return;
    }
    let wi = w as i32;
    let bh = bh.max(1);
    let src = img.clone();
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let shift = glitch_band_shift(base, y as u32 / bh, prob, maxs);
        let get = |x: i32| src.get(x.rem_euclid(wi) as usize, y);
        let dim = if scan && y % 2 == 1 { 0.5 } else { 1.0 };
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let sx = x as i32 - shift;
            let g = get(sx);
            let r = get(sx.saturating_add(cs));
            let b = get(sx.saturating_sub(cs));
            d.copy_from_slice(&[r[0] * dim, g[1] * dim, b[2] * dim, g[3]]);
        }
    });
}

/// Kaleidoscope: the frame folded into mirrored wedges of angle `seg` around `c`.
pub fn kaleidoscope(img: &mut Image, c: [f32; 2], seg: f32, rot: f32, inv_zoom: f32) {
    if ![c[0], c[1], seg, rot, inv_zoom].iter().all(|v| v.is_finite()) || seg <= 0.0 {
        return;
    }
    let w = img.w;
    if w == 0 || img.h == 0 || img.px.len() != w * img.h * 4 {
        return;
    }
    let src = img.clone();
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let (rx, ry) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
            let r = (rx * rx + ry * ry).sqrt() * inv_zoom;
            let th = ry.atan2(rx) - rot;
            let m = th - seg * (th / seg).floor();
            let a = (m - seg * 0.5).abs() + rot;
            d.copy_from_slice(&src.sample_bilinear_clamped(c[0] + r * a.cos(), c[1] + r * a.sin()));
        }
    });
}

#[cfg(test)]
mod tests;
