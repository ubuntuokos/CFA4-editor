//! Picture analysis (plan §4.4): black pictures, luma clipped to black or white, and a contact
//! sheet of evenly spaced frames for the human review.
//!
//! Like the audio analysis it runs on the pictures the integrity decode returns, so the file is
//! read once. Only the luma plane is measured: 8-bit to 16-bit Y'CbCr directly, RGB through its
//! Rec. 709 luma.

use std::panic::{AssertUnwindSafe, catch_unwind};

use cfa4_color::Range;
use cfa4_frame::{PixelData, VideoFrame};

use crate::inspect::{Findings, Found};

/// A luma sample at most this far above black (as a fraction of the black–white range) is black
/// (as in `ffmpeg blackdetect`, `pix_th = 0.10`).
pub const BLACK_PIXEL: f64 = 0.10;
/// A picture is black when this share of its luma samples is black (`pic_th = 0.98`).
pub const BLACK_PICTURE: f64 = 0.98;
/// Largest mean absolute luma difference (8-bit scale) between two pictures that still count as
/// the same picture: lossy coding noise on a held frame stays below it, real motion does not.
pub const FROZEN_DIFF: f64 = 0.5;
/// A held picture is frozen from this long on (a still title or a slate rarely lasts this long
/// inside a programme; it is a WARN to look at, not a verdict).
pub const FROZEN_MIN_MS: f64 = 2000.0;
/// The same limit in pictures, for streams without presentation times (2 s at 25 fps).
pub const FROZEN_MIN_FRAMES: u64 = 50;
/// The luma signature of a picture: a grid of this many columns and rows.
const SIG_COLS: usize = 64;
const SIG_ROWS: usize = 36;
/// Frames on the contact sheet.
pub const SHEET_FRAMES: usize = 12;
pub const SHEET_COLUMNS: usize = 4;
/// Largest thumbnail side, in pixels.
pub const THUMB: usize = 160;
const GAP: usize = 4;
const BACKGROUND: [u8; 4] = [24, 24, 24, 255];

/// A run of black pictures, in presentation order.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BlackRun {
    pub first: u64,
    pub frames: u64,
    pub start_ms: Option<f64>,
    pub end_ms: Option<f64>,
}

/// A picture is combed (interlace artefacts: lines of the two fields differ from each other but
/// not from their own field) when this share of the sampled luma pixels shows combing.
pub const COMB_PICTURE: f64 = 0.005;
/// A luma step (8-bit levels) between a line and both of its neighbours, in the same direction,
/// that counts as combing at one pixel.
const COMB_STEP: i16 = 24;
/// A run of identical pictures (a frozen picture), in presentation order.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FrozenRun {
    pub first: u64,
    pub frames: u64,
    pub start_ms: Option<f64>,
    pub end_ms: Option<f64>,
}

/// The contact sheet: a PNG and the frames on it, in reading order.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct ContactSheet {
    #[serde(with = "crate::checkpoint::hex")]
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub columns: u32,
    pub frames: Vec<(u64, Option<f64>)>,
}

