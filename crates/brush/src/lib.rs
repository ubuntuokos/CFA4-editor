//! Raster brush engine adapter (CFA4-IMAGE-INTELLIGENCE-001 K2.3).
//!
//! The only CFA4 code that talks to `hokusai-core` (vendored, `vendor/hokusai-core`). A `.myb` file
//! and pointer input are untrusted: the file is size- and range-checked on import, the engine bounds
//! the work of one event, the canvas only keeps tiles inside its own size, and an engine panic ends
//! the stroke, not the process. A refused stroke yields no pixels.
//!
//! The project file stores CFA4's own stroke fields; the same brush, colour and points give the
//! same pixels.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod canvas;

use std::panic::{AssertUnwindSafe, catch_unwind};

use hokusai_core::{BrushSetting, BrushState, SettingValue, StrokeError};

pub use canvas::{Canvas, TILE_SIZE, Tile};

/// Largest `.myb` file read. The largest mypaint-brushes preset is about 26 KB.
pub const MAX_PRESET_BYTES: usize = 64 * 1024;
/// Largest magnitude of a setting value or curve point (mypaint-brushes stays within 360).
const MAX_SETTING: f32 = 10_000.0;
/// Most points of one input curve (mypaint-brushes uses at most 41).
const MAX_CURVE_POINTS: usize = 128;

#[derive(Debug, thiserror::Error)]
pub enum BrushError {
    #[error("brush file is larger than {MAX_PRESET_BYTES} bytes")]
    PresetTooLarge,
    #[error("brush file cannot be read: {0}")]
    Preset(String),
    #[error("brush setting is not finite or out of range")]
    SettingRange,
    #[error("canvas size must be between 1 and {} pixels", canvas::MAX_SIDE)]
    CanvasSize,
    #[error("stroke refused: {0}")]
    Stroke(#[from] StrokeError),
    #[error("the brush engine failed on this stroke")]
    Engine,
    #[error("the stroke was already refused")]
    Poisoned,
}

/// A checked brush preset.
#[derive(Debug, Clone)]
pub struct Brush(hokusai_core::Brush);

impl Brush {
    /// Read a MyPaint `.myb` (JSON) preset.
    pub fn from_myb(bytes: &[u8]) -> Result<Self, BrushError> {
        if bytes.len() > MAX_PRESET_BYTES {
            return Err(BrushError::PresetTooLarge);
        }
        let text = std::str::from_utf8(bytes).map_err(|e| BrushError::Preset(e.to_string()))?;
        let brush = catch_unwind(|| hokusai_brush::from_str(text)).map_err(|_| BrushError::Engine)?.map_err(|e| BrushError::Preset(e.to_string()))?;
        let fits = |v: f32| v.is_finite() && v.abs() <= MAX_SETTING;
        let ok = brush
            .settings()
            .iter()
            .all(|s| fits(s.base_value) && s.inputs.iter().all(|m| m.points.len() <= MAX_CURVE_POINTS && m.points.iter().all(|&(x, y)| fits(x) && fits(y))));
        if ok { Ok(Self(brush)) } else { Err(BrushError::SettingRange) }
    }

    /// Paint colour as hue, saturation and value, each `0.0..=1.0`.
    pub fn set_color(&mut self, hsv: [f32; 3]) -> Result<(), BrushError> {
        if !hsv.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(BrushError::SettingRange);
        }
        for (setting, v) in [BrushSetting::ColorH, BrushSetting::ColorS, BrushSetting::ColorV].into_iter().zip(hsv) {
            self.0.set(setting, SettingValue::constant(v));
        }
        Ok(())
    }
}

/// One pointer sample in canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    /// `0.0..=1.0`.
    pub pressure: f32,
    /// Each `-1.0..=1.0`; zero without a tablet.
    pub tilt: [f32; 2],
    /// Seconds since the previous sample.
    pub dt: f64,
}

/// A stroke being painted onto its own transparent canvas.
pub struct Stroke {
    brush: Brush,
    state: BrushState,
    canvas: Canvas,
    failed: bool,
}

impl Stroke {
    pub fn new(brush: Brush, width: u32, height: u32) -> Result<Self, BrushError> {
        Ok(Self { brush, state: BrushState::default(), canvas: Canvas::new(width, height)?, failed: false })
    }

    /// Paint up to `p`. After an error the stroke is unusable.
    pub fn push(&mut self, p: Point) -> Result<(), BrushError> {
        self.run(|brush, state, canvas| brush.stroke_to(state, canvas, p.x, p.y, p.pressure, p.tilt[0], p.tilt[1], p.dt))
    }

    /// Pointer up: paint the lag of the smoothing and hand over the pixels.
    pub fn finish(mut self) -> Result<Canvas, BrushError> {
        self.run(|brush, state, canvas| brush.finish_stroke(state, canvas))?;
        Ok(self.canvas)
    }

    /// The pixels so far, for the live preview; `None` once the stroke is refused.
    pub fn canvas(&self) -> Option<&Canvas> {
        (!self.failed).then_some(&self.canvas)
    }

    fn run(&mut self, f: impl FnOnce(&hokusai_core::Brush, &mut BrushState, &mut Canvas) -> Result<bool, StrokeError>) -> Result<(), BrushError> {
        if self.failed {
            return Err(BrushError::Poisoned);
        }
        let Self { brush, state, canvas, .. } = self;
        match catch_unwind(AssertUnwindSafe(|| f(&brush.0, state, canvas))) {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => {
                self.failed = true;
                Err(e.into())
            }
            Err(_) => {
                self.failed = true;
                Err(BrushError::Engine)
            }
        }
    }
}
