//! Tests for Channel Matte (`effects::channel_matte`, B6 H-2): no matte leaves the layer alone, the alpha
//! channel of a matte layer gives the same result as Track Matte Key (Matte Alpha), Reverse is the complement,
//! and hostile input stays finite. Run `cargo test -p cfa4-render channel_matte -- --nocapture`.

use cfa4_geom::Affine;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;
use crate::key_synth::{H, Scene, W, frame};
use crate::vfx::FxEnv;

struct Env(Image);
impl FxEnv for Env {
    fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
        None
    }
    fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
        None
    }
    fn track(&self, i: usize) -> Option<Image> {
        (i == 0).then(|| self.0.clone())
    }
    fn layer_to_output(&self) -> Affine {
        Affine::IDENTITY
    }
    fn clip_seconds(&self) -> f64 {
        1.0
    }
    fn clip_offset(&self) -> f64 {
        0.0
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
        (W as u32, H as u32)
    }
    fn source_size(&self) -> (u32, u32) {
        (W as u32, H as u32)
    }
    fn clip_key(&self) -> u64 {
        1
    }
}

fn cx_with(env: Option<&dyn FxEnv>) -> FxCtx<'_> {
    FxCtx {
        t: Tick::ZERO,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: 0.0,
        timecode: "01:00:00:00",
        clip_name: "clip",
        project: None,
        env,
        frame_rate: 24.0,
        working: cfa4_color::WorkingSpace::Rec709,
    }
}

fn effect(name: &str, set: &[(&str, ParamValue)]) -> EffectInstance {
    let mut e = find_effect(name).map(|d| d.instance()).unwrap_or_else(|| panic!("{name} is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// A matte layer whose alpha is the Z0 disc truth (premultiplied white).
fn matte_layer() -> Image {
    let (_, truth) = frame(Scene::Disc, 0);
    let mut m = Image::new(W, H);
    for (i, t) in truth.iter().enumerate() {
        m.px[i * 4..i * 4 + 4].copy_from_slice(&[*t, *t, *t, *t]);
    }
    m
}

fn base() -> Image {
    let mut b = Image::new(W, H);
    b.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0.5, 0.4, 0.3, 1.0]));
    b
}

#[test]
fn no_matte_or_no_environment_leaves_the_layer_alone() {
    let e = effect("channel_matte", &[]);
    let mut a = base();
    apply(&mut a, &e, &cx_with(None));
    assert_eq!(a.px, base().px);
    let env = Env(matte_layer());
    let mut b = base();
    apply(&mut b, &e, &cx_with(Some(&env)));
    assert_eq!(b.px, base().px, "matte = None");
}

#[test]
fn alpha_channel_equals_track_matte_alpha_and_reverse_is_the_complement() {
    let env = Env(matte_layer());
    let c = cx_with(Some(&env));
    let mut a = base();
    apply(&mut a, &effect("channel_matte", &[("matte", ParamValue::Choice(1))]), &c);
    let mut t = base();
    apply(&mut t, &effect("track_matte", &[("matte", ParamValue::Choice(1))]), &c);
    for i in 0..W * H * 4 {
        assert!((a.px[i] - t.px[i]).abs() < 1e-5, "differs from Track Matte Key at {i}");
    }
    let mut r = base();
    apply(&mut r, &effect("channel_matte", &[("matte", ParamValue::Choice(1)), ("reverse", ParamValue::Bool(true))]), &c);
    for i in 0..W * H {
        assert!((a.px[i * 4 + 3] + r.px[i * 4 + 3] - 1.0).abs() < 1e-5);
    }
}

#[test]
fn every_channel_is_finite_and_the_view_is_opaque_grey() {
    let mut hostile = matte_layer();
    hostile.px[0] = f32::NAN;
    hostile.px[7] = f32::INFINITY;
    let env = Env(hostile);
    let c = cx_with(Some(&env));
    for ch in 0..5 {
        for out in 0..2 {
            let mut o = base();
            apply(
                &mut o,
                &effect("channel_matte", &[("matte", ParamValue::Choice(1)), ("channel", ParamValue::Choice(ch)), ("output", ParamValue::Choice(out))]),
                &c,
            );
            assert!(o.px.iter().all(|v| v.is_finite()), "channel {ch} output {out}");
            if out == 1 {
                assert!(o.px.chunks(4).all(|p| p[3] == 1.0 && (p[0] - p[1]).abs() < 1e-6));
            }
        }
    }
}
