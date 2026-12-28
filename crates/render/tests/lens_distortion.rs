//! `lens_distortion` (Video Effects ▸ Distort): the Brown–Conrady mode added by
//! CFA4-UNREAL-CAPABILITY-ADAPTATION-001 D-4, and the unchanged "Artistic" default.

use cfa4_geom::Vec2;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_render::{
    Image,
    effects::{FxCtx, apply},
};
use cfa4_time::Tick;

fn cx(px_scale: f32) -> FxCtx<'static> {
    FxCtx {
        t: Tick::ZERO,
        px_scale,
        mask_scale: px_scale,
        seconds: 0.0,
        timecode: "00:00:00:00",
        clip_name: "",
        project: None,
        env: None,
        frame_rate: 24.0,
        working: cfa4_color::WorkingSpace::Rec709,
    }
}

fn lens(params: &[(&str, ParamValue)]) -> EffectInstance {
    let mut e = find_effect("lens_distortion").expect("lens_distortion").instance();
    for (k, v) in params {
        e.param_mut(k).unwrap_or_else(|| panic!("lens_distortion.{k}")).value = v.clone();
    }
    e
}

fn run(e: &EffectInstance, img: &Image, px_scale: f32) -> Image {
    let mut out = img.clone();
    apply(&mut out, e, &cx(px_scale));
    out
}

fn fl(v: f64) -> ParamValue {
    ParamValue::Float(v)
}
fn ch(c: u32) -> ParamValue {
    ParamValue::Choice(c)
}

/// Horizontal ramp (red = x / w): bilinear sampling of it is exact, so positions can be read back.
fn ramp(w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        p.copy_from_slice(&[(i % w) as f32 / w as f32, 0.2, 0.3, 1.0]);
    }
    img
}

/// Smooth, low-frequency picture so a distort/undistort round trip loses almost nothing.
fn smooth(w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
        p.copy_from_slice(&[0.5 + 0.4 * (x * 3.0).sin(), 0.5 + 0.4 * (y * 2.0).cos(), 0.5 + 0.3 * (x * y * 4.0).sin(), 1.0]);
    }
    img
}

#[test]
fn defaults_are_the_identity() {
    let img = smooth(64, 40);
    assert_eq!(run(&lens(&[]), &img, 1.0).px, img.px);
    // Brown-Conrady with all-zero coefficients too
    assert_eq!(run(&lens(&[("model", ch(1))]), &img, 1.0).px, img.px);
}

#[test]
fn artistic_mode_is_unchanged_by_the_new_parameters() {
    let img = smooth(64, 40);
    let base = run(&lens(&[("curvature", fl(40.0)), ("h_decentering", fl(10.0))]), &img, 1.0);
    // Brown-Conrady parameters set, but the model is still "Artistic": same pixels
    let with_bc = run(&lens(&[("curvature", fl(40.0)), ("h_decentering", fl(10.0)), ("k1", fl(0.3)), ("p1", fl(0.05)), ("direction", ch(1))]), &img, 1.0);
    assert_eq!(base.px, with_bc.px);
    assert_ne!(base.px, img.px, "the artistic mode still distorts");
}

#[test]
fn undistort_samples_the_forward_model() {
    let (w, h) = (200usize, 100usize);
    let img = ramp(w, h);
    // focal = 100 px, k1 = 0.1, principal point at the centre (100, 50)
    let e = lens(&[("model", ch(1)), ("k1", fl(0.1)), ("focal", fl(100.0))]);
    let out = run(&e, &img, 1.0);
    // output pixel x = 150 (centre 150.5) on the middle row: normalised (0.505, 0.005);
    // the source is read at 0.505 * (1 + 0.1 * r²) in x
    let (nx, ny) = ((150.5 - 100.0) / 100.0, (50.5 - 50.0) / 100.0);
    let r2 = nx * nx + ny * ny;
    let sx = 100.0 + nx * (1.0 + 0.1 * r2) * 100.0;
    let got = out.px[(50 * w + 150) * 4];
    let want = ((sx - 0.5) / w as f64) as f32;
    assert!((got - want).abs() < 1e-3, "got {got}, want {want}");
}

