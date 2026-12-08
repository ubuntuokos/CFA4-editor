//! Text warps: text bent along a circular arc and text tilted in perspective (F10-C18).
//!
//! A warp maps layer-space points to layer-space points. It is applied to the flattened glyph and
//! underline outlines after layout, so shaping, line breaking, carets and style runs stay those of
//! the straight text. Straight segments are split before mapping, so stems and underlines bend
//! with the arc instead of staying chords.
//!
//! - **Arc**: the first line's baseline is bent onto a circle; `arc` is the angle (degrees) the
//!   text's width spans on it. Positive arches upward (the circle's centre is below the text),
//!   negative bends downward. Points above the baseline move away from the centre, so letters
//!   keep their height.
//! - **Perspective**: the text turns about its centre, `tilt` degrees about the horizontal axis
//!   (positive leans the top away from the viewer) and `turn` degrees about the vertical axis
//!   (positive moves the right side away), seen from `distance` pixels.
//!
//! Vertical text is never warped. Arc is applied before perspective.

use crate::layout::Layout;
use crate::raster::{Mask, Path, Xform, apply, fill_into, xform_scale};
use crate::render::layout_path_run;

/// Largest arc, in degrees, either way (a full circle).
pub const MAX_ARC: f32 = 360.0;
/// Largest perspective tilt or turn, in degrees, either way.
pub const MAX_TILT: f32 = 80.0;
/// Nearest viewing distance in pixels.
pub const MIN_DISTANCE: f32 = 50.0;

/// The warp settings of a text layer (all zero: no warp).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Warp {
    /// Degrees of arc the text's width spans (0 = straight).
    pub arc: f32,
    /// Degrees about the horizontal axis.
    pub tilt: f32,
    /// Degrees about the vertical axis.
    pub turn: f32,
    /// Viewing distance in pixels for the perspective.
    pub distance: f32,
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

impl Warp {
    /// Whether the warp leaves the text as it is.
    pub fn is_none(&self) -> bool {
        let w = self.clamped();
        w.arc == 0.0 && w.tilt == 0.0 && w.turn == 0.0
    }

    /// The settings with every value finite and inside its range.
    pub fn clamped(&self) -> Warp {
        Warp {
            arc: finite(self.arc).clamp(-MAX_ARC, MAX_ARC),
            tilt: finite(self.tilt).clamp(-MAX_TILT, MAX_TILT),
            turn: finite(self.turn).clamp(-MAX_TILT, MAX_TILT),
            distance: finite(self.distance).max(MIN_DISTANCE),
        }
    }

    /// The warp fitted to a laid-out text (None: nothing to warp).
    pub fn frame(&self, l: &Layout) -> Option<WarpFrame> {
        if l.vertical || self.is_none() {
            return None;
        }
        let w = self.clamped();
        let b = l.bounds;
        let width = b[2] - b[0];
        let cx = (b[0] + b[2]) * 0.5;
        let y0 = l.lines.first().map_or((b[1] + b[3]) * 0.5, |ln| ln.baseline);
        let theta = w.arc.to_radians();
        let radius = (theta != 0.0 && width > 1e-3).then(|| width / theta);
        let persp = (w.tilt != 0.0 || w.turn != 0.0).then(|| {
            let (st, ct) = w.tilt.to_radians().sin_cos();
            let (sr, cr) = w.turn.to_radians().sin_cos();
            Persp { centre: (cx, (b[1] + b[3]) * 0.5), st, ct, sr, cr, d: w.distance }
        });
        if radius.is_none() && persp.is_none() {
            return None;
        }
        let size = l.glyphs.iter().map(|g| g.size).fold(0.0f32, f32::max).max(1.0);
        Some(WarpFrame { cx, y0, radius, persp, step: size / 12.0 })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Persp {
    centre: (f32, f32),
    st: f32,
    ct: f32,
    sr: f32,
    cr: f32,
    d: f32,
}

/// A [`Warp`] fitted to one layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarpFrame {
    cx: f32,
    y0: f32,
    radius: Option<f32>,
    persp: Option<Persp>,
    /// Longest straight segment (layer px) mapped without splitting.
    step: f32,
}

impl WarpFrame {
    /// Map a layer-space point.
    pub fn map(&self, x: f32, y: f32) -> (f32, f32) {
        let (mut x, mut y) = (x, y);
        if let Some(r) = self.radius {
            let phi = (x - self.cx) / r;
            let rr = r + (self.y0 - y);
            let (s, c) = phi.sin_cos();
            x = self.cx + rr * s;
            y = self.y0 + r - rr * c;
        }
        if let Some(p) = &self.persp {
            let (dx, dy) = (x - p.centre.0, y - p.centre.1);
            let x1 = dx * p.cr;
            let z1 = dx * p.sr;
            let y2 = dy * p.ct;
            let z = z1 - dy * p.st;
            // a point at or behind the eye is kept just in front of it
            let f = p.d / (p.d + z).max(p.d * 0.1);
            x = p.centre.0 + x1 * f;
            y = p.centre.1 + y2 * f;
        }
        (x, y)
    }

