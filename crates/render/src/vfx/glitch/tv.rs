// SPDX-License-Identifier: GPL-3.0-or-later
//! Analog TV faults in the Glitch folder (CFA4-SHADERS-001 H2): Vertical Sync Roll, TV Reception
//! and Old TV. CFA4's own code; the effect ideas come from the glitch-effect review
//! (Video-Glitcher's "vertical sync roll" and "TV reception", the X-PostProcessing Library's
//! "Old TV"), no code or formulas were taken from them.
//!
//! Noise uses the Glitch folder's generator ([`super::state_at`]), one state per pixel, so the CPU
//! and `fx.wgsl` draw the same values.

use rayon::prelude::*;

use super::{Rng, fin, seed_of, state_at, step, stream_base, usable};
use crate::effects::FxCtx;
use crate::gpufx::FxOp;
use crate::image::Image;
use crate::vfx::{dec, enc, fv, luma};
use cfa4_project::EffectInstance;

/// Generator streams (`fx.wgsl` uses the same numbers).
pub const STREAM_RECEPTION: u32 = 0x7E1E;
pub const STREAM_OLD_TV: u32 = 0x01D7;

/// The frame clock: one time step per frame of the sequence.
fn frame_step(cx: &FxCtx<'_>) -> u32 {
    let fps = if cx.frame_rate.is_finite() && cx.frame_rate > 0.0 { cx.frame_rate as f32 } else { 24.0 };
    step(cx, fps)
}

fn frac(e: &EffectInstance, id: &str, cx: &FxCtx<'_>, max: f32) -> f32 {
    (fin(fv(e, id, cx), 0.0) / 100.0).clamp(0.0, max)
}

/// Evaluate one of the analog TV effects (None: not one of them).
pub(crate) fn eval(e: &EffectInstance, cx: &FxCtx<'_>, w: usize, h: usize) -> Option<FxOp> {
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    Some(match e.effect.as_str() {
        "vertical_sync_roll" => {
            let bar = (frac(e, "bar", cx, 1.0) * hf).round() as u32;
            let total = h as u64 + u64::from(bar);
            let speed = f64::from(fin(fv(e, "speed", cx), 0.0).clamp(-1000.0, 1000.0));
            let pos = (cx.seconds * speed).rem_euclid(1.0);
            let off = if pos.is_finite() { ((pos * total as f64).floor() as u64).min(total.saturating_sub(1)) as u32 } else { 0 };
            let tear = fin(fin(fv(e, "tear", cx), 0.0).max(0.0) * cx.px_scale, 0.0).min(wf);
            FxOp::SyncRoll { off, bar, tear }
        }
        "tv_reception" => {
            let dx = fin(fin(fv(e, "ghost_offset", cx), 0.0) * cx.px_scale, 0.0).clamp(-4.0 * wf, 4.0 * wf);
            let frame = frame_step(cx);
            FxOp::TvReception {
                base: stream_base(seed_of(e, cx), frame, STREAM_RECEPTION),
                ghost_dx: dx,
                ghost: frac(e, "ghost", cx, 1.0),
                snow: frac(e, "snow", cx, 1.0),
                interference: frac(e, "interference", cx, 1.0),
                // the bands crawl up the picture, a little every frame
                phase: (f64::from(frame) * 0.37).rem_euclid(std::f64::consts::TAU) as f32,
            }
        }
        "old_tv" => {
            let base = stream_base(seed_of(e, cx), frame_step(cx), STREAM_OLD_TV);
            let flicker = frac(e, "flicker", cx, 1.0);
            let gain = 1.0 + (Rng(state_at(base, u32::MAX)).f() * 2.0 - 1.0) * flicker * 0.25;
            FxOp::OldTv { base, vignette: frac(e, "vignette", cx, 1.0), noise: frac(e, "noise", cx, 1.0), gain, sat: frac(e, "saturation", cx, 2.0) }
        }
        _ => return None,
    })
}

/// Vertical Sync Roll: the picture rolls down by `off` rows of a strip `h + bar` rows tall, with a
/// black sync bar `bar` rows high between the copies; the rows just under the bar are torn
/// sideways by up to `tear` pixels (fading out over `bar` rows). Whole rows and pixels are copied.
pub fn sync_roll(img: &mut Image, off: u32, bar: u32, tear: f32) {
    if !usable(img) || !tear.is_finite() || (off == 0 && bar == 0) {
        return;
    }
    let (w, h) = (img.w, img.h);
    let bar = (bar as usize).min(h);
    let total = h + bar;
    let src = img.clone();
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let q = (y + off as usize) % total;
        if q >= h {
            for o in row.chunks_exact_mut(4) {
                o.copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
            }
            return;
        }
        let shift = tear_shift(q as u32, bar as u32, tear) as i64;
        let Some(srow) = src.px.get(q * w * 4..(q + 1) * w * 4) else { return };
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let sx = (x as i64 - shift).clamp(0, w as i64 - 1) as usize;
            if let Some(p) = srow.get(sx * 4..sx * 4 + 4) {
                o.copy_from_slice(p);
            }
        }
    });
}

