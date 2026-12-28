//! Tests for Translucent Screen Key (`effects::translucent_key`, CFA4-VFX-001 VFX-5 P1): the key colour
//! goes fully transparent, a neutral foreground stays opaque and unchanged, a known foreground-over-screen
//! mix gets about its true alpha (the point of the keyer), alpha only ever shrinks, and on the Z0 synthetic
//! translucent scene (smoke) the matte error is well below Color Key's. Numbers are synthetic; run
//! `cargo test -p cfa4-render translucent_ -- --nocapture`.

use cfa4_project::{EffectInstance, ParamValue, find_effect};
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

const KEY: [f32; 4] = [0.05, 0.72, 0.18, 1.0];

fn set(e: &mut EffectInstance, k: &str, v: ParamValue) {
    match e.params.get_mut(k) {
        Some(p) => p.value = v,
        None => panic!("no param {k}"),
    }
}

fn tkey(img: &Image, output: u32) -> Image {
    let mut e = find_effect("translucent_key").map(|d| d.instance()).unwrap_or_else(|| panic!("translucent_key is registered"));
    set(&mut e, "key_color", ParamValue::Color(KEY));
    set(&mut e, "output", ParamValue::Choice(output));
    let mut o = img.clone();
    apply(&mut o, &e, &cx());
    o
}

fn color_key(img: &Image) -> Image {
    let mut e = find_effect("color_key").map(|d| d.instance()).unwrap_or_else(|| panic!("color_key is registered"));
    set(&mut e, "color", ParamValue::Color(KEY));
    set(&mut e, "tolerance", ParamValue::Float(40.0));
    set(&mut e, "feather", ParamValue::Float(10.0));
    let mut o = img.clone();
    apply(&mut o, &e, &cx());
    o
}

/// Linear premultiplied pixel from a display-encoded straight colour.
fn px(c: [f32; 3]) -> Image {
    let l = cfa4_color::srgb_to_linear;
    Image { w: 1, h: 1, px: vec![l(c[0]), l(c[1]), l(c[2]), 1.0] }
}

/// (MAE over the frame, leak = mean alpha where truth is 0, hole = mean 1-alpha where truth >= 0.98).
fn score(out: &Image, truth: &[f32]) -> (f32, f32, f32) {
    let (mut s, mut leak, mut ln, mut hole, mut hn) = (0.0, 0.0, 0usize, 0.0, 0usize);
    for (p, &t) in out.px.chunks(4).zip(truth) {
        s += (p[3] - t).abs();
        if t <= 0.02 {
            leak += p[3];
            ln += 1;
        } else if t >= 0.98 {
            hole += 1.0 - p[3];
            hn += 1;
        }
    }
    (s / truth.len() as f32, leak / ln.max(1) as f32, hole / hn.max(1) as f32)
}

#[test]
fn translucent_key_colour_goes_transparent_and_a_neutral_foreground_stays() {
    let o = tkey(&px([KEY[0], KEY[1], KEY[2]]), 0);
    assert!(o.px[3] < 0.01, "the key colour must be transparent, alpha {}", o.px[3]);
    let grey = px([0.45, 0.45, 0.45]);
    let o = tkey(&grey, 0);
    for k in 0..4 {
        assert!((o.px[k] - grey.px[k]).abs() < 2e-3, "a neutral foreground changed in channel {k}");
    }
}

#[test]
fn translucent_estimates_a_known_mix_over_the_screen() {
    // 0.4 of a muted foreground over the screen, display-encoded like the Z0 generator does
    let fg = [0.45f32, 0.40, 0.38];
    for a in [0.2f32, 0.4, 0.6] {
        let c = [0, 1, 2].map(|i| a * fg[i] + (1.0 - a) * KEY[i]);
        let o = tkey(&px(c), 0);
        // clip black/white (10 %/90 %) widen the estimate slightly; the true alpha stays within a band
        assert!((o.px[3] - a).abs() < 0.15, "true alpha {a}, estimated {}", o.px[3]);
    }
}

#[test]
fn translucent_only_reduces_alpha_and_a_grey_key_is_a_no_op() {
    let (img, _) = frame(Scene::Hair, 0);
    let o = tkey(&img, 0);
    for (a, b) in img.px.chunks(4).zip(o.px.chunks(4)) {
        assert!(b[3] <= a[3] + 1e-6, "alpha grew");
    }
    let mut e = find_effect("translucent_key").map(|d| d.instance()).unwrap_or_else(|| panic!("registered"));
    set(&mut e, "key_color", ParamValue::Color([0.5, 0.5, 0.5, 1.0]));
    let mut same = img.clone();
    apply(&mut same, &e, &cx());
    assert_eq!(same.px, img.px, "a key colour without a dominant channel has no difference to key on");
}