/// What the picture analysis found.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct PictureFacts {
    pub analysed: u64,
    pub luma_samples: u64,
    /// Luma samples below the black limit of [`limits`].
    pub below_black: u64,
    /// Luma samples above the white limit of [`limits`].
    pub above_white: u64,
    /// Worst picture for each, `(frame, percent, ms)`.
    pub worst_black: Option<(u64, f64, Option<f64>)>,
    pub worst_white: Option<(u64, f64, Option<f64>)>,
    pub black_frames: u64,
    /// Runs of black pictures (at most [`crate::inspect::MAX_KEPT`]; `black_runs_total` counts all).
    pub black_runs: Vec<BlackRun>,
    pub black_runs_total: u64,
    /// Pictures that declare an interlaced field order, pictures measured for combing, pictures that
    /// comb, and the first of each kind of mismatch `(frame, ms)`.
    pub declared_interlaced: u64,
    pub combed_frames: u64,
    pub combed_measured: u64,
    pub first_combed_progressive: Option<(u64, Option<f64>)>,
    pub first_clean_interlaced: Option<(u64, Option<f64>)>,
    /// Pictures that belong to a frozen run (see [`FROZEN_MIN_MS`]); black pictures are never
    /// counted, `video.black` reports those.
    pub frozen_frames: u64,
    /// Frozen runs (at most [`crate::inspect::MAX_KEPT`]; `frozen_runs_total` counts all).
    pub frozen_runs: Vec<FrozenRun>,
    pub frozen_runs_total: u64,
    /// Flash pre-screen (see [`crate::flash`]): flashes counted and the stretches with too many.
    pub flash_total: u64,
    pub flash_runs: Vec<crate::flash::FlashRun>,
    pub flash_runs_total: u64,
    /// PSE follow-up (CFA4-TV-EDITING-STUDIO-001 15.2): area-weighted general flashes, saturated-red
    /// flashes and stripe patterns, on the colour grid (their runs are separate from `flash_runs`).
    pub area_flash_total: u64,
    pub area_flash_runs: Vec<crate::flash::FlashRun>,
    pub area_flash_runs_total: u64,
    pub red_flash_total: u64,
    pub red_flash_runs: Vec<crate::flash::FlashRun>,
    pub red_flash_runs_total: u64,
    pub pattern_runs: Vec<crate::flash::PatternRun>,
    pub pattern_runs_total: u64,
    pub full_range: bool,
    pub bits: u32,
    pub sheet: Option<ContactSheet>,
    /// Why there is no contact sheet.
    pub sheet_error: Option<String>,
}

struct Luma {
    n: u64,
    below: u64,
    above: u64,
    black: u64,
}

/// Count the luma samples of a plane. `lo`, `hi`: nominal black and white (they set the black
/// threshold); `under`, `over`: the limits beyond which a sample counts as clipped.
fn count<T: Copy + Into<u32>>(plane: &[T], n: usize, (lo, hi): (u32, u32), (under, over): (f64, f64)) -> Luma {
    let thr = f64::from(lo) + BLACK_PIXEL * f64::from(hi.saturating_sub(lo));
    let mut l = Luma { n: 0, below: 0, above: 0, black: 0 };
    for v in plane.iter().take(n).map(|v| f64::from((*v).into())) {
        l.n += 1;
        if v < under {
            l.below += 1;
        }
        if v > over {
            l.above += 1;
        }
        if v <= thr {
            l.black += 1;
        }
    }
    l
}

/// Nominal black and white and the clipping limits for `bits` and the range. Limited range: the
/// EBU R 103 limits, −1 % and 103 % of the black–white range (8-bit: below 13.8, above 241.6),
/// so lossy-coding ripple around legal black and white is not counted. Full range: the first and
/// last code.
pub fn limits(bits: u32, full: bool) -> ((u32, u32), (f64, f64)) {
    let bits = bits.clamp(8, 16);
    let max = (1u32 << bits) - 1;
    if full {
        return ((0, max), (0.5, f64::from(max) - 0.5));
    }
    let scale = f64::from(1u32 << (bits - 8));
    let (lo, hi) = (16.0 * scale, 235.0 * scale);
    ((lo as u32, hi as u32), (lo - 0.01 * (hi - lo), hi + 0.03 * (hi - lo)))
}

fn luma(f: &VideoFrame) -> (Luma, bool, u32) {
    if let PixelData::Gpu(_) = &f.data {
        return luma(&f.host());
    }
    let n = (f.width as usize).saturating_mul(f.height as usize);
    let full = f.color.range == Range::Full;
    match &f.data {
        PixelData::Yuv8 { planes, .. } => {
            let (nominal, clip) = limits(8, full);
            (count(planes[0].as_slice(), n, nominal, clip), full, 8)
        }
        PixelData::Yuv16 { planes, bits, .. } => {
            let bits = (*bits).clamp(8, 16);
            let (nominal, clip) = limits(bits, full);
            (count(planes[0].as_slice(), n, nominal, clip), full, bits)
        }
        PixelData::Rgba8(_) | PixelData::RgbaF32(_) | PixelData::Rgb16 { .. } | PixelData::Gpu(_) => {
            let (nominal, clip) = limits(8, true);
            (count(&f.luma8(), n, nominal, clip), true, 8)
        }
    }
}

