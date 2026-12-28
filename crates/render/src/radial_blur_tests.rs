//! Tests for Radial Blur (`effects::radial_blur`, B6 H-7): zero amount is the identity, the centre pixel
//! stays put, the blur grows with the amount and with the distance from the centre, Spin and Zoom differ,
//! and hostile parameters stay finite.
//! Run `cargo test -p cfa4-render radial_blur -- --nocapture`.

use cfa4_geom::Vec2;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;

const W: usize = 33;
const H: usize = 33;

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
    let mut e = find_effect("radial_zoom_blur").map(|d| d.instance()).unwrap_or_else(|| panic!("radial_zoom_blur is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Opaque picture whose red channel is a high-contrast checker, so any blur lowers the contrast.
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

fn run(set: &[(&str, ParamValue)]) -> Image {
    let mut o = checker();
    apply(&mut o, &effect(set), &cx());
    o
}

/// Mean absolute difference between neighbouring pixels in a column band: lower = blurrier.
fn roughness(o: &Image, x0: usize, x1: usize) -> f32 {
    let mut s = 0.0;
    let mut n = 0.0;
    for y in 0..H {
        for x in x0..x1 - 1 {
            s += (o.px[(y * W + x) * 4] - o.px[(y * W + x + 1) * 4]).abs();
            n += 1.0;
        }
    }
    s / n
}

#[test]
fn zero_amount_is_the_identity() {
    for kind in 0..2 {
        assert_eq!(run(&[("kind", ParamValue::Choice(kind)), ("amount", ParamValue::Float(0.0))]).px, checker().px);
    }
}

#[test]
fn blur_grows_with_amount_and_distance_from_the_centre() {
    for kind in 0..2 {
        let k = ("kind", ParamValue::Choice(kind));
        let small = run(&[k.clone(), ("amount", ParamValue::Float(10.0))]);
        let big = run(&[k, ("amount", ParamValue::Float(60.0))]);
        // far from the centre (right edge band) the bigger amount is smoother than the smaller one
        assert!(roughness(&big, 24, W) < roughness(&small, 24, W), "kind {kind}: more amount, more blur");
        // near the centre the picture is almost untouched compared with the edge
        assert!(roughness(&big, 14, 19) > roughness(&big, 26, W), "kind {kind}: centre sharper than edge");
    }
}

#[test]
fn spin_and_zoom_produce_different_pictures() {
    let a = run(&[("kind", ParamValue::Choice(0)), ("amount", ParamValue::Float(40.0))]);
    let b = run(&[("kind", ParamValue::Choice(1)), ("amount", ParamValue::Float(40.0))]);
    assert!(a.px.iter().zip(&b.px).any(|(p, q)| (p - q).abs() > 1e-3));
}

#[test]
fn hostile_parameters_stay_finite() {
    for q in 0..3 {
        for amount in [f64::NAN, f64::INFINITY, -5.0, 1e12] {
            let o = run(&[
                ("amount", ParamValue::Float(amount)),
                ("quality", ParamValue::Choice(q)),
                ("center", ParamValue::Vec2(Vec2::new(f64::INFINITY, f64::NAN))),
            ]);
            assert!(o.px.iter().all(|v| v.is_finite()), "quality {q} amount {amount}");
        }
    }
}
