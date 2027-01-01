use super::*;
use cfa4_project::paint::{PAINT_VERSION, PaintBrush, PaintData, PaintRange, Symmetry, SymmetryMode};
use cfa4_time::Tick;
use std::sync::Arc;

use crate::vfx::FxEnv;

const W: usize = 64;
const H: usize = 32;

/// Every pixel distinct: red rises with x, green with y.
fn ramp(blue: f32) -> Image {
    let mut img = Image::new(W, H);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        p.copy_from_slice(&[(i % W) as f32 / 64.0, (i / W) as f32 / 32.0, blue, 1.0]);
    }
    img
}

/// A hard brush, fully opaque.
fn brush(size: f32) -> PaintBrush {
    PaintBrush { size, hardness: 1.0, spacing: 0.1, ..PaintBrush::default() }
}

fn point(x: f32, y: f32) -> PaintPoint {
    PaintPoint { x, y, pressure: 1.0, time: Tick::ZERO }
}

fn clone_from(anchor: [f32; 2], source: [f32; 2]) -> CloneSource {
    CloneSource { anchor, source, scale: 1.0, rotation: 0.0, mirror: false, time: CloneTime::Same, include_strokes: false }
}

fn stroke(tool: PaintTool, at: (f32, f32), clone: Option<CloneSource>) -> PaintStroke {
    PaintStroke { id: 1, tool, brush: brush(8.0), points: vec![point(at.0, at.1)], range: None, clone, enabled: true, symmetry: None, raster: None }
}

fn effect(strokes: Vec<PaintStroke>) -> EffectInstance {
    let mut e = cfa4_project::find_effect("paint").map(|d| d.instance()).expect("paint is registered");
    e.paint = Some(Arc::new(PaintData { version: PAINT_VERSION, next_id: 2, presets: Vec::new(), strokes: strokes.into_iter().map(Arc::new).collect() }));
    e
}

fn run(e: &EffectInstance, img: &Image, t: Tick, scale: f32, env: Option<&dyn FxEnv>) -> Image {
    let mut out = img.clone();
    let cx = FxCtx {
        t,
        px_scale: scale,
        mask_scale: scale,
        seconds: 0.0,
        timecode: "",
        clip_name: "clip",
        project: None,
        env,
        frame_rate: 25.0,
        working: cfa4_color::WorkingSpace::Rec709,
    };
    crate::effects::apply(&mut out, e, &cx);
    out
}

fn draw(strokes: Vec<PaintStroke>, img: &Image) -> Image {
    run(&effect(strokes), img, Tick::ZERO, 1.0, None)
}

#[test]
fn an_empty_paint_effect_changes_nothing() {
    let img = ramp(0.25);
    assert_eq!(draw(vec![], &img), img);
    let e = cfa4_project::find_effect("paint").map(|d| d.instance()).expect("registered");
    assert_eq!(run(&e, &img, Tick::ZERO, 1.0, None), img);
}

#[test]
fn a_clone_copies_the_source_pixel_for_pixel() {
    let img = ramp(0.25);
    let out = draw(vec![stroke(PaintTool::Clone, (48.0, 16.0), Some(clone_from([48.0, 16.0], [16.0, 16.0])))], &img);
    // the dab's core
    for (x, y) in [(46, 14), (48, 16), (49, 17)] {
        assert_eq!(out.get(x, y), img.get(x - 32, y));
    }
    // far from the stroke
    assert_eq!(out.get(5, 5), img.get(5, 5));
    assert_eq!(out.get(60, 30), img.get(60, 30));
}

#[test]
fn strokes_that_share_the_anchor_stay_aligned() {
    let img = ramp(0.25);
    let map = clone_from([40.0, 16.0], [10.0, 16.0]);
    let out = draw(vec![stroke(PaintTool::Clone, (40.0, 16.0), Some(map)), stroke(PaintTool::Clone, (52.0, 16.0), Some(map))], &img);
    assert_eq!(out.get(52, 16), img.get(22, 16));
}