/// A coarse luma picture, `SIG_COLS` x `SIG_ROWS` samples (nearest neighbour), to compare pictures.
fn signature(f: &VideoFrame) -> Vec<u8> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let owned;
    let luma: &[u8] = match &f.data {
        PixelData::Yuv8 { planes, .. } => planes[0].as_slice(),
        _ => {
            owned = catch_unwind(AssertUnwindSafe(|| f.luma8())).unwrap_or_default();
            &owned
        }
    };
    let mut out = Vec::with_capacity(SIG_COLS * SIG_ROWS);
    for y in 0..SIG_ROWS {
        let sy = y.saturating_mul(h) / SIG_ROWS;
        for x in 0..SIG_COLS {
            let sx = x.saturating_mul(w) / SIG_COLS;
            out.push(sy.checked_mul(w).and_then(|r| luma.get(r.saturating_add(sx))).copied().unwrap_or(0));
        }
    }
    out
}

/// The colour grid of a picture, `SIG_COLS` x `SIG_ROWS` cells (nearest neighbour) of linear
/// luminance and red measure, for the area, red and pattern flash pre-screens. Empty when the
/// picture cannot be converted.
fn colour_grid(f: &VideoFrame) -> Vec<crate::flash::Cell> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let Ok(rgba) = catch_unwind(AssertUnwindSafe(|| f.to_rgba8())) else { return Vec::new() };
    let mut out = Vec::with_capacity(SIG_COLS * SIG_ROWS);
    for y in 0..SIG_ROWS {
        let sy = y.saturating_mul(h) / SIG_ROWS;
        for x in 0..SIG_COLS {
            let sx = x.saturating_mul(w) / SIG_COLS;
            let at = sy.saturating_mul(w).saturating_add(sx).saturating_mul(4);
            match rgba.get(at..at.saturating_add(3)) {
                Some([r, g, b]) => out.push(crate::flash::Cell::from_rgb8(*r, *g, *b)),
                _ => return Vec::new(),
            }
        }
    }
    out
}

/// Mean relative luminance (0..1, display gamma 2.4 undone) of a signature of 8-bit luma codes.
/// `bits` is the source depth (the signature is 8-bit either way); limited range puts black at 16.
fn relative_luminance(sig: &[u8], full: bool, _bits: u32) -> f64 {
    if sig.is_empty() {
        return 0.0;
    }
    let (lo, span) = if full { (0.0, 255.0) } else { (16.0, 219.0) };
    let sum: f64 = sig.iter().map(|y| ((f64::from(*y) - lo) / span).clamp(0.0, 1.0).powf(2.4)).sum();
    sum / sig.len() as f64
}

/// Mean absolute difference of two signatures; `None` when they cannot be compared.
fn signature_diff(a: &[u8], b: &[u8]) -> Option<f64> {
    if a.is_empty() || a.len() != b.len() {
        return None;
    }
    let sum: u64 = a.iter().zip(b).map(|(x, y)| u64::from(x.abs_diff(*y))).sum();
    Some(sum as f64 / a.len() as f64)
}

/// A thumbnail: RGBA, at most [`THUMB`] on its longer side (nearest neighbour).
fn thumbnail(f: &VideoFrame) -> Option<(Vec<u8>, usize, usize)> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w == 0 || h == 0 {
        return None;
    }
    let rgba = catch_unwind(AssertUnwindSafe(|| f.to_rgba8())).ok()?;
    if rgba.len() < w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let (tw, th) = if w >= h { (THUMB.min(w), (h * THUMB.min(w) / w).max(1)) } else { ((w * THUMB.min(h) / h).max(1), THUMB.min(h)) };
    let mut out = vec![0u8; tw * th * 4];
    for y in 0..th {
        let sy = y * h / th;
        for x in 0..tw {
            let sx = x * w / tw;
            let (s, d) = ((sy * w + sx) * 4, (y * tw + x) * 4);
            if let (Some(src), Some(dst)) = (rgba.get(s..s + 4), out.get_mut(d..d + 4)) {
                dst.copy_from_slice(src);
            }
        }
    }
    Some((out, tw, th))
}

fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Lay the thumbnails out in a grid and encode it.
fn compose(thumbs: &[(u64, Option<f64>, Vec<u8>, usize, usize)]) -> Result<ContactSheet, String> {
    compose_columns(thumbs, SHEET_COLUMNS)
}

/// A contact sheet of the given thumbnails `(frame, ms, RGBA, width, height)` in `columns` columns
/// (at least one, at most one per thumbnail), the same drawing the QC report uses.
pub fn compose_columns(thumbs: &[(u64, Option<f64>, Vec<u8>, usize, usize)], columns: usize) -> Result<ContactSheet, String> {
    if thumbs.iter().any(|t| t.2.len() != t.3.saturating_mul(t.4).saturating_mul(4)) {
        return Err("a thumbnail's pixel data does not match its size".into());
    }
    let cols = columns.min(thumbs.len()).max(1);
    let rows = thumbs.len().div_ceil(cols);
    let cw = thumbs.iter().map(|t| t.3).max().unwrap_or(1);
    let ch = thumbs.iter().map(|t| t.4).max().unwrap_or(1);
    let w = cols * cw + (cols + 1) * GAP;
    let h = rows * ch + (rows + 1) * GAP;
    let mut px: Vec<u8> = BACKGROUND.iter().copied().cycle().take(w * h * 4).collect();
    for (k, (_, _, rgba, tw, th)) in thumbs.iter().enumerate() {
        let (cx, cy) = (GAP + (k % cols) * (cw + GAP), GAP + (k / cols) * (ch + GAP));
        // centre the thumbnail in its cell
        let (ox, oy) = (cx + (cw - tw) / 2, cy + (ch - th) / 2);
        for y in 0..*th {
            let (s, d) = (y * tw * 4, ((oy + y) * w + ox) * 4);
            if let (Some(src), Some(dst)) = (rgba.get(s..s + tw * 4), px.get_mut(d..d + tw * 4)) {
                dst.copy_from_slice(src);
            }
        }
    }
    let (wu, hu) = (u32::try_from(w).map_err(|e| e.to_string())?, u32::try_from(h).map_err(|e| e.to_string())?);
    Ok(ContactSheet { png: encode_png(&px, wu, hu)?, width: wu, height: hu, columns: cols as u32, frames: thumbs.iter().map(|t| (t.0, t.1)).collect() })
}

/// Streaming analysis of the decoded pictures, in presentation order.
pub(crate) struct PictureAnalyzer {
    facts: PictureFacts,
    /// Frames for the contact sheet (ascending presentation indices).
    pick: Vec<u64>,
    thumbs: Vec<(u64, Option<f64>, Vec<u8>, usize, usize)>,
    run: Option<BlackRun>,
    last_ms: Option<f64>,
    /// The previous picture's signature and time (None after a black picture).
    prev: Option<(Vec<u8>, Option<f64>)>,
    frozen: Option<FrozenRun>,
    flash: crate::flash::FlashTracker,
    area_flash: crate::flash::AreaTracker,
    red_flash: crate::flash::AreaTracker,
    pattern: crate::flash::PatternTracker,
}

impl PictureAnalyzer {
    /// `expected`: how many pictures the stream should have (to spread the contact sheet).
    pub(crate) fn new(expected: usize) -> Self {
        let n = expected as u64;
        let k = SHEET_FRAMES as u64;
        let pick = if n <= k { (0..n).collect() } else { (0..k).map(|i| i * (n - 1) / (k - 1)).collect() };
        PictureAnalyzer {
            facts: PictureFacts::default(),
            pick,
            thumbs: Vec::new(),
            run: None,
            last_ms: None,
            prev: None,
            frozen: None,
            flash: crate::flash::FlashTracker::default(),
            area_flash: crate::flash::AreaTracker::new(crate::flash::AreaMode::General),
            red_flash: crate::flash::AreaTracker::new(crate::flash::AreaMode::Red),
            pattern: crate::flash::PatternTracker::default(),
        }
    }

