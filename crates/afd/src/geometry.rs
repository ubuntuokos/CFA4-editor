//! Line numbering of the production formats (ST 2016-1 §5.1, Table 2, Annex B) and the active
//! image rectangle an AFD code and Bar Data describe (§5, §6, §8).

use crate::afd::{Afd, AltCentre, ImageAspect, Placement};
use crate::{AfdError, BarData};

/// The production formats of Table 2 (the coded frame is 720 pixels wide for the 480 and 576
/// line formats, §5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoFormat {
    /// 720 x 480 interlaced (SMPTE 125M).
    I480,
    /// 720 x 480 progressive (SMPTE 293M).
    P480,
    /// 720 x 576 interlaced (ITU-R BT.656).
    I576,
    /// 720 x 576 progressive (ITU-R BT.1358).
    P576,
    /// 1280 x 720 progressive (SMPTE 296M).
    P720,
    /// 1920 x 1080 interlaced (SMPTE 274M).
    I1080,
    /// 1920 x 1080 progressive (SMPTE 274M).
    P1080,
}

/// How the lines of a format are numbered: progressive from one first line, or two fields.
#[derive(Clone, Copy)]
enum Lines {
    Progressive { first: i64 },
    Interlaced { first_field: i64, second_field: i64 },
}

impl VideoFormat {
    /// The coded pixels per line.
    pub const fn width(self) -> u32 {
        match self {
            VideoFormat::I480 | VideoFormat::P480 | VideoFormat::I576 | VideoFormat::P576 => 720,
            VideoFormat::P720 => 1280,
            VideoFormat::I1080 | VideoFormat::P1080 => 1920,
        }
    }

    /// The coded lines per frame.
    pub const fn height(self) -> u32 {
        match self {
            VideoFormat::I480 | VideoFormat::P480 => 480,
            VideoFormat::I576 | VideoFormat::P576 => 576,
            VideoFormat::P720 => 720,
            VideoFormat::I1080 | VideoFormat::P1080 => 1080,
        }
    }

    const fn lines(self) -> Lines {
        match self {
            VideoFormat::I480 => Lines::Interlaced { first_field: 23, second_field: 286 },
            VideoFormat::P480 | VideoFormat::P576 => Lines::Progressive { first: 45 },
            VideoFormat::I576 => Lines::Interlaced { first_field: 23, second_field: 336 },
            VideoFormat::P720 => Lines::Progressive { first: 26 },
            VideoFormat::I1080 => Lines::Interlaced { first_field: 21, second_field: 584 },
            VideoFormat::P1080 => Lines::Progressive { first: 42 },
        }
    }

    /// The line number of picture row `row` (0 is the top row). Row `-1` is the line before the
    /// first row and row `height` the line after the last first-field row: the two numbers a bar
    /// of height 0 needs. Interlaced rows alternate between the fields, the first field on the
    /// even rows.
    fn line_of_row(self, row: i64) -> i64 {
        match self.lines() {
            Lines::Progressive { first } => first + row,
            Lines::Interlaced { first_field, second_field } => {
                if row.rem_euclid(2) == 0 {
                    first_field + row.div_euclid(2)
                } else {
                    second_field + row.div_euclid(2)
                }
            }
        }
    }

    /// The picture row of a line number, `-1` to `height` as in [`Self::line_of_row`]; `None`
    /// for a number that is no line of the format.
    fn row_of_line(self, line: i64) -> Option<i64> {
        let h = i64::from(self.height());
        let row = match self.lines() {
            Lines::Progressive { first } => line - first,
            Lines::Interlaced { first_field, second_field } => {
                let n = h / 2;
                if (first_field..=first_field + n).contains(&line) {
                    2 * (line - first_field)
                } else if (second_field - 1..second_field + n).contains(&line) {
                    2 * (line - second_field) + 1
                } else {
                    return None;
                }
            }
        };
        (-1..=h).contains(&row).then_some(row)
    }

    /// Bar Data for a letterbox of `top` lines above and `bottom` lines below the image
    /// (Annex B); the numbers are the line numbers of the format.
    pub fn letterbox_bars(self, top: u32, bottom: u32) -> Result<BarData, AfdError> {
        let h = self.height();
        if top > h || bottom > h || top + bottom >= h {
            return Err(AfdError::BarSize(top.max(bottom)));
        }
        let end = self.line_of_row(i64::from(top) - 1);
        let start = self.line_of_row(i64::from(h - bottom));
        let (Ok(top_end), Ok(bottom_start)) = (u16::try_from(end), u16::try_from(start)) else {
            return Err(AfdError::BarPosition(end.max(start)));
        };
        Ok(BarData::TopBottom { top_end, bottom_start })
    }

    /// Bar Data for a pillarbox of `left` (at least 1) pixels and `right` pixels (pixels are
    /// numbered from 0).
    pub fn pillarbox_bars(self, left: u32, right: u32) -> Result<BarData, AfdError> {
        let w = self.width();
        if left > w || right > w || left + right >= w {
            return Err(AfdError::BarSize(left.max(right)));
        }
        // The last pixel of a zero-width left bar would be pixel -1, which the 14-bit field cannot
        // hold, so a pillarbox needs a left bar of at least one pixel.
        if left == 0 {
            return Err(AfdError::BarPosition(-1));
        }
        Ok(BarData::LeftRight { left_end: (left - 1) as u16, right_start: (w - right) as u16 })
    }
}

