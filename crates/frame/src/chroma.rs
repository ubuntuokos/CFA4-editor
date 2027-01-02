//! Where subsampled chroma sits and how it is brought to the luma grid (CFA4-RENDER F4-2).
//!
//! Every conversion of Y'CbCr to RGB, on the CPU and in the GPU compositor, interpolates chroma
//! bilinearly at the position [`ChromaLocation`] names, then converts and linearises per luma pixel.

use crate::{Chroma, ChromaLocation, FieldOrder, FrameLayout};

/// The chroma sampling grid of one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChromaGrid {
    /// Chroma is half width.
    pub sub_x: bool,
    /// Chroma is half height.
    pub sub_y: bool,
    /// Rows repeat instead of blending: interlaced 4:2:0, where neighbouring chroma rows belong to
    /// different fields.
    pub nearest_y: bool,
    /// Twice the chroma sample's offset from the first luma sample it covers, in luma pixels.
    pub off2_x: u8,
    pub off2_y: u8,
}

/// One axis of the interpolation: two chroma indices and the weight of the second in quarters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tap {
    pub i0: usize,
    pub i1: usize,
    pub f: u32,
}

impl Tap {
    fn new(x: usize, subsampled: bool, off2: u8, len: usize) -> Tap {
        let last = len.saturating_sub(1);
        if !subsampled {
            let i = x.min(last);
            return Tap { i0: i, i1: i, f: 0 };
        }
        // the chroma coordinate (x - off2/2) / 2, in quarters
        let q = (x as i64).saturating_mul(2).saturating_sub(i64::from(off2));
        let i = q >> 2;
        let clamp = |v: i64| usize::try_from(v.max(0)).unwrap_or(0).min(last);
        Tap { i0: clamp(i), i1: clamp(i.saturating_add(1)), f: (q & 3) as u32 }
    }
}

impl ChromaLocation {
    /// Twice the (horizontal, vertical) offset of the chroma sample, in luma pixels.
    pub fn offset2(self) -> (u8, u8) {
        match self {
            ChromaLocation::Left => (0, 1),
            ChromaLocation::Center => (1, 1),
            ChromaLocation::TopLeft => (0, 0),
            ChromaLocation::Top => (1, 0),
            ChromaLocation::BottomLeft => (0, 2),
            ChromaLocation::Bottom => (1, 2),
        }
    }

    fn from_offset2(x: u8, y: u8) -> Option<ChromaLocation> {
        (0..6).filter_map(ChromaLocation::from_code).find(|l| l.offset2() == (x, y))
    }

    /// The location after the picture (`w`×`h`) turns clockwise by `q` quarter turns, or `None`
    /// when the turned samples fit no location (the chroma then has to be widened to 4:4:4).
    pub(crate) fn turned(self, chroma: Chroma, w: usize, h: usize, q: u8) -> Option<ChromaLocation> {
        let (sx, sy) = chroma.shifts();
        if sx == 0 && sy == 0 {
            return Some(self);
        }
        // mirroring an axis keeps an even-length grid on the sample positions; an odd one only
        // when the samples are co-sited with the first luma sample
        let flip = |o: u8, len: usize| {
            if len.is_multiple_of(2) { Some(2u8.saturating_sub(o)) } else { (o == 0).then_some(0) }
        };
        let (x, y) = self.offset2();
        let (x, y) = match q % 4 {
            0 => (x, y),
            2 => (flip(x, w)?, if sy == 0 { y } else { flip(y, h)? }),
            // 4:2:2 has no half-height variant: a quarter turn always widens
            _ if sy == 0 => return None,
            1 => (flip(y, h)?, x),
            _ => (y, flip(x, w)?),
        };
        ChromaLocation::from_offset2(x, y)
    }
}

impl ChromaGrid {
    pub fn new(chroma: Chroma, layout: FrameLayout) -> ChromaGrid {
        let (sx, sy) = chroma.shifts();
        let (off2_x, off2_y) = layout.chroma_location.offset2();
        ChromaGrid { sub_x: sx == 1, sub_y: sy == 1, nearest_y: sy == 1 && layout.field_order != FieldOrder::Progressive, off2_x, off2_y }
    }

    /// The horizontal tap of luma column `x`, for a chroma plane `cw` wide.
    pub fn tap_x(&self, x: usize, cw: usize) -> Tap {
        Tap::new(x, self.sub_x, self.off2_x, cw)
    }

    /// The vertical tap of luma row `y`, for a chroma plane `ch` high.
    pub fn tap_y(&self, y: usize, ch: usize) -> Tap {
        if self.nearest_y {
            let i = (y >> 1).min(ch.saturating_sub(1));
            return Tap { i0: i, i1: i, f: 0 };
        }
        Tap::new(y, self.sub_y, self.off2_y, ch)
    }
}

