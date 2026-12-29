//! Monitor assist views (CFA4-PROFESSIONAL-COLOR-SUITE-001 C1): a monitoring LUT, false colour,
//! zebra and a gamut / clipping warning.
//!
//! These are view parameters of one frame request, not effects: export, previews, proxies and the
//! scopes never see them. They run as one pass over the finished picture, so a frame composited on
//! the GPU and one rendered on the CPU are marked the same way. SDR monitor frames are marked by
//! `cfa4_gpu::GpuAssist` where a hardware GPU is in use; this CPU pass is its reference.
//!
//! # What is measured
//! * SDR sequences: the signal the monitor shows (the sRGB-coded bytes, as the waveform scope
//!   does), in IRE of the BT.709 luma.
//! * HDR sequences: the working-space light, in cd/m² (1.0 = the 203 cd/m² reference white).
//! * Gamut / clipping: linear light in the sequence's target gamut (BT.709 for SDR, BT.2020 for
//!   HDR) outside 0 … peak.
//!
//! False colour and zebra measure the sequence's own signal, before the monitoring LUT.

use cfa4_color::spaces::{apply3, gamut_matrix, to_f32};
use cfa4_color::{ColorPipeline, Gamut, Lut, OutputTransform, REFERENCE_WHITE_NITS, WorkingSpace};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::image::Image;

/// Upper bound of a threshold (IRE or cd/m²).
const MAX_LEVEL: f32 = 10_000.0;
/// Tolerance of the gamut / range test (linear light), above float rounding.
const RANGE_EPS: f32 = 1.0 / 1024.0;
/// Zebra and gamut stripe half-period in pixels.
const STRIPE: usize = 4;

/// Thresholds of one unit system. The eight false-colour levels ascend and cut nine zones.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Levels {
    pub false_color: [f32; 8],
    pub zebra_low: f32,
    pub zebra_high: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self::SDR
    }
}

impl Levels {
    /// IRE. Mid grey (18 %) sits near 46 IRE on the sRGB-coded monitor signal.
    pub const SDR: Levels = Levels { false_color: [2.0, 10.0, 40.0, 50.0, 55.0, 65.0, 95.0, 99.0], zebra_low: 3.0, zebra_high: 95.0 };
    /// cd/m² (BT.2408: 18 % grey ≈ 26, reference white 203).
    pub const HDR: Levels = Levels { false_color: [0.05, 1.0, 22.0, 30.0, 60.0, 110.0, 203.0, 1000.0], zebra_low: 0.1, zebra_high: 203.0 };

    fn check(&self, what: &str) -> Result<(), String> {
        let all = self.false_color.iter().chain([&self.zebra_low, &self.zebra_high]);
        if all.into_iter().any(|v| !v.is_finite() || !(0.0..=MAX_LEVEL).contains(v)) {
            return Err(format!("{what}: levels must be numbers in 0..={MAX_LEVEL}"));
        }
        if self.false_color.windows(2).any(|w| w.first() > w.last()) {
            return Err(format!("{what}: false colour levels must ascend"));
        }
        if self.zebra_low > self.zebra_high {
            return Err(format!("{what}: the low zebra level is above the high one"));
        }
        Ok(())
    }
}

/// The assist views of one frame request (`frame.render {assist}`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Assist {
    /// Monitoring LUT: "", `builtin:<id>` or `lib:<id>` (as Lumetri's LUT references).
    pub lut: String,
    pub false_color: bool,
    pub zebra: bool,
    pub gamut: bool,
    pub sdr: Levels,
    pub hdr: Levels,
}

impl Default for Assist {
    fn default() -> Self {
        Self { lut: String::new(), false_color: false, zebra: false, gamut: false, sdr: Levels::SDR, hdr: Levels::HDR }
    }
}

impl Assist {
    /// Whether any view is on. Off means the frame takes the ordinary path, with no extra work.
    pub fn is_active(&self) -> bool {
        !self.lut.is_empty() || self.false_color || self.zebra || self.gamut
    }

    pub fn check(&self) -> Result<(), String> {
        self.sdr.check("sdr")?;
        self.hdr.check("hdr")
    }

    /// The thresholds that apply to a sequence with this pipeline.
    pub fn levels(&self, pipe: &ColorPipeline) -> Levels {
        if pipe.working.is_hdr() { self.hdr } else { self.sdr }
    }

    /// Whether the pass needs the linear working-space picture instead of the monitor's bytes.
    pub fn needs_linear(&self, pipe: &ColorPipeline) -> bool {
        pipe.working.is_hdr() || self.gamut
    }
}

