//! Tests for Glow (`effects::glow`, B6 H-10): a picture entirely below the threshold is unchanged, a
//! bright spot lights up its surroundings (more with a larger radius and intensity), Glow Only keeps just
//! the added light, the glow never darkens, and hostile parameters stay finite.
//! Run `cargo test -p cfa4-render glow_tests -- --nocapture`.

use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;

const W: usize = 40;
const H: usize = 40;

fn cx() -> FxCtx<'static> {
    FxCtx {
        t: Tick::ZERO,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: 0.0,
        timecode: "01:00:00:00",
        clip_name: "clip",
        project: None,
        env: None,
        frame_rate: 24.0,
        working: cfa4_color::WorkingSpace::Rec709,
    }
}

fn effect(set: &[(&str, ParamValue)]) -> EffectInstance {
    let mut e = find_effect("glow_bloom").map(|d| d.instance()).unwrap_or_else(|| panic!("glow_bloom is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Mid-grey opaque picture with one bright 4×4 spot in the middle.
fn spot() -> Image {
    let mut b = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let v = if (18..22).contains(&x) && (18..22).contains(&y) { 1.0 } else { 0.02 };
            b.px[(y * W + x) * 4..(y * W + x) * 4 + 4].copy_from_slice(&[v, v, v, 1.0]);
        }
    }
    b
}

fn run(set: &[(&str, ParamValue)]) -> Image {
    let mut o = spot();
    apply(&mut o, &effect(set), &cx());
    o
}

fn at(o: &Image, x: usize, y: usize) -> f32 {
    o.px[(y * W + x) * 4]
}

#[test]
fn nothing_above_the_threshold_leaves_the_picture_alone() {
    let mut dark = Image::new(W, H);
    dark.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0.02, 0.02, 0.02, 1.0]));
    let mut o = dark.clone();
    apply(&mut o, &effect(&[("threshold", ParamValue::Float(60.0))]), &cx());
    assert_eq!(o.px, dark.px);
}

#[test]
fn a_bright_spot_lights_up_its_surroundings_and_never_darkens() {
    let o = run(&[("radius", ParamValue::Float(4.0))]);
    assert!(at(&o, 14, 20) > at(&spot(), 14, 20) + 0.01, "light spills next to the spot");
    assert!(o.px.iter().zip(&spot().px).all(|(a, b)| *a >= *b - 1e-6), "glow only adds light");
    let big = run(&[("radius", ParamValue::Float(10.0))]);
    assert!(at(&big, 8, 20) > at(&o, 8, 20), "a larger radius reaches farther");
    let strong = run(&[("radius", ParamValue::Float(4.0)), ("intensity", ParamValue::Float(300.0))]);
    assert!(at(&strong, 14, 20) > at(&o, 14, 20), "more intensity, more light");
}

#[test]
fn glow_only_keeps_just_the_added_light() {
    let both = run(&[("radius", ParamValue::Float(4.0))]);
    let only = run(&[("radius", ParamValue::Float(4.0)), ("glow_only", ParamValue::Bool(true))]);
    assert!(at(&only, 2, 2) < 1e-3, "the dark background is gone");
    assert!(at(&only, 14, 20) > 0.0 && at(&only, 14, 20) <= at(&both, 14, 20));
}

#[test]
fn hostile_parameters_stay_finite() {
    for v in [f64::NAN, f64::INFINITY, -1e12, 1e12] {
        let o = run(&[("threshold", ParamValue::Float(v)), ("radius", ParamValue::Float(v)), ("intensity", ParamValue::Float(v))]);
        assert!(o.px.iter().all(|x| x.is_finite()), "value {v}");
    }
}
