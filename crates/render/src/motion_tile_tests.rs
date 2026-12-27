//! Tests for Motion Tile (`effects::motion_tile`, B6 H-13): the default settings are the identity, a half-size
//! tile repeats the picture with that period, mirroring makes the seams continuous, a smaller output area
//! leaves the rest transparent, and hostile parameters stay finite.
//! Run `cargo test -p cfa4-render motion_tile -- --nocapture`.

use cfa4_geom::Vec2;
use cfa4_project::{EffectInstance, ParamValue, find_effect};
use cfa4_time::Tick;

use crate::effects::{FxCtx, apply};
use crate::image::Image;

const W: usize = 64;
const H: usize = 64;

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

fn effect(set: &[(&str, ParamValue)]) -> EffectInstance {
    let mut e = find_effect("motion_tile").map(|d| d.instance()).unwrap_or_else(|| panic!("motion_tile is registered"));
    for (k, v) in set {
        if let Some(p) = e.params.get_mut(*k) {
            p.value = v.clone();
        }
    }
    e
}

/// Opaque picture whose red channel is a smooth function of the position (no repeats of its own).
fn gradient() -> Image {
    let mut b = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let v = (x as f32 * 0.9 + y as f32 * 0.4) / 100.0;
            b.px[(y * W + x) * 4..(y * W + x) * 4 + 4].copy_from_slice(&[v, v, v, 1.0]);
        }
    }
    b
}

fn run(set: &[(&str, ParamValue)]) -> Image {
    let mut o = gradient();
    apply(&mut o, &effect(set), &cx());
    o
}

fn at(o: &Image, x: usize, y: usize) -> f32 {
    o.px[(y * W + x) * 4]
}

#[test]
fn default_settings_are_the_identity() {
    for (a, b) in run(&[]).px.iter().zip(&gradient().px) {
        assert!((a - b).abs() < 1e-4);
    }
}

#[test]
fn a_half_size_tile_repeats_with_that_period() {
    let o = run(&[("tile_w", ParamValue::Float(50.0)), ("tile_h", ParamValue::Float(50.0))]);
    for (x, y) in [(5usize, 7usize), (20, 12), (10, 40)] {
        assert!((at(&o, x, y) - at(&o, x + 32, y)).abs() < 1e-3, "horizontal period at ({x},{y})");
    }
    assert!((at(&o, 3, 9) - at(&o, 3, 9 + 32)).abs() < 1e-3, "vertical period");
}

#[test]
fn mirroring_makes_the_seams_continuous() {
    let plain = run(&[("tile_w", ParamValue::Float(50.0))]);
    let mirrored = run(&[("tile_w", ParamValue::Float(50.0)), ("mirror", ParamValue::Bool(true))]);
    // the seam of the tiles at x = 48 (the middle of the right half): jump across it
    let jump = |o: &Image| (at(o, 47, 30) - at(o, 48, 30)).abs();
    assert!(jump(&mirrored) < 0.5 * jump(&plain), "mirrored seam {} vs plain {}", jump(&mirrored), jump(&plain));
    assert!((at(&mirrored, 47, 30) - at(&mirrored, 48, 30)).abs() < 0.02);
}

#[test]
fn a_smaller_output_area_leaves_the_rest_transparent() {
    let o = run(&[("out_w", ParamValue::Float(50.0))]);
    assert_eq!(o.px[(30 * W + 2) * 4 + 3], 0.0, "left edge cleared");
    assert_eq!(o.px[(30 * W + W - 3) * 4 + 3], 0.0, "right edge cleared");
    assert!(o.px[(30 * W + 32) * 4 + 3] > 0.99, "middle kept");
}

#[test]
fn hostile_parameters_stay_finite() {
    for v in [f64::NAN, f64::INFINITY, -1e12, 1e12, 0.0] {
        let o = run(&[
            ("tile_w", ParamValue::Float(v)),
            ("tile_h", ParamValue::Float(v)),
            ("out_w", ParamValue::Float(v)),
            ("out_h", ParamValue::Float(v)),
            ("center", ParamValue::Vec2(Vec2::new(v, f64::NAN))),
            ("mirror", ParamValue::Bool(true)),
        ]);
        assert!(o.px.iter().all(|x| x.is_finite()), "value {v}");
    }
}
