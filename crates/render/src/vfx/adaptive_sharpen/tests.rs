//! Known-value and hostile-parameter tests for Adaptive Sharpen.

use cfa4_color::srgb_to_linear;
use cfa4_project::{ParamValue, find_effect};

use super::*;

fn cx() -> FxCtx<'static> {
    FxCtx {
        t: cfa4_time::Tick::ZERO,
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

fn inst() -> EffectInstance {
    find_effect("adaptive_sharpen").expect("adaptive_sharpen").instance()
}

fn setf(e: &mut EffectInstance, k: &str, v: f64) {
    e.params.get_mut(k).unwrap_or_else(|| panic!("no param {k}")).value = ParamValue::Float(v);
}

/// An opaque image from display-encoded grey levels.
fn levels(w: usize, h: usize, v: impl Fn(usize, usize) -> f32) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let l = srgb_to_linear(v(x, y));
            let i = (y * w + x) * 4;
            img.px[i..i + 4].copy_from_slice(&[l, l, l, 1.0]);
        }
    }
    img
}

fn level(img: &Image, x: usize, y: usize) -> f32 {
    cfa4_color::linear_to_srgb(img.get(x, y)[0])
}

#[test]
fn the_effect_is_in_blur_and_sharpen_and_gpu_capable() {
    let d = find_effect("adaptive_sharpen").expect("adaptive_sharpen");
    assert_eq!(d.name, "Adaptive Sharpen");
    assert_eq!(d.category, &["Video Effects", "Blur & Sharpen"]);
    assert!(cfa4_project::effect::CFA4_OWN.contains(&"adaptive_sharpen"));
    assert!(crate::gpufx::GPU_EFFECTS.contains(&"adaptive_sharpen"));
    assert!(FxOp::eval(&inst(), &cx(), 4, 4).is_some_and(|op| op.gpu_ok()));
}

#[test]
fn flat_areas_and_linear_ramps_are_unchanged() {
    let flat = levels(6, 5, |_, _| 0.4);
    let ramp = levels(9, 7, |x, y| 0.1 + 0.05 * x as f32 + 0.02 * y as f32);
    for src in [flat, ramp] {
        let mut out = src.clone();
        crate::effects::apply(&mut out, &inst(), &cx());
        for y in 1..src.h - 1 {
            for x in 1..src.w - 1 {
                assert!((level(&out, x, y) - level(&src, x, y)).abs() < 1e-4, "({x},{y})");
            }
        }
    }
}

#[test]
fn a_soft_edge_gets_steeper_and_the_limit_stops_the_ringing() {
    let profile = [0.3, 0.3, 0.32, 0.4, 0.55, 0.6, 0.6, 0.6];
    let src = levels(8, 3, |x, _| profile[x]);
    let mut e = inst();
    setf(&mut e, "amount", 200.0);
    let mut free = src.clone();
    crate::effects::apply(&mut free, &e, &cx());
    assert!(level(&free, 2, 1) < 0.32 - 1e-3, "the knee steepens: {}", level(&free, 2, 1));
    assert!(level(&free, 1, 1) < 0.3 - 1e-3, "without the limit the edge rings: {}", level(&free, 1, 1));
    setf(&mut e, "limit", 100.0);
    let mut limited = src.clone();
    crate::effects::apply(&mut limited, &e, &cx());
    assert!(level(&limited, 2, 1) < 0.32 - 1e-3, "still steeper: {}", level(&limited, 2, 1));
    for x in 0..8 {
        let v = level(&limited, x, 1);
        assert!((0.3 - 1e-4..=0.6 + 1e-4).contains(&v), "column {x} left the range: {v}");
    }
}

#[test]
fn a_hard_edge_at_the_ends_of_the_range_is_left_alone() {
    let src = levels(6, 3, |x, _| if x < 3 { 0.0 } else { 1.0 });
    let mut out = src.clone();
    crate::effects::apply(&mut out, &inst(), &cx());
    assert!(out.px.iter().zip(&src.px).all(|(a, b)| (a - b).abs() < 1e-5));
}

#[test]
fn zero_amount_is_identity_and_alpha_is_kept() {
    let mut src = levels(5, 4, |x, y| ((x * 7 + y * 3) % 5) as f32 / 5.0);
    src.px[3] = 0.0;
    src.px[0..3].copy_from_slice(&[0.0; 3]);
    src.px[7] = 0.5;
    src.px[4..7].iter_mut().for_each(|v| *v *= 0.5);
    let mut e = inst();
    setf(&mut e, "amount", 0.0);
    let mut out = src.clone();
    crate::effects::apply(&mut out, &e, &cx());
    assert_eq!(out.px, src.px);
    let mut sharp = src.clone();
    crate::effects::apply(&mut sharp, &inst(), &cx());
    assert!(sharp.px.chunks(4).zip(src.px.chunks(4)).all(|(a, b)| a[3] == b[3]));
    assert_eq!(&sharp.px[0..4], &[0.0; 4]);
}

#[test]
fn hostile_parameters_and_pixels_do_not_panic_or_produce_nan() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e30, 1e30] {
        let mut e = inst();
        setf(&mut e, "amount", v);
        setf(&mut e, "limit", v);
        let mut img = levels(4, 3, |x, _| x as f32 / 3.0);
        img.px[0] = f32::MAX;
        img.px[5] = f32::NAN;
        crate::effects::apply(&mut img, &e, &cx());
        assert!(img.px.iter().enumerate().all(|(i, p)| i == 5 || p.is_finite()), "{v}");
    }
    for (w, h) in [(0, 0), (1, 1), (1, 5), (5, 1)] {
        let mut img = levels(w, h, |_, _| 0.5);
        crate::effects::apply(&mut img, &inst(), &cx());
    }
}
