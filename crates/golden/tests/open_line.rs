//! CFA4-LINEART-001, phase L2b: open lines on the render path. The same drawing, in layer
//! pixels of a 1080p canvas, goes through `cfa4_render::graphic_clip::raster_open_lines` at 1080p
//! (matrix scale 1) and at 4K (matrix scale 2); the 4K frame is also checked against the 1080p
//! one (resolution independence, plan D3). A constant-width stroke on the render path must equal
//! the plain `cfa4_text::pen` stroke, and hostile input must never panic.
//!
//! References: `crates/golden/goldens/lineart_open_line_1080p.png` and `lineart_open_line_4k.png`;
//! `CFA4_BLESS=1 cargo test -p cfa4-golden --test open_line` rewrites them.

use cfa4_geom::Vec2;
use cfa4_project::graphic::{Appearance, LayerContent, LayerSpec, LayerTransform, ShapeProps};
use cfa4_render::graphic_clip::{composite_raster, raster_open_lines, raster_open_lines_cached};
use cfa4_render::image::Image;
use cfa4_render::open_line::{MAX_STROKE_POINTS, MAX_STROKES, OpenLines, OpenStroke, StrokePoint, Wobble};
use cfa4_testkit::golden::{Rgba8, Tolerance, assert_golden, diff};
use cfa4_text::pen::stroke_polyline;
use cfa4_text::raster::fill;
use std::path::PathBuf;

const INK: [f32; 4] = [0.011, 0.011, 0.011, 1.0]; // ~ #1c1c1c in linear light
const PAPER: [f32; 4] = [0.982, 0.982, 0.973, 1.0];

fn spec(fill: Option<[f32; 4]>) -> LayerSpec {
    LayerSpec {
        name: "lines".into(),
        enabled: true,
        uid: 1,
        pin: None,
        content: LayerContent::Shape(ShapeProps {
            shape: 0,
            size: (1.0, 1.0),
            sides: 4,
            corner_radius: 0.0,
            points: Vec::new(),
            trim: None,
            line: Default::default(),
        }),
        appearance: Appearance { fill, gradient: None, strokes: Vec::new(), background: None, shadow: None, glow: None },
        transform: LayerTransform { position: Vec2::new(0.0, 0.0), anchor: Vec2::new(0.0, 0.0), scale: Vec2::new(1.0, 1.0), rotation: 0.0, opacity: 1.0 },
        mask: None,
        reveal: None,
        blend: 0,
        group: 0,
        parent: None,
        depth: 0.0,
    }
}

fn pt(x: f32, y: f32) -> StrokePoint {
    StrokePoint { x, y, width: None }
}
fn ptw(x: f32, y: f32, w: f32) -> StrokePoint {
    StrokePoint { x, y, width: Some(w) }
}

/// A curve with a pressure-like width, a zigzag with round joins, a wobbling ground line.
fn scene() -> (OpenLines, OpenLines) {
    let curve: Vec<StrokePoint> = (0..=60)
        .map(|i| {
            let t = i as f32 / 60.0;
            let w = 3.0 + 22.0 * (std::f32::consts::PI * t).sin();
            ptw(300.0 + 700.0 * t, 420.0 + 160.0 * (t * 6.0).sin(), w)
        })
        .collect();
    let zig = vec![pt(300.0, 760.0), pt(480.0, 640.0), pt(640.0, 780.0), pt(800.0, 640.0), pt(960.0, 780.0)];
    let plain = OpenLines { strokes: vec![OpenStroke { points: curve, width: 6.0 }, OpenStroke { points: zig.clone(), width: 14.0 }], wobble: None };
    let ground = OpenLines {
        strokes: vec![
            OpenStroke { points: vec![pt(200.0, 900.0), pt(700.0, 905.0), pt(1300.0, 898.0), pt(1700.0, 903.0)], width: 4.0 },
            OpenStroke { points: zig, width: 4.0 },
        ],
        wobble: Some(Wobble { seed: 7, amplitude: 3.6, frequency: 0.05 }),
    };
    (plain, ground)
}

