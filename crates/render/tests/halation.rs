//! Halation (`halation`, Video Effects ▸ Creative Looks, CFA4-PROFESSIONAL-COLOR-SUITE-001 C6):
//! identity at zero strength, the tinted ring around highlights, HDR headroom, hostile input.

use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_render::{
    Image,
    effects::{FxCtx, apply},
};
use cfa4_time::Tick;

fn cx() -> FxCtx<'static> {
    FxCtx {
        t: Tick(0),
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: 0.0,
        timecode: "00:00:00:00",
        clip_name: "",
        project: None,
        env: None,
        frame_rate: 24.0,
        working: cfa4_color::WorkingSpace::Rec709,
    }
}

fn halation(params: &[(&str, f64)]) -> EffectInstance {
    let mut e = find_effect("halation").expect("halation").instance();
    for (k, v) in params {
        e.param_mut(k).unwrap_or_else(|| panic!("halation.{k}")).value = ParamValue::Float(*v);
    }
    e
}

/// A dark opaque frame with a bright 8×8 square of level `v` in the middle.
fn lamp(v: f32) -> Image {
    let mut img = Image::filled(64, 64, [0.02, 0.02, 0.02, 1.0]);
    for y in 28..36 {
        for x in 28..36 {
            let i = (y * 64 + x) * 4;
            img.px[i..i + 3].copy_from_slice(&[v; 3]);
        }
    }
    img
}

fn run(mut img: Image, e: &EffectInstance) -> Image {
    apply(&mut img, e, &cx());
    img
}

fn px(img: &Image, x: usize, y: usize) -> [f32; 4] {
    img.get(x, y)
}

#[test]
fn zero_strength_or_radius_leaves_the_frame_bit_identical() {
    let src = lamp(1.0);
    for e in [halation(&[("strength", 0.0)]), halation(&[("radius", 0.0)])] {
        let out = run(src.clone(), &e);
        assert!(out.px.iter().zip(&src.px).all(|(a, b)| a.to_bits() == b.to_bits()));
    }
}

#[test]
fn a_tinted_ring_appears_around_the_highlight() {
    let src = lamp(1.0);
    let out = run(src.clone(), &halation(&[("radius", 6.0), ("strength", 100.0)]));
    let near = px(&out, 39, 32);
    let added: Vec<f32> = (0..3).map(|k| near[k] - px(&src, 39, 32)[k]).collect();
    assert!(added[0] > 0.01 && added[0] > added[1] && added[1] > added[2], "{added:?}");
    // the core of the lamp is brighter than its blur, so it keeps its colour
    assert_eq!(px(&out, 32, 32), px(&src, 32, 32));
    // the glow fades with distance
    assert!(px(&out, 48, 32)[0] < near[0]);
    // nothing below the threshold glows
    let dim = lamp(0.3);
    assert_eq!(run(dim.clone(), &halation(&[])).px, dim.px);
}

#[test]
fn hdr_highlights_are_not_clipped() {
    let src = lamp(8.0);
    let out = run(src.clone(), &halation(&[("radius", 6.0), ("strength", 300.0)]));
    assert_eq!(px(&out, 32, 32), px(&src, 32, 32));
    assert!(px(&out, 37, 32)[0] > 1.0, "halo of an HDR lamp stays above reference white: {:?}", px(&out, 37, 32));
    assert!(out.px.iter().all(|v| v.is_finite()));
}

#[test]
fn the_halo_spills_past_the_layer_edge() {
    let mut src = Image::filled(64, 64, [0.0; 4]);
    for y in 28..36 {
        for x in 28..36 {
            src.px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].copy_from_slice(&[1.0; 4]);
        }
    }
    let out = run(src, &halation(&[("radius", 6.0), ("strength", 100.0)]));
    let p = px(&out, 39, 32);
    assert!(p[0] > 0.0 && p[3] > 0.0 && p[3] <= 1.0, "{p:?}");
}

#[test]
fn hostile_values_neither_panic_nor_produce_non_finite_pixels() {
    let mut src = lamp(1.0);
    src.px[0] = f32::NAN;
    src.px[4] = f32::INFINITY;
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e300, 1e300] {
        for k in ["threshold", "radius", "strength"] {
            let out = run(src.clone(), &halation(&[(k, v)]));
            // away from the two poisoned source pixels everything stays finite
            assert!(out.px.iter().skip(8).all(|v| v.is_finite()), "{k} = {v}");
        }
    }
    let out = run(Image::filled(1, 1, [1.0; 4]), &halation(&[("radius", 1e9)]));
    assert_eq!(out.px.len(), 4);
}