#[test]
fn distort_inverts_undistort() {
    let (w, h) = (96usize, 64usize);
    let img = smooth(w, h);
    let params = [("model", ch(1)), ("k1", fl(-0.12)), ("k2", fl(0.02)), ("p1", fl(0.002)), ("focal", fl(90.0))];
    let mut distort_p = params.to_vec();
    distort_p.push(("direction", ch(1)));
    let lens_image = run(&lens(&distort_p), &img, 1.0);
    let back = run(&lens(&params), &lens_image, 1.0);
    // compare the central region (the border is outside the source after the first pass)
    let mut worst = 0.0f32;
    for y in 16..h - 16 {
        for x in 24..w - 24 {
            for c in 0..3 {
                worst = worst.max((back.px[(y * w + x) * 4 + c] - img.px[(y * w + x) * 4 + c]).abs());
            }
        }
    }
    assert!(worst < 0.02, "round trip error {worst}");
}

#[test]
fn principal_point_moves_the_centre_of_distortion() {
    let img = ramp(100, 50);
    let e = lens(&[("model", ch(1)), ("k1", fl(0.3)), ("focal", fl(60.0))]);
    let mut shifted = e.clone();
    shifted.param_mut("principal_point").expect("principal_point").value = ParamValue::Vec2(Vec2::new(20.0, 25.0));
    assert_ne!(run(&e, &img, 1.0).px, run(&shifted, &img, 1.0).px);
}

#[test]
fn scales_with_the_working_resolution() {
    // half-resolution preview of a full-resolution look: focal and principal point scale with px_scale
    let full = smooth(128, 64);
    let half = smooth(64, 32);
    let e = lens(&[("model", ch(1)), ("k1", fl(-0.2)), ("focal", fl(120.0))]);
    let a = run(&e, &full, 1.0);
    let b = run(&e, &half, 0.5);
    let mut worst = 0.0f32;
    for y in 4..28 {
        for x in 4..60 {
            worst = worst.max((b.px[(y * 64 + x) * 4] - a.px[((y * 2) * 128 + x * 2) * 4]).abs());
        }
    }
    assert!(worst < 0.03, "preview differs by {worst}");
}

#[test]
fn hostile_parameters_stay_finite_and_never_panic() {
    let img = smooth(48, 32);
    let bad = [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e300, -1e300, 0.0];
    for &v in &bad {
        for dir in 0..2u32 {
            let e =
                lens(&[("model", ch(1)), ("direction", ch(dir)), ("k1", fl(v)), ("k2", fl(v)), ("k3", fl(v)), ("p1", fl(v)), ("p2", fl(v)), ("focal", fl(v))]);
            let mut e = e;
            e.param_mut("principal_point").expect("principal_point").value = ParamValue::Vec2(Vec2::new(v, v));
            let out = run(&e, &img, 1.0);
            assert!(out.px.iter().all(|c| c.is_finite()), "non-finite output for {v} dir {dir}");
        }
    }
    // zero-sized image and an out-of-range choice do not panic either
    let mut empty = Image::new(0, 0);
    apply(&mut empty, &lens(&[("model", ch(1)), ("k1", fl(0.1))]), &cx(1.0));
    let out = run(&lens(&[("model", ch(9)), ("k1", fl(0.3))]), &img, 1.0);
    assert!(out.px.iter().all(|c| c.is_finite()));
}

#[test]
fn an_old_project_without_the_new_parameters_still_renders() {
    let img = smooth(48, 32);
    let mut e = lens(&[("curvature", fl(30.0))]);
    for k in ["model", "direction", "k1", "k2", "k3", "p1", "p2", "focal", "principal_point"] {
        e.params.remove(k);
    }
    let out = run(&e, &img, 1.0);
    assert_ne!(out.px, img.px);
    assert!(out.px.iter().all(|c| c.is_finite()));
}
