//! Tests for Ripple (`effects::ripple`, B6 H-16): zero amplitude is the identity, the centre does not move,
//! a radially symmetric picture stays symmetric, the ripple changes the picture and the phase moves it,
//! pixels beyond a finite radius stay untouched, and hostile parameters stay finite.
//! Run `cargo test -p cfa4-render ripple_tests -- --nocapture`.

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
    let mut e = find_effect("ripple").map(|d| d.instance()).unwrap_or_else(|| panic!("ripple is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Opaque picture whose red channel is a smooth function of the distance from the centre (32, 32).
fn rings() -> Image {
    let mut b = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let v = (((x as f32 + 0.5 - 32.0).hypot(y as f32 + 0.5 - 32.0)) * 0.12).sin() * 0.5 + 0.5;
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

fn diff(a: &Image, b: &Image) -> f32 {
    a.px.iter().zip(&b.px).map(|(p, q)| (p - q).abs()).sum::<f32>() / a.px.len() as f32
}

#[test]
fn zero_amplitude_is_the_identity() {
    assert_eq!(run(rings(), &[("amplitude", ParamValue::Float(0.0))]).px, rings().px);
}

#[test]
fn a_symmetric_picture_stays_symmetric_and_the_centre_stays() {
    let o = run(rings(), &[("amplitude", ParamValue::Float(6.0)), ("wavelength", ParamValue::Float(20.0))]);
    assert!(diff(&o, &rings()) > 0.005, "the ripple changes the picture");
    let d = 14;
    let (a, b, c) = (at(&o, 32 + d, 32), at(&o, 32 - d - 1, 32), at(&o, 32, 32 + d));
    assert!((a - b).abs() < 0.05 && (a - c).abs() < 0.05, "same radius, same value: {a} {b} {c}");
    let exact = run(rings(), &[("amplitude", ParamValue::Float(6.0)), ("center", ParamValue::Vec2(Vec2::new(32.5, 32.5)))]);
    assert_eq!(at(&exact, 32, 32), at(&rings(), 32, 32), "the centre pixel does not move");
}

#[test]
fn the_phase_moves_the_pattern() {
    let a = run(rings(), &[("phase", ParamValue::Float(0.0))]);
    let b = run(rings(), &[("phase", ParamValue::Float(90.0))]);
    assert!(diff(&a, &b) > 0.005);
}

#[test]
fn nothing_moves_beyond_a_finite_radius() {
    let o = run(rings(), &[("radius", ParamValue::Float(12.0)), ("amplitude", ParamValue::Float(8.0))]);
    for (x, y) in [(2usize, 2usize), (60, 5), (5, 58), (60, 60)] {
        assert_eq!(at(&o, x, y), at(&rings(), x, y), "({x},{y}) is far from the centre");
    }
    assert!(diff(&o, &rings()) > 0.0005, "inside the radius it does move");
}

#[test]
fn hostile_parameters_stay_finite() {
    for v in [f64::NAN, f64::INFINITY, -1e12, 1e12] {
        let o = run(
            rings(),
            &[
                ("amplitude", ParamValue::Float(v)),
                ("wavelength", ParamValue::Float(v)),
                ("phase", ParamValue::Float(v)),
                ("radius", ParamValue::Float(v)),
                ("center", ParamValue::Vec2(Vec2::new(v, f64::NAN))),
            ],
        );
        assert!(o.px.iter().all(|x| x.is_finite()), "value {v}");
    }
}
