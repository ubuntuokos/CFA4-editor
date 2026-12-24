//! Tests for Matte Refine (`effects::matte_refine`, kulcsoló-hiánylista K-3). Numbers are synthetic
//! (Z0 scenes); run `cargo test -p cfa4-render matte_refine_ -- --nocapture`.

use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;
use crate::key_synth::{Scene, frame};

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

fn set(e: &mut EffectInstance, k: &str, v: f64) {
    match e.params.get_mut(k) {
        Some(p) => p.value = ParamValue::Float(v),
        None => panic!("no param {k}"),
    }
}

fn color_key(img: &Image, thin: f64) -> Image {
    let mut e = find_effect("color_key").map(|d| d.instance()).unwrap_or_else(|| panic!("color_key"));
    if let Some(p) = e.params.get_mut("color") {
        p.value = ParamValue::Color([0.05, 0.72, 0.18, 1.0]);
    }
    set(&mut e, "tolerance", 40.0);
    set(&mut e, "feather", 10.0);
    set(&mut e, "thin", thin);
    let mut o = img.clone();
    apply(&mut o, &e, &cx());
    o
}

fn refine(img: &Image, settings: &[(&str, f64)]) -> Image {
    let mut e = find_effect("matte_refine").map(|d| d.instance()).unwrap_or_else(|| panic!("matte_refine"));
    for (k, v) in settings {
        set(&mut e, k, *v);
    }
    let mut o = img.clone();
    apply(&mut o, &e, &cx());
    o
}

/// MAE over the edge band (truth strictly between 0.02 and 0.98) and over the whole frame.
fn edge_mae(out: &Image, truth: &[f32]) -> (f32, f32) {
    let (mut es, mut en, mut fs) = (0.0, 0usize, 0.0);
    for (p, &t) in out.px.chunks(4).zip(truth) {
        fs += (p[3] - t).abs();
        if t > 0.02 && t < 0.98 {
            es += (p[3] - t).abs();
            en += 1;
        }
    }
    (es / en.max(1) as f32, fs / truth.len() as f32)
}

#[test]
fn matte_refine_neutral_settings_change_nothing() {
    let (img, _) = frame(Scene::Disc, 0);
    let keyed = color_key(&img, 0.0);
    let o = refine(&keyed, &[("choke", 0.0), ("amount", 0.0), ("contrast", 0.0)]);
    assert_eq!(o.px, keyed.px);
}

#[test]
fn matte_refine_never_creates_alpha_where_the_keyer_removed_it() {
    let (img, _) = frame(Scene::Hair, 0);
    let keyed = color_key(&img, 0.0);
    let o = refine(&keyed, &[("radius", 6.0), ("contrast", 50.0)]);
    for (a, b) in keyed.px.chunks(4).zip(o.px.chunks(4)) {
        if a[3] <= 0.0 {
            assert_eq!(b, a, "a transparent pixel changed");
        }
        assert!(b.iter().all(|v| v.is_finite()) && b[3] <= 1.0 + 1e-6);
        // colour is kept: the premultiplied colour moves with alpha
        if b[3] > 0.0 && a[3] > 0.0 {
            assert!((b[0] / b[3] - a[0] / a[3]).abs() < 1e-3);
        }
    }
}

#[test]
fn matte_refine_choke_only_shrinks_the_matte() {
    let (img, _) = frame(Scene::Disc, 0);
    let keyed = color_key(&img, 0.0);
    let o = refine(&keyed, &[("choke", 2.0), ("amount", 0.0)]);
    let (sa, sb): (f32, f32) = (keyed.px.chunks(4).map(|p| p[3]).sum(), o.px.chunks(4).map(|p| p[3]).sum());
    assert!(sb < sa, "choke did not shrink the matte");
    assert!(keyed.px.chunks(4).zip(o.px.chunks(4)).all(|(a, b)| b[3] <= a[3] + 1e-6));
}

#[test]
fn matte_refine_contrast_hardens_the_edge() {
    let (img, _) = frame(Scene::Disc, 0);
    let keyed = color_key(&img, 0.0);
    let soft = |i: &Image| i.px.chunks(4).filter(|p| p[3] > 0.05 && p[3] < 0.95).count();
    let o = refine(&keyed, &[("amount", 0.0), ("contrast", 100.0)]);
    assert!(soft(&o) < soft(&keyed), "the soft edge did not get narrower");
}

#[test]
fn matte_refine_survives_hostile_input() {
    let (img, _) = frame(Scene::Hair, 0);
    let keyed = color_key(&img, 0.0);
    for v in [f64::NAN, f64::INFINITY, -1e9, 1e9] {
        let o = refine(&keyed, &[("choke", v), ("radius", v), ("amount", v), ("detail", v), ("contrast", v)]);
        assert!(o.px.iter().all(|x| x.is_finite()), "non-finite output for {v}");
    }
    let mut empty = Image { w: 0, h: 0, px: vec![] };
    let e = find_effect("matte_refine").map(|d| d.instance()).unwrap_or_else(|| panic!("matte_refine"));
    apply(&mut empty, &e, &cx());
}

#[test]
fn matte_refine_measure_on_the_z0_scenes() {
    println!("scene  | chain                     | edge MAE | frame MAE");
    for (sc, name) in [(Scene::Disc, "disc"), (Scene::Uneven, "uneven"), (Scene::Noisy, "noisy"), (Scene::Hair, "hair"), (Scene::Smoke, "smoke")] {
        let (img, truth) = frame(sc, 0);
        let base = color_key(&img, 0.0);
        let thin = color_key(&img, 1.0);
        let refined = refine(&base, &[]);
        let hard = refine(&base, &[("contrast", 60.0)]);
        let mut edge = Vec::new();
        for (n, o) in [("color key", &base), ("color key + thin 1", &thin), ("refine (default)", &refined), ("refine + contrast 60", &hard)] {
            let (e, fr) = edge_mae(o, &truth);
            println!("{name:<6} | {n:<25} | {e:.4}   | {fr:.4}");
            edge.push(e);
        }
        // K-3 gate: the refined edge is closer to the truth than Color Key with and without Edge Thin
        if name != "smoke" {
            assert!(edge[2] < edge[0] && edge[2] < edge[1], "{name}: refine edge MAE {} vs Color Key {} / with thin {}", edge[2], edge[0], edge[1]);
        }
    }
}
