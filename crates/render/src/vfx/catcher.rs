// SPDX-License-Identifier: GPL-3.0-or-later
//! Shadow / Reflection Catcher (Video Effects ▸ Utility, CFA4's own;
//! CFA4-UNREAL-CAPABILITY-ADAPTATION-001 package D-4/D-5).
//!
//! A catcher layer is a CG render of a ground plane (or any receiving surface): its alpha is the
//! surface, its colour is how the CG scene lights it. Laid over a live-action plate it must show
//! only what the CG objects *add* to the plate, never the surface itself:
//!
//! * **Shadow** keeps the darkening. Where the surface is darker than the unshadowed surface
//!   (`reference`), the output is the shadow colour with the alpha of the darkening; everywhere
//!   else it is transparent, so the plate shows through untouched.
//! * **Reflection** keeps the surface colour scaled by the reflectivity. It is added to the plate
//!   by default (premultiplied colour with zero alpha), or composited over it.
//!
//! Plain per-pixel maths on a premultiplied linear image; no state between frames. Where the
//! unshadowed level (`reference`) comes from is the `reference_mode` (N-2, plan 1.12 §31):
//!
//! * *Automatic* (the default, and what projects saved before the mode existed get): the
//!   `reference` value if it is set, else the brightest surface luma in the frame.
//! * *Fixed Value*: the `reference` value (0 falls back to the frame's brightest surface).
//! * *Brightest Surface Per Frame*: always the frame's brightest surface. It follows the frame, so
//!   it flickers when the brightest area is shadowed in some frames only.
//! * *Measured From First Frame*: the brightest surface of the clip's first frame, the same level
//!   for every frame of the clip. A stored `measured_reference` wins (measured once, kept in the
//!   project); with none stored the first frame is measured on the fly through the clip's
//!   environment, and a frame without an environment falls back to its own brightest surface.
//!
//! An optional *holdout* (`holdout_layer`) is the matte of the CG object on another track: the
//! shadow / reflection is cut out where that matte is opaque, so the surface never darkens or
//! lights the object that casts it.

use rayon::prelude::*;

use super::{bv, chv, cv, fv};
use crate::effects::FxCtx;
use crate::image::Image;
use cfa4_color::luma709;
use cfa4_project::EffectInstance;

/// A finite value clamped to `lo..=hi`, or `fallback`.
fn fin(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

/// Straight colour of a premultiplied pixel and its (sanitised) alpha.
fn straight(p: &[f32]) -> ([f32; 3], f32) {
    let a = fin(p[3], 0.0, 1.0, 0.0);
    if a <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    let g = |v: f32| if v.is_finite() { (v / a).max(0.0) } else { 0.0 };
    ([g(p[0]), g(p[1]), g(p[2])], a)
}

pub(crate) fn catcher(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let mode = chv(e, "mode");
    if mode == 1 {
        reflection(img, e, cx);
    } else {
        shadow(img, e, cx);
    }
    holdout(img, e, cx);
}

/// The brightest straight-colour luma among the surface pixels (alpha > 0) of `img`; 0 when there
/// is no surface. Non-finite pixels are ignored.
pub(crate) fn surface_peak(img: &Image) -> f32 {
    img.px
        .par_chunks_exact(4)
        .map(|p| {
            let (c, a) = straight(p);
            if a > 0.0 { luma709(c[0], c[1], c[2]).max(0.0) } else { 0.0 }
        })
        .reduce(|| 0.0, f32::max)
}

/// The unshadowed level for this frame, per `reference_mode` (see the module docs).
fn reference_level(img: &Image, e: &EffectInstance, cx: &FxCtx<'_>) -> f32 {
    let fixed = fin(fv(e, "reference", cx), 0.0, 1.0e6, 0.0);
    match chv(e, "reference_mode") {
        2 => surface_peak(img),
        3 => {
            let stored = fin(fv(e, "measured_reference", cx), 0.0, 1.0e6, 0.0);
            if stored > 0.0 {
                return stored;
            }
            first_frame_peak(img, e, cx)
        }
        // 0 = automatic, 1 = fixed: a set value wins, else the frame's own brightest surface
        _ => {
            if fixed > 0.0 {
                fixed
            } else {
                surface_peak(img)
            }
        }
    }
}

/// The brightest surface of the clip's first frame (the catcher's own input there), or of `img`
/// when this is the first frame or the clip's surroundings are unknown.
fn first_frame_peak(img: &Image, e: &EffectInstance, cx: &FxCtx<'_>) -> f32 {
    let Some(env) = cx.env else { return surface_peak(img) };
    let offset = env.clip_offset();
    let fps = env.frame_rate();
    let half_frame = if fps.is_finite() && fps > 0.0 { 0.5 / fps } else { 0.0 };
    if !offset.is_finite() || offset <= half_frame {
        return surface_peak(img);
    }
    match env.frame(-offset, e) {
        Some(first) => surface_peak(&first),
        None => surface_peak(img),
    }
}

/// Cuts the result out where the holdout layer's matte is opaque (`result × (1 − matte)`, valid
/// on the premultiplied image). No holdout layer, or one that cannot be rendered, changes nothing.
fn holdout(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let layer = chv(e, "holdout_layer") as usize;
    if layer == 0 {
        return;
    }
    let Some(env) = cx.env else { return };
    let Some(track) = env.track(layer - 1) else { return };
    if track.w == 0 || track.h == 0 || img.w == 0 || img.h == 0 {
        return;
    }
    let feather = fin(fv(e, "holdout_feather", cx), 0.0, 1.0e4, 0.0) * cx.px_scale;
    let plane = super::blur::matte_plane(img, &track, &env.layer_to_output(), true, chv(e, "holdout_source") == 1, feather);
    let w = img.w;
    img.px.par_chunks_exact_mut(4).enumerate().for_each(|(i, p)| {
        let m = plane.get(i % w, i / w)[3];
        let keep = 1.0 - if m.is_finite() { m.clamp(0.0, 1.0) } else { 0.0 };
        for v in p.iter_mut() {
            *v *= keep;
        }
    });
}

fn shadow(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let density = fin(fv(e, "density", cx) / 100.0, 0.0, 1.0, 1.0);
    let threshold = fin(fv(e, "threshold", cx) / 100.0, 0.0, 0.99, 0.0);
    let reference = reference_level(img, e, cx);
    let tint = cv(e, "shadow_color", cx);
    let tint = [fin(tint[0], 0.0, 1.0e3, 0.0), fin(tint[1], 0.0, 1.0e3, 0.0), fin(tint[2], 0.0, 1.0e3, 0.0)];
    img.px.par_chunks_exact_mut(4).for_each(|p| {
        let (c, a) = straight(p);
        // nothing to catch on a pixel that is not the surface, or with no light to compare to
        let s = if a > 0.0 && reference > 1.0e-6 {
            let dark = 1.0 - luma709(c[0], c[1], c[2]) / reference;
            ((dark - threshold) / (1.0 - threshold)).clamp(0.0, 1.0) * density
        } else {
            0.0
        };
        let out_a = a * s;
        p.copy_from_slice(&[tint[0] * out_a, tint[1] * out_a, tint[2] * out_a, out_a]);
    });
}

fn reflection(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let refl = fin(fv(e, "reflectivity", cx) / 100.0, 0.0, 1.0, 1.0);
    let additive = bv(e, "additive");
    img.px.par_chunks_exact_mut(4).for_each(|p| {
        let (c, a) = straight(p);
        let k = a * refl;
        let alpha = if additive { 0.0 } else { k };
        p.copy_from_slice(&[c[0] * k, c[1] * k, c[2] * k, alpha]);
    });
}