#[test]
fn translucent_alpha_channel_output_is_gray_and_matches_the_composite_alpha() {
    let (img, _) = frame(Scene::Smoke, 0);
    let (comp, mat) = (tkey(&img, 0), tkey(&img, 1));
    for (c, m) in comp.px.chunks(4).zip(mat.px.chunks(4)) {
        assert!((m[0] - m[1]).abs() < 1e-6 && (m[1] - m[2]).abs() < 1e-6, "not gray");
        let straight = if m[3] > 0.0 { cfa4_color::linear_to_srgb(m[0] / m[3]) } else { 0.0 };
        assert!((straight - c[3]).abs() < 2e-3, "matte {straight} != composite alpha {}", c[3]);
    }
}

/// K-2: the same keyer with Spill Compensation off, for the comparison.
fn tkey_no_comp(img: &Image) -> Image {
    let mut e = find_effect("translucent_key").map(|d| d.instance()).unwrap_or_else(|| panic!("registered"));
    set(&mut e, "key_color", ParamValue::Color(KEY));
    set(&mut e, "spill_comp", ParamValue::Float(0.0));
    let mut o = img.clone();
    apply(&mut o, &e, &cx());
    o
}

#[test]
fn translucent_spill_compensation_stops_spill_from_cutting_holes() {
    let (img, truth) = frame(Scene::Disc, 0);
    let (with, without) = (score(&tkey(&img, 0), &truth).2, score(&tkey_no_comp(&img), &truth).2);
    assert!(with < without * 0.2, "compensation must remove most of the hole ({with} vs {without})");
}

#[test]
fn translucent_a_dark_foreground_and_a_dimmer_screen_are_told_apart() {
    // black foreground stays opaque; a 75 % bright screen (uneven lighting) stays transparent
    let o = tkey(&px([0.02, 0.03, 0.02]), 0);
    assert!(o.px[3] > 0.9, "a black foreground was keyed out, alpha {}", o.px[3]);
    let o = tkey(&px([KEY[0] * 0.75, KEY[1] * 0.75, KEY[2] * 0.75]), 0);
    assert!(o.px[3] < 0.05, "a dimmer screen leaked, alpha {}", o.px[3]);
}

/// The K-1/K-2 gate of the approved gap list (KULCSOLO-HIANYLISTA, 2026-12-07): smoke MAE at most half of
/// Color Key's; on disc, uneven and noisy the hole is at most twice Color Key's (Color Key's is 0, so a
/// floor of 0.01 stands in for "zero") and the MAE of the solid subject does not get worse.
#[test]
fn translucent_measure_on_the_z0_scenes() {
    println!("scene  | keyer       | MAE    | leak   | hole");
    for (sc, name) in [(Scene::Smoke, "smoke"), (Scene::Disc, "disc"), (Scene::Uneven, "uneven"), (Scene::Noisy, "noisy"), (Scene::Hair, "hair")] {
        let (img, truth) = frame(sc, 0);
        assert_eq!(truth.len(), W * H);
        let (t, c) = (score(&tkey(&img, 0), &truth), score(&color_key(&img), &truth));
        println!("{name:<6} | translucent | {:.4} | {:.4} | {:.4}", t.0, t.1, t.2);
        println!("{name:<6} | color key   | {:.4} | {:.4} | {:.4}", c.0, c.1, c.2);
        match name {
            "smoke" => assert!(t.0 <= c.0 * 0.5, "smoke MAE {} vs Color Key {}", t.0, c.0),
            "disc" | "uneven" | "noisy" => {
                assert!(t.2 <= (c.2 * 2.0).max(0.01), "{name}: hole {} vs Color Key {}", t.2, c.2);
                assert!(t.0 <= c.0, "{name}: MAE {} worse than Color Key {}", t.0, c.0);
            }
            _ => {}
        }
    }
}

#[test]
fn translucent_survives_hostile_input() {
    // zero / NaN / huge pixels, a degenerate key colour and extreme parameters never panic and stay finite
    let mut e = find_effect("translucent_key").map(|d| d.instance()).unwrap_or_else(|| panic!("registered"));
    for (k, v) in [("balance", 1e9f64), ("clip_black", -5.0), ("clip_white", 1e9), ("recover", f64::NAN), ("spill_comp", 1e9), ("fg_level", f64::NAN)] {
        set(&mut e, k, ParamValue::Float(v));
    }
    for key in [[0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 1.0], [0.05, 0.72, 0.18, 1.0], [f32::NAN, 0.5, 0.2, 1.0]] {
        set(&mut e, "key_color", ParamValue::Color(key));
        let mut img = Image { w: 4, h: 1, px: vec![0.0, 0.0, 0.0, 0.0, 1e30, 0.5, 0.2, 1.0, 0.1, 0.2, 0.3, 1e-30, 0.4, 0.4, 0.4, 1.0] };
        apply(&mut img, &e, &cx());
        assert!(img.px.iter().all(|v| v.is_finite()), "non-finite output for key {key:?}");
    }
}
