//! Tests for HSL Qualifier (`effects::hsl_qualifier`, B6 H-1): Keep and Remove Selection are complements,
//! Matte View is opaque grey, and removing the green selection recovers the Z0 synthetic matte with a
//! small error (synthetic numbers; run `cargo test -p cfa4-render hsl_qualifier -- --nocapture`).

use cfa4_project::{ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;
use crate::key_synth::{H, Scene, W, frame};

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

fn run(img: &Image, mode: u32, tune: &[(&str, f64)]) -> Image {
    let mut e = find_effect("hsl_qualifier").map(|d| d.instance()).unwrap_or_else(|| panic!("hsl_qualifier is registered"));
    for (k, v) in tune {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = ParamValue::Float(*v);
        }
    }
    if let Some(p) = e.params.get_mut("mode") {
        p.value = ParamValue::Choice(mode);
    }
    let mut o = img.clone();
    apply(&mut o, &e, &cx());
    o
}

#[test]
fn keep_and_remove_selection_are_complements() {
    let (img, _) = frame(Scene::Disc, 0);
    let (keep, remove) = (run(&img, 0, &[]), run(&img, 1, &[]));
    for i in 0..W * H {
        let s = keep.px[i * 4 + 3] + remove.px[i * 4 + 3];
        assert!((s - 1.0).abs() < 1e-4, "pixel {i}: alphas add to {s}");
    }
}

#[test]
fn removing_the_green_selection_recovers_the_matte() {
    let (img, truth) = frame(Scene::Disc, 0);
    let out = run(&img, 1, &[("hue", 130.0), ("hue_range", 90.0)]);
    let mae: f32 = (0..W * H).map(|i| (out.px[i * 4 + 3] - truth[i]).abs()).sum::<f32>() / (W * H) as f32;
    println!("hsl_qualifier disc MAE {mae:.4}");
    assert!(mae < 0.1, "the green screen must be mostly removed, MAE {mae}");
    let leak: f32 = (0..W * H).filter(|&i| truth[i] <= 0.02).map(|i| out.px[i * 4 + 3]).sum::<f32>() / truth.iter().filter(|&&t| t <= 0.02).count() as f32;
    assert!(leak < 0.05, "background leak {leak}");
}

#[test]
fn matte_view_is_opaque_grey_and_hostile_values_stay_finite() {
    let (img, _) = frame(Scene::Hair, 0);
    let v = run(&img, 2, &[]);
    for p in v.px.chunks(4) {
        assert_eq!(p[3], 1.0);
        assert!((p[0] - p[1]).abs() < 1e-6 && (p[1] - p[2]).abs() < 1e-6);
    }
    let extreme = run(&img, 0, &[("hue", f64::NAN), ("hue_range", 0.0), ("soft", 1e9), ("luma_min", 500.0), ("luma_max", -3.0)]);
    assert!(extreme.px.iter().all(|v| v.is_finite()));
    let mut bad = img.clone();
    bad.px[0] = f32::NAN;
    bad.px[3] = 1.0;
    assert!(run(&bad, 0, &[]).px.iter().all(|v| v.is_finite()));
}
