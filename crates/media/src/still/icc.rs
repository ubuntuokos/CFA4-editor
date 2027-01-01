//! Embedded ICC profiles of still images (CFA4-PROFESSIONAL-COLOR-SUITE-001 C4), with the pure
//! Rust `moxcms`. A picture whose profile differs from sRGB is converted to the compositor's
//! working light (premultiplied linear Rec.709 floats, out-of-gamut values kept). A profile that
//! says the same as sRGB leaves the picture as it is.
//!
//! The profile is untrusted input: its size is bounded, and parsing and converting run under
//! `catch_unwind`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use cfa4_color::spaces::{apply3, gamut_matrix, to_f32};
use cfa4_color::{Gamut, Transfer};
use moxcms::{ColorProfile, DataColorSpace, Layout, ParsingOptions, ProfileText, ToneReprCurve, TransformOptions};
use rayon::prelude::*;

/// Largest profile we read. Camera, scanner and print profiles are well below this.
pub const MAX_PROFILE_BYTES: usize = 4 * 1024 * 1024;

/// Longest profile name we keep.
const MAX_NAME_CHARS: usize = 64;

/// Pixels converted at a time.
const CHUNK: usize = 4096;

/// A transformed sRGB code value may differ by this much (of 1.0) and still count as sRGB:
/// below one 8-bit step.
const SRGB_TOLERANCE: f32 = 0.6 / 255.0;

/// What became of a still's embedded ICC profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IccStatus {
    /// Converted with it (or it describes sRGB); the profile's name.
    Applied(String),
    /// Damaged or unsupported: the picture shows as sRGB.
    Unusable,
    /// Present, but not used: the file's CICP description takes precedence, Project Settings
    /// turned profiles off, or Interpret Footage overrides the colour space.
    NotUsed,
}

/// A profile ready to convert samples.
pub struct Profile {
    source: ColorProfile,
    gray: bool,
    name: String,
}

fn name_of(p: &ColorProfile) -> String {
    let text = match &p.description {
        Some(ProfileText::PlainString(s)) => s.as_str(),
        Some(ProfileText::Localizable(v)) => v.first().map_or("", |l| l.value.as_str()),
        Some(ProfileText::Description(d)) => d.ascii_string.as_str(),
        None => "",
    };
    let name: String = text.chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect();
    let name = name.trim();
    if name.is_empty() { "ICC".to_string() } else { name.to_string() }
}

