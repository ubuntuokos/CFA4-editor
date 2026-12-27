//! Shadow/Reflection Catcher (Video Effects ▸ Utility): a CG ground plane that shows only what
//! the CG scene adds to the plate (CFA4-UNREAL-CAPABILITY-ADAPTATION-001 D-5).

use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_render::{
    Image,
    effects::{FxCtx, apply},
};
use cfa4_time::Tick;

fn cx() -> FxCtx<'static> {
    FxCtx {
        t: Tick::ZERO,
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

fn catcher(params: &[(&str, ParamValue)]) -> EffectInstance {
    let mut e = find_effect("catcher").expect("catcher").instance();
    for (k, v) in params {
        e.param_mut(k).unwrap_or_else(|| panic!("catcher.{k}")).value = v.clone();
    }
    e
}

fn run(e: &EffectInstance, img: &Image) -> Image {
    let mut out = img.clone();
    apply(&mut out, e, &cx());
    out
}

fn fl(v: f64) -> ParamValue {
    ParamValue::Float(v)
}

/// 8x2: columns 0..4 lit ground (grey 0.8), columns 4..6 shadowed ground (0.4), 6..8 no surface.
fn ground() -> Image {
    let mut img = Image::new(8, 2);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        let x = i % 8;
        let (g, a) = match x {
            0..=3 => (0.8, 1.0),
            4..=5 => (0.4, 1.0),
            _ => (0.0, 0.0),
        };
        p.copy_from_slice(&[g * a, g * a, g * a, a]);
    }
    img
}

fn px(img: &Image, x: usize, y: usize) -> [f32; 4] {
    let i = (y * img.w + x) * 4;
    [img.px[i], img.px[i + 1], img.px[i + 2], img.px[i + 3]]
}

#[test]
fn shadow_keeps_only_the_darkening() {
    let out = run(&catcher(&[("threshold", fl(0.0))]), &ground());
    // lit ground (the brightest surface) and non-surface pixels are transparent
    assert_eq!(px(&out, 1, 0), [0.0; 4]);
    assert_eq!(px(&out, 7, 1), [0.0; 4]);
    // shadowed ground: alpha = 1 - 0.4 / 0.8 = 0.5, black shadow colour
    let s = px(&out, 4, 0);
    assert!((s[3] - 0.5).abs() < 1e-6, "{s:?}");
    assert_eq!(&s[..3], &[0.0, 0.0, 0.0]);
}

#[test]
fn shadow_colour_density_threshold_and_manual_reference() {
    let tint = ParamValue::Color([0.0, 0.0, 1.0, 1.0]);
    let out = run(&catcher(&[("threshold", fl(0.0)), ("density", fl(50.0)), ("shadow_color", tint.clone())]), &ground());
    let s = px(&out, 5, 0);
    assert!((s[3] - 0.25).abs() < 1e-6 && (s[2] - 0.25).abs() < 1e-6 && s[0] == 0.0, "{s:?}");
    // a threshold above the darkening drops it (0.5 < 0.6)
    assert_eq!(px(&run(&catcher(&[("threshold", fl(60.0))]), &ground()), 4, 0)[3], 0.0);
    // a manual reference of 1.6 makes even the lit ground a shadow (1 - 0.8/1.6 = 0.5)
    let out = run(&catcher(&[("threshold", fl(0.0)), ("reference", fl(1.6))]), &ground());
    assert!((px(&out, 0, 0)[3] - 0.5).abs() < 1e-6);
    assert!((px(&out, 4, 0)[3] - 0.75).abs() < 1e-6);
}

#[test]
fn shadow_over_a_plate_darkens_only_the_shadowed_part() {
    let out = run(&catcher(&[("threshold", fl(0.0))]), &ground());
    // plate pixel 0.6, composited "over": out = src + plate * (1 - alpha)
    let comp = |x: usize| {
        let p = px(&out, x, 0);
        p[0] + 0.6 * (1.0 - p[3])
    };
    assert!((comp(0) - 0.6).abs() < 1e-6, "lit ground leaves the plate untouched");
    assert!((comp(4) - 0.3).abs() < 1e-6, "shadow halves the plate");
    assert!((comp(7) - 0.6).abs() < 1e-6, "no surface, no change");
}

#[test]
fn reflection_adds_the_scaled_surface() {
    let out = run(&catcher(&[("mode", ParamValue::Choice(1)), ("reflectivity", fl(50.0))]), &ground());
    let r = px(&out, 0, 0);
    assert!((r[0] - 0.4).abs() < 1e-6 && r[3] == 0.0, "additive: premultiplied colour, zero alpha: {r:?}");
    assert_eq!(px(&out, 7, 0), [0.0; 4]);
    // composited over the plate instead
    let out = run(&catcher(&[("mode", ParamValue::Choice(1)), ("reflectivity", fl(50.0)), ("additive", ParamValue::Bool(false))]), &ground());
    let r = px(&out, 0, 0);
    assert!((r[0] - 0.4).abs() < 1e-6 && (r[3] - 0.5).abs() < 1e-6, "{r:?}");
}

#[test]
fn deterministic_and_disabled_is_untouched() {
    let e = catcher(&[]);
    assert_eq!(run(&e, &ground()).px, run(&e, &ground()).px);
    let mut off = e.clone();
    off.enabled = false;
    assert_eq!(run(&off, &ground()).px, ground().px);
}

#[test]
fn hostile_pixels_and_parameters_stay_finite() {
    let mut img = ground();
    img.px[0] = f32::NAN;
    img.px[5] = f32::INFINITY;
    img.px[7] = f32::NAN;
    img.px[11] = 1e30;
    let bad = [f64::NAN, f64::INFINITY, -1e300, 1e300, 0.0];
    for &v in &bad {
        for mode in 0..3u32 {
            let e = catcher(&[("mode", ParamValue::Choice(mode)), ("reference", fl(v)), ("threshold", fl(v)), ("density", fl(v)), ("reflectivity", fl(v))]);
            let out = run(&e, &img);
            assert!(out.px.iter().all(|c| c.is_finite()), "non-finite for {v} mode {mode}");
        }
    }
    let mut empty = Image::new(0, 0);
    apply(&mut empty, &catcher(&[]), &cx());
}