/// A rectangle of the frame in pixels; `x1` and `y1` are exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Left edge.
    pub x0: u32,
    /// Top edge.
    pub y0: u32,
    /// Right edge, exclusive.
    pub x1: u32,
    /// Bottom edge, exclusive.
    pub y1: u32,
}

impl Rect {
    /// Width in pixels.
    pub const fn width(self) -> u32 {
        self.x1 - self.x0
    }

    /// Height in lines.
    pub const fn height(self) -> u32 {
        self.y1 - self.y0
    }
}

/// The active image an AFD code (with Bar Data) describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveImage {
    /// The active image.
    pub rect: Rect,
    /// `false` when the signal cannot give the exact rectangle (code `0000` or `0100` without
    /// Bar Data, a reserved code): the whole frame is returned.
    pub exact: bool,
    /// The alternative centre cut inside the active image, if the code has one.
    pub alt_centre: Option<Rect>,
    /// All image areas are protected (code `1010`).
    pub all_protected: bool,
}

fn round_div(n: u64, d: u64) -> u64 {
    (2 * n + d) / (2 * d)
}

fn ratio(a: ImageAspect) -> Option<(u64, u64)> {
    match a {
        ImageAspect::R4x3 => Some((4, 3)),
        ImageAspect::R14x9 => Some((14, 9)),
        ImageAspect::R16x9 => Some((16, 9)),
        ImageAspect::Unspecified | ImageAspect::WiderThan16x9 => None,
    }
}

/// The largest centred rectangle of aspect `num:den` inside `r`, sizes rounded to the nearest
/// whole number (§5.1).
fn centred(r: Rect, num: u64, den: u64) -> Rect {
    let (w, h) = (u64::from(r.width()), u64::from(r.height()));
    let (nw, nh) = if w * den >= h * num { (round_div(h * num, den).min(w), h) } else { (w, round_div(w * den, num).min(h)) };
    // nw <= w and nh <= h, both fit u32.
    let (nw, nh) = (nw as u32, nh as u32);
    let x0 = r.x0 + (r.width() - nw) / 2;
    let y0 = r.y0 + (r.height() - nh) / 2;
    Rect { x0, y0, x1: x0 + nw, y1: y0 + nh }
}

/// The active image of a frame of format `video` that carries `afd` and `bars` (§8: the AFD
/// decides, except that codes `0000` and `0100` take their exact extent from the Bar Data).
/// The aspect ratio of the coded frame is the one `afd` says; `video` supplies the size and the
/// line numbering of the bars. A reserved code, or `0000`/`0100` without bars, gives the whole
/// frame with `exact` false.
pub fn active_image(afd: Afd, bars: BarData, video: VideoFormat) -> Result<ActiveImage, AfdError> {
    let (w, h) = (video.width(), video.height());
    let full = Rect { x0: 0, y0: 0, x1: w, y1: h };
    let whole = |exact| ActiveImage { rect: full, exact, alt_centre: None, all_protected: false };
    let Some(f) = afd.format() else { return Ok(whole(false)) };
    if matches!(afd.code.bits(), 0b0000 | 0b0100) {
        return match bars {
            BarData::None => Ok(whole(false)),
            BarData::TopBottom { top_end, bottom_start } => {
                let y0 = video.row_of_line(i64::from(top_end)).ok_or(AfdError::BarPosition(i64::from(top_end)))? + 1;
                let y1 = video.row_of_line(i64::from(bottom_start)).ok_or(AfdError::BarPosition(i64::from(bottom_start)))?;
                if y0 < 0 || y1 > i64::from(h) || y0 >= y1 {
                    return Err(AfdError::EmptyImage);
                }
                Ok(ActiveImage { rect: Rect { x0: 0, y0: y0 as u32, x1: w, y1: y1 as u32 }, ..whole(true) })
            }
            BarData::LeftRight { left_end, right_start } => {
                let (x0, x1) = (u32::from(left_end) + 1, u32::from(right_start));
                if x1 > w || x0 >= x1 {
                    return Err(AfdError::EmptyImage);
                }
                Ok(ActiveImage { rect: Rect { x0, y0: 0, x1, y1: h }, ..whole(true) })
            }
        };
    }
    let rect = match (f.placement, ratio(f.aspect)) {
        (Placement::FullFrame, _) | (_, None) => full,
        (Placement::PillarboxCentre, Some((n, d))) => {
            let pw = round_div(u64::from(h) * n, d).min(u64::from(w)) as u32;
            let x0 = (w - pw) / 2;
            Rect { x0, y0: 0, x1: x0 + pw, y1: h }
        }
        (p, Some((n, d))) => {
            let lh = round_div(u64::from(w) * d, n).min(u64::from(h)) as u32;
            let y0 = if p == Placement::LetterboxTop { 0 } else { (h - lh) / 2 };
            Rect { x0: 0, y0, x1: w, y1: y0 + lh }
        }
    };
    let alt_centre = f.alt_centre.map(|a| match a {
        AltCentre::R14x9 => centred(rect, 14, 9),
        AltCentre::R4x3 => centred(rect, 4, 3),
    });
    Ok(ActiveImage { rect, exact: true, alt_centre, all_protected: f.all_protected })
}
