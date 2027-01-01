//! Brush strokes of the Paint effect (CFA4-IMAGE-INTELLIGENCE-001 K2.3).

use super::*;
use cfa4_project::paint::{PAINT_VERSION, PaintBrush, PaintData, Raster, Symmetry, SymmetryMode};
use cfa4_time::Tick;
use std::sync::Arc;

const W: usize = 128;
const H: usize = 64;

fn gray() -> Image {
    let mut img = Image::new(W, H);
    for p in img.px.chunks_exact_mut(4) {
        p.copy_from_slice(&[0.5, 0.5, 0.5, 1.0]);
    }
    img
}

fn line(id: u64, from: (f32, f32), to: (f32, f32)) -> PaintStroke {
    let points = (0..=10u8)
        .map(|i| {
            let t = f32::from(i) / 10.0;
            PaintPoint { x: from.0 + (to.0 - from.0) * t, y: from.1 + (to.1 - from.1) * t, pressure: 1.0, time: Tick(i64::from(i) * 2_540_160_000) }
        })
        .collect();
    PaintStroke {
        id,
        tool: PaintTool::Brush,
        brush: PaintBrush { size: 10.0, hardness: 1.0, spacing: 0.1, ..PaintBrush::default() },
        points,
        range: None,
        clone: None,
        enabled: true,
        symmetry: None,
        raster: Some(Raster { preset: 0, color: [1.0, 0.0, 0.0] }),
    }
}

fn draw(preset: &str, strokes: Vec<PaintStroke>, scale: f32) -> Image {
    let preset = cfa4_brush::preset(preset).unwrap_or(preset).to_owned();
    let mut e = cfa4_project::find_effect("paint").map(|d| d.instance()).expect("paint is registered");
    e.paint =
        Some(Arc::new(PaintData { version: PAINT_VERSION, next_id: 9, presets: vec![Arc::new(preset)], strokes: strokes.into_iter().map(Arc::new).collect() }));
    let mut img = gray();
    let cx = FxCtx {
        t: Tick::ZERO,
        px_scale: scale,
        mask_scale: scale,
        seconds: 0.0,
        timecode: "",
        clip_name: "clip",
        project: None,
        env: None,
        frame_rate: 25.0,
        working: cfa4_color::WorkingSpace::Rec709,
    };
    crate::effects::apply(&mut img, &e, &cx);
    img
}

#[test]
fn a_pen_stroke_paints_its_colour_along_the_path_only() {
    let out = draw("pen", vec![line(1, (20.0, 32.0), (100.0, 32.0))], 1.0);
    let mid = out.get(60, 32);
    assert!(mid[0] > 0.9 && mid[1] < 0.05 && mid[2] < 0.05 && mid[3] > 0.99, "{mid:?}");
    assert_eq!(out.get(60, 10), [0.5, 0.5, 0.5, 1.0]);
    assert_eq!(out.get(120, 32), [0.5, 0.5, 0.5, 1.0]);
}

#[test]
fn opacity_is_the_ceiling_and_a_click_leaves_a_dot() {
    let mut s = line(1, (20.0, 32.0), (100.0, 32.0));
    s.brush.opacity = 0.5;
    let out = draw("pen", vec![s], 1.0);
    let mid = out.get(60, 32);
    assert!((mid[0] - 0.75).abs() < 0.05 && (mid[1] - 0.25).abs() < 0.05, "{mid:?}");
    let mut dot = line(2, (60.0, 32.0), (60.0, 32.0));
    dot.points.truncate(1);
    assert!(draw("pen", vec![dot], 1.0).get(60, 32)[1] < 0.2);
}

