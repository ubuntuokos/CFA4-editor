//! CFA4-DIGITAL-DRAWING-001 D5: the Ink layer on the render path. Its strokes are drawn by the
//! open-line renderer of CFA4-LINEART-001 L2b, so a pen stroke of one colour must equal the
//! open-line raster of the same points pixel for pixel, the eraser must take ink away, the layer
//! opacity must apply to the finished layer, and hostile input must never panic.

use cfa4_geom::Vec2;
use cfa4_project::graphic::{Appearance, InkProps, LayerContent, LayerSpec, LayerTransform, ShapeProps};
use cfa4_project::graphic_ink::{InkBrush, InkPoint, InkStroke};
use cfa4_render::graphic_clip::{composite_raster, raster_layer, raster_layer_cached, raster_open_lines};
use cfa4_render::image::Image;
use cfa4_render::open_line::{OpenLines, OpenStroke, StrokePoint};
use cfa4_time::Tick;

const ID: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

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

fn ink_spec(strokes: Vec<InkStroke>) -> LayerSpec {
    let mut s = spec(None);
    s.content = LayerContent::Ink(InkProps { strokes });
    s
}

fn stroke(id: u64, color: &str, brush: InkBrush, pts: &[(f32, f32, Option<f32>)], width: f32) -> InkStroke {
    InkStroke {
        id,
        color: color.into(),
        width,
        opacity: 1.0,
        brush,
        start: Tick::ZERO,
        points: pts.iter().map(|&(x, y, p)| InkPoint { x, y, pressure: p, tilt: None }).collect(),
        schema: 1,
    }
}

fn draw(spec: &LayerSpec, w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    if let Some(r) = raster_layer(spec, &ID, w, h) {
        composite_raster(&mut img, &r, 0, 0);
    }
    img
}

fn alpha_at(img: &Image, x: usize, y: usize) -> f32 {
    img.px[(y * img.w + x) * 4 + 3]
}

const LINE: [(f32, f32, Option<f32>); 3] = [(20.0, 40.0, None), (100.0, 60.0, None), (180.0, 40.0, None)];

#[test]
fn a_pen_stroke_equals_the_open_line_raster_of_the_same_points() {
    let ink = draw(&ink_spec(vec![stroke(1, "#ff8000", InkBrush::Pen, &LINE, 8.0)]), 200, 100);
    let lines =
        OpenLines { strokes: vec![OpenStroke { points: LINE.iter().map(|&(x, y, _)| StrokePoint { x, y, width: None }).collect(), width: 8.0 }], wobble: None };
    let lin = |v: f32| cfa4_color::srgb_to_linear(v);
    let fill = [lin(1.0), lin(128.0 / 255.0), lin(0.0), 1.0];
    let mut want = Image::new(200, 100);
    if let Some(r) = raster_open_lines(&spec(Some(fill)), &lines, &ID, 200, 100) {
        composite_raster(&mut want, &r, 0, 0);
    }
    assert!(ink.px.iter().any(|&v| v > 0.0), "something is drawn");
    assert_eq!(ink.px, want.px, "the Ink layer uses the open-line renderer, not a second one");
}

#[test]
fn pressure_sets_the_width_and_no_pressure_draws_the_full_width() {
    let thin = [(20.0, 50.0, Some(0.0)), (180.0, 50.0, Some(0.0))];
    let thick = [(20.0, 50.0, Some(1.0)), (180.0, 50.0, Some(1.0))];
    let t = draw(&ink_spec(vec![stroke(1, "#ffffff", InkBrush::Pen, &thin, 20.0)]), 200, 100);
    let k = draw(&ink_spec(vec![stroke(1, "#ffffff", InkBrush::Pen, &thick, 20.0)]), 200, 100);
    let plain = draw(&ink_spec(vec![stroke(1, "#ffffff", InkBrush::Pen, &[(20.0, 50.0, None), (180.0, 50.0, None)], 20.0)]), 200, 100);
    let cover = |i: &Image| (0..100).filter(|&y| alpha_at(i, 100, y) > 0.5).count();
    assert!(cover(&t) >= 1 && cover(&t) < cover(&k), "{} {}", cover(&t), cover(&k));
    assert_eq!(cover(&k), cover(&plain), "full pressure is the stroke's width");
}

