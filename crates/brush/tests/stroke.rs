//! K2.3 gate as regression tests: hostile presets return fast with an error, strokes are
//! deterministic and stay inside the canvas.

use std::time::{Duration, Instant};

use cfa4_brush::{Brush, BrushError, Point, Stroke, TILE_SIZE};
use hokusai_core::{BrushSetting, BrushState, SettingValue, StrokeError, TiledSurface};

const PLAIN: &str = r#"{"version":3,"settings":{"radius_logarithmic":{"base_value":2.0},"opaque":{"base_value":1.0}}}"#;

fn point(x: f32, y: f32) -> Point {
    Point { x, y, pressure: 1.0, tilt: [0.0, 0.0], dt: 0.01 }
}

fn paint(preset: &str) -> Vec<((u32, u32), Vec<u16>)> {
    let mut brush = Brush::from_myb(preset.as_bytes()).expect("preset");
    brush.set_color([0.0, 1.0, 1.0]).expect("colour");
    let mut stroke = Stroke::new(brush, 320, 200).expect("canvas");
    for i in 0..20u8 {
        stroke.push(point(f32::from(i) * 25.0 - 40.0, 100.0)).expect("push");
    }
    let canvas = stroke.finish().expect("finish");
    canvas.tiles().map(|(at, t)| (at, t.iter().flatten().flatten().copied().collect())).collect()
}

#[test]
fn paints_the_same_pixels_twice_and_only_inside_the_canvas() {
    let first = paint(PLAIN);
    assert!(first.iter().any(|(_, t)| t.iter().any(|&c| c != 0)));
    assert!(first.iter().all(|&((x, y), _)| x < 320u32.div_ceil(TILE_SIZE as u32) && y < 200u32.div_ceil(TILE_SIZE as u32)));
    assert_eq!(first, paint(PLAIN));
}

struct Discard(Box<hokusai_core::TilePixels>);
impl TiledSurface for Discard {
    fn tile_request_start(&mut self, _: i32, _: i32) -> &mut hokusai_core::TilePixels {
        &mut self.0
    }
    fn tile_request_end(&mut self, _: i32, _: i32) {}
    fn draw_dab(&mut self, _: &hokusai_core::Dab) -> bool {
        true
    }
}

/// The four presets that hung upstream 0.3.0, fed to the engine without the import range check.
#[test]
fn the_engine_refuses_the_presets_that_hung_upstream() {
    let cases: [(BrushSetting, f32); 3] = [(BrushSetting::DabsPerActualRadius, 1e30), (BrushSetting::DabsPerSecond, 1e12), (BrushSetting::TrackingNoise, 1e30)];
    let mut brushes: Vec<hokusai_core::Brush> = cases
        .into_iter()
        .map(|(setting, v)| {
            let mut b = hokusai_brush::from_str(PLAIN).expect("preset");
            b.set(setting, SettingValue::constant(v));
            b
        })
        .collect();
    brushes.push(
        hokusai_brush::from_str(r#"{"version":3,"settings":{"dabs_per_second":{"base_value":0,"inputs":{"pressure":[[0,0],[1,1e9]]}}}}"#).expect("preset"),
    );
    for brush in brushes {
        let started = Instant::now();
        let mut state = BrushState::default();
        let mut surface = Discard(hokusai_core::tile::empty_tile());
        let refused = (0..60u8).find_map(|i| brush.stroke_to(&mut state, &mut surface, f32::from(i) * 10.0, 100.0, 1.0, 0.0, 0.0, 0.008).err());
        assert!(matches!(refused, Some(StrokeError::TooMuchWork | StrokeError::OutOfRange)), "{refused:?}");
        assert!(started.elapsed() < Duration::from_secs(if cfg!(debug_assertions) { 10 } else { 1 }));
    }
}

#[test]
fn refuses_bad_presets_and_input() {
    let huge = r#"{"version":3,"settings":{"dabs_per_actual_radius":{"base_value":1e30}}}"#;
    assert!(matches!(Brush::from_myb(huge.as_bytes()), Err(BrushError::SettingRange)));
    assert!(matches!(Brush::from_myb(&vec![b' '; 70_000]), Err(BrushError::PresetTooLarge)));
    assert!(matches!(Brush::from_myb(b"["), Err(BrushError::Preset(_))));
    let brush = Brush::from_myb(PLAIN.as_bytes()).expect("preset");
    assert!(matches!(Stroke::new(brush.clone(), 0, 10), Err(BrushError::CanvasSize)));
    let mut stroke = Stroke::new(brush, 64, 64).expect("canvas");
    assert!(matches!(stroke.push(point(f32::NAN, 0.0)), Err(BrushError::Stroke(StrokeError::InvalidInput))));
    assert!(matches!(stroke.push(point(1.0, 1.0)), Err(BrushError::Poisoned)));
    assert!(stroke.canvas().is_none());
}
