//! Tests for the Shadow/Reflection Catcher's N-2 additions (plan 1.12 §31): the reference mode
//! (fixed / per-frame / measured from the first frame) and the holdout matte. Run
//! `cargo test -p cfa4-render catcher_tests`.

use cfa4_geom::Affine;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;
use crate::vfx::FxEnv;

const W: usize = 8;

/// A clip `offset` seconds in: `first` is its first frame, `track` the holdout track.
struct Env {
    offset: f64,
    first: Option<Image>,
    track: Option<Image>,
}
impl FxEnv for Env {
    fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
        self.first.clone()
    }
    fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
        None
    }
    fn track(&self, i: usize) -> Option<Image> {
        if i == 0 { self.track.clone() } else { None }
    }
    fn layer_to_output(&self) -> Affine {
        Affine::IDENTITY
    }
    fn clip_seconds(&self) -> f64 {
        10.0
    }
    fn clip_offset(&self) -> f64 {
        self.offset
    }
    fn frame_rate(&self) -> f64 {
        24.0
    }
    fn media_timecode(&self) -> String {
        String::new()
    }
    fn file_name(&self) -> String {
        String::new()
    }
    fn sequence_name(&self) -> String {
        String::new()
    }
    fn sequence_size(&self) -> (u32, u32) {
        (W as u32, 2)
    }
    fn source_size(&self) -> (u32, u32) {
        (W as u32, 2)
    }
    fn clip_key(&self) -> u64 {
        7
    }
}

fn cx_with(env: Option<&dyn FxEnv>) -> FxCtx<'_> {
    FxCtx {
        t: Tick::ZERO,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: 0.0,
        timecode: "00:00:00:00",
        clip_name: "",
        project: None,
        env,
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

fn fl(v: f64) -> ParamValue {
    ParamValue::Float(v)
}

fn ch(v: u32) -> ParamValue {
    ParamValue::Choice(v)
}

/// 8x2 surface: columns 0..4 grey `a`, columns 4..8 grey `b` (all opaque).
fn surface(a: f32, b: f32) -> Image {
    let mut img = Image::new(W, 2);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        let g = if i % W < 4 { a } else { b };
        p.copy_from_slice(&[g, g, g, 1.0]);
    }
    img
}