#[test]
fn the_eraser_takes_ink_away_only_from_the_strokes_before_it() {
    let pen = stroke(1, "#ffffff", InkBrush::Pen, &[(20.0, 50.0, None), (180.0, 50.0, None)], 30.0);
    let rub = stroke(2, "#000000", InkBrush::Eraser, &[(100.0, 0.0, None), (100.0, 100.0, None)], 20.0);
    let after = stroke(3, "#ffffff", InkBrush::Pen, &[(100.0, 50.0, None), (101.0, 50.0, None)], 6.0);
    let img = draw(&ink_spec(vec![pen.clone(), rub.clone()]), 200, 100);
    assert!(alpha_at(&img, 50, 50) > 0.99, "ink away from the eraser stays");
    assert!(alpha_at(&img, 100, 50) < 0.01, "the eraser cleared the ink under it");
    let img = draw(&ink_spec(vec![pen, rub, after]), 200, 100);
    assert!(alpha_at(&img, 100, 50) > 0.9, "a stroke drawn after the eraser is not erased");
}

#[test]
fn layer_opacity_applies_to_the_finished_layer() {
    let s = stroke(1, "#ffffff", InkBrush::Pen, &LINE, 12.0);
    let mut half = ink_spec(vec![s.clone(), stroke(2, "#ffffff", InkBrush::Pen, &LINE, 12.0)]);
    half.transform.opacity = 0.5;
    let full = draw(&ink_spec(vec![s]), 200, 100);
    let img = draw(&half, 200, 100);
    let (a, b) = (alpha_at(&full, 100, 55), alpha_at(&img, 100, 55));
    assert!(a > 0.9 && (b - 0.5).abs() < 0.02, "{a} {b}: two overlapping strokes are 50 %, not 75 %");
}

#[test]
fn hostile_ink_never_panics_and_an_empty_layer_draws_nothing() {
    let nan = f32::NAN;
    let bad = [
        stroke(1, "not a colour", InkBrush::Pen, &LINE, 8.0),
        stroke(2, "#ffffff", InkBrush::Pen, &[(nan, 0.0, None), (10.0, f32::INFINITY, Some(nan))], 8.0),
        stroke(3, "#ffffff", InkBrush::Pen, &[], 8.0),
        stroke(4, "#ffffff", InkBrush::Pen, &LINE, f32::NAN),
        stroke(5, "#ffffff", InkBrush::Eraser, &[(1e30, 1e30, None), (-1e30, 5.0, None)], 1e30),
    ];
    for b in bad {
        let _ = raster_layer(&ink_spec(vec![b]), &ID, 200, 100);
    }
    assert!(raster_layer(&ink_spec(Vec::new()), &ID, 200, 100).is_none());
    let mut off = ink_spec(vec![stroke(1, "#ffffff", InkBrush::Pen, &LINE, 8.0)]);
    off.enabled = false;
    assert!(raster_layer(&off, &ID, 200, 100).is_none());
    // many strokes: bounded by the open-line renderer, the layer still draws
    let many: Vec<InkStroke> = (0..6000).map(|i| stroke(i + 1, "#ffffff", InkBrush::Pen, &[(10.0, 10.0, None), (11.0, 10.0, None)], 2.0)).collect();
    assert!(raster_layer(&ink_spec(many), &ID, 200, 100).is_some());
}

#[test]
fn the_cached_entry_point_of_the_compositor_draws_the_same() {
    let spec = ink_spec(vec![stroke(1, "#40a0ff", InkBrush::Pen, &LINE, 10.0)]);
    let a = raster_layer_cached(&spec, &ID, 200, 100).expect("drawn");
    let b = raster_layer_cached(&spec, &ID, 200, 100).expect("cached");
    assert!(std::sync::Arc::ptr_eq(&a, &b), "the second call is the cache");
    let direct = raster_layer(&spec, &ID, 200, 100).expect("drawn");
    assert_eq!((a.x, a.y, &a.img.px), (direct.x, direct.y, &direct.img.px));
}