impl Profile {
    /// Parse an embedded profile for a picture that is (`gray`) or is not greyscale.
    pub fn parse(bytes: &[u8], gray: bool) -> Option<Self> {
        if bytes.len() > MAX_PROFILE_BYTES {
            return None;
        }
        let options = ParsingOptions { max_profile_size: MAX_PROFILE_BYTES + 1, ..Default::default() };
        let source = catch_unwind(|| ColorProfile::new_from_slice_with_options(bytes, options)).ok()?.ok()?;
        let fits = match source.color_space {
            DataColorSpace::Rgb => true,
            DataColorSpace::Gray => gray,
            _ => false,
        };
        fits.then(|| Self { gray: source.color_space == DataColorSpace::Gray, name: name_of(&source), source })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Straight-alpha RGBA samples (0–1) in the profile's space to premultiplied linear Rec.709,
    /// `fill` supplying chunk `i` (of [`CHUNK`] pixels) of the source.
    fn convert(&self, pixels: usize, fill: impl Fn(usize, &mut Vec<f32>) + Sync) -> Option<Vec<f32>> {
        catch_unwind(AssertUnwindSafe(|| self.convert_unguarded(pixels, fill))).ok().flatten()
    }

    fn convert_unguarded(&self, pixels: usize, fill: impl Fn(usize, &mut Vec<f32>) + Sync) -> Option<Vec<f32>> {
        // linear BT.2020 holds the wide display gamuts without clipping; the matrix then takes
        // it to the Rec.709 working primaries, where the excess stays as negative values
        let mut destination = ColorProfile::new_bt2020();
        destination.cicp = None;
        let linear = ToneReprCurve::Parametric(vec![1.0]);
        destination.red_trc = Some(linear.clone());
        destination.green_trc = Some(linear.clone());
        destination.blue_trc = Some(linear);
        let layout = if self.gray { Layout::Gray } else { Layout::Rgb };
        let transform = self.source.create_transform_f32(layout, &destination, Layout::Rgb, TransformOptions::default()).ok()?;
        let matrix = to_f32(&gamut_matrix(Gamut::Bt2020, Gamut::Bt709));
        let channels = if self.gray { 1 } else { 3 };
        let mut out = vec![0f32; pixels.checked_mul(4)?];
        out.par_chunks_mut(CHUNK * 4).enumerate().try_for_each(|(i, dst)| {
            let mut rgba = Vec::with_capacity(CHUNK * 4);
            fill(i, &mut rgba);
            let input: Vec<f32> = rgba.chunks_exact(4).flat_map(|p| p.iter().take(channels).copied()).collect();
            let mut rgb = vec![0f32; rgba.len() / 4 * 3];
            transform.transform(&input, &mut rgb).ok()?;
            for ((d, c), s) in dst.chunks_exact_mut(4).zip(rgb.chunks_exact(3)).zip(rgba.chunks_exact(4)) {
                let c = apply3(&matrix, [*c.first()?, *c.get(1)?, *c.get(2)?]);
                let a = s.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
                for (d, v) in d.iter_mut().zip([c[0] * a, c[1] * a, c[2] * a, a]) {
                    *d = if v.is_finite() { v } else { 0.0 };
                }
            }
            Some(())
        })?;
        Some(out)
    }

    /// Whether converting with this profile would change nothing: it describes sRGB.
    pub fn is_srgb(&self) -> bool {
        const STEPS: usize = 6;
        let mut grid = Vec::new();
        for r in 0..STEPS {
            for g in 0..STEPS {
                for b in 0..STEPS {
                    let v = |i: usize| i as f32 / (STEPS - 1) as f32;
                    let (r, g, b) = if self.gray { (v(g), v(g), v(g)) } else { (v(r), v(g), v(b)) };
                    grid.extend([r, g, b, 1.0]);
                }
            }
        }
        let Some(out) = self.convert(grid.len() / 4, |_, v| v.extend_from_slice(&grid)) else { return false };
        out.chunks_exact(4).zip(grid.chunks_exact(4)).all(|(o, s)| {
            o.iter().take(3).zip(s.iter().take(3)).all(|(&o, &s)| {
                // near black one linear step of the transform's tables is over an 8-bit code value
                let encoded = cfa4_color::from_linear(o.max(0.0), Transfer::Srgb);
                o > -0.002 && ((encoded - s).abs() <= SRGB_TOLERANCE || (o - cfa4_color::to_linear(s, Transfer::Srgb)).abs() <= 0.001)
            })
        })
    }

    /// Convert 8-bit straight-alpha RGBA.
    pub fn convert_rgba8(&self, rgba: &[u8]) -> Option<Vec<f32>> {
        self.convert(rgba.len() / 4, |i, v| {
            let chunk = rgba.chunks(CHUNK * 4).nth(i).unwrap_or_default();
            v.extend(chunk.iter().map(|&s| f32::from(s) / 255.0));
        })
    }

    /// Convert 16-bit straight-alpha RGBA.
    pub fn convert_rgba16(&self, rgba: &[u16]) -> Option<Vec<f32>> {
        self.convert(rgba.len() / 4, |i, v| {
            let chunk = rgba.chunks(CHUNK * 4).nth(i).unwrap_or_default();
            v.extend(chunk.iter().map(|&s| f32::from(s) / 65535.0));
        })
    }

    /// Convert straight-alpha float RGBA (nominally 0–1).
    pub fn convert_rgba_f32(&self, rgba: &[f32]) -> Option<Vec<f32>> {
        self.convert(rgba.len() / 4, |i, v| {
            v.extend_from_slice(rgba.chunks(CHUNK * 4).nth(i).unwrap_or_default());
        })
    }

    /// The linear-light matrix to Rec.709 of an RGB profile that uses the sRGB curve (Display
    /// P3), for pictures already linearised with that curve (gain map JPEGs). `None` when the
    /// profile is sRGB or has another curve.
    pub fn srgb_curve_matrix(&self) -> Option<[[f32; 3]; 3]> {
        if self.gray || self.is_srgb() {
            return None;
        }
        // the profile's pure primaries at full drive give the matrix columns; a mid grey checks
        // that the curve is sRGB's
        let probe = [1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.5, 0.5, 0.5, 1.0];
        let out = self.convert(4, |_, v| v.extend_from_slice(&probe))?;
        let px = |i: usize| -> Option<[f32; 3]> { out.get(i * 4..i * 4 + 3)?.try_into().ok() };
        let (r, g, b, grey) = (px(0)?, px(1)?, px(2)?, px(3)?);
        let expected = cfa4_color::to_linear(0.5, Transfer::Srgb);
        grey.iter().all(|v| (v - expected).abs() < 0.004).then(|| [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]])
    }
}

#[cfg(test)]
mod tests;
