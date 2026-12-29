//! Known-value and hostile-parameter tests for Glitch and Kaleidoscope.

use cfa4_project::{ParamValue, find_effect};

use super::*;

fn cx(seconds: f64) -> FxCtx<'static> {
    FxCtx {
        t: cfa4_time::Tick::ZERO,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds,
        timecode: "01:00:00:00",
        clip_name: "clip",
        project: None,
        env: None,
        frame_rate: 24.0,
        working: cfa4_color::WorkingSpace::Rec709,
    }
}

fn inst(id: &str) -> EffectInstance {
    find_effect(id).unwrap_or_else(|| panic!("no effect {id}")).instance()
}

fn set(e: &mut EffectInstance, k: &str, v: ParamValue) {
    e.params.get_mut(k).unwrap_or_else(|| panic!("{}: no param {k}", e.effect)).value = v;
}

fn setf(e: &mut EffectInstance, k: &str, v: f64) {
    set(e, k, ParamValue::Float(v));
}

fn run(e: &EffectInstance, img: &Image, seconds: f64) -> Image {
    let mut o = img.clone();
    crate::effects::apply(&mut o, e, &cx(seconds));
    o
}

/// Every pixel a different colour: red follows x, green follows y.
fn ramp(w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            img.px[i..i + 4].copy_from_slice(&[x as f32 / w as f32, y as f32 / h as f32, 0.25, 1.0]);
        }
    }
    img
}

#[test]
fn effects_are_in_their_folders() {
    let g = find_effect("quick_glitch").expect("quick_glitch");
    assert_eq!(g.category, cfa4_project::effect::GLITCH);
    let k = find_effect("kaleidoscope_mirror").expect("kaleidoscope_mirror");
    assert_eq!(k.category, &["Video Effects", "Distort"][..]);
}

#[test]
fn glitch_off_is_identity_and_rows_only_move_sideways() {
    let img = ramp(64, 48);
    let mut e = inst("quick_glitch");
    setf(&mut e, "amount", 0.0);
    setf(&mut e, "channel", 0.0);
    assert_eq!(run(&e, &img, 0.4).px, img.px);
    // amount on, channel off: each row is a wrapped shift of itself
    setf(&mut e, "amount", 100.0);
    let o = run(&e, &img, 0.4);
    assert_ne!(o.px, img.px, "full amount moves some bands");
    for y in 0..48 {
        let row = |im: &Image| (0..64).map(|x| im.get(x, y)).collect::<Vec<_>>();
        let (a, b) = (row(&img), row(&o));
        assert!((0..64).any(|s| (0..64).all(|x| b[x] == a[(x + 64 - s) % 64])), "row {y} is a rotation");
    }
}

#[test]
fn glitch_channel_split_and_scan_lines() {
    let img = ramp(80, 10);
    let mut e = inst("quick_glitch");
    setf(&mut e, "amount", 0.0);
    setf(&mut e, "channel", 100.0);
    let o = run(&e, &img, 0.0);
    // green and alpha stay, red and blue come from the sides
    for (a, b) in img.px.chunks_exact(4).zip(o.px.chunks_exact(4)) {
        assert_eq!(a[1], b[1]);
        assert_eq!(a[3], b[3]);
    }
    assert_ne!(o.px, img.px, "red moved");
    setf(&mut e, "channel", 0.0);
    set(&mut e, "scanlines", ParamValue::Bool(true));
    let o = run(&e, &img, 0.0);
    assert_eq!(o.get(3, 0), img.get(3, 0));
    let (a, b) = (img.get(3, 1), o.get(3, 1));
    assert!((b[0] - a[0] * 0.5).abs() < 1e-7 && b[3] == a[3]);
}

#[test]
fn glitch_changes_with_rate_and_seed() {
    let img = ramp(64, 64);
    let mut e = inst("quick_glitch");
    setf(&mut e, "amount", 80.0);
    setf(&mut e, "rate", 10.0);
    let (a, b) = (run(&e, &img, 0.0), run(&e, &img, 0.05));
    assert_eq!(a.px, b.px, "same step");
    assert_ne!(a.px, run(&e, &img, 0.55).px, "a later step re-rolls");
    setf(&mut e, "seed", 7.0);
    assert_ne!(a.px, run(&e, &img, 0.0).px, "seed changes the look");
}

#[test]
fn kaleidoscope_is_mirror_symmetric() {
    let img = ramp(64, 64);
    let mut e = inst("kaleidoscope_mirror");
    setf(&mut e, "segments", 4.0);
    let o = run(&e, &img, 0.0);
    assert_ne!(o.px, img.px);
    // 4 mirrored wedges around the centre: the picture is symmetric about the diagonal
    let d = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    for (x, y) in [(10, 20), (5, 40), (50, 12), (33, 60)] {
        assert!(d(o.get(x, y), o.get(y, x)) < 1e-3, "({x},{y}) mirrors ({y},{x})");
    }
}

#[test]
fn kaleidoscope_center_and_zoom() {
    let img = ramp(40, 30);
    let mut e = inst("kaleidoscope_mirror");
    set(&mut e, "center", ParamValue::Vec2(cfa4_geom::Vec2::new(5.0, 5.0)));
    setf(&mut e, "zoom", 400.0);
    let o = run(&e, &img, 0.0);
    // zoomed in 4× around (5, 5): every sample stays near the centre
    for p in o.px.chunks_exact(4) {
        assert!(p[0] < 0.6 && p[1] < 0.8, "{p:?}");
    }
}

#[test]
fn hostile_parameters_do_not_break() {
    let img = ramp(9, 7);
    for id in ["quick_glitch", "kaleidoscope_mirror"] {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e30, 1e30] {
            let mut e = inst(id);
            for k in ["amount", "channel", "rate", "seed", "segments", "rotation", "zoom"] {
                if e.params.contains_key(k) {
                    setf(&mut e, k, v);
                }
            }
            if id == "kaleidoscope_mirror" {
                set(&mut e, "center", ParamValue::Vec2(cfa4_geom::Vec2::new(v, -v)));
            }
            for s in [0.0, 1e12, f64::NAN] {
                let o = run(&e, &img, s);
                assert!(o.px.iter().all(|c| c.is_finite()), "{id} {v} {s}");
            }
            let mut one = Image::new(1, 1);
            one.px.copy_from_slice(&[0.5, 0.5, 0.5, 1.0]);
            assert!(run(&e, &one, 0.0).px.iter().all(|c| c.is_finite()));
        }
    }
}
