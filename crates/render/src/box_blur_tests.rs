//! Tests for Box Blur (`effects::box_blur_effect`, B6 H-8): zero radius is the identity, a box blur
//! preserves a flat picture and the mean brightness, the blur grows with radius and iterations, the axis
//! choice only blurs that axis, and hostile parameters stay finite.
//! Run `cargo test -p cfa4-render box_blur_tests -- --nocapture`.

use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;

const W: usize = 32;
const H: usize = 32;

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
    let mut e = find_effect("box_blur").map(|d| d.instance()).unwrap_or_else(|| panic!("box_blur is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Opaque checker (red channel 0/1).
fn checker() -> Image {
    let mut b = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let v = if (x + y) % 2 == 0 { 1.0 } else { 0.0 };
            b.px[(y * W + x) * 4..(y * W + x) * 4 + 4].copy_from_slice(&[v, v, v, 1.0]);
        }
    }
    b
}

fn run(src: Image, set: &[(&str, ParamValue)]) -> Image {
    let mut o = src;
    apply(&mut o, &effect(set), &cx());
    o
}

/// Mean absolute difference of horizontal (`dx`) or vertical neighbours in the interior: lower = blurrier.
fn rough(o: &Image, dx: bool) -> f32 {
    let (mut s, mut n) = (0.0, 0.0);
    for y in 2..H - 3 {
        for x in 2..W - 3 {
            let (x2, y2) = if dx { (x + 1, y) } else { (x, y + 1) };
            s += (o.px[(y * W + x) * 4] - o.px[(y2 * W + x2) * 4]).abs();
            n += 1.0;
        }
    }
    s / n
}

#[test]
fn zero_radius_is_the_identity() {
    assert_eq!(run(checker(), &[("radius", ParamValue::Float(0.0))]).px, checker().px);
}

#[test]
fn flat_picture_and_mean_brightness_are_preserved() {
    let mut flat = Image::new(W, H);
    flat.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0.3, 0.3, 0.3, 1.0]));
    let o = run(flat, &[("radius", ParamValue::Float(5.0)), ("iterations", ParamValue::Float(3.0)), ("repeat_edge", ParamValue::Bool(true))]);
    assert!(o.px.chunks(4).all(|p| (p[0] - 0.3).abs() < 1e-4 && (p[3] - 1.0).abs() < 1e-4));
}

#[test]
fn blur_grows_with_radius_and_iterations() {
    let r = |radius: f64, it: f64| run(checker(), &[("radius", ParamValue::Float(radius)), ("iterations", ParamValue::Float(it))]);
    assert!(rough(&r(3.0, 1.0), true) < rough(&checker(), true));
    assert!(rough(&r(6.0, 1.0), true) <= rough(&r(3.0, 1.0), true) + 1e-4);
    assert!(rough(&r(3.0, 3.0), true) < rough(&r(3.0, 1.0), true), "more iterations, smoother");
}

#[test]
fn dimensions_blur_only_the_chosen_axis() {
    // rows alternate 0/1: a horizontal-only blur must leave them as they are, a vertical-only blur flattens them
    let mut stripes = Image::new(W, H);
    for y in 0..H {
        let v = (y % 2) as f32;
        for x in 0..W {
            stripes.px[(y * W + x) * 4..(y * W + x) * 4 + 4].copy_from_slice(&[v, v, v, 1.0]);
        }
    }
    let horiz = run(stripes.clone(), &[("radius", ParamValue::Float(4.0)), ("dimensions", ParamValue::Choice(1)), ("repeat_edge", ParamValue::Bool(true))]);
    let vert = run(stripes.clone(), &[("radius", ParamValue::Float(4.0)), ("dimensions", ParamValue::Choice(2)), ("repeat_edge", ParamValue::Bool(true))]);
    assert!((rough(&horiz, false) - rough(&stripes, false)).abs() < 1e-3, "horizontal blur keeps the row detail");
    assert!(rough(&vert, false) < 0.5 * rough(&stripes, false), "vertical blur flattens it");
}

#[test]
fn hostile_parameters_stay_finite() {
    for radius in [f64::NAN, f64::INFINITY, -3.0, 1e12] {
        for it in [f64::NAN, 0.0, 1e9] {
            let o = run(checker(), &[("radius", ParamValue::Float(radius)), ("iterations", ParamValue::Float(it))]);
            assert!(o.px.iter().all(|v| v.is_finite()), "radius {radius} iterations {it}");
        }
    }
}