fn render(w: usize, h: usize, k: f32) -> Rgba8 {
    let mut img = Image::new(w, h);
    img.px.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&PAPER));
    let m = [k, 0.0, 0.0, k, 0.0, 0.0];
    let (a, b) = scene();
    for lines in [&a, &b] {
        if let Some(r) = raster_open_lines(&spec(Some(INK)), lines, &m, w, h) {
            composite_raster(&mut img, &r, 0, 0);
        }
    }
    Rgba8::new(w as u32, h as u32, img.to_rgba8())
}

fn crop(img: &Rgba8, x: u32, y: u32, w: u32, h: u32) -> Rgba8 {
    let mut px = Vec::with_capacity(w as usize * h as usize * 4);
    for row in y..y + h {
        let a = (row as usize * img.w as usize + x as usize) * 4;
        px.extend_from_slice(&img.px[a..a + w as usize * 4]);
    }
    Rgba8::new(w, h, px)
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens").join(format!("{name}.png"))
}

const TITLE: &str = "Line-art open lines on the render path: variable width, round joins, ink wobble";

#[test]
fn open_line_1080p() {
    let img = crop(&render(1920, 1080, 1.0), 280, 380, 640, 580);
    let d = assert_golden(&golden("lineart_open_line_1080p"), &img, Tolerance::RENDER, TITLE, "crates/golden/tests/open_line.rs (lineart_open_line_1080p)");
    eprintln!("lineart_open_line_1080p: {d}");
}

#[test]
fn open_line_4k() {
    let img = crop(&render(3840, 2160, 2.0), 1120, 800, 640, 580);
    let d = assert_golden(&golden("lineart_open_line_4k"), &img, Tolerance::RENDER, TITLE, "crates/golden/tests/open_line.rs (lineart_open_line_4k)");
    eprintln!("lineart_open_line_4k: {d}");
}

