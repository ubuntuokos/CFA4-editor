//! Bounded grayscale images for F2 tracking and calibration.

use crate::CameraError;

/// Largest width or height accepted from hostile input.
pub const MAX_SIDE: usize = 4096;
/// Largest pixel count accepted from hostile input.
pub const MAX_PIXELS: usize = 4096 * 4096;

/// Single-channel f32 image, 0..1 luma.
#[derive(Clone, Debug, PartialEq)]
pub struct GrayImage {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
}

impl GrayImage {
    pub fn new(w: usize, h: usize, px: Vec<f32>) -> Result<Self, CameraError> {
        if w == 0 || h == 0 {
            return Err(CameraError::Invalid("empty image".into()));
        }
        if w > MAX_SIDE || h > MAX_SIDE {
            return Err(CameraError::Invalid("image side exceeds limit".into()));
        }
        let n = w.checked_mul(h).ok_or_else(|| CameraError::Invalid("image size overflow".into()))?;
        if n > MAX_PIXELS {
            return Err(CameraError::Invalid("image pixel count exceeds limit".into()));
        }
        if px.len() != n {
            return Err(CameraError::Invalid("pixel buffer length does not match size".into()));
        }
        if px.iter().any(|v| !v.is_finite()) {
            return Err(CameraError::Invalid("non-finite pixel".into()));
        }
        Ok(Self { w, h, px })
    }

    pub fn filled(w: usize, h: usize, value: f32) -> Result<Self, CameraError> {
        let n = w.checked_mul(h).ok_or_else(|| CameraError::Invalid("image size overflow".into()))?;
        Self::new(w, h, vec![value; n])
    }

    pub fn from_luma8(w: usize, h: usize, luma: &[u8]) -> Result<Self, CameraError> {
        let n = w.checked_mul(h).ok_or_else(|| CameraError::Invalid("image size overflow".into()))?;
        if luma.len() != n {
            return Err(CameraError::Invalid("luma buffer length does not match size".into()));
        }
        let px = luma.iter().map(|v| f32::from(*v) / 255.0).collect();
        Self::new(w, h, px)
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Option<f32> {
        if x >= self.w || y >= self.h {
            return None;
        }
        self.px.get(y.checked_mul(self.w)?.checked_add(x)?).copied()
    }

    #[inline]
    fn at_clamped(&self, x: i32, y: i32) -> f32 {
        let x = x.clamp(0, self.w as i32 - 1) as usize;
        let y = y.clamp(0, self.h as i32 - 1) as usize;
        self.px.get(y * self.w + x).copied().unwrap_or(0.0)
    }

    /// Bilinear sample; pixel centres sit on integers. Out-of-range samples clamp.
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        if !x.is_finite() || !y.is_finite() {
            return 0.0;
        }
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let x0 = x0 as i32;
        let y0 = y0 as i32;
        let a = self.at_clamped(x0, y0);
        let b = self.at_clamped(x0 + 1, y0);
        let c = self.at_clamped(x0, y0 + 1);
        let d = self.at_clamped(x0 + 1, y0 + 1);
        let top = a + (b - a) * fx;
        let bot = c + (d - c) * fx;
        top + (bot - top) * fy
    }

    pub fn set(&mut self, x: usize, y: usize, v: f32) {
        if x < self.w
            && y < self.h
            && v.is_finite()
            && let Some(p) = self.px.get_mut(y * self.w + x)
        {
            *p = v.clamp(0.0, 1.0);
        }
    }
}