/// A false-colour zone as the legend shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Zone {
    pub from: f32,
    /// `None`: no upper end.
    pub to: Option<f32>,
    pub color: [u8; 3],
}

/// The coloured zones by index into the nine zones (the others show the picture's grey).
pub const ZONE_COLORS: [Option<[u8; 3]>; 9] =
    [Some([106, 27, 154]), Some([30, 91, 214]), None, Some([46, 158, 79]), None, Some([232, 106, 160]), None, Some([242, 208, 0]), Some([224, 42, 31])];

/// The legend of the false-colour scale.
pub fn legend(levels: &Levels) -> Vec<Zone> {
    let mut from = 0.0;
    let mut out = Vec::new();
    for (i, color) in ZONE_COLORS.iter().enumerate() {
        let to = levels.false_color.get(i).copied();
        if let Some(color) = *color {
            out.push(Zone { from, to, color });
        }
        from = to.unwrap_or(from);
    }
    out
}

/// The colour of `level`'s zone, or `None` for a grey zone.
fn zone_color(levels: &[f32; 8], level: f32) -> Option<[u8; 3]> {
    let zone = levels.iter().take_while(|t| level >= **t).count();
    ZONE_COLORS.get(zone).copied().flatten()
}

fn luma709(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn to_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// What to draw over one pixel.
struct Marks<'a> {
    assist: &'a Assist,
    levels: Levels,
    lut: Option<&'a Lut>,
}

impl Marks<'_> {
    /// One pixel: `signal` is the sequence's signal (what the LUT takes), `level` its measured
    /// IRE or cd/m², `out` the picture's RGB as the monitor shows it without any assist.
    #[inline]
    fn pixel(&self, x: usize, y: usize, signal: [f32; 3], level: f32, outside: bool, out: &mut [u8]) {
        let rgb = if self.assist.false_color {
            zone_color(&self.levels.false_color, level).unwrap_or_else(|| {
                let grey = to_byte(luma709([out[0], out[1], out[2]].map(|v| f32::from(v) / 255.0)));
                [grey; 3]
            })
        } else if let Some(lut) = self.lut {
            lut.apply(signal).map(to_byte)
        } else {
            [out[0], out[1], out[2]]
        };
        out[..3].copy_from_slice(&rgb);
        if outside && ((x + STRIPE * 2 - y % (STRIPE * 2)) / STRIPE).is_multiple_of(2) {
            out[..3].copy_from_slice(&[255, 0, 255]);
        }
        if self.assist.zebra && ((x + y) / STRIPE).is_multiple_of(2) {
            if level >= self.levels.zebra_high {
                out[..3].copy_from_slice(&[0, 0, 0]);
            } else if level <= self.levels.zebra_low {
                out[..3].copy_from_slice(&[0, 200, 255]);
            }
        }
    }
}

/// Apply the views to the monitor's RGBA8 frame of an SDR sequence (`w` pixels wide). The gamut
/// warning needs the linear picture and is not drawn here (see [`Assist::needs_linear`]).
pub fn apply_rgba8(assist: &Assist, lut: Option<&Lut>, w: usize, px: &mut [u8]) {
    if !assist.is_active() || w == 0 {
        return;
    }
    let marks = Marks { assist, levels: assist.sdr, lut };
    px.par_chunks_mut(w.saturating_mul(4)).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let signal = [o[0], o[1], o[2]].map(|v| f32::from(v) / 255.0);
            marks.pixel(x, y, signal, luma709(signal) * 100.0, false, o);
        }
    });
}