    /// Analyse picture `index` (presentation order), shown at `ms`.
    pub(crate) fn take(&mut self, f: &VideoFrame, index: u64, ms: Option<f64>) {
        let (l, full, bits) = luma(f);
        let fa = &mut self.facts;
        fa.analysed = fa.analysed.saturating_add(1);
        fa.full_range = full;
        fa.bits = bits;
        fa.luma_samples = fa.luma_samples.saturating_add(l.n);
        fa.below_black = fa.below_black.saturating_add(l.below);
        fa.above_white = fa.above_white.saturating_add(l.above);
        if l.n > 0 {
            let pb = l.below as f64 * 100.0 / l.n as f64;
            let pw = l.above as f64 * 100.0 / l.n as f64;
            if pb > 0.0 && fa.worst_black.is_none_or(|w| pb > w.1) {
                fa.worst_black = Some((index, pb, ms));
            }
            if pw > 0.0 && fa.worst_white.is_none_or(|w| pw > w.1) {
                fa.worst_white = Some((index, pw, ms));
            }
        }
        let black = l.n > 0 && l.black as f64 >= BLACK_PICTURE * l.n as f64;
        if black {
            fa.black_frames = fa.black_frames.saturating_add(1);
            let r = self.run.get_or_insert(BlackRun { first: index, frames: 0, start_ms: ms, end_ms: None });
            r.frames = r.frames.saturating_add(1);
        } else {
            self.close_run(ms);
        }
        if let Some(ratio) = comb_ratio(f) {
            let fa = &mut self.facts;
            fa.combed_measured = fa.combed_measured.saturating_add(1);
            let combed = ratio >= COMB_PICTURE;
            let declared = f.layout.field_order.is_interlaced();
            if combed {
                fa.combed_frames = fa.combed_frames.saturating_add(1);
                if !declared && fa.first_combed_progressive.is_none() {
                    fa.first_combed_progressive = Some((index, ms));
                }
            } else if declared && fa.first_clean_interlaced.is_none() {
                fa.first_clean_interlaced = Some((index, ms));
            }
        }
        if f.layout.field_order.is_interlaced() {
            self.facts.declared_interlaced = self.facts.declared_interlaced.saturating_add(1);
        }
        let sig = signature(f);
        self.flash.push(index, ms, relative_luminance(&sig, full, bits));
        let cells = colour_grid(f);
        self.area_flash.push(index, ms, &cells);
        self.red_flash.push(index, ms, &cells);
        self.pattern.push(index, ms, &cells, SIG_COLS, SIG_ROWS);
        self.track_frozen(&sig, index, ms, black);
        self.last_ms = ms;
        if self.pick.binary_search(&index).is_ok()
            && let Some((rgba, w, h)) = thumbnail(f)
        {
            self.thumbs.push((index, ms, rgba, w, h));
        }
    }

    /// Extend or close the frozen run: this picture against the one before.
    fn track_frozen(&mut self, sig: &[u8], index: u64, ms: Option<f64>, black: bool) {
        if black {
            self.close_frozen(ms);
            self.prev = None;
            return;
        }
        let same = self.prev.as_ref().and_then(|(p, _)| signature_diff(p, sig)).is_some_and(|d| d <= FROZEN_DIFF);
        if same {
            let start = self.prev.as_ref().and_then(|p| p.1);
            let r = self.frozen.get_or_insert(FrozenRun { first: index.saturating_sub(1), frames: 1, start_ms: start, end_ms: None });
            r.frames = r.frames.saturating_add(1);
        } else {
            self.close_frozen(ms);
            self.prev = Some((sig.to_vec(), ms));
        }
    }

