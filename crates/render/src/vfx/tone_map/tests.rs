//! Known-value and hostile-parameter tests for Tone Map.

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
    find_effect("tone_map").expect("tone_map").instance()
}

fn setf(e: &mut EffectInstance, k: &str, v: f64) {
    e.params.get_mut(k).unwrap_or_else(|| panic!("no param {k}")).value = ParamValue::Float(v);
}

fn setc(e: &mut EffectInstance, k: &str, v: u32) {
    e.params.get_mut(k).unwrap_or_else(|| panic!("no param {k}")).value = ParamValue::Choice(v);
}

fn params(e: &EffectInstance) -> ToneParams {
    match eval(e, &cx()) {
        Some(FxOp::ToneMap(t)) => t,
        other => panic!("not a tone map: {other:?}"),
    }
}

fn solid(c: [f32; 4]) -> Image {
    let mut img = Image::new(3, 2);
    for p in img.px.as_chunks_mut::<4>().0 {
        *p = c;
    }
    img
}

#[test]
fn the_effect_is_in_color_correction_and_gpu_capable() {
    let d = find_effect("tone_map").expect("tone_map");
    assert_eq!(d.name, "Tone Map");
    assert_eq!(d.category, &["Video Effects", "Color Correction"]);
    assert!(cfa4_project::effect::CFA4_OWN.contains(&"tone_map"));
    assert!(crate::gpufx::GPU_EFFECTS.contains(&"tone_map"));
    assert!(FxOp::eval(&inst(), &cx(), 4, 4).is_some_and(|op| op.gpu_ok()));
}

#[test]
fn every_curve_maps_black_to_black_and_stays_in_range() {
    for curve in 0..3 {
        let mut e = inst();
        setc(&mut e, "curve", curve);
        let t = params(&e);
        assert_eq!(map([0.0; 3], &t), [0.0; 3], "curve {curve}");
        let mut last = 0.0;
        for i in 0..=400 {
            let v = i as f32 * 0.25; // up to 100 × reference white
            let y = super::curve(v, &t);
            assert!((0.0..=1.0).contains(&y), "curve {curve} at {v}: {y}");
            assert!(y >= last - 1e-6, "curve {curve} is not monotonic at {v}");
            last = y;
        }
    }
}

#[test]
fn bt2390_matches_the_colour_crate_and_keeps_the_dark_unchanged() {
    let t = params(&inst());
    for nits in [1.0f32, 20.0, 45.0, 100.0, 203.0, 500.0, 1000.0] {
        let want = (cfa4_color::transform::bt2390_eetf(nits as f64, 1000.0, 203.0) / 203.0) as f32;
        let got = super::curve(nits / 203.0, &t);
        assert!((got - want).abs() < 2e-3, "{nits} nits: {got} vs {want}");
    }
    // below the knee the curve is the identity (a 1000-nit source to 203: knee above ~45 nits)
    assert!((super::curve(0.1, &t) - 0.1).abs() < 1e-3);
    // the source peak reaches the target's white
    assert!((super::curve(1000.0 / 203.0, &t) - 1.0).abs() < 1e-3);
}

#[test]
fn aces_and_soft_filmic_known_values() {
    let mut e = inst();
    setc(&mut e, "curve", 1);
    let t = params(&e);
    // Narkowicz at x = 0.6: (0.6 * 1.536) / (0.6 * 2.048 + 0.14)
    assert!((super::curve(1.0, &t) - 0.9216 / 1.3688).abs() < 1e-5);
    setc(&mut e, "curve", 2);
    setf(&mut e, "source_peak", 812.0); // white = 4 × reference
    let t = params(&e);
    assert!((super::curve(4.0, &t) - 1.0).abs() < 1e-5, "reaches white at the source peak");
    assert!((super::curve(1.0, &t) - (1.0 + 1.0 / 16.0) / 2.0).abs() < 1e-5);
}

#[test]
fn hue_preservation_keeps_channel_ratios() {
    let t = params(&inst());
    let c = [4.0, 2.0, 1.0];
    let y = map(c, &t);
    assert!((y[1] / y[0] - 0.5).abs() < 1e-4 && (y[2] / y[0] - 0.25).abs() < 1e-4, "{y:?}");
    let mut e = inst();
    setf(&mut e, "hue_preservation", 0.0);
    let y = map(c, &params(&e));
    assert!(y[1] / y[0] > 0.5, "per channel compresses the brightest channel most: {y:?}");
}

#[test]
fn highlight_desaturation_greys_bright_colours_only() {
    let mut e = inst();
    setc(&mut e, "curve", 1);
    setf(&mut e, "highlight_desaturation", 100.0);
    let t = params(&e);
    let dark = map([0.1, 0.05, 0.02], &t);
    let mut plain = e.clone();
    setf(&mut plain, "highlight_desaturation", 0.0);
    assert_eq!(dark, map([0.1, 0.05, 0.02], &params(&plain)), "dark colours unchanged");
    let bright = map([40.0, 20.0, 10.0], &t);
    let spread = bright[0] - bright[2];
    let plain_bright = map([40.0, 20.0, 10.0], &params(&plain));
    assert!(spread < plain_bright[0] - plain_bright[2], "{bright:?} vs {plain_bright:?}");
}

#[test]
fn exposure_scales_before_the_curve() {
    let mut e = inst();
    setc(&mut e, "curve", 1);
    setf(&mut e, "exposure", 1.0);
    let up = map([0.5; 3], &params(&e));
    setf(&mut e, "exposure", 0.0);
    let base = map([1.0; 3], &params(&e));
    assert!((up[0] - base[0]).abs() < 1e-6);
}

#[test]
fn alpha_and_transparent_pixels_are_kept() {
    let mut img = solid([2.0, 1.0, 0.5, 0.5]);
    img.px[3] = 0.0;
    img.px[0] = 0.0;
    let mut e = inst();
    setc(&mut e, "curve", 1);
    crate::effects::apply(&mut img, &e, &cx());
    assert_eq!(img.px[3], 0.0);
    assert!(img.px.chunks(4).skip(1).all(|p| p[3] == 0.5 && p[0] <= 0.5 + 1e-6));
}

#[test]
fn hostile_parameters_do_not_panic_or_produce_nan() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e30, 1e30, 0.0] {
        let mut e = inst();
        for k in ["exposure", "source_peak", "hue_preservation", "highlight_desaturation"] {
            setf(&mut e, k, v);
        }
        setc(&mut e, "curve", 99);
        let mut img = solid([f32::MAX, -1.0, f32::NAN, 1.0]);
        crate::effects::apply(&mut img, &e, &cx());
        let t = params(&e);
        assert!(t.is_finite(), "{v}: {t:?}");
        let y = map([1e30, 0.5, -3.0], &t);
        assert!(y.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)), "{v}: {y:?}");
    }
    // an empty image is a no-op
    let mut empty = Image::new(0, 0);
    crate::effects::apply(&mut empty, &inst(), &cx());
}