    /// Bounds `[x0, y0, x1, y1]` of the warped rectangle `b` grown by `pad` (layer px).
    pub fn bounds(&self, b: [f32; 4], pad: f32) -> [f32; 4] {
        const N: usize = 48;
        let (x0, y0, x1, y1) = (b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad);
        let mut o = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for i in 0..=N {
            let t = i as f32 / N as f32;
            let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            for (px, py) in [(x, y0), (x, y1), (x0, y), (x1, y)] {
                let (a, c) = self.map(px, py);
                o = [o[0].min(a), o[1].min(c), o[2].max(a), o[3].max(c)];
            }
        }
        o
    }

    /// The warped glyphs and underlines of style `run` (all with None) as a device-space path:
    /// `m` maps layer pixels to the device.
    pub fn path(&self, l: &Layout, m: &Xform, run: Option<u16>) -> Path {
        let s = xform_scale(m).max(1e-6);
        // outlines flattened at the device resolution, in layer space scaled by `s`
        let mut p = layout_path_run(l, &[s, 0.0, 0.0, s, 0.0, 0.0], run);
        self.warp_scaled(&mut p, s, m);
        p
    }

    /// Warp a path given in layer space scaled by `s` and map it to the device with `m`. Long
    /// straight segments are split first so they bend with the warp.
    pub fn warp_scaled(&self, p: &mut Path, s: f32, m: &Xform) {
        let s = s.max(1e-6);
        let step = (self.step * s).max(0.5);
        for c in &mut p.contours {
            let mut out = Vec::with_capacity(c.len());
            let n = c.len();
            for i in 0..n {
                let (Some(&a), Some(&b)) = (c.get(i), c.get((i + 1) % n)) else { continue };
                out.push(a);
                let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
                // bounded: at most 256 extra points per segment
                let k = ((len / step).ceil() as usize).clamp(1, 256);
                for j in 1..k {
                    let t = j as f32 / k as f32;
                    out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                }
            }
            for q in &mut out {
                let (x, y) = self.map(q.0 / s, q.1 / s);
                *q = apply(m, x, y);
            }
            *c = out;
        }
    }
}

/// Add the coverage of the warped layout (style `run`, all with None) under `m` into `out`, whose
/// pixel (0, 0) is device pixel `origin`.
pub fn draw_run(l: &Layout, frame: &WarpFrame, m: &Xform, out: &mut Mask, origin: (i32, i32), run: Option<u16>) {
    let p = frame.path(l, m, run);
    fill_into(&p, out, -origin.0 as f32, -origin.1 as f32);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{ParagraphStyle, TextStyle, layout};

    fn title() -> std::sync::Arc<Layout> {
        layout("ARC TITLE", &TextStyle { size: 60.0, ..Default::default() }, &ParagraphStyle::default())
    }

    #[test]
    fn no_warp_is_no_frame() {
        let l = title();
        assert!(Warp::default().frame(&l).is_none());
        assert!(Warp { distance: 1000.0, ..Default::default() }.is_none());
        let bad = Warp { arc: f32::NAN, tilt: f32::INFINITY, turn: 0.0, distance: f32::NAN };
        assert!(
            bad.clamped().tilt == 0.0
                && Warp { tilt: 500.0, ..Default::default() }.clamped().tilt == MAX_TILT
                && bad.clamped().arc == 0.0
                && bad.clamped().distance == MIN_DISTANCE
        );
    }

    #[test]
    fn arc_bends_the_baseline() {
        let l = title();
        let f = Warp { arc: 90.0, ..Default::default() }.frame(&l).unwrap();
        let b = l.bounds;
        let base = l.lines[0].baseline;
        let mid = f.map((b[0] + b[2]) * 0.5, base);
        let left = f.map(b[0], base);
        let right = f.map(b[2], base);
        assert!((mid.1 - base).abs() < 1e-3, "the centre stays on the baseline");
        // arching up: both ends drop below the centre, symmetric
        assert!(left.1 > base + 5.0 && right.1 > base + 5.0, "{left:?} {right:?}");
        assert!((left.1 - right.1).abs() < 1e-2);
        // a point above the baseline moves out from the centre of the circle
        let top = f.map((b[0] + b[2]) * 0.5, base - 40.0);
        assert!((top.1 - (base - 40.0)).abs() < 1e-3);
        // bending the other way lifts the ends
        let g = Warp { arc: -90.0, ..Default::default() }.frame(&l).unwrap();
        assert!(g.map(b[0], base).1 < base - 5.0);
    }

    #[test]
    fn perspective_narrows_the_far_side() {
        let l = title();
        let f = Warp { tilt: 50.0, distance: 600.0, ..Default::default() }.frame(&l).unwrap();
        let b = l.bounds;
        let top_w = f.map(b[2], b[1]).0 - f.map(b[0], b[1]).0;
        let bot_w = f.map(b[2], b[3]).0 - f.map(b[0], b[3]).0;
        assert!(top_w < bot_w * 0.98, "the top leans away: {top_w} vs {bot_w}");
        let g = Warp { turn: 50.0, distance: 600.0, ..Default::default() }.frame(&l).unwrap();
        let right_h = g.map(b[2], b[3]).1 - g.map(b[2], b[1]).1;
        let left_h = g.map(b[0], b[3]).1 - g.map(b[0], b[1]).1;
        assert!(right_h < left_h, "the right side turns away: {right_h} vs {left_h}");
        // a hostile distance never divides by zero
        let h = Warp { tilt: 80.0, distance: 0.0, ..Default::default() }.frame(&l).unwrap();
        let p = h.map(0.0, -1e6);
        assert!(p.0.is_finite() && p.1.is_finite());
    }

    #[test]
    fn warped_text_draws_inside_its_bounds() {
        let l = title();
        let f = Warp { arc: 120.0, tilt: 20.0, distance: 900.0, ..Default::default() }.frame(&l).unwrap();
        let m: Xform = [1.0, 0.0, 0.0, 1.0, 400.0, 300.0];
        let p = f.path(&l, &m, None);
        let pb = p.bounds().unwrap();
        let pad = 60.0 * 0.35;
        let wb = f.bounds(l.bounds, pad);
        let (wx0, wy0) = apply(&m, wb[0], wb[1]);
        let (wx1, wy1) = apply(&m, wb[2], wb[3]);
        assert!(pb.0 >= wx0 - 1.0 && pb.1 >= wy0 - 1.0 && pb.2 <= wx1 + 1.0 && pb.3 <= wy1 + 1.0, "{pb:?} in {wb:?}");
        let mut out = Mask::new(900, 700);
        draw_run(&l, &f, &m, &mut out, (0, 0), None);
        let ink: f32 = out.a.iter().sum();
        let mut flat = Mask::new(900, 700);
        crate::render::draw(&l, &m, &mut flat, (0, 0));
        let flat_ink: f32 = flat.a.iter().sum();
        assert!(ink > flat_ink * 0.5 && ink < flat_ink * 1.5, "{ink} vs {flat_ink}");
    }

    #[test]
    fn vertical_text_is_not_warped() {
        let l = layout("縦", &TextStyle { size: 40.0, ..Default::default() }, &ParagraphStyle { vertical: true, ..Default::default() });
        assert!(Warp { arc: 90.0, ..Default::default() }.frame(&l).is_none());
    }
}
