//! Golden pixels of the onion skin: order, colour and opacity.

use std::sync::Arc;

use cfa4_project::paint::{PAINT_VERSION, PaintBrush, PaintData, PaintPoint, PaintRange, PaintStroke, PaintTool};
use cfa4_time::Tick;

use super::{OnionSkin, overlay};
use crate::Image;

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];

fn skin() -> OnionSkin {
    OnionSkin { before: 2, after: 2, before_color: RED, after_color: GREEN, strength: 0.5, step: 0.5, below: false }
}

/// A hard dab of diameter 4 at `x` that shows during `[k, k+1)`.
fn dab(id: u64, tool: PaintTool, x: f32, k: i64) -> Arc<PaintStroke> {
    let brush = PaintBrush { size: 4.0, hardness: 1.0, ..PaintBrush::default() };
    Arc::new(PaintStroke {
        id,
        tool,
        brush,
        points: vec![PaintPoint { x, y: 4.0, pressure: 1.0, time: Tick::ZERO }],
        range: Some(PaintRange { start: Tick(k), end: Tick(k + 1) }),
        clone: None,
        enabled: true,
        symmetry: None,
    })
}

/// Five drawings, one dab each, at x = 4, 12, 20, 28, 36.
fn drawings() -> PaintData {
    let strokes = (0..5).map(|k| dab(k as u64 + 1, PaintTool::Clone, 4.0 + 8.0 * k as f32, k)).collect();
    PaintData { version: PAINT_VERSION, next_id: 6, strokes }
}

fn shown(data: &PaintData, t: i64, o: &OnionSkin) -> Vec<[f32; 4]> {
    let mut img = Image::filled(40, 8, [0.0, 0.0, 0.0, 1.0]);
    overlay(&mut img, data, Tick(t), 1.0, o);
    (0..5).map(|k| img.get(4 + 8 * k, 4)).collect()
}

fn close(a: [f32; 4], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
}

#[test]
fn neighbours_are_tinted_and_fade_by_drawing() {
    let px = shown(&drawings(), 2, &skin());
    assert!(close(px[0], [0.25, 0.0, 0.0]), "two back: red, half as strong: {px:?}");
    assert!(close(px[1], [0.5, 0.0, 0.0]), "one back: red: {px:?}");
    assert!(close(px[2], [0.0; 3]), "the drawing on screen is not tinted: {px:?}");
    assert!(close(px[3], [0.0, 0.5, 0.0]), "one on: green: {px:?}");
    assert!(close(px[4], [0.0, 0.25, 0.0]), "two on: {px:?}");
}

#[test]
fn counts_are_drawings_not_time() {
    let mut data = drawings();
    // the second drawing is held much longer than the others
    for s in &mut data.strokes {
        let s = Arc::make_mut(s);
        s.range = s.range.map(|r| if r.start >= Tick(2) { PaintRange { start: Tick(r.start.0 + 100), end: Tick(r.end.0 + 100) } } else { r });
    }
    let px = shown(&data, 102, &OnionSkin { before: 1, after: 0, ..skin() });
    assert!(close(px[1], [0.5, 0.0, 0.0]) && close(px[0], [0.0; 3]) && close(px[3], [0.0; 3]), "{px:?}");
}

#[test]
fn reversed_swaps_sides() {
    let px = shown(&drawings(), 2, &OnionSkin { before: 1, after: 0, ..skin() }.reversed());
    assert!(close(px[3], [1.0 * 0.5, 0.0, 0.0]) && close(px[1], [0.0; 3]), "{px:?}");
}

#[test]
fn below_hides_under_the_current_drawing_and_erase_takes_away() {
    let mut data = drawings();
    // the previous drawing lies where the current one is, and half of it is erased again
    data.strokes =
        vec![dab(1, PaintTool::Clone, 20.0, 1), dab(2, PaintTool::Clone, 20.0, 2), dab(3, PaintTool::Clone, 28.0, 3), dab(4, PaintTool::Erase, 28.0, 3)];
    let over = shown(&data, 2, &skin());
    let under = shown(&data, 2, &OnionSkin { below: true, ..skin() });
    assert!(close(over[2], [0.5, 0.0, 0.0]) && close(under[2], [0.0; 3]), "{over:?} {under:?}");
    assert!(close(over[3], [0.0; 3]), "an erased drawing leaves no skin: {over:?}");
}

#[test]
fn hostile_numbers_do_not_panic() {
    let o = OnionSkin { before: 255, after: 255, before_color: [f32::NAN; 3], strength: f32::INFINITY, step: f32::NAN, ..skin() };
    let mut img = Image::filled(1, 1, [0.0; 4]);
    overlay(&mut img, &drawings(), Tick(2), f32::MAX, &o);
    overlay(&mut Image::new(0, 0), &drawings(), Tick(2), 1.0, &o);
}