#[test]
fn every_base_brush_paints_the_same_twice_and_differs_from_the_others() {
    let pictures: Vec<Image> = cfa4_brush::PRESETS
        .iter()
        .map(|(id, preset)| {
            // the settings a command starts from
            let mut s = line(1, (20.0, 32.0), (100.0, 40.0));
            let d = cfa4_brush::Brush::from_myb(preset.as_bytes()).expect("base brush").defaults();
            (s.brush.size, s.brush.hardness, s.brush.spacing) = (d.size, d.hardness, d.spacing);
            let first = draw(id, vec![s.clone()], 1.0);
            // a second stroke object, so nothing comes from the cache
            assert_eq!(draw(id, vec![s], 1.0), first, "{id}");
            assert_ne!(first, gray(), "{id}");
            first
        })
        .collect();
    for (i, a) in pictures.iter().enumerate() {
        assert!(pictures.iter().skip(i + 1).all(|b| a != b));
    }
}

#[test]
fn a_kept_patch_gives_the_same_picture() {
    let s = line(1, (20.0, 32.0), (100.0, 32.0));
    let preset = Arc::new(cfa4_brush::preset("pencil").expect("pencil").to_owned());
    let mut e = cfa4_project::find_effect("paint").map(|d| d.instance()).expect("registered");
    e.paint = Some(Arc::new(PaintData { version: PAINT_VERSION, next_id: 2, presets: vec![preset], strokes: vec![Arc::new(s)] }));
    let cx = FxCtx {
        t: Tick::ZERO,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: 0.0,
        timecode: "",
        clip_name: "clip",
        project: None,
        env: None,
        frame_rate: 25.0,
        working: cfa4_color::WorkingSpace::Rec709,
    };
    let (mut a, mut b) = (gray(), gray());
    crate::effects::apply(&mut a, &e, &cx);
    crate::effects::apply(&mut b, &e, &cx);
    assert_eq!(a, b);
}

#[test]
fn eraser_symmetry_taper_and_pressure_work_on_brush_strokes() {
    let s = line(1, (20.0, 16.0), (100.0, 16.0));
    let mut erase = line(2, (20.0, 16.0), (100.0, 16.0));
    (erase.tool, erase.raster, erase.brush.size) = (PaintTool::Erase, None, 30.0);
    assert_eq!(draw("pen", vec![s.clone(), erase], 1.0), gray());

    let mirrored = PaintStroke { symmetry: Some(Symmetry { center: [64.0, 32.0], mode: SymmetryMode::Vertical }), ..s.clone() };
    let out = draw("pen", vec![mirrored], 1.0);
    assert!(out.get(60, 16)[1] < 0.05 && out.get(60, 48)[1] < 0.05);

    let mut tapered = s.clone();
    tapered.brush.taper_in = 60.0;
    let out = draw("pen", vec![tapered], 1.0);
    // near the start the line is thinner than at the end
    let width = |x: usize| (0..H).filter(|&y| out.get(x, y)[1] < 0.3).count();
    assert!(width(28) < width(90), "{} {}", width(28), width(90));

    let mut light = s;
    light.brush.pressure_size = true;
    for p in &mut light.points {
        p.pressure = 0.3;
    }
    let out = draw("pen", vec![light], 1.0);
    assert!((0..H).filter(|&y| out.get(60, y)[1] < 0.3).count() < 7);
}

#[test]
fn hostile_brush_data_draws_nothing_and_does_not_fail() {
    let good = line(1, (20.0, 32.0), (100.0, 32.0));
    // a preset the import check refuses, a missing preset, bad numbers
    assert_eq!(draw(r#"{"version":3,"settings":{"dabs_per_actual_radius":{"base_value":1e30}}}"#, vec![good.clone()], 1.0), gray());
    assert_eq!(draw("not json", vec![good.clone()], 1.0), gray());
    let missing = PaintStroke { raster: Some(Raster { preset: u32::MAX, color: [0.0; 3] }), ..good.clone() };
    let mut broken = good.clone();
    broken.brush.size = f32::NAN;
    let mut far = good.clone();
    far.points[5].x = 999_999.0;
    far.points[6].y = f32::INFINITY;
    assert_eq!(draw("pen", vec![missing, broken], 1.0), gray());
    let _ = draw("pen", vec![far], 1.0);
    let odd = PaintStroke { raster: Some(Raster { preset: 0, color: [f32::NAN, 9.0, -1.0] }), ..good };
    let _ = draw("pen", vec![odd], 1.0);
}