#[test]
fn open_line_is_resolution_independent() {
    let small = render(1920, 1080, 1.0);
    let big = render(3840, 2160, 2.0);
    let mut px = Vec::with_capacity(small.px.len());
    for y in 0..1080usize {
        for x in 0..1920usize {
            for k in 0..3 {
                let at = |dx: usize, dy: usize| u32::from(big.px[((2 * y + dy) * 3840 + 2 * x + dx) * 4 + k]);
                px.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
            px.push(255);
        }
    }
    let d = diff(&small, &Rgba8::new(1920, 1080, px)).expect("same size");
    eprintln!("1080p vs 4K down: {d}");
    assert!(d.psnr >= 32.0 && d.mean_abs < 1.0, "{d}");
}

#[test]
fn frame_is_not_blank_and_deterministic() {
    let a = render(480, 270, 0.25);
    assert_eq!(a, render(480, 270, 0.25));
    assert!(a.px.chunks(4).filter(|p| p[0] < 100).count() > 100, "something is drawn");
}

/// The render path adds nothing to a constant-width stroke: its coverage is the plain pen stroke.
#[test]
fn constant_width_stroke_equals_the_plain_pen_stroke() {
    let pts = [(20.0f32, 30.0f32), (90.0, 40.0), (60.0, 80.0), (140.0, 90.0)];
    let lines = OpenLines { strokes: vec![OpenStroke { points: pts.iter().map(|&(x, y)| pt(x, y)).collect(), width: 9.0 }], wobble: None };
    let m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let r = raster_open_lines(&spec(Some([1.0, 1.0, 1.0, 1.0])), &lines, &m, 200, 120).expect("drawn");
    let direct = fill(&stroke_polyline(&pts, 9.0), 200, 120, 0.0, 0.0);
    let mut worst = 0.0f32;
    for y in 0..r.img.h {
        for x in 0..r.img.w {
            let (gx, gy) = (x as i32 + r.x, y as i32 + r.y);
            let want = if (0..200).contains(&gx) && (0..120).contains(&gy) { direct.get(gx as usize, gy as usize) } else { 0.0 };
            worst = worst.max((r.img.px[(y * r.img.w + x) * 4 + 3] - want).abs());
        }
    }
    assert!(worst < 0.02, "worst coverage difference {worst}");
}

#[test]
fn without_a_fill_nothing_is_drawn_and_the_cache_agrees() {
    let (a, _) = scene();
    let m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    assert!(raster_open_lines(&spec(None), &a, &m, 1920, 1080).is_none_or(|r| r.img.px.iter().all(|&v| v == 0.0)));
    let r1 = raster_open_lines_cached(&spec(Some(INK)), &a, &m, 1920, 1080).expect("drawn");
    let r2 = raster_open_lines_cached(&spec(Some(INK)), &a, &m, 1920, 1080).expect("cached");
    assert!(std::sync::Arc::ptr_eq(&r1, &r2), "the second call is the cached raster");
}

/// R2.4 / R2.6: hostile input is drawn as nothing or as a bounded picture, never a panic.
#[test]
fn hostile_input_does_not_panic() {
    let m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let draw = |lines: OpenLines, m: &[f32; 6]| {
        let _ = raster_open_lines(&spec(Some(INK)), &lines, m, 320, 180).map(|r| assert!(r.img.px.len() == r.img.w * r.img.h * 4));
    };
    let one = |points: Vec<StrokePoint>, width: f32| OpenLines { strokes: vec![OpenStroke { points, width }], wobble: None };
    draw(OpenLines::default(), &m);
    draw(one(Vec::new(), 4.0), &m);
    draw(one(vec![pt(10.0, 10.0)], 4.0), &m);
    draw(one(vec![pt(f32::NAN, 1.0), pt(f32::INFINITY, f32::NEG_INFINITY)], 4.0), &m);
    draw(one(vec![pt(1.0, 1.0), pt(50.0, 50.0)], 0.0), &m);
    draw(one(vec![pt(1.0, 1.0), pt(50.0, 50.0)], -3.0), &m);
    draw(one(vec![pt(1.0, 1.0), pt(50.0, 50.0)], f32::NAN), &m);
    draw(one(vec![ptw(1.0, 1.0, f32::NAN), ptw(50.0, 50.0, -1.0)], 4.0), &m);
    draw(one(vec![pt(-1.0e30, 1.0e30), pt(1.0e30, -1.0e30)], 4.0), &m);
    draw(one(vec![pt(1.0, 1.0), pt(50.0, 50.0)], 1.0e30), &m);
    draw(one(vec![pt(1.0, 1.0), pt(50.0, 50.0)], 4.0), &[f32::NAN, 0.0, 0.0, f32::NAN, 0.0, 0.0]);
    draw(one(vec![pt(1.0, 1.0), pt(50.0, 50.0)], 4.0), &[0.0; 6]);
    let wob = |amplitude, frequency| OpenLines {
        strokes: vec![OpenStroke { points: vec![pt(1.0, 1.0), pt(300.0, 100.0)], width: 4.0 }],
        wobble: Some(Wobble { seed: 1, amplitude, frequency }),
    };
    draw(wob(f32::NAN, f32::NAN), &m);
    draw(wob(1.0e30, 1.0e-30), &m);
    draw(wob(2.0, 0.0), &m);
    // more than the caps: the rest is ignored
    let many_points = one((0..MAX_STROKE_POINTS + 500).map(|i| pt((i % 300) as f32, (i % 170) as f32)).collect(), 1.0);
    assert!(many_points.path().contours.len() <= 2 * MAX_STROKE_POINTS);
    draw(many_points, &m);
    let many_strokes = OpenLines {
        strokes: (0..MAX_STROKES + 200).map(|i| OpenStroke { points: vec![pt(i as f32 % 300.0, 5.0), pt(i as f32 % 300.0, 100.0)], width: 1.0 }).collect(),
        wobble: None,
    };
    assert!(many_strokes.path().contours.len() <= MAX_STROKES * 3);
    draw(many_strokes, &m);
}
