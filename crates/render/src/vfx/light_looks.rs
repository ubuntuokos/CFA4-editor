// SPDX-License-Identifier: GPL-3.0-or-later
//! Light looks in the Creative Looks folder (CFA4-SHADERS-001 H3): Starburst, Diffraction, Neon,
//! Hue Drift (GPU-capable [`FxOp`]s) and Light Trails (reads earlier frames, CPU).
//!
//! CFA4's own code. The ideas come from glitchESP's effect list (starburst, diffraction, light
//! trails, neon, hue drift; MIT, reviewed in the glitch-effect review); no code or formula was
//! taken from it. Light is added in linear light on premultiplied colour, like the other glows.

use std::f32::consts::TAU;

use rayon::prelude::*;

use super::{chv, dec, enc, fv, luma};
use crate::effects::FxCtx;
use crate::gpufx::FxOp;
use crate::image::Image;
use cfa4_project::EffectInstance;

/// The longest Starburst / Diffraction ray in working pixels (the cost is rays × length).
pub const MAX_RAY: f32 = 200.0;

fn fin(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

fn pct(e: &EffectInstance, id: &str, cx: &FxCtx<'_>, max: f32) -> f32 {
    (fin(fv(e, id, cx), 0.0) / 100.0).clamp(0.0, max)
}

/// Evaluate one of the GPU-capable light looks (None: not one of them).
pub(crate) fn eval(e: &EffectInstance, cx: &FxCtx<'_>, w: usize, h: usize) -> Option<FxOp> {
    let _ = (w, h);
    Some(match e.effect.as_str() {
        "starburst" | "diffraction" => {
            let spectral = e.effect == "diffraction";
            let rays = if spectral { 2 } else { [4u32, 6, 8].get(chv(e, "rays") as usize).copied().unwrap_or(4) };
            let len = (fin(fv(e, "length", cx), 0.0).max(0.0) * cx.px_scale).round();
            let len = fin(len, 0.0).min(MAX_RAY) as u32;
            let angle = fin(fv(e, "angle", cx), 0.0).rem_euclid(360.0).to_radians();
            let mut dirs = [[0.0f32; 2]; 8];
            for (i, d) in dirs.iter_mut().enumerate().take(rays as usize) {
                let a = angle + TAU * i as f32 / rays as f32;
                *d = [a.cos(), a.sin()];
            }
            FxOp::Starburst { thr: pct(e, "threshold", cx, 1.0), len, rays, dirs, gain: pct(e, "intensity", cx, 4.0), spectral }
        }
        "neon" => FxOp::Neon { thr: pct(e, "threshold", cx, 1.0), gain: pct(e, "intensity", cx, 4.0), bg: pct(e, "background", cx, 1.0) },
        "hue_drift" => {
            let speed = f64::from(fin(fv(e, "speed", cx), 0.0).clamp(-1000.0, 1000.0));
            let turn = (f64::from(fin(fv(e, "hue", cx), 0.0)) / 360.0 + cx.seconds * speed).rem_euclid(1.0);
            let spread = fin(fv(e, "spread", cx), 0.0).clamp(-36000.0, 36000.0) / 360.0;
            FxOp::HueDrift { turn: if turn.is_finite() { turn as f32 } else { 0.0 }, spread, blend: pct(e, "blend", cx, 1.0) }
        }
        _ => return None,
    })
}

/// How far over the threshold a straight linear colour is (0..1).
pub fn brightness_over(c: [f32; 3], thr: f32) -> f32 {
    ((luma(c) - thr).max(0.0) / (1.0 - thr).max(1e-3)).min(1.0)
}

/// The rainbow colour at `t` in 0..1 (red to violet). `fx.wgsl` (`spectrum`) mirrors it.
pub fn spectrum(t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0) * 0.8;
    [((t * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0), (2.0 - (t * 6.0 - 2.0).abs()).clamp(0.0, 1.0), (2.0 - (t * 6.0 - 4.0).abs()).clamp(0.0, 1.0)]
}

/// Starburst / Diffraction: every pixel brighter than `thr` sends `rays` streaks `len` pixels
/// long along `dirs`, fading with distance; Diffraction (`spectral`) colours them as a rainbow
/// along the streak. Each pixel gathers the streaks that pass through it and adds them.
#[allow(clippy::too_many_arguments)]
pub fn starburst(img: &mut Image, thr: f32, len: u32, rays: u32, dirs: &[[f32; 2]; 8], gain: f32, spectral: bool) {
    let (w, h) = (img.w, img.h);
    if w == 0 || h == 0 || img.px.len() != w * h * 4 || len == 0 || !(gain.is_finite() && gain > 0.0) || !thr.is_finite() {
        return;
    }
    if !dirs.iter().flatten().all(|v| v.is_finite()) {
        return;
    }
    let len = len.min(MAX_RAY as u32);
    let scale = gain * 3.0 / len as f32;
    let src = img.clone();
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let mut acc = [0.0f32; 3];
            for d in dirs.iter().take(rays.min(8) as usize) {
                for k in 1..=len {
                    let (qx, qy) = ((x as f32 + 0.5 - d[0] * k as f32).floor(), (y as f32 + 0.5 - d[1] * k as f32).floor());
                    if qx < 0.0 || qy < 0.0 || qx >= w as f32 || qy >= h as f32 {
                        break;
                    }
                    let s = src.get(qx as usize, qy as usize);
                    if s[3] <= 1e-6 {
                        continue;
                    }
                    let c = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
                    let b = brightness_over(c, thr);
                    if b <= 0.0 {
                        continue;
                    }
                    let f = 1.0 - k as f32 / (len + 1) as f32;
                    let wgt = f * f * b * s[3];
                    let col = if spectral { spectrum(k as f32 / len as f32).map(|v| v * luma(c)) } else { c };
                    for i in 0..3 {
                        acc[i] += col[i] * wgt;
                    }
                }
            }
            let add = acc.map(|v| v * scale);
            o[0] += add[0];
            o[1] += add[1];
            o[2] += add[2];
            o[3] = o[3].max(add[0].max(add[1]).max(add[2]).min(1.0));
        }
    });
}