/// `plane` (`cw` wide) at the taps, as sixteen times the code value (exact). A sample missing from a
/// short plane reads as 0.
#[inline]
pub fn sample16<T: Copy + Into<u32>>(plane: &[T], cw: usize, x: Tap, y: Tap) -> u32 {
    let at = |i: usize, j: usize| plane.get(j * cw + i).map_or(0, |&v| v.into());
    let row = |j: usize| at(x.i0, j) * (4 - x.f) + at(x.i1, j) * x.f;
    row(y.i0) * (4 - y.f) + row(y.i1) * y.f
}

/// [`sample16`] for a whole luma row: blends the two chroma rows once (`blend`, `cw` long), then
/// spreads them over the columns of `xt` into `out` (as long as `xt`).
#[inline]
pub fn row16<T: Copy + Into<u32>>(plane: &[T], xt: &[Tap], y: Tap, blend: &mut [u32], out: &mut [u32]) {
    let cw = blend.len();
    let row = |j: usize| plane.get(j * cw..(j + 1) * cw);
    let (Some(a), Some(b)) = (row(y.i0), row(y.i1)) else {
        out.fill(0);
        return;
    };
    for ((o, &a), &b) in blend.iter_mut().zip(a).zip(b) {
        *o = a.into() * (4 - y.f) + b.into() * y.f;
    }
    for (o, t) in out.iter_mut().zip(xt) {
        let (Some(&a), Some(&b)) = (blend.get(t.i0), blend.get(t.i1)) else {
            *o = 0;
            continue;
        };
        *o = a * (4 - t.f) + b * t.f;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{PixelData, VideoFrame};

    fn taps(loc: ChromaLocation, n: usize) -> Vec<(usize, usize, u32)> {
        let g = ChromaGrid::new(Chroma::C420, FrameLayout { field_order: FieldOrder::Progressive, chroma_location: loc });
        (0..n).map(|x| g.tap_x(x, n.div_ceil(2))).map(|t| (t.i0, t.i1, t.f)).collect()
    }

    #[test]
    fn taps_follow_the_location() {
        // co-sited: even luma columns take their sample, odd ones the mean of two; edges repeat
        assert_eq!(taps(ChromaLocation::Left, 4), [(0, 1, 0), (0, 1, 2), (1, 1, 0), (1, 1, 2)]);
        // centred: quarters
        assert_eq!(taps(ChromaLocation::Center, 4), [(0, 0, 3), (0, 1, 1), (0, 1, 3), (1, 1, 1)]);
        let interlaced = ChromaGrid::new(Chroma::C420, FrameLayout { field_order: FieldOrder::TopFirst, ..Default::default() });
        assert_eq!(interlaced.tap_y(3, 4), Tap { i0: 1, i1: 1, f: 0 });
        assert_eq!(sample16(&[10u8, 20], 2, Tap { i0: 0, i1: 1, f: 2 }, Tap { i0: 0, i1: 0, f: 0 }), 15 * 16);
    }

    #[test]
    fn a_turn_keeps_the_picture() {
        // turning the planes must give the turned conversion, for every location and parity
        for (w, h) in [(6u32, 4u32), (5, 3), (6, 3)] {
            for chroma in [Chroma::C420, Chroma::C422] {
                let (cw, ch) = (w.div_ceil(2), if chroma == Chroma::C420 { h.div_ceil(2) } else { h });
                let plane = |n: u32, k: u32| Arc::new((0..n).map(|i| (40 + (i * k) % 170) as u8).collect::<Vec<_>>());
                for location in (0..6).filter_map(ChromaLocation::from_code) {
                    let f = VideoFrame {
                        width: w,
                        height: h,
                        data: PixelData::Yuv8 { planes: [plane(w * h, 11), plane(cw * ch, 67), plane(cw * ch, 29)], chroma, alpha: None },
                        color: Default::default(),
                        par: (1, 1),
                        pts: Default::default(),
                        layout: FrameLayout { field_order: FieldOrder::Progressive, chroma_location: location },
                    };
                    let upright = f.to_rgba8();
                    for q in 1..4u8 {
                        let turned = f.rotated(q);
                        let back = turned.to_rgba8();
                        let (tw, th) = (turned.width as usize, turned.height as usize);
                        assert_eq!(tw * th, (w * h) as usize);
                        for y in 0..th {
                            for x in 0..tw {
                                let (sx, sy) = match q {
                                    1 => (y, h as usize - 1 - x),
                                    2 => (w as usize - 1 - x, h as usize - 1 - y),
                                    _ => (w as usize - 1 - y, x),
                                };
                                let (a, b) = ((y * tw + x) * 4, (sy * w as usize + sx) * 4);
                                // widening rounds the chroma to a whole code: a few output codes
                                let d = (0..3).map(|k| back[a + k].abs_diff(upright[b + k])).max().unwrap_or(0);
                                assert!(d <= 2, "{w}x{h} {chroma:?} {location:?} q={q} at {x},{y}: {d}");
                            }
                        }
                    }
                }
            }
        }
    }
}
