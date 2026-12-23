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
//! Plain per-pixel maths on a premultiplied linear image; no state between frames. With
//! `reference = 0` the unshadowed level is the brightest surface luma in the frame (deterministic,
//! but it follows the frame, so give a fixed value when the brightest area may be shadowed).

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
}

fn shadow(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let density = fin(fv(e, "density", cx) / 100.0, 0.0, 1.0, 1.0);
    let threshold = fin(fv(e, "threshold", cx) / 100.0, 0.0, 0.99, 0.0);
    let user_ref = fin(fv(e, "reference", cx), 0.0, 1.0e6, 0.0);
    let reference = if user_ref > 0.0 {
        user_ref
    } else {
        img.px
            .par_chunks_exact(4)
            .map(|p| {
                let (c, a) = straight(p);
                if a > 0.0 { luma709(c[0], c[1], c[2]) } else { 0.0 }
            })
            .reduce(|| 0.0, f32::max)
    };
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