/// The matte of a CG object: opaque on columns 4..8, transparent elsewhere.
fn object_matte() -> Image {
    let mut img = Image::new(W, 2);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        if i % W >= 4 {
            p.copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    img
}

fn run(e: &EffectInstance, img: &Image, env: Option<&dyn FxEnv>) -> Image {
    let mut out = img.clone();
    apply(&mut out, e, &cx_with(env));
    out
}

fn alpha(img: &Image, x: usize) -> f32 {
    img.get(x, 0)[3]
}

#[test]
fn modes_pick_their_reference() {
    // this frame: lit 0.4, shadowed 0.2; the clip's first frame was lit at 0.8
    let now = surface(0.4, 0.2);
    let env = Env { offset: 2.0, first: Some(surface(0.8, 0.8)), track: None };
    let e = |mode: u32, extra: &[(&str, ParamValue)]| {
        let mut p = vec![("reference_mode", ch(mode)), ("threshold", fl(0.0))];
        p.extend_from_slice(extra);
        catcher(&p)
    };
    // per frame: the brightest surface of this frame (0.4) is "lit": 1 - 0.2/0.4
    let out = run(&e(2, &[]), &now, Some(&env));
    assert!(alpha(&out, 0).abs() < 1e-6 && (alpha(&out, 5) - 0.5).abs() < 1e-6, "{:?}", out.px);
    // measured from the first frame (0.8): this frame's lit part is itself half shadow
    let out = run(&e(3, &[]), &now, Some(&env));
    assert!((alpha(&out, 0) - 0.5).abs() < 1e-6 && (alpha(&out, 5) - 0.75).abs() < 1e-6, "{:?}", out.px);
    // a stored measurement wins over measuring
    let out = run(&e(3, &[("measured_reference", fl(0.4))]), &now, Some(&env));
    assert!(alpha(&out, 0).abs() < 1e-6 && (alpha(&out, 5) - 0.5).abs() < 1e-6);
    // fixed value
    let out = run(&e(1, &[("reference", fl(0.8))]), &now, Some(&env));
    assert!((alpha(&out, 0) - 0.5).abs() < 1e-6);
    // fixed with nothing set falls back to the frame's brightest surface
    let out = run(&e(1, &[]), &now, Some(&env));
    assert!((alpha(&out, 5) - 0.5).abs() < 1e-6);
}

#[test]
fn first_frame_mode_is_steady_over_the_clip_and_safe_without_context() {
    let env_far = Env { offset: 3.0, first: Some(surface(0.8, 0.8)), track: None };
    let e = catcher(&[("reference_mode", ch(3)), ("threshold", fl(0.0))]);
    // two later frames with a different brightest area get the same reference
    let a = run(&e, &surface(0.4, 0.2), Some(&env_far));
    let b = run(&e, &surface(0.2, 0.4), Some(&env_far));
    assert!((alpha(&a, 0) - alpha(&b, 4)).abs() < 1e-6);
    // on the first frame itself the frame is measured directly
    let env_first = Env { offset: 0.0, first: None, track: None };
    let out = run(&e, &surface(0.8, 0.4), Some(&env_first));
    assert!(alpha(&out, 0).abs() < 1e-6 && (alpha(&out, 5) - 0.5).abs() < 1e-6);
    // no environment, or a first frame that cannot be read: the frame's own brightest surface
    let own = run(&e, &surface(0.8, 0.4), None);
    assert_eq!(own.px, out.px);
    let env_missing = Env { offset: 3.0, first: None, track: None };
    assert_eq!(run(&e, &surface(0.8, 0.4), Some(&env_missing)).px, out.px);
}

#[test]
fn projects_saved_before_the_mode_render_unchanged() {
    // an instance that has no `reference_mode` / holdout parameters at all (an older project file)
    let mut old = catcher(&[("threshold", fl(0.0))]);
    for id in ["reference_mode", "measured_reference", "holdout_layer", "holdout_source", "holdout_feather"] {
        assert!(old.params.remove(id).is_some(), "{id} is a catcher parameter");
    }
    let img = surface(0.8, 0.4);
    let new = catcher(&[("threshold", fl(0.0))]);
    assert_eq!(run(&old, &img, None).px, run(&new, &img, None).px);
    // legacy meaning: the frame's brightest surface is the reference, a set value overrides it
    assert!((alpha(&run(&old, &img, None), 5) - 0.5).abs() < 1e-6);
    let set = catcher(&[("threshold", fl(0.0)), ("reference", fl(1.6))]);
    assert!((alpha(&run(&set, &img, None), 0) - 0.5).abs() < 1e-6);
}

#[test]
fn holdout_cuts_the_result_out_where_the_object_is() {
    let img = surface(0.8, 0.4);
    let env = Env { offset: 0.0, first: None, track: Some(object_matte()) };
    let plain = catcher(&[("threshold", fl(0.0))]);
    let held = catcher(&[("threshold", fl(0.0)), ("holdout_layer", ch(1))]);
    let before = run(&plain, &img, Some(&env));
    let after = run(&held, &img, Some(&env));
    // the shadow sits on the right half, where the object is: removed there
    assert!((alpha(&before, 5) - 0.5).abs() < 1e-6);
    assert_eq!(after.get(5, 0), [0.0; 4]);
    // outside the object nothing changes
    assert_eq!(after.get(1, 0), before.get(1, 0));
    // reflection is held out too (premultiplied colour goes to zero with the matte)
    let refl = catcher(&[("mode", ch(1)), ("holdout_layer", ch(1))]);
    let out = run(&refl, &img, Some(&env));
    assert!(out.get(1, 0)[0] > 0.7 && out.get(5, 0) == [0.0; 4], "{:?}", out.px);
    // luminance source: the matte is opaque white on the same columns
    let lum = catcher(&[("threshold", fl(0.0)), ("holdout_layer", ch(1)), ("holdout_source", ch(1))]);
    assert!(run(&lum, &img, Some(&env)).get(5, 0).iter().all(|c| c.abs() < 1e-5));
}

#[test]
fn holdout_without_a_usable_matte_changes_nothing() {
    let img = surface(0.8, 0.4);
    let plain = run(&catcher(&[("threshold", fl(0.0))]), &img, None);
    let held = catcher(&[("threshold", fl(0.0)), ("holdout_layer", ch(1))]);
    // no environment
    assert_eq!(run(&held, &img, None).px, plain.px);
    // a track that is not there (Video 2) or cannot be rendered
    let env = Env { offset: 0.0, first: None, track: None };
    assert_eq!(run(&held, &img, Some(&env)).px, plain.px);
    let held2 = catcher(&[("threshold", fl(0.0)), ("holdout_layer", ch(2))]);
    let env2 = Env { offset: 0.0, first: None, track: Some(object_matte()) };
    assert_eq!(run(&held2, &img, Some(&env2)).px, plain.px);
}

#[test]
fn hostile_input_stays_finite() {
    let mut nan_matte = object_matte();
    nan_matte.px[19] = f32::NAN;
    nan_matte.px[23] = f32::INFINITY;
    let mut bad_first = surface(0.8, 0.8);
    bad_first.px[3] = f32::NAN;
    bad_first.px[0] = f32::NAN;
    let mut img = surface(0.8, 0.4);
    img.px[1] = f32::NAN;
    let bad = [f64::NAN, f64::INFINITY, -1e300, 1e300, 0.0];
    let tracks = [Some(nan_matte), Some(Image::new(0, 0)), None];
    for &v in &bad {
        for mode in 0..6u32 {
            for track in &tracks {
                for offset in [0.0, 5.0, f64::NAN, f64::INFINITY, -1.0] {
                    let env = Env { offset, first: Some(bad_first.clone()), track: track.clone() };
                    let e = catcher(&[
                        ("reference_mode", ch(mode)),
                        ("measured_reference", fl(v)),
                        ("reference", fl(v)),
                        ("holdout_layer", ch(1)),
                        ("holdout_source", ch(mode % 2)),
                        ("holdout_feather", fl(v)),
                    ]);
                    let out = run(&e, &img, Some(&env));
                    assert!(out.px.iter().all(|c| c.is_finite()), "non-finite: v {v} mode {mode} offset {offset}");
                }
            }
        }
    }
    let mut empty = Image::new(0, 0);
    let env = Env { offset: 1.0, first: None, track: Some(object_matte()) };
    apply(&mut empty, &catcher(&[("holdout_layer", ch(1)), ("reference_mode", ch(3))]), &cx_with(Some(&env)));
}