#[test]
fn mirror_scale_and_rotation_move_the_read_position() {
    let img = ramp(0.25);
    let at = (48.0, 16.0);
    let mirrored = CloneSource { mirror: true, ..clone_from([48.0, 16.0], [16.0, 16.0]) };
    let out = draw(vec![stroke(PaintTool::Clone, at, Some(mirrored))], &img);
    // the pixel right of the anchor reads the one left of the source
    assert_eq!(out.get(49, 16), img.get(14, 16));
    let zoomed = CloneSource { scale: 2.0, ..clone_from([48.0, 16.0], [16.0, 16.0]) };
    let out = draw(vec![stroke(PaintTool::Clone, at, Some(zoomed))], &img);
    assert!(out.get(50, 16)[0] < img.get(18, 16)[0], "a source shown twice as large is read half as fast");
    let turned = CloneSource { rotation: 180.0, ..clone_from([48.0, 16.0], [16.0, 16.0]) };
    let out = draw(vec![stroke(PaintTool::Clone, at, Some(turned))], &img);
    assert!(out.get(49, 17)[0] < img.get(16, 16)[0] && out.get(49, 17)[1] < img.get(16, 16)[1]);
}

#[test]
fn a_source_outside_the_picture_paints_nothing() {
    let img = ramp(0.25);
    let out = draw(vec![stroke(PaintTool::Clone, (32.0, 16.0), Some(clone_from([32.0, 16.0], [-100.0, 16.0])))], &img);
    assert_eq!(out, img);
}

#[test]
fn erase_brings_back_the_effect_input() {
    let img = ramp(0.25);
    let painted = stroke(PaintTool::Clone, (48.0, 16.0), Some(clone_from([48.0, 16.0], [16.0, 16.0])));
    let mut erase = stroke(PaintTool::Erase, (48.0, 16.0), None);
    erase.brush = brush(20.0);
    assert_eq!(draw(vec![painted.clone(), erase], &img), img);
    assert_ne!(draw(vec![painted], &img), img);
}

#[test]
fn a_later_stroke_reads_earlier_ones_only_when_asked() {
    let img = ramp(0.25);
    let first = stroke(PaintTool::Clone, (32.0, 16.0), Some(clone_from([32.0, 16.0], [8.0, 16.0])));
    let again = |include_strokes| {
        let c = CloneSource { include_strokes, ..clone_from([52.0, 16.0], [32.0, 16.0]) };
        stroke(PaintTool::Clone, (52.0, 16.0), Some(c))
    };
    assert_eq!(draw(vec![first.clone(), again(false)], &img).get(52, 16), img.get(32, 16));
    assert_eq!(draw(vec![first, again(true)], &img).get(52, 16), img.get(8, 16));
}

#[test]
fn a_stroke_shows_only_in_its_source_time_range_and_when_enabled() {
    let img = ramp(0.25);
    let mut s = stroke(PaintTool::Clone, (48.0, 16.0), Some(clone_from([48.0, 16.0], [16.0, 16.0])));
    s.range = Some(PaintRange { start: Tick(100), end: Tick(200) });
    let e = effect(vec![s.clone()]);
    for (t, shown) in [(99, false), (100, true), (199, true), (200, false)] {
        assert_eq!(run(&e, &img, Tick(t), 1.0, None) != img, shown, "t = {t}");
    }
    s.range = None;
    s.enabled = false;
    assert_eq!(draw(vec![s], &img), img);
}

#[test]
fn coordinates_follow_the_working_scale() {
    // the same picture at half size: source pixel coordinates are halved with it
    let img = ramp(0.25);
    let mut s = stroke(PaintTool::Clone, (96.0, 32.0), Some(clone_from([96.0, 32.0], [32.0, 32.0])));
    s.brush = brush(16.0);
    let out = run(&effect(vec![s]), &img, Tick::ZERO, 0.5, None);
    assert_eq!(out.get(48, 16), img.get(16, 16));
}

#[test]
fn a_long_stroke_has_no_gaps_and_soft_edges_fade() {
    let img = ramp(0.0);
    let mut s = stroke(PaintTool::Clone, (10.0, 8.0), Some(clone_from([10.0, 8.0], [10.0, 24.0])));
    s.points.push(point(54.0, 8.0));
    let out = draw(vec![s.clone()], &img);
    for x in 10..54 {
        assert_eq!(out.get(x, 8), img.get(x, 24), "x = {x}");
    }
    s.brush = PaintBrush { hardness: 0.0, flow: 0.3, ..brush(12.0) };
    let soft = draw(vec![s], &img);
    let change = |y: usize| soft.get(32, y)[1] - img.get(32, y)[1];
    assert!(change(8) > change(12) && change(12) > 0.0, "{} {}", change(8), change(12));
}