/// Hermite step between `e0` and `e1` (`fx.wgsl`'s `smoothstep_fx`).
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The sRGB-encoded luma of a premultiplied pixel (0 where transparent).
fn enc_luma(p: [f32; 4]) -> f32 {
    if p[3] <= 1e-6 { 0.0 } else { luma(enc([p[0] / p[3], p[1] / p[3], p[2] / p[3]])) }
}

/// Neon: edges (a Sobel gradient of the encoded luma over `thr`) light up in their own colour,
/// saturated to full brightness, by `gain`; the rest of the picture is dimmed to `bg`.
pub fn neon(img: &mut Image, thr: f32, gain: f32, bg: f32) {
    let (w, h) = (img.w, img.h);
    if w == 0 || h == 0 || img.px.len() != w * h * 4 || ![thr, gain, bg].iter().all(|v| v.is_finite()) {
        return;
    }
    let src = img.clone();
    let l = |x: i64, y: i64| enc_luma(src.get(x.clamp(0, w as i64 - 1) as usize, y.clamp(0, h as i64 - 1) as usize));
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let y = y as i64;
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let a = o[3];
            if a <= 1e-6 {
                continue;
            }
            let x = x as i64;
            let gx = l(x + 1, y - 1) + 2.0 * l(x + 1, y) + l(x + 1, y + 1) - l(x - 1, y - 1) - 2.0 * l(x - 1, y) - l(x - 1, y + 1);
            let gy = l(x - 1, y + 1) + 2.0 * l(x, y + 1) + l(x + 1, y + 1) - l(x - 1, y - 1) - 2.0 * l(x, y - 1) - l(x + 1, y - 1);
            let g = (gx * gx + gy * gy).sqrt() * 0.25;
            let edge = smoothstep(thr, thr + 0.1, g);
            let e = enc([o[0] / a, o[1] / a, o[2] / a]);
            let m = e[0].max(e[1]).max(e[2]).max(0.05);
            let c = dec([0, 1, 2].map(|i| e[i] * bg + e[i] / m * edge * gain));
            o[0] = c[0] * a;
            o[1] = c[1] * a;
            o[2] = c[2] * a;
        }
    });
}

/// The hue of an sRGB-encoded colour turned by `theta` radians around the grey axis (Rodrigues'
/// rotation about (1, 1, 1) / √3). `fx.wgsl` (`hue_turn`) mirrors it.
pub fn hue_turn(e: [f32; 3], theta: f32) -> [f32; 3] {
    let s = 1.0 / 3f32.sqrt();
    let (cs, sn) = (theta.cos(), theta.sin());
    let cross = [s * (e[2] - e[1]), s * (e[0] - e[2]), s * (e[1] - e[0])];
    let dot = s * s * (e[0] + e[1] + e[2]) * (1.0 - cs);
    [0, 1, 2].map(|i| e[i] * cs + cross[i] * sn + dot)
}

/// Hue Drift: the hue turns by `turn` of a full circle, plus `spread` turns across the width, so
/// the colours drift through the rainbow over time and across the frame; `blend` keeps the
/// original.
pub fn hue_drift(img: &mut Image, turn: f32, spread: f32, blend: f32) {
    if ![turn, spread, blend].iter().all(|v| v.is_finite()) || blend >= 1.0 || (turn == 0.0 && spread == 0.0) {
        return;
    }
    let w = img.w.max(1) as f32;
    img.map_rgb(|c, x, _| {
        let e = enc(c);
        let r = hue_turn(e, TAU * (turn + spread * (x as f32 + 0.5) / w));
        dec([0, 1, 2].map(|i| r[i] + (e[i] - r[i]) * blend))
    });
}

/// Light Trails: the bright parts (over Threshold) of up to Trail Length earlier frames stay
/// behind, each frame back dimmed by Decay; the brightest of them and the current frame wins per
/// channel. Reads earlier frames, so it runs on the CPU.
pub fn light_trails(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let Some(env) = cx.env else { return };
    let n = fin(fv(e, "frames", cx), 0.0).clamp(0.0, 30.0) as usize;
    let thr = pct(e, "threshold", cx, 1.0);
    let decay = pct(e, "decay", cx, 1.0);
    let gain = pct(e, "intensity", cx, 4.0);
    let fps = if cx.frame_rate.is_finite() && cx.frame_rate > 0.0 { cx.frame_rate } else { 24.0 };
    if n == 0 || gain <= 0.0 || decay <= 0.0 || img.w == 0 || img.h == 0 {
        return;
    }
    let mut k_gain = gain;
    for k in 1..=n {
        k_gain *= decay;
        if k_gain < 1e-4 {
            break;
        }
        let Some(f) = env.frame(-(k as f64) / fps, e) else { continue };
        if f.w != img.w || f.h != img.h || f.px.len() != img.px.len() {
            continue;
        }
        img.px.par_chunks_mut(4).zip(f.px.par_chunks(4)).for_each(|(o, s)| {
            if s[3] <= 1e-6 {
                return;
            }
            let c = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
            let b = brightness_over(c, thr) * s[3] * k_gain;
            if b <= 0.0 {
                return;
            }
            for i in 0..3 {
                o[i] = o[i].max(c[i] * b);
            }
            o[3] = o[3].max(b.min(1.0));
        });
    }
}

#[cfg(test)]
mod tests;
