//! Tests for Difference Matte (`effects::difference_matte`, CFA4-VFX-001 VFX-5 P0-2): without a plate
//! the layer is untouched, alpha only ever shrinks, and on the Z0 synthetic scenes a clean plate of the
//! empty screen gives a matte close to the truth, also where the screen is uneven (where a single key
//! colour fails). Numbers are synthetic; run `cargo test -p cfa4-render difference_ -- --nocapture`.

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

fn instance(plate: u32, tol: f64, soft: f64, output: u32) -> EffectInstance {
    let mut e = find_effect("difference_matte").map(|d| d.instance()).unwrap_or_else(|| panic!("difference_matte is registered"));
    for (k, v) in [
        ("plate", ParamValue::Choice(plate)),
        ("tolerance", ParamValue::Float(tol)),
        ("softness", ParamValue::Float(soft)),
        ("output", ParamValue::Choice(output)),
    ] {
        match e.params.get_mut(k) {
            Some(p) => p.value = v,
            None => panic!("no param {k}"),
        }
    }
    e
}

/// The empty screen of a Z0 scene (same generator formula, no subject), display-encoded like the scene.
fn plate_of(scene: Scene) -> Image {
    let mut img = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let k = if scene == Scene::Uneven { 0.75 + 0.5 * (x as f32 / W as f32) } else { 1.0 };
            let l = cfa4_color::srgb_to_linear;
            let o = (y * W + x) * 4;
            img.px[o..o + 4].copy_from_slice(&[l(0.05 * k), l(0.72 * k), l(0.18 * k), 1.0]);
        }
    }
    img
}

fn key(img: &Image, plate: &Image, e: &EffectInstance) -> Image {
    let env = Env(plate.clone());
    let mut o = img.clone();
    apply(&mut o, e, &cx_with(Some(&env)));
    o
}

/// (MAE over the frame, leak = mean alpha where the truth is 0, hole = mean 1-alpha where the truth is 1).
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
fn difference_without_a_plate_or_environment_is_a_bit_identical_no_op() {
    let (img, _) = frame(Scene::Disc, 0);
    let plate = plate_of(Scene::Disc);
    let mut none = img.clone();
    apply(&mut none, &instance(0, 10.0, 10.0, 0), &cx_with(Some(&Env(plate))));
    assert_eq!(none.px, img.px, "plate = None must not touch the layer");
    let mut noenv = img.clone();
    apply(&mut noenv, &instance(1, 10.0, 10.0, 0), &cx_with(None));
    assert_eq!(noenv.px, img.px, "no environment must not touch the layer");
}

#[test]
fn difference_only_ever_reduces_alpha_and_a_transparent_plate_leaves_the_layer_alone() {
    let (img, _) = frame(Scene::Hair, 0);
    let out = key(&img, &plate_of(Scene::Hair), &instance(1, 5.0, 20.0, 0));
    for (a, b) in img.px.chunks(4).zip(out.px.chunks(4)) {
        assert!(b[3] <= a[3] + 1e-6, "alpha grew");
    }
    let empty = Image::new(W, H);
    assert_eq!(key(&img, &empty, &instance(1, 5.0, 20.0, 0)).px, img.px, "a transparent plate carries no information");
}

#[test]
fn difference_alpha_channel_output_is_gray_and_matches_the_composite_alpha() {
    let (img, _) = frame(Scene::Disc, 0);
    let plate = plate_of(Scene::Disc);
    let comp = key(&img, &plate, &instance(1, 10.0, 10.0, 0));
    let mat = key(&img, &plate, &instance(1, 10.0, 10.0, 1));
    for (c, m) in comp.px.chunks(4).zip(mat.px.chunks(4)) {
        assert!((m[0] - m[1]).abs() < 1e-6 && (m[1] - m[2]).abs() < 1e-6, "not gray");
        let straight = if m[3] > 0.0 { cfa4_color::linear_to_srgb(m[0] / m[3]) } else { 0.0 };
        assert!((straight - c[3]).abs() < 2e-3, "matte {straight} != composite alpha {}", c[3]);
    }
}

#[test]
fn difference_measure_on_the_z0_scenes() {
    println!("scene  | MAE    | leak   | hole");
    for (sc, name) in [(Scene::Disc, "disc"), (Scene::Uneven, "uneven"), (Scene::Hair, "hair")] {
        let (img, truth) = frame(sc, 0);
        let (mae, leak, hole) = score(&key(&img, &plate_of(sc), &instance(1, 10.0, 10.0, 0)), &truth);
        println!("{name:<6} | {mae:.4} | {leak:.4} | {hole:.4}");
        assert!(leak < 0.01, "{name}: the clean plate must remove the background, leak {leak}");
    }
    // the point of a plate: an uneven screen costs a single-colour keyer, not the plate difference
    let (img, truth) = frame(Scene::Uneven, 0);
    let (mae, leak, _) = score(&key(&img, &plate_of(Scene::Uneven), &instance(1, 10.0, 10.0, 0)), &truth);
    assert!(leak < 0.01 && mae < 0.1, "uneven screen: mae {mae} leak {leak}");
}