struct OtherFrame;
impl FxEnv for OtherFrame {
    fn frame(&self, dt: f64, _upto: &EffectInstance) -> Option<Image> {
        // two frames at 25 fps
        ((dt - 0.08).abs() < 1e-9).then(|| ramp(0.75))
    }
    fn frame_at_source(&self, source: Tick, _upto: &EffectInstance) -> Option<Image> {
        (source == Tick(5)).then(|| ramp(0.5))
    }
    fn source_frame(&self, _dt: f64, _scale: f32) -> Option<Image> {
        None
    }
    fn track(&self, _index: usize) -> Option<Image> {
        None
    }
    fn layer_to_output(&self) -> cfa4_geom::Affine {
        cfa4_geom::Affine::IDENTITY
    }
    fn clip_seconds(&self) -> f64 {
        10.0
    }
    fn clip_offset(&self) -> f64 {
        0.0
    }
    fn frame_rate(&self) -> f64 {
        25.0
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

#[test]
fn a_clone_can_read_another_frame() {
    let img = ramp(0.25);
    let at = |time| {
        let c = CloneSource { time, ..clone_from([48.0, 16.0], [48.0, 16.0]) };
        effect(vec![stroke(PaintTool::Clone, (48.0, 16.0), Some(c))])
    };
    let blue = |e: &EffectInstance, env: Option<&dyn FxEnv>| run(e, &img, Tick::ZERO, 1.0, env).get(48, 16)[2];
    assert_eq!(blue(&at(CloneTime::Offset(2)), Some(&OtherFrame)), 0.75);
    assert_eq!(blue(&at(CloneTime::Frame(Tick(5))), Some(&OtherFrame)), 0.5);
    // a frame that is not there, or no clip at all: nothing is painted
    assert_eq!(blue(&at(CloneTime::Offset(9)), Some(&OtherFrame)), 0.25);
    assert_eq!(blue(&at(CloneTime::Offset(2)), None), 0.25);
}

#[test]
fn hostile_numbers_neither_panic_nor_run_away() {
    let img = ramp(0.25);
    let mut s = stroke(PaintTool::Clone, (f32::NAN, f32::INFINITY), Some(clone_from([f32::NAN, 0.0], [f32::MAX, f32::MIN])));
    s.points.extend([point(-1.0e6, -1.0e6), point(1.0e6, 1.0e6), point(1.0e30, 0.0), point(32.0, 16.0)]);
    s.brush = PaintBrush {
        size: f32::MAX,
        hardness: f32::NAN,
        opacity: 9.0,
        flow: -1.0,
        spacing: 0.0,
        pressure_size: true,
        pressure_opacity: true,
        ..PaintBrush::default()
    };
    draw(vec![s.clone()], &img);
    s.brush = PaintBrush { size: 1.0e9, spacing: f32::NAN, ..brush(8.0) };
    let c = CloneSource { scale: 0.0, rotation: f32::INFINITY, time: CloneTime::Offset(i32::MIN), ..clone_from([0.0, 0.0], [0.0, 0.0]) };
    s.clone = Some(c);
    draw(vec![s.clone()], &img);
    // a tiny brush over an enormous path
    s.points = (0..MAX_POINTS_PER_STROKE).map(|i| point(if i % 2 == 0 { -1.0e6 } else { 1.0e6 }, 16.0)).collect();
    s.brush = brush(0.1);
    s.clone = Some(clone_from([0.0, 0.0], [1.0, 0.0]));
    draw(vec![s], &img);
}

/// Paint `points` with a clone reading far below them.
fn painted(img: &Image, points: Vec<PaintPoint>, b: PaintBrush, symmetry: Option<Symmetry>) -> Image {
    let mut s = stroke(PaintTool::Clone, (0.0, 0.0), None);
    s.clone = points.first().map(|p| clone_from([p.x, p.y], [p.x, p.y + 100.0]));
    s.points = points;
    s.brush = b;
    s.symmetry = symmetry;
    draw(vec![s], img)
}

/// A black top half and a white bottom half to clone from.
fn halves() -> Image {
    let mut img = Image::new(W, 2 * H);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        let v = if i / W < H { 0.0 } else { 1.0 };
        p.copy_from_slice(&[v, v, v, 1.0]);
    }
    img
}

/// Draw on the black top half, reading the white bottom half.
fn white_on_black(points: &[(f32, f32)], b: PaintBrush, symmetry: Option<Symmetry>) -> Image {
    let mut s = stroke(PaintTool::Clone, points[0], None);
    s.points = points.iter().map(|&(x, y)| point(x, y)).collect();
    s.clone = Some(clone_from([points[0].0, points[0].1], [points[0].0, points[0].1 + H as f32]));
    s.brush = b;
    s.symmetry = symmetry;
    draw(vec![s], &halves())
}

fn white(img: &Image, x: usize, y: usize) -> bool {
    img.get(x, y)[0] > 0.5
}

#[test]
fn a_mirrored_stroke_is_drawn_on_both_sides() {
    let sym = Symmetry { center: [32.0, 16.0], mode: SymmetryMode::Horizontal };
    let out = white_on_black(&[(10.0, 8.0)], brush(6.0), Some(sym));
    assert!(white(&out, 10, 8) && white(&out, 53, 7));
    assert!(!white(&out, 32, 8) && !white(&out, 10, 24 - 1));
    let sym = Symmetry { center: [32.0, 16.0], mode: SymmetryMode::Vertical };
    let out = white_on_black(&[(10.0, 8.0)], brush(6.0), Some(sym));
    assert!(white(&out, 10, 8) && white(&out, 10, 23));
}

#[test]
fn a_radial_stroke_is_drawn_at_every_turn() {
    let sym = Symmetry { center: [32.0, 16.0], mode: SymmetryMode::Radial(4) };
    let out = white_on_black(&[(42.0, 16.0)], brush(4.0), Some(sym));
    for (x, y) in [(41, 16), (31, 25), (22, 15), (32, 6)] {
        assert!(white(&out, x, y), "{x},{y}");
    }
    assert!(!white(&out, 32, 16));
}

#[test]
fn a_symmetric_clone_reads_the_mirrored_source() {
    let img = ramp(0.25);
    let sym = Symmetry { center: [32.0, 16.0], mode: SymmetryMode::Horizontal };
    let mut s = stroke(PaintTool::Clone, (10.0, 10.0), Some(clone_from([10.0, 10.0], [20.0, 10.0])));
    s.symmetry = Some(sym);
    let out = draw(vec![s], &img);
    // the drawn side shows the pixels 10 px to the right, the other side their mirror image
    assert_eq!(out.get(10, 10), img.get(20, 10));
    assert_eq!(out.get(53, 10), img.get(20, 10));
}

#[test]
fn tapering_thins_the_ends_but_not_the_middle() {
    let b = PaintBrush { taper_in: 20.0, taper_out: 20.0, ..brush(10.0) };
    let out = white_on_black(&[(4.0, 16.0), (60.0, 16.0)], b, None);
    let height = |x: usize| (0..H).filter(|&y| white(&out, x, y)).count();
    assert!(height(32) >= 9, "{}", height(32));
    assert!(height(8) < height(32) && height(56) < height(32));
    // a single click has no length to taper over
    let out = white_on_black(&[(10.0, 16.0)], b, None);
    assert!(white(&out, 10, 16));
}

#[test]
fn smoothing_flattens_a_jagged_path_and_keeps_its_ends() {
    let zigzag: Vec<(f32, f32)> = (0..15).map(|i| (4.0 + 4.0 * i as f32, if i % 2 == 0 { 8.0 } else { 24.0 })).collect();
    let rough = white_on_black(&zigzag, brush(3.0), None);
    let smooth = white_on_black(&zigzag, PaintBrush { smoothing: 1.0, ..brush(3.0) }, None);
    let top = |img: &Image| (16..48).filter(|&x| white(img, x, 8)).count();
    assert!(top(&rough) > 0 && top(&smooth) == 0);
    assert!(white(&smooth, 4, 8) && white(&smooth, 60, 8));
}

#[test]
fn the_pressure_curve_changes_the_width_of_a_light_touch() {
    let width = |curve: f32| {
        let b = PaintBrush { pressure_size: true, pressure_curve: curve, ..brush(20.0) };
        let mut s = stroke(PaintTool::Clone, (32.0, 8.0), Some(clone_from([32.0, 8.0], [32.0, 40.0])));
        s.brush = b;
        s.points[0].pressure = 0.5;
        let out = draw(vec![s], &halves());
        (0..W).filter(|&x| white(&out, x, 8)).count()
    };
    assert!(width(0.25) > width(1.0) && width(1.0) > width(4.0));
}

#[test]
fn hostile_brush_and_symmetry_numbers_neither_panic_nor_run_away() {
    let bad = [f32::NAN, f32::INFINITY, -1.0e30, 1.0e30];
    for v in bad {
        let b = PaintBrush { pressure_curve: v, smoothing: v, taper_in: v, taper_out: v, ..brush(8.0) };
        for mode in [SymmetryMode::Horizontal, SymmetryMode::Radial(u32::MAX), SymmetryMode::Radial(0)] {
            let _ = painted(&ramp(0.0), vec![point(3.0, 3.0), point(v, v), point(40.0, 20.0)], b, Some(Symmetry { center: [v, v], mode }));
        }
    }
}