    /// End the frozen run at `end_ms` (when the next different picture starts); keep it if long enough.
    fn close_frozen(&mut self, end_ms: Option<f64>) {
        let Some(mut r) = self.frozen.take() else { return };
        r.end_ms = end_ms;
        let long = match (r.start_ms, r.end_ms) {
            (Some(a), Some(b)) => b - a >= FROZEN_MIN_MS,
            _ => r.frames >= FROZEN_MIN_FRAMES,
        };
        if long {
            self.facts.frozen_frames = self.facts.frozen_frames.saturating_add(r.frames);
            self.facts.frozen_runs_total = self.facts.frozen_runs_total.saturating_add(1);
            if self.facts.frozen_runs.len() < crate::inspect::MAX_KEPT {
                self.facts.frozen_runs.push(r);
            }
        }
    }

    fn close_run(&mut self, end_ms: Option<f64>) {
        if let Some(mut r) = self.run.take() {
            r.end_ms = end_ms;
            self.facts.black_runs_total = self.facts.black_runs_total.saturating_add(1);
            if self.facts.black_runs.len() < crate::inspect::MAX_KEPT {
                self.facts.black_runs.push(r);
            }
        }
    }

    /// `end_ms`: when the last picture ends (the stream's presented end).
    pub(crate) fn finish(mut self, end_ms: Option<f64>) -> PictureFacts {
        self.close_run(end_ms.or(self.last_ms));
        self.close_frozen(end_ms.or(self.last_ms));
        let fl = std::mem::take(&mut self.flash).finish();
        self.facts.flash_total = fl.flash_total;
        self.facts.flash_runs_total = fl.runs_total;
        self.facts.flash_runs = fl.runs;
        let af = std::mem::replace(&mut self.area_flash, crate::flash::AreaTracker::new(crate::flash::AreaMode::General)).finish();
        self.facts.area_flash_total = af.flash_total;
        self.facts.area_flash_runs_total = af.runs_total;
        self.facts.area_flash_runs = af.runs;
        let rf = std::mem::replace(&mut self.red_flash, crate::flash::AreaTracker::new(crate::flash::AreaMode::Red)).finish();
        self.facts.red_flash_total = rf.flash_total;
        self.facts.red_flash_runs_total = rf.runs_total;
        self.facts.red_flash_runs = rf.runs;
        let pt = std::mem::take(&mut self.pattern).finish();
        self.facts.pattern_runs_total = pt.runs_total;
        self.facts.pattern_runs = pt.runs;
        if self.thumbs.is_empty() {
            self.facts.sheet_error = Some("no picture could be turned into a thumbnail".into());
        } else {
            match compose(&self.thumbs) {
                Ok(s) => self.facts.sheet = Some(s),
                Err(e) => self.facts.sheet_error = Some(format!("the contact sheet could not be encoded: {e}")),
            }
        }
        self.facts
    }
}

/// Share of the sampled luma pixels that show combing, or `None` when the picture has no readable
/// 8-bit luma or is too small to judge.
fn comb_ratio(f: &VideoFrame) -> Option<f64> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w < 8 || h < 8 {
        return None;
    }
    let owned;
    let plane: &[u8] = match &f.data {
        PixelData::Yuv8 { planes, .. } => planes[0].as_slice(),
        PixelData::Yuv16 { .. } => return None,
        _ => {
            owned = catch_unwind(AssertUnwindSafe(|| f.luma8())).ok()?;
            owned.as_slice()
        }
    };
    if plane.len() < w.checked_mul(h)? {
        return None;
    }
    let (mut n, mut hits) = (0u64, 0u64);
    for y in (1..h - 1).step_by(2) {
        for x in (0..w).step_by(2) {
            let (a, b, c) = (plane.get((y - 1) * w + x)?, plane.get(y * w + x)?, plane.get((y + 1) * w + x)?);
            let (up, down) = (i16::from(*b) - i16::from(*a), i16::from(*b) - i16::from(*c));
            n += 1;
            if (up > COMB_STEP && down > COMB_STEP) || (up < -COMB_STEP && down < -COMB_STEP) {
                hits += 1;
            }
        }
    }
    if n == 0 { None } else { Some(hits as f64 / n as f64) }
}

