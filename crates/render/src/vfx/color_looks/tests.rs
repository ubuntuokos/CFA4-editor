//! Known-value and hostile-parameter tests for the colour looks.

use cfa4_color::srgb_to_linear;
use cfa4_project::{ParamValue, find_effect};

use super::*;

fn cx(seconds: f64) -> FxCtx<'static> {
    FxCtx {
        // whole ticks, so the per-frame noise seed follows the time
        t: cfa4_time::Tick(if seconds.is_finite() { (seconds * 254_016_000_000.0) as i64 } else { 0 }),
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

/// A grey with display-encoded level `v` (0..1).
fn grey(w: usize, h: usize, v: f32) -> Image {
    let l = srgb_to_linear(v);
    let mut img = Image::new(w, h);
    for p in img.px.as_chunks_mut::<4>().0 {
        *p = [l, l, l, 1.0];
    }
    img
}

fn close(a: [f32; 4], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - srgb_to_linear(y)).abs() < 2e-4)
}

#[test]
fn looks_are_in_creative_looks() {
    for id in ["duotone", "gradient_map", "night_vision"] {
        assert_eq!(find_effect(id).expect(id).category, cfa4_project::effect::CREATIVE_LOOKS, "{id}");
    }
}

#[test]
fn duotone_maps_black_and_white_to_its_colours() {
    let mut e = inst("duotone");
    set(&mut e, "shadow_color", ParamValue::Color([0.1, 0.2, 0.3, 1.0]));
    set(&mut e, "highlight_color", ParamValue::Color([0.9, 0.8, 0.7, 1.0]));
    assert!(close(run(&e, &grey(2, 2, 0.0), 0.0).get(0, 0), [0.1, 0.2, 0.3]));
    assert!(close(run(&e, &grey(2, 2, 1.0), 0.0).get(0, 0), [0.9, 0.8, 0.7]));
    assert!(close(run(&e, &grey(2, 2, 0.5), 0.0).get(0, 0), [0.5, 0.5, 0.5]));
    // contrast -100 flattens everything to the middle of the ramp
    setf(&mut e, "contrast", -100.0);
    assert!(close(run(&e, &grey(2, 2, 0.1), 0.0).get(0, 0), [0.5, 0.5, 0.5]));
    // balance +100 brightens the middle
    setf(&mut e, "contrast", 0.0);
    setf(&mut e, "balance", 100.0);
    let mid = run(&e, &grey(2, 2, 0.5), 0.0).get(0, 0);
    assert!(mid[0] > srgb_to_linear(0.75), "{mid:?}");
}

#[test]
fn gradient_map_hits_its_three_stops() {
    let mut e = inst("gradient_map");
    set(&mut e, "shadow_color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
    set(&mut e, "midtone_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
    set(&mut e, "highlight_color", ParamValue::Color([1.0, 1.0, 0.0, 1.0]));
    setf(&mut e, "midpoint", 25.0);
    assert!(close(run(&e, &grey(2, 2, 0.0), 0.0).get(0, 0), [0.0, 0.0, 1.0]));
    assert!(close(run(&e, &grey(2, 2, 0.25), 0.0).get(0, 0), [1.0, 0.0, 0.0]));
    assert!(close(run(&e, &grey(2, 2, 1.0), 0.0).get(0, 0), [1.0, 1.0, 0.0]));
    assert!(close(run(&e, &grey(2, 2, 0.625), 0.0).get(0, 0), [1.0, 0.5, 0.0]));
}

#[test]
fn night_vision_is_tinted_noisy_and_darker_at_the_corners() {
    let mut e = inst("night_vision");
    setf(&mut e, "noise", 0.0);
    setf(&mut e, "gain", 100.0);
    let o = run(&e, &grey(41, 41, 0.6), 0.0);
    let c = o.get(20, 20);
    assert!(c[1] > c[0] && c[1] > c[2], "green tint {c:?}");
    assert!(o.get(0, 0)[1] < c[1] * 0.8, "vignette");
    setf(&mut e, "noise", 100.0);
    let (a, b) = (run(&e, &grey(16, 16, 0.4), 0.0), run(&e, &grey(16, 16, 0.4), 0.5));
    assert_ne!(a.px, b.px, "the noise moves from frame to frame");
    let n: std::collections::HashSet<u32> = a.px.chunks_exact(4).map(|p| p[1].to_bits()).collect();
    assert!(n.len() > 20, "noisy");
}

#[test]
fn hostile_parameters_do_not_break() {
    let img = grey(9, 7, 0.4);
    for id in ["duotone", "gradient_map", "night_vision"] {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e30, 1e30] {
            let mut e = inst(id);
            for k in ["contrast", "balance", "blend", "midpoint", "gain", "noise", "vignette"] {
                if e.params.contains_key(k) {
                    setf(&mut e, k, v);
                }
            }
            for k in ["shadow_color", "midtone_color", "highlight_color", "color"] {
                if e.params.contains_key(k) {
                    set(&mut e, k, ParamValue::Color([v as f32, 0.5, -(v as f32), 1.0]));
                }
            }
            for s in [0.0, 1e12, f64::NAN] {
                assert!(run(&e, &img, s).px.iter().all(|c| c.is_finite()), "{id} {v} {s}");
            }
        }
    }
}
