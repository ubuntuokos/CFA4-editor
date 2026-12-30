//! Tests for Time Displacement (`vfx::temporal::time_displacement`, B6 H-14): a black map shows the moment
//! `-Max Displacement`, white `+Max Displacement`, mid grey now; no map or no span leaves the picture alone;
//! a map that changes across the frame gives a time gradient; hostile parameters stay finite.
//! Run `cargo test -p cfa4-render time_displacement -- --nocapture`.

use cfa4_geom::Affine;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::FxCtx;
use crate::image::Image;
use crate::vfx::FxEnv;

const W: usize = 16;
const H: usize = 8;

struct Env(Image);
impl FxEnv for Env {
    fn frame(&self, dt: f64, _: &EffectInstance) -> Option<Image> {
        // the picture at `dt` seconds: a flat grey that encodes the time, so a test can read which moment a pixel took
        let mut b = Image::new(W, H);
        let v = (0.5 + dt as f32 * 0.1).clamp(0.0, 1.0);
        b.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[v, v, v, 1.0]));
        Some(b)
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

fn effect(set: &[(&str, ParamValue)]) -> EffectInstance {
    let mut e = find_effect("time_displacement").map(|d| d.instance()).unwrap_or_else(|| panic!("time_displacement is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Opaque map of one display-signal grey.
fn grey_map(display: f32) -> Image {
    let lin = crate::effects::dec([display; 3]);
    let mut m = Image::new(W, H);
    m.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[lin[0], lin[1], lin[2], 1.0]));
    m
}

/// Current picture: a flat mid grey so the "now" value is recognisable.
fn now() -> Image {
    let mut b = Image::new(W, H);
    b.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0.5, 0.5, 0.5, 1.0]));
    b
}

fn run(map: Image, set: &[(&str, ParamValue)]) -> Image {
    let env = Env(map);
    let mut o = now();
    crate::effects::apply(&mut o, &effect(set), &cx_with(Some(&env)));
    o
}

fn on() -> Vec<(&'static str, ParamValue)> {
    vec![("map", ParamValue::Choice(1)), ("max_time", ParamValue::Float(2.0)), ("slices", ParamValue::Float(5.0))]
}

#[test]
fn black_white_and_grey_maps_pick_early_late_and_now() {
    let v = |map: f32| run(grey_map(map), &on()).px[0];
    // frame(dt) encodes the time as 0.5 + dt * 0.1: -2 s -> 0.3, +2 s -> 0.7, now -> 0.5
    assert!((v(0.0) - 0.3).abs() < 0.01, "black: {}", v(0.0));
    assert!((v(1.0) - 0.7).abs() < 0.01, "white: {}", v(1.0));
    assert!((v(0.5) - 0.5).abs() < 0.02, "grey: {}", v(0.5));
}

#[test]
fn no_map_or_no_span_leaves_the_picture_alone() {
    let mut off = on();
    off[0].1 = ParamValue::Choice(0);
    assert_eq!(run(grey_map(1.0), &off).px, now().px);
    let mut zero = on();
    zero[1].1 = ParamValue::Float(0.0);
    assert_eq!(run(grey_map(1.0), &zero).px, now().px);
}

#[test]
fn a_map_ramp_gives_a_time_gradient() {
    let mut ramp = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let g = crate::effects::dec([(x as f32 + 0.5) / W as f32; 3]);
            ramp.px[(y * W + x) * 4..(y * W + x) * 4 + 4].copy_from_slice(&[g[0], g[1], g[2], 1.0]);
        }
    }
    let o = run(ramp, &on());
    let r = |x: usize| o.px[(3 * W + x) * 4];
    assert!(r(1) < r(8) && r(8) < r(14), "monotonic in the map: {} {} {}", r(1), r(8), r(14));
}

#[test]
fn hostile_parameters_stay_finite() {
    let mut bad = grey_map(0.5);
    bad.px[0] = f32::NAN;
    for v in [f64::NAN, f64::INFINITY, -1e12, 1e12] {
        let o = run(bad.clone(), &[("map", ParamValue::Choice(1)), ("max_time", ParamValue::Float(v)), ("slices", ParamValue::Float(v))]);
        assert!(o.px.iter().all(|x| x.is_finite()), "value {v}");
    }
}