/// Black runs as findings (for messages): where they start and how long they last.
pub fn black_findings(runs: &[BlackRun]) -> Findings {
    let mut f = Findings::default();
    for r in runs {
        f.push(Found { index: r.first, ms: r.start_ms, end_ms: r.end_ms, message: format!("{} black picture(s)", r.frames) });
    }
    f
}

/// Flash stretches as findings: where they start and how many flashes fall in one second.
pub fn flash_findings(runs: &[crate::flash::FlashRun]) -> Findings {
    let mut f = Findings::default();
    for r in runs {
        f.push(Found { index: r.first, ms: r.start_ms, end_ms: r.end_ms, message: format!("{} flashes within one second", r.flashes) });
    }
    f
}

/// Stripe pattern stretches as findings.
pub fn pattern_findings(runs: &[crate::flash::PatternRun]) -> Findings {
    let mut f = Findings::default();
    for r in runs {
        f.push(Found {
            index: r.first,
            ms: r.start_ms,
            end_ms: r.end_ms,
            message: format!("regular stripe pattern of more than {} light-dark pairs over {} pictures", crate::flash::PATTERN_PAIRS, r.pictures),
        });
    }
    f
}

/// Frozen runs as findings (for messages): where they start and how long they last.
pub fn frozen_findings(runs: &[FrozenRun]) -> Findings {
    let mut f = Findings::default();
    for r in runs {
        f.push(Found { index: r.first, ms: r.start_ms, end_ms: r.end_ms, message: format!("{} identical picture(s) in a row", r.frames) });
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_color::ColorInfo;
    use std::sync::Arc;

    fn frame(y: u8, w: u32, h: u32) -> VideoFrame {
        let n = (w * h) as usize;
        VideoFrame {
            width: w,
            height: h,
            data: PixelData::Yuv8 {
                planes: [Arc::new(vec![y; n]), Arc::new(vec![128; n / 4]), Arc::new(vec![128; n / 4])],
                chroma: cfa4_frame::Chroma::C420,
                alpha: None,
            },
            color: ColorInfo::default(),
            par: (1, 1),
            pts: cfa4_time::Tick(0),
            layout: Default::default(),
        }
    }

    #[test]
    fn black_runs_clipping_and_sheet() {
        let mut a = PictureAnalyzer::new(20);
        for i in 0..20u64 {
            let y = match i {
                5..=7 => 16,
                10 => 250,
                _ => 120,
            };
            a.take(&frame(y, 32, 18), i, Some(i as f64 * 40.0));
        }
        let f = a.finish(Some(800.0));
        assert_eq!(f.analysed, 20);
        assert_eq!(f.black_frames, 3);
        assert_eq!(f.black_runs, vec![BlackRun { first: 5, frames: 3, start_ms: Some(200.0), end_ms: Some(320.0) }]);
        assert_eq!(f.above_white, 32 * 18);
        assert_eq!(f.worst_white.map(|w| (w.0, w.1)), Some((10, 100.0)));
        assert_eq!(f.below_black, 0, "legal black is not below black");
        let s = f.sheet.unwrap();
        assert_eq!(s.frames.len(), SHEET_FRAMES);
        assert_eq!((s.frames[0].0, s.frames[11].0), (0, 19));
        assert_eq!(&s.png[1..4], b"PNG");
        assert_eq!(s.width as usize, 4 * 32 + 5 * GAP);
    }

    #[test]
    fn short_planes_do_not_crash() {
        let mut f = frame(0, 64, 64);
        f.data = PixelData::Yuv8 { planes: [Arc::new(vec![0; 10]), Arc::new(vec![]), Arc::new(vec![])], chroma: cfa4_frame::Chroma::C420, alpha: None };
        let mut a = PictureAnalyzer::new(1);
        a.take(&f, 0, None);
        let r = a.finish(None);
        assert_eq!(r.luma_samples, 10);
        assert!(r.sheet.is_none() && r.sheet_error.is_some());
    }

    fn combed(w: u32, h: u32, interlaced: bool) -> VideoFrame {
        let mut f = frame(0, w, h);
        let mut y = vec![0u8; (w * h) as usize];
        for (i, v) in y.iter_mut().enumerate() {
            *v = if (i / w as usize).is_multiple_of(2) { 40 } else { 200 };
        }
        f.data = PixelData::Yuv8 {
            planes: [Arc::new(y), Arc::new(vec![128; (w * h / 4) as usize]), Arc::new(vec![128; (w * h / 4) as usize])],
            chroma: cfa4_frame::Chroma::C420,
            alpha: None,
        };
        if interlaced {
            f.layout.field_order = cfa4_frame::FieldOrder::TopFirst;
        }
        f
    }

    /// A picture whose luma is a ramp that moves with `phase` (different phases differ clearly).
    fn moving(phase: u8) -> VideoFrame {
        let mut f = frame(0, 64, 36);
        let luma: Vec<u8> = (0..64 * 36).map(|i| 60 + ((i % 64) as u8).wrapping_add(phase.wrapping_mul(7)) % 100).collect();
        if let PixelData::Yuv8 { planes, .. } = &mut f.data {
            planes[0] = Arc::new(luma);
        }
        f
    }

    #[test]
    fn scan_mismatches_are_found() {
        let mut a = PictureAnalyzer::new(3);
        a.take(&frame(120, 32, 32), 0, Some(0.0)); // progressive, clean
        a.take(&combed(32, 32, false), 1, Some(40.0)); // combed but declared progressive
        a.take(&frame(120, 32, 32), 2, Some(80.0)); // clean
        let mut i = frame(120, 32, 32);
        i.layout.field_order = cfa4_frame::FieldOrder::BottomFirst;
        a.take(&i, 3, Some(120.0)); // declared interlaced, no combing
        a.take(&combed(32, 32, true), 4, Some(160.0)); // interlaced and combed: consistent
        let f = a.finish(Some(200.0));
        assert_eq!((f.combed_measured, f.combed_frames, f.declared_interlaced), (5, 2, 2));
        assert_eq!(f.first_combed_progressive, Some((1, Some(40.0))));
        assert_eq!(f.first_clean_interlaced, Some((3, Some(120.0))));
    }

    #[test]
    fn frozen_run_is_found_only_when_long_and_not_black() {
        let mut a = PictureAnalyzer::new(200);
        // 0..20 move; 20..90 held (70 pictures at 40 ms = 2.8 s); 90..100 move; 100..110 held 0.4 s
        for i in 0..110u64 {
            let f = match i {
                0..=19 => moving(i as u8),
                20..=89 => moving(200),
                90..=99 => moving(i as u8),
                _ => moving(150),
            };
            a.take(&f, i, Some(i as f64 * 40.0));
        }
        let r = a.finish(Some(110.0 * 40.0));
        assert_eq!(r.frozen_runs_total, 1, "{:?}", r.frozen_runs);
        let run = r.frozen_runs[0];
        assert_eq!((run.first, run.frames), (20, 70));
        assert_eq!(run.start_ms, Some(20.0 * 40.0));
        assert_eq!(run.end_ms, Some(90.0 * 40.0));
        assert_eq!(r.frozen_frames, 70);
    }

    #[test]
    fn small_noise_is_still_frozen_but_black_is_not() {
        let mut a = PictureAnalyzer::new(300);
        for i in 0..80u64 {
            let mut f = moving(10);
            if let PixelData::Yuv8 { planes, .. } = &mut f.data {
                let mut v = planes[0].as_ref().clone();
                if let Some(x) = v.get_mut((i as usize * 13) % 2304) {
                    *x = x.saturating_add(3);
                }
                planes[0] = Arc::new(v);
            }
            a.take(&f, i, Some(i as f64 * 40.0));
        }
        // then 80 black pictures: a black run, not a frozen one
        for i in 80..160u64 {
            a.take(&frame(16, 64, 36), i, Some(i as f64 * 40.0));
        }
        let r = a.finish(Some(160.0 * 40.0));
        assert_eq!(r.frozen_runs_total, 1);
        assert_eq!(r.frozen_runs[0].frames, 80);
        assert_eq!(r.black_frames, 80);
    }
}
