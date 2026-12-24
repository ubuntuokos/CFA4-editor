//! Tests for Inner/Outer Matte (`effects::inner_outer_matte`, CFA4-VFX-001 VFX-5 P0-3): no outer matte
//! leaves the layer alone, alpha only ever shrinks, outside the outer matte the layer is cut, and on the
//! Z0 synthetic scenes the edge band between a hard inner and a dilated outer matte gets an alpha close to
//! the truth. Numbers are synthetic; run `cargo test -p cfa4-render inner_outer_ -- --nocapture`.

use cfa4_geom::Affine;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;
use crate::key_synth::{H, Scene, W, frame};
use crate::vfx::FxEnv;

/// Video 1 = the inner matte, Video 2 = the outer matte.
struct Env(Image, Image);
impl FxEnv for Env {
    fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
        None
    }
    fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
        None
    }
    fn track(&self, i: usize) -> Option<Image> {
        match i {
            0 => Some(self.0.clone()),
            1 => Some(self.1.clone()),
            _ => None,
        }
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

fn instance(inner: u32, outer: u32, radius: f64, output: u32) -> EffectInstance {
    let mut e = find_effect("inner_outer_matte").map(|d| d.instance()).unwrap_or_else(|| panic!("inner_outer_matte is registered"));
    for (k, v) in [
        ("inner", ParamValue::Choice(inner)),
        ("outer", ParamValue::Choice(outer)),
        ("radius", ParamValue::Float(radius)),
        ("output", ParamValue::Choice(output)),
    ] {
        match e.params.get_mut(k) {
            Some(p) => p.value = v,
            None => panic!("no param {k}"),
        }
    }
    e
}

fn mask(f: impl Fn(usize) -> f32) -> Image {
    let mut m = Image::new(W, H);
    for i in 0..W * H {
        let a = f(i);
        m.px[i * 4..i * 4 + 4].copy_from_slice(&[a, a, a, a]);
    }
    m
}

/// A hard inner matte (truth ≥ 0.999) and an outer matte that is the truth dilated by `grow` pixels.
fn mattes(truth: &[f32], grow: usize) -> (Image, Image) {
    let inner = mask(|i| f32::from(truth[i] >= 0.999));
    let outer = mask(|i| {
        let (x, y) = (i % W, i / W);
        let mut hit = false;
        for yy in y.saturating_sub(grow)..=(y + grow).min(H - 1) {
            for xx in x.saturating_sub(grow)..=(x + grow).min(W - 1) {
                hit |= truth[yy * W + xx] > 0.001;
            }
        }
        f32::from(hit)
    });
    (inner, outer)
}

fn key(img: &Image, inner: &Image, outer: &Image, e: &EffectInstance) -> Image {
    let env = Env(inner.clone(), outer.clone());
    let mut o = img.clone();
    apply(&mut o, e, &cx_with(Some(&env)));
    o
}

/// (MAE over the frame, leak = mean alpha where truth is 0, hole = mean 1-alpha where truth is 1).
fn score(out: &Image, truth: &[f32]) -> (f32, f32, f32) {
    let (mut s, mut leak, mut ln, mut hole, mut hn) = (0.0, 0.0, 0usize, 0.0, 0usize);
    for (p, &t) in out.px.chunks(4).zip(truth) {
        s += (p[3] - t).abs();
        if t <= 0.0 {
            leak += p[3];
            ln += 1;
        } else if t >= 1.0 {
            hole += 1.0 - p[3];
            hn += 1;
        }
    }
    (s / truth.len() as f32, leak / ln.max(1) as f32, hole / hn.max(1) as f32)
}

#[test]
fn inner_outer_without_an_outer_matte_or_environment_is_a_bit_identical_no_op() {
    let (img, truth) = frame(Scene::Disc, 0);
    let (inner, outer) = mattes(&truth, 6);
    let mut none = img.clone();
    apply(&mut none, &instance(1, 0, 12.0, 0), &cx_with(Some(&Env(inner, outer))));
    assert_eq!(none.px, img.px, "outer = None must not touch the layer");
    let mut noenv = img.clone();
    apply(&mut noenv, &instance(1, 2, 12.0, 0), &cx_with(None));
    assert_eq!(noenv.px, img.px, "no environment must not touch the layer");
}

#[test]
fn inner_outer_only_ever_reduces_alpha_and_cuts_outside_the_outer_matte() {
    let (img, truth) = frame(Scene::Hair, 0);
    let (inner, outer) = mattes(&truth, 6);
    let out = key(&img, &inner, &outer, &instance(1, 2, 12.0, 0));
    for ((a, b), o) in img.px.chunks(4).zip(out.px.chunks(4)).zip(outer.px.chunks(4)) {
        assert!(b[3] <= a[3] + 1e-6, "alpha grew");
        if o[3] < 0.01 {
            assert_eq!(b[3], 0.0, "the layer survived outside the outer matte");
        }
    }
}

#[test]
fn inner_outer_without_an_inner_matte_is_a_plain_garbage_matte() {
    let (img, truth) = frame(Scene::Disc, 0);
    let (_, outer) = mattes(&truth, 6);
    let out = key(&img, &outer, &outer, &instance(0, 2, 12.0, 0));
    for ((a, b), o) in img.px.chunks(4).zip(out.px.chunks(4)).zip(outer.px.chunks(4)) {
        assert!((b[3] - a[3] * o[3]).abs() < 1e-6, "garbage matte must multiply the alpha by the outer matte");
    }
}

#[test]
fn inner_outer_alpha_channel_output_is_gray_and_matches_the_composite_alpha() {
    let (img, truth) = frame(Scene::Disc, 0);
    let (inner, outer) = mattes(&truth, 6);
    let comp = key(&img, &inner, &outer, &instance(1, 2, 12.0, 0));
    let mat = key(&img, &inner, &outer, &instance(1, 2, 12.0, 1));
    for (c, m) in comp.px.chunks(4).zip(mat.px.chunks(4)) {
        assert!((m[0] - m[1]).abs() < 1e-6 && (m[1] - m[2]).abs() < 1e-6, "not gray");
        let straight = if m[3] > 0.0 { cfa4_color::linear_to_srgb(m[0] / m[3]) } else { 0.0 };
        assert!((straight - c[3]).abs() < 2e-3, "matte {straight} != composite alpha {}", c[3]);
    }
}

#[test]
fn inner_outer_measure_on_the_z0_scenes() {
    println!("scene  | MAE no key | MAE keyed | leak   | hole");
    for (sc, name) in [(Scene::Disc, "disc"), (Scene::Uneven, "uneven"), (Scene::Noisy, "noisy")] {
        let (img, truth) = frame(sc, 0);
        let (inner, outer) = mattes(&truth, 6);
        let (raw, _, _) = score(&img, &truth);
        let (mae, leak, hole) = score(&key(&img, &inner, &outer, &instance(1, 2, 12.0, 0)), &truth);
        println!("{name:<6} | {raw:.4}     | {mae:.4}    | {leak:.4} | {hole:.4}");
        assert!(mae < raw * 0.25, "{name}: the matte pair must remove most of the error (raw {raw}, keyed {mae})");
        assert!(hole < 0.01, "{name}: the certain foreground must stay opaque, hole {hole}");
    }
}
