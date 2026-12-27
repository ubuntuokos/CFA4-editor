//! Tests for Fractal Noise (`effects::fractal_noise`, B6 H-9): deterministic, smooth (a small `Scale` is
//! rougher than a large one), `Evolution` changes the picture continuously, Fractal and Turbulent differ,
//! Blend With Original 100 % is the identity, transparent pixels stay transparent, and hostile
//! parameters stay finite.
//! Run `cargo test -p cfa4-render fractal_noise -- --nocapture`.

use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;

const W: usize = 48;
const H: usize = 48;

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
    let mut e = find_effect("fractal_noise").map(|d| d.instance()).unwrap_or_else(|| panic!("fractal_noise is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

fn solid(a: f32) -> Image {
    let mut b = Image::new(W, H);
    b.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0.2 * a, 0.4 * a, 0.6 * a, a]));
    b
}

fn run(a: f32, set: &[(&str, ParamValue)]) -> Image {
    let mut o = solid(a);
    apply(&mut o, &effect(set), &cx());
    o
}

fn rough(o: &Image) -> f32 {
    let (mut s, mut n) = (0.0, 0.0);
    for y in 0..H {
        for x in 0..W - 1 {
            s += (o.px[(y * W + x) * 4] - o.px[(y * W + x + 1) * 4]).abs();
            n += 1.0;
        }
    }
    s / n
}

fn spread(o: &Image) -> f32 {
    let (mn, mx) = o.px.chunks(4).fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
    mx - mn
}

#[test]
fn is_deterministic_and_varies_across_the_picture() {
    let a = run(1.0, &[]);
    assert_eq!(a.px, run(1.0, &[]).px);
    assert!(spread(&a) > 0.05, "a flat result is not noise");
}

#[test]
fn smaller_scale_is_rougher() {
    let big = run(1.0, &[("scale", ParamValue::Float(200.0))]);
    let small = run(1.0, &[("scale", ParamValue::Float(6.0))]);
    assert!(rough(&small) > 2.0 * rough(&big));
}

#[test]
fn evolution_moves_the_pattern_continuously() {
    let d = |x: &Image, y: &Image| x.px.iter().zip(&y.px).map(|(p, q)| (p - q).abs()).sum::<f32>() / x.px.len() as f32;
    let a = run(1.0, &[("evolution", ParamValue::Float(0.0))]);
    let near = run(1.0, &[("evolution", ParamValue::Float(0.05))]);
    let far = run(1.0, &[("evolution", ParamValue::Float(3.0))]);
    assert!(d(&a, &near) > 0.0 && d(&a, &near) < d(&a, &far), "small step, small change");
}

#[test]
fn fractal_and_turbulent_differ() {
    assert!(run(1.0, &[]).px.iter().zip(&run(1.0, &[("kind", ParamValue::Choice(1))]).px).any(|(p, q)| (p - q).abs() > 1e-3));
}

#[test]
fn full_blend_is_the_identity_and_transparent_stays_transparent() {
    assert_eq!(run(1.0, &[("blend", ParamValue::Float(100.0))]).px, solid(1.0).px);
    assert!(run(0.0, &[]).px.iter().all(|v| *v == 0.0));
}

#[test]
fn hostile_parameters_stay_finite() {
    for v in [f64::NAN, f64::INFINITY, -1e12, 1e12] {
        let o = run(
            1.0,
            &[
                ("scale", ParamValue::Float(v)),
                ("complexity", ParamValue::Float(v)),
                ("contrast", ParamValue::Float(v)),
                ("evolution", ParamValue::Float(v)),
                ("blend", ParamValue::Float(v)),
            ],
        );
        assert!(o.px.iter().all(|x| x.is_finite()), "value {v}");
    }
}
