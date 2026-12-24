//! Tests for Displacement Map (`effects::displacement_map`, B6 H-6): a neutral map (0.5) and a zero amount
//! are the identity, a constant map shifts the picture by the right number of pixels in the right direction,
//! `Edges` decides what comes in from outside, and hostile maps stay finite.
//! Run `cargo test -p cfa4-render displacement_map -- --nocapture`.

use cfa4_geom::Affine;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;
use crate::vfx::FxEnv;

const W: usize = 32;
const H: usize = 16;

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

fn effect(set: &[(&str, ParamValue)]) -> EffectInstance {
    let mut e = find_effect("displacement_map").map(|d| d.instance()).unwrap_or_else(|| panic!("displacement_map is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Opaque map of one display-signal grey (the effect reads display-encoded channels).
fn grey_map(display: f32) -> Image {
    let lin = crate::effects::dec([display; 3]);
    let mut m = Image::new(W, H);
    m.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[lin[0], lin[1], lin[2], 1.0]));
    m
}

/// A layer whose red channel is the column index / W (a horizontal ramp), opaque.
fn ramp() -> Image {
    let mut b = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let v = (x as f32 + 0.5) / W as f32;
            b.px[(y * W + x) * 4..(y * W + x) * 4 + 4].copy_from_slice(&[v, 0.2, 0.2, 1.0]);
        }
    }
    b
}

fn run(map: Image, set: &[(&str, ParamValue)]) -> Image {
    let env = Env(map);
    let mut o = ramp();
    apply(&mut o, &effect(set), &cx_with(Some(&env)));
    o
}

#[test]
fn neutral_map_zero_amount_and_no_map_are_the_identity() {
    let on = [("map", ParamValue::Choice(1)), ("h_amount", ParamValue::Float(7.0))];
    assert_eq!(run(grey_map(0.5), &on).px.len(), ramp().px.len());
    for (a, b) in run(grey_map(0.5), &on).px.iter().zip(&ramp().px) {
        assert!((a - b).abs() < 2e-3, "neutral map moved a pixel");
    }
    let zero = [("map", ParamValue::Choice(1)), ("h_amount", ParamValue::Float(0.0)), ("v_amount", ParamValue::Float(0.0))];
    assert_eq!(run(grey_map(1.0), &zero).px, ramp().px);
    assert_eq!(run(grey_map(1.0), &[]).px, ramp().px, "map = None");
}

#[test]
fn a_bright_map_pulls_pixels_from_the_right_by_the_amount() {
    let o = run(grey_map(1.0), &[("map", ParamValue::Choice(1)), ("h_amount", ParamValue::Float(4.0)), ("v_amount", ParamValue::Float(0.0))]);
    let r = |x: usize| o.px[(8 * W + x) * 4];
    let src = ramp();
    for x in 2..W - 8 {
        let want = src.px[(8 * W + x + 4) * 4];
        assert!((r(x) - want).abs() < 2e-3, "column {x}: {} vs {want}", r(x));
    }
}

#[test]
fn edges_clamp_wrap_and_transparent_differ_at_the_border() {
    let base = [("map", ParamValue::Choice(1)), ("h_amount", ParamValue::Float(6.0)), ("v_amount", ParamValue::Float(0.0))];
    let with = |edges: u32| {
        let mut s = base.to_vec();
        s.push(("edges", ParamValue::Choice(edges)));
        run(grey_map(1.0), &s)
    };
    let last = |o: &Image| (o.px[(8 * W + W - 1) * 4], o.px[(8 * W + W - 1) * 4 + 3]);
    let (clamp, wrap, clear) = (last(&with(0)), last(&with(1)), last(&with(2)));
    assert!(clamp.1 > 0.99 && wrap.1 > 0.99);
    assert!(wrap.0 < clamp.0, "wrapped pixel comes from the left side of the ramp");
    assert!(clear.1 < 0.01, "outside the layer is transparent");
}

#[test]
fn hostile_maps_and_amounts_stay_finite() {
    let mut bad = grey_map(0.5);
    bad.px[0] = f32::NAN;
    bad.px[5] = f32::INFINITY;
    for edges in 0..3 {
        let o = run(
            bad.clone(),
            &[
                ("map", ParamValue::Choice(1)),
                ("h_amount", ParamValue::Float(f64::NAN)),
                ("v_amount", ParamValue::Float(1e12)),
                ("edges", ParamValue::Choice(edges)),
            ],
        );
        assert!(o.px.iter().all(|v| v.is_finite()), "edges {edges}");
    }
}