/// The sideways tear of source row `q` (whole pixels). `fx.wgsl` mirrors it.
pub fn tear_shift(q: u32, bar: u32, tear: f32) -> i32 {
    if bar == 0 || q >= bar {
        return 0;
    }
    (tear * (1.0 - q as f32 / bar as f32)).round() as i32
}

/// TV Reception: a faint ghost of the picture `ghost_dx` pixels to the right (multipath), snow
/// (each pixel drawn towards its own random grey by `snow`) and interference bands crawling up
/// the picture, on sRGB-encoded straight colour.
#[allow(clippy::too_many_arguments)]
pub fn tv_reception(img: &mut Image, base: u32, ghost_dx: f32, ghost: f32, snow: f32, interference: f32, phase: f32) {
    if !usable(img) || ![ghost_dx, ghost, snow, interference, phase].iter().all(|v| v.is_finite()) {
        return;
    }
    if ghost <= 0.0 && snow <= 0.0 && interference <= 0.0 {
        return;
    }
    let w = img.w;
    let src = img.clone();
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let s = src.get(x, y);
            let g = src.sample_bilinear_clamped(x as f32 + 0.5 - ghost_dx, y as f32 + 0.5);
            let p: [f32; 4] = std::array::from_fn(|i| s[i] + (g[i] - s[i]) * ghost);
            let a = p[3];
            if a <= 1e-6 {
                o.copy_from_slice(&p);
                continue;
            }
            let n = Rng(state_at(base, (y as u32).wrapping_mul(w as u32).wrapping_add(x as u32))).f();
            let band = interference * 0.12 * (y as f32 * 0.9 + x as f32 * 0.05 - phase).sin();
            let e = enc([p[0] / a, p[1] / a, p[2] / a]).map(|v| v + (n - v) * snow * 0.8 + band);
            let c = dec(e);
            o.copy_from_slice(&[c[0] * a, c[1] * a, c[2] * a, a]);
        }
    });
}

