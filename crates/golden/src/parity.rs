//! CPU–GPU parity meter on the linear float picture an export works on
//! (CFA4-RENDER-INTEGRATION-PLAN-001, F4: AC-04 / AC-18 GPU side).
//!
//! [`measure`] compares two premultiplied linear-light RGBA f32 pictures (what
//! `cfa4_render::render_sequence` and `cfa4_gpu::ExportRenderer::render` return) and reports
//! PSNR, SSIM, ΔE₀₀ and the alpha error. It only measures: the limits the plan calls
//! *Küszöb@F0* for a GPU are still to be measured on the reference machine, so nothing here says
//! PASS or FAIL.

use std::fmt;

use cfa4_color::Gamut;
use cfa4_metrics::{MetricError, ciede2000, diff_f32, linear_rgb_to_lab, ssim};

/// The figures of one compared picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinearParity {
    /// PSNR over premultiplied linear R, G, B with peak 1.0 (`+∞` when identical).
    pub rgb_psnr_db: f64,
    /// Largest |Δ| on R, G, B, in linear light.
    pub rgb_max_abs: f64,
    /// Mean SSIM of R, G, B (data range 1.0).
    pub ssim: f64,
    /// Largest |Δ| on alpha.
    pub alpha_max_abs: f64,
    /// ΔE₀₀ of the pictures over black (Rec. 709 primaries): mean, 99th percentile, maximum.
    pub de_mean: f64,
    pub de_p99: f64,
    pub de_max: f64,
    /// Pixels the figures (all but SSIM) were taken over.
    pub pixels: usize,
}

impl fmt::Display for LinearParity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PSNR {:.2} dB, SSIM {:.5}, max |Δ| {:.5}, alpha {:.5}, ΔE00 mean {:.4} p99 {:.4} max {:.3} ({} px)",
            self.rgb_psnr_db, self.ssim, self.rgb_max_abs, self.alpha_max_abs, self.de_mean, self.de_p99, self.de_max, self.pixels
        )
    }
}

/// Compare `test` with `reference` (both `width × height × 4` samples).
///
/// `counted` selects the pixels (by index) every per-pixel figure is taken over, so a caller can
/// leave out the layer outlines the two rasterisers anti-alias differently. SSIM needs whole
/// windows and is always over the whole picture. A NaN or infinite sample in either picture is an
/// error.
pub fn measure(reference: &[f32], test: &[f32], width: usize, height: usize, counted: impl Fn(usize) -> bool) -> Result<LinearParity, MetricError> {
    let expected = width.checked_mul(height).and_then(|n| n.checked_mul(4)).ok_or(MetricError::TooLarge)?;
    if reference.len() != expected {
        return Err(MetricError::BadLength { expected, got: reference.len() });
    }
    if test.len() != expected {
        return Err(MetricError::SizeMismatch { reference: reference.len(), distorted: test.len() });
    }
    // a NaN difference would vanish from a maximum: refuse it instead of reporting a good figure
    if reference.iter().chain(test).any(|v| !v.is_finite()) {
        return Err(MetricError::DataRange);
    }
    let plane = |px: &[f32], c: usize| -> Vec<f32> { px.chunks_exact(4).filter_map(|p| p.get(c).copied()).collect() };
    let mut similarity = 0.0;
    for c in 0..3 {
        similarity += ssim(&plane(reference, c), &plane(test, c), width, height, 1.0)? / 3.0;
    }
    let (mut rgb_a, mut rgb_b, mut alpha_a, mut alpha_b, mut de) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, (a, b)) in reference.chunks_exact(4).zip(test.chunks_exact(4)).enumerate() {
        if !counted(i) {
            continue;
        }
        rgb_a.extend(a.iter().take(3));
        rgb_b.extend(b.iter().take(3));
        alpha_a.extend(a.get(3));
        alpha_b.extend(b.get(3));
        let lab = |p: &[f32]| {
            let c = |k: usize| f64::from(p.get(k).copied().unwrap_or(0.0).max(0.0));
            linear_rgb_to_lab([c(0), c(1), c(2)], Gamut::Bt709)
        };
        let same = a.iter().take(3).eq(b.iter().take(3));
        de.push(if same { 0.0 } else { ciede2000(&lab(a), &lab(b)) });
    }
    let n = de.len();
    if n == 0 {
        return Err(MetricError::TooSmall { width, height });
    }
    let colour = diff_f32(&rgb_a, &rgb_b, 1.0)?;
    let alpha = diff_f32(&alpha_a, &alpha_b, 1.0)?;
    de.sort_unstable_by(f64::total_cmp);
    Ok(LinearParity {
        rgb_psnr_db: colour.psnr,
        rgb_max_abs: colour.max_abs,
        ssim: similarity,
        alpha_max_abs: alpha.max_abs,
        de_mean: de.iter().sum::<f64>() / n as f64,
        de_p99: de.get(n.saturating_mul(99) / 100).copied().unwrap_or(0.0),
        de_max: de.last().copied().unwrap_or(0.0),
        pixels: n,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Vec<f32> {
        (0..16 * 16).flat_map(|i| [(i % 16) as f32 / 15.0, (i / 16) as f32 / 15.0, 0.25, 1.0]).collect()
    }

    #[test]
    fn identical_pictures_have_no_difference() {
        let p = picture();
        let m = measure(&p, &p, 16, 16, |_| true).unwrap();
        assert_eq!((m.rgb_max_abs, m.alpha_max_abs, m.de_max, m.pixels), (0.0, 0.0, 0.0, 256));
        assert!(m.rgb_psnr_db.is_infinite());
    }

    #[test]
    fn a_colour_change_and_an_alpha_change_are_seen() {
        let p = picture();
        let mut q = p.clone();
        q[4 * 100] += 0.2;
        q[4 * 101 + 3] = 0.5;
        let m = measure(&p, &q, 16, 16, |_| true).unwrap();
        assert!(m.rgb_max_abs > 0.19 && m.alpha_max_abs == 0.5 && m.de_max > 1.0, "{m}");
        // pixels left out of the count do not show in any per-pixel figure
        let m = measure(&p, &q, 16, 16, |i| i != 100 && i != 101).unwrap();
        assert!(m.de_max == 0.0 && m.rgb_max_abs == 0.0 && m.alpha_max_abs == 0.0 && m.rgb_psnr_db.is_infinite(), "{m}");
    }

    #[test]
    fn bad_input_is_an_error() {
        let p = picture();
        assert!(measure(&p, &p, 16, 15, |_| true).is_err());
        assert!(measure(&p, &p[..p.len() - 4], 16, 16, |_| true).is_err());
        let mut q = p.clone();
        q[0] = f32::NAN;
        assert!(measure(&p, &q, 16, 16, |_| true).is_err());
        assert!(measure(&p, &p, 16, 16, |_| false).is_err());
    }
}