/// Apply the views to the working-space picture (`working_output`) and return the monitor's RGBA8
/// bytes, over black and opaque unless `keep_alpha`.
pub fn apply_linear(assist: &Assist, lut: Option<&Lut>, pipe: &ColorPipeline, img: &Image, keep_alpha: bool) -> Vec<u8> {
    let mut shown = img.clone();
    crate::colorman::to_display(&mut shown, pipe);
    let mut out = shown.over_black_rgba8();
    if img.w == 0 {
        return out;
    }
    let hdr = pipe.working.is_hdr();
    let marks = Marks { assist, levels: assist.levels(pipe), lut };
    let (target, peak) = match pipe.working {
        WorkingSpace::Rec709 => (Gamut::Bt709, 1.0),
        WorkingSpace::Rec2100Pq => (Gamut::Bt2020, (10_000.0 / REFERENCE_WHITE_NITS) as f32),
        WorkingSpace::Rec2100Hlg => (Gamut::Bt2020, (1000.0 / REFERENCE_WHITE_NITS) as f32),
    };
    let working = pipe.working_gamut();
    let to_target = (working != target).then(|| to_f32(&gamut_matrix(working, target)));
    let luma = working.luma().map(|v| v as f32);
    let signal_of = hdr.then(|| OutputTransform::new(pipe, pipe.working.output_space()));
    let stride = img.w.saturating_mul(4);
    out.par_chunks_mut(stride).zip(img.px.par_chunks(stride)).enumerate().for_each(|(y, (row, src))| {
        for (x, (o, s)) in row.chunks_exact_mut(4).zip(src.chunks_exact(4)).enumerate() {
            // premultiplied colour is the colour over black
            let c = [s[0], s[1], s[2]].map(|v| if v.is_finite() { v } else { 0.0 });
            let outside = assist.gamut && {
                let t = to_target.as_ref().map_or(c, |m| apply3(m, c));
                t.iter().any(|v| *v < -RANGE_EPS || *v > peak + RANGE_EPS)
            };
            let (signal, level) = match &signal_of {
                Some(t) => {
                    let nits = (luma[0] * c[0] + luma[1] * c[1] + luma[2] * c[2]).max(0.0) * REFERENCE_WHITE_NITS as f32;
                    // the signal costs a curve evaluation: only the LUT reads it
                    let signal = if lut.is_some() { t.encode(c.map(|v| v.max(0.0))) } else { [0.0; 3] };
                    (signal, nits)
                }
                None => {
                    let signal = [o[0], o[1], o[2]].map(|v| f32::from(v) / 255.0);
                    (signal, luma709(signal) * 100.0)
                }
            };
            marks.pixel(x, y, signal, level, outside, o);
            if keep_alpha {
                o[3] = to_byte(s[3]);
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_color::{Lut3d, linear_to_srgb};

    fn assist() -> Assist {
        Assist::default()
    }

    fn grey_row(values: &[u8]) -> Vec<u8> {
        values.iter().flat_map(|&v| [v, v, v, 255]).collect()
    }

    fn pixels(px: &[u8]) -> Vec<[u8; 3]> {
        px.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect()
    }

    #[test]
    fn off_changes_nothing() {
        let mut px = grey_row(&[0, 64, 128, 255]);
        let before = px.clone();
        apply_rgba8(&assist(), None, 4, &mut px);
        assert_eq!(px, before);
        assert!(!assist().is_active());
    }

    #[test]
    fn false_colour_marks_the_zone_of_each_level() {
        // IRE 0, 5, 25, 45, 52.5, 60, 80, 97, 100
        let codes = [0u8, 13, 64, 115, 134, 153, 204, 247, 255];
        let mut px = grey_row(&codes);
        apply_rgba8(&Assist { false_color: true, ..assist() }, None, codes.len(), &mut px);
        let want: Vec<[u8; 3]> = codes.iter().enumerate().map(|(i, &c)| ZONE_COLORS.get(i).copied().flatten().unwrap_or([c; 3])).collect();
        assert_eq!(pixels(&px), want);
    }

    #[test]
    fn zebra_stripes_only_the_pixels_past_a_threshold() {
        let a = Assist { zebra: true, ..assist() };
        // the first four pixels of the first row are on a stripe
        for (code, want) in [(255u8, [0u8, 0, 0]), (128, [128; 3]), (0, [0, 200, 255])] {
            let mut px = grey_row(&[code; 8]);
            apply_rgba8(&a, None, 8, &mut px);
            let out = pixels(&px);
            assert!(out[..4].iter().all(|p| *p == want), "{code}: {out:?}");
            assert!(out[4..].iter().all(|p| *p == [code; 3]), "{code}: {out:?}");
        }
    }

    #[test]
    fn the_monitoring_lut_changes_the_picture_but_not_the_measurement() {
        let invert = Lut::from_cube(Lut3d::from_fn(5, |c| c.map(|v| 1.0 - v)));
        let mut px = grey_row(&[0, 255]);
        apply_rgba8(&Assist { lut: "x".into(), ..assist() }, Some(&invert), 2, &mut px);
        assert_eq!(pixels(&px), [[255; 3], [0; 3]]);
        // false colour measures the sequence's signal: black stays in the crushed zone
        let mut px = grey_row(&[0]);
        apply_rgba8(&Assist { lut: "x".into(), false_color: true, ..assist() }, Some(&invert), 1, &mut px);
        assert_eq!(pixels(&px), [ZONE_COLORS[0].unwrap_or_default()]);
    }

    fn linear(values: &[[f32; 3]]) -> Image {
        let mut img = Image::new(values.len(), 1);
        img.px = values.iter().flat_map(|c| [c[0], c[1], c[2], 1.0]).collect();
        img
    }

    #[test]
    fn gamut_warning_marks_only_values_outside_the_range() {
        let a = Assist { gamut: true, ..assist() };
        let img = linear(&[[1.5, 0.5, 0.5], [0.0, 0.5, 1.0], [-0.2, 0.5, 0.5]]);
        let out = pixels(&apply_linear(&a, None, &ColorPipeline::REC709, &img, false));
        let plain = pixels(&img.over_black_rgba8());
        assert_eq!(out[0], [255, 0, 255]);
        assert_eq!(out[1], plain[1], "the range's ends are inside");
        assert_eq!(out[2], [255, 0, 255]);
        // a BT.2020 green that BT.709 cannot hold
        let wide = ColorPipeline { wide_gamut: true, ..ColorPipeline::REC709 };
        let out = pixels(&apply_linear(&a, None, &wide, &linear(&[[0.0, 0.8, 0.0]]), false));
        assert_eq!(out[0], [255, 0, 255]);
    }

    #[test]
    fn hdr_levels_are_in_candelas() {
        let pipe = ColorPipeline { working: WorkingSpace::Rec2100Pq, ..ColorPipeline::REC709 };
        let white = REFERENCE_WHITE_NITS as f32;
        // 0.01, 26, 2000 cd/m²
        let img = linear(&[[0.01 / white; 3], [26.0 / white; 3], [2000.0 / white; 3]]);
        let out = pixels(&apply_linear(&Assist { false_color: true, ..assist() }, None, &pipe, &img, false));
        assert_eq!(out, [ZONE_COLORS[0], ZONE_COLORS[3], ZONE_COLORS[8]].map(|c| c.unwrap_or_default()));
    }

    #[test]
    fn linear_and_byte_paths_agree_on_an_sdr_picture() {
        let a = Assist { false_color: true, zebra: true, ..assist() };
        let img = linear(&(0..64).map(|i| [(i as f32 / 63.0).powf(2.4); 3]).collect::<Vec<_>>());
        let mut bytes = img.over_black_rgba8();
        apply_rgba8(&a, None, 64, &mut bytes);
        assert_eq!(apply_linear(&a, None, &ColorPipeline::REC709, &img, false), bytes);
        assert!(linear_to_srgb(0.18) > 0.45);
    }

    #[test]
    fn bad_levels_are_rejected() {
        let mut a = assist();
        assert!(a.check().is_ok());
        a.sdr.false_color[3] = f32::NAN;
        assert!(a.check().is_err());
        a.sdr = Levels { false_color: [9.0, 8.0, 40.0, 50.0, 55.0, 65.0, 95.0, 99.0], ..Levels::SDR };
        assert!(a.check().is_err());
        a.sdr = Levels { zebra_low: 80.0, zebra_high: 20.0, ..Levels::SDR };
        assert!(a.check().is_err());
        a.sdr = Levels::SDR;
        a.hdr.zebra_high = 20_000.0;
        assert!(a.check().is_err());
    }

    /// The pass's cost on a UHD frame (the plan asks for it in the PR):
    /// `cargo test -p cfa4-render --release --lib assist::tests::cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn cost_of_a_uhd_frame() {
        let (w, h) = (3840usize, 2160usize);
        let base: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, (i % 241) as u8, (i % 239) as u8, 255]).collect();
        let lut = Lut::from_cube(Lut3d::identity(33));
        for (name, a, lut) in [
            ("false colour", Assist { false_color: true, ..assist() }, None),
            ("zebra", Assist { zebra: true, ..assist() }, None),
            ("LUT 33³", Assist { lut: "x".into(), ..assist() }, Some(&lut)),
            ("all", Assist { lut: "x".into(), false_color: true, zebra: true, ..assist() }, Some(&lut)),
        ] {
            let mut px = base.clone();
            let n = 20;
            let t = std::time::Instant::now();
            for _ in 0..n {
                apply_rgba8(&a, lut, w, &mut px);
            }
            println!("{name}: {:.1} ms per 3840x2160 frame", t.elapsed().as_secs_f64() * 1000.0 / f64::from(n));
        }
    }

    #[test]
    fn legend_covers_the_coloured_zones_in_order() {
        let l = legend(&Levels::SDR);
        assert_eq!(l.len(), 6);
        assert_eq!((l[0].from, l[0].to), (0.0, Some(2.0)));
        assert_eq!((l[5].from, l[5].to), (99.0, None));
    }
}
