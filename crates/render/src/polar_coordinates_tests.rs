//! Tests for Polar Coordinates (`effects::polar_coordinates`, B6 H-11): zero interpolation is the identity,
//! Rectangular to Polar turns rows into circles and columns into rays, Polar to Rectangular unrolls circles
//! into rows, and hostile parameters stay finite.
//! Run `cargo test -p cfa4-render polar_coordinates -- --nocapture`.

use cfa4_geom::Vec2;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;

const W: usize = 64;
const H: usize = 64;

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
    let mut e = find_effect("polar_coordinates").map(|d| d.instance()).unwrap_or_else(|| panic!("polar_coordinates is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Opaque picture whose red channel is `f(x, y)` in 0…1.
fn make(f: impl Fn(f32, f32) -> f32) -> Image {
    let mut b = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let v = f(x as f32 + 0.5, y as f32 + 0.5);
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

fn at(o: &Image, x: usize, y: usize) -> f32 {
    o.px[(y * W + x) * 4]
}

#[test]
fn zero_interpolation_is_the_identity() {
    let src = make(|x, y| (x * 0.013 + y * 0.007).fract());
    for kind in 0..2 {
        assert_eq!(run(src.clone(), &[("kind", ParamValue::Choice(kind)), ("interpolation", ParamValue::Float(0.0))]).px, src.px);
    }
}

#[test]
fn rows_become_circles_and_columns_become_rays() {
    // value depends on the row only: after Rectangular to Polar it depends on the distance from the centre
    let rows = run(make(|_, y| y / H as f32), &[]);
    let (a, b) = (at(&rows, 32 + 14, 32), at(&rows, 32, 32 + 14));
    assert!((a - b).abs() < 0.03, "same radius, same value: {a} vs {b}");
    assert!(at(&rows, 32 + 28, 32) > at(&rows, 32 + 7, 32), "grows with the radius");
    // value depends on the column only: it depends on the angle, constant along a ray
    let cols = run(make(|x, _| x / W as f32), &[]);
    let (n1, n2) = (at(&cols, 32, 32 - 10), at(&cols, 32, 32 - 25));
    assert!((n1 - n2).abs() < 0.03, "constant along a ray: {n1} vs {n2}");
    assert!((at(&cols, 32 + 20, 32) - at(&cols, 32, 32 - 20)).abs() > 0.1, "changes with the angle");
}

#[test]
fn polar_to_rectangular_unrolls_circles_into_rows() {
    let circles = make(|x, y| ((x - 32.0).hypot(y - 32.0) / 45.0).min(1.0));
    let o = run(circles, &[("kind", ParamValue::Choice(1))]);
    for y in [10usize, 22, 34] {
        let (l, m, r) = (at(&o, 8, y), at(&o, 32, y), at(&o, 56, y));
        assert!((l - m).abs() < 0.05 && (m - r).abs() < 0.05, "row {y} is constant along x: {l} {m} {r}");
    }
    assert!(at(&o, 32, 34) > at(&o, 32, 10), "grows with the row");
}

#[test]
fn hostile_parameters_stay_finite() {
    for v in [f64::NAN, f64::INFINITY, -1e12, 1e12] {
        for kind in 0..2 {
            let o = run(
                make(|x, y| (x + y) / 128.0),
                &[("kind", ParamValue::Choice(kind)), ("interpolation", ParamValue::Float(v)), ("center", ParamValue::Vec2(Vec2::new(v, f64::NAN)))],
            );
            assert!(o.px.iter().all(|x| x.is_finite()), "value {v} kind {kind}");
        }
    }
}