/// Old TV: colour drained to `sat`, brightness scaled by `gain` (the flicker), mono noise of up to
/// ±`noise` / 2 and a vignette darkening the corners by `vignette`, on sRGB-encoded straight colour.
pub fn old_tv(img: &mut Image, base: u32, vignette: f32, noise: f32, gain: f32, sat: f32) {
    if !usable(img) || ![vignette, noise, gain, sat].iter().all(|v| v.is_finite()) {
        return;
    }
    if vignette <= 0.0 && noise <= 0.0 && gain == 1.0 && sat == 1.0 {
        return;
    }
    let (w, h) = (img.w, img.h);
    img.map_rgb(|c, x, y| {
        let e = enc(c);
        let l = luma(e);
        let n = (Rng(state_at(base, (y as u32).wrapping_mul(w as u32).wrapping_add(x as u32))).f() * 2.0 - 1.0) * noise * 0.5;
        let (u, v) = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, (y as f32 + 0.5) / h as f32 * 2.0 - 1.0);
        let vf = 1.0 - vignette * (u * u + v * v) * 0.5;
        dec(e.map(|ch| ((l + (ch - l) * sat) * gain + n) * vf))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_project::{ParamValue, find_effect};

    fn cx(seconds: f64) -> FxCtx<'static> {
        FxCtx {
            t: cfa4_time::Tick::ZERO,
            px_scale: 1.0,
            mask_scale: 1.0,
            seconds,
            timecode: "01:00:00:00",
            clip_name: "clip",
            project: None,
            env: None,
            frame_rate: 24.0,
            working: cfa4_color::WorkingSpace::Rec709,
        }
    }

    fn inst(id: &str) -> EffectInstance {
        find_effect(id).unwrap_or_else(|| panic!("no effect {id}")).instance()
    }

    fn setf(e: &mut EffectInstance, k: &str, v: f64) {
        e.params.get_mut(k).unwrap_or_else(|| panic!("{}: no param {k}", e.effect)).value = ParamValue::Float(v);
    }

    fn picture(w: usize, h: usize) -> Image {
        let mut img = Image::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let c = [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32, ((x * 7 + y * 13) % 17) as f32 / 17.0];
                img.px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 1.0]);
            }
        }
        img
    }

    fn run(e: &EffectInstance, img: &Image, seconds: f64) -> Image {
        let mut o = img.clone();
        crate::effects::apply(&mut o, e, &cx(seconds));
        o
    }

    const IDS: [&str; 3] = ["vertical_sync_roll", "tv_reception", "old_tv"];

    #[test]
    fn tv_effects_sit_in_the_glitch_folder() {
        for id in IDS {
            let d = find_effect(id).unwrap_or_else(|| panic!("{id}"));
            assert_eq!(d.category, cfa4_project::effect::GLITCH, "{id}");
            assert!(cfa4_project::effect::CFA4_OWN.contains(&id), "{id}");
        }
    }

    #[test]
    fn sync_roll_moves_rows_down_and_draws_the_bar() {
        let img = picture(10, 20);
        let mut e = inst("vertical_sync_roll");
        setf(&mut e, "bar", 10.0); // 2 rows
        setf(&mut e, "tear", 0.0);
        setf(&mut e, "speed", 1.0);
        // a quarter of the way through a roll of 22 rows: 5 rows on
        let o = run(&e, &img, 0.25);
        let row = |im: &Image, y: usize| (0..10).map(|x| im.get(x, y)).collect::<Vec<_>>();
        for y in 0..15 {
            assert_eq!(row(&o, y), row(&img, y + 5), "row {y}");
        }
        for y in 15..17 {
            assert!(row(&o, y).iter().all(|p| *p == [0.0, 0.0, 0.0, 1.0]), "bar row {y}");
        }
        assert_eq!(row(&o, 17), row(&img, 0));
        // the tear pushes the first row under the bar sideways
        setf(&mut e, "tear", 3.0);
        let o = run(&e, &img, 0.25);
        assert_eq!(o.get(5, 17), img.get(2, 0));
    }

    #[test]
    fn reception_ghost_and_old_tv_change_the_picture_within_bounds() {
        let img = picture(24, 16);
        let mut e = inst("tv_reception");
        setf(&mut e, "snow", 0.0);
        setf(&mut e, "interference", 0.0);
        setf(&mut e, "ghost", 50.0);
        setf(&mut e, "ghost_offset", 4.0);
        let o = run(&e, &img, 0.0);
        // half the picture, half its copy 4 pixels to the left
        let (s, g, p) = (img.get(10, 5), img.get(6, 5), o.get(10, 5));
        for i in 0..4 {
            assert!((p[i] - (s[i] + g[i]) / 2.0).abs() < 1e-3, "{i}: {p:?}");
        }
        // Old TV with no colour is grey, darker in the corners than in the middle
        let mut e = inst("old_tv");
        setf(&mut e, "saturation", 0.0);
        setf(&mut e, "noise", 0.0);
        setf(&mut e, "flicker", 0.0);
        setf(&mut e, "vignette", 100.0);
        let mut flat = Image::new(16, 16);
        for p in flat.px.as_chunks_mut::<4>().0 {
            *p = [0.4, 0.2, 0.1, 1.0];
        }
        let o = run(&e, &flat, 0.0);
        for p in o.px.as_chunks::<4>().0 {
            assert!((p[0] - p[1]).abs() < 1e-5 && (p[1] - p[2]).abs() < 1e-5, "{p:?}");
        }
        assert!(o.get(0, 0)[0] < o.get(8, 8)[0]);
    }

    #[test]
    fn hostile_parameters_and_tiny_frames_stay_finite() {
        let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0e300, 1.0e300, 1.0e30, -1.0e30, 3.0e9, 0.0];
        for id in IDS {
            let d = find_effect(id).unwrap_or_else(|| panic!("{id}"));
            for (w, h) in [(1, 1), (1, 5), (5, 1), (3, 2), (33, 17)] {
                let img = picture(w, h);
                for v in bad {
                    let mut e = d.instance();
                    for p in &d.params {
                        if matches!(p.default, ParamValue::Float(_)) {
                            setf(&mut e, p.id, v);
                        }
                    }
                    for t in [0.0, 1.0e12, f64::NAN] {
                        let o = run(&e, &img, t);
                        assert_eq!((o.w, o.h), (w, h));
                        assert!(o.px.iter().all(|v| v.is_finite()), "{id} {w}x{h} {v} {t}");
                    }
                }
            }
        }
    }
}
