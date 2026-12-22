//! CFA4-LINEART-001, phase L2: golden images of the pen-drawing primitives (`cfa4_text::pen`):
//! open strokes with round caps and joins, ink wobble in the geometry, the stripe hatch, and
//! paper-filled limbs. The same drawing in figure units is rendered at 1080p and at 4K; the 4K
//! frame is also checked against the 1080p one (resolution independence, plan D3).
//!
//! Coverage masks are the whole interface to the compositor, so the CPU and GPU paths receive
//! identical input; there is no separate GPU rasteriser to compare.
//!
//! References: `crates/golden/goldens/lineart_pen_1080p.png` and `lineart_pen_4k.png`;
//! `CFA4_BLESS=1 cargo test -p cfa4-golden --test pen` rewrites them.

use cfa4_testkit::golden::{Rgba8, Tolerance, assert_golden, diff};
use cfa4_text::pen::{hatch, resample, stroke_polyline, wobble};
use cfa4_text::raster::{Mask, Path, fill};
use std::path::PathBuf;

const PAPER: [f32; 3] = [253.0, 253.0, 252.0]; // lib/ink.ts PAPER #fdfdfc
const INK: [f32; 3] = [28.0, 28.0, 28.0]; // INK_DAY #1c1c1c
const PEN: f32 = 1.35;
const SEED: u32 = 7;

struct Canvas {
    w: usize,
    h: usize,
    scale: f32,
    ox: f32,
    oy: f32,
    rgb: Vec<[f32; 3]>,
}

impl Canvas {
    fn new(w: usize, h: usize, scale: f32, ox: f32, oy: f32) -> Self {
        Self { w, h, scale, ox, oy, rgb: vec![PAPER; w * h] }
    }
    fn px(&self, p: (f32, f32)) -> (f32, f32) {
        (p.0 * self.scale + self.ox, p.1 * self.scale + self.oy)
    }
    fn layer(&mut self, m: &Mask, colour: [f32; 3]) {
        for (d, &c) in self.rgb.iter_mut().zip(&m.a) {
            for k in 0..3 {
                d[k] += (colour[k] - d[k]) * c;
            }
        }
    }
    /// A pen line: resampled, wobbled in figure space, stroked at the pen weight.
    fn pen(&mut self, pts: &[(f32, f32)], width: f32) {
        let w = wobble(&resample(pts, 0.8), SEED, 0.45, 0.6);
        let px: Vec<_> = w.iter().map(|&p| self.px(p)).collect();
        let m = fill(&stroke_polyline(&px, width * self.scale), self.w, self.h, 0.0, 0.0);
        self.layer(&m, INK);
    }
    fn polygon_mask(&self, pts: &[(f32, f32)]) -> Mask {
        let w = wobble(&resample(&[pts, &pts[..1]].concat(), 0.8), SEED, 0.45, 0.6);
        let px: Vec<_> = w.iter().map(|&p| self.px(p)).collect();
        fill(&Path::polygon(&px), self.w, self.h, 0.0, 0.0)
    }
    /// Paper-filled outline (hides what is behind) and, optionally, the stripe hatch inside it.
    fn body(&mut self, pts: &[(f32, f32)], striped: bool) {
        let m = self.polygon_mask(pts);
        self.layer(&m, PAPER);
        if striped {
            let h = hatch(self.w, self.h, self.scale, self.ox, self.oy);
            let mut s = m.clone();
            for (a, b) in s.a.iter_mut().zip(&h.a) {
                *a *= b;
            }
            self.layer(&s, INK);
        }
    }
}

/// The signature limb: a paper band between two pen lines that stop short of each other at the
/// far end (the open double stroke), along a quadratic curve through `s`, `m`, `e`.
fn limb(c: &mut Canvas, s: (f32, f32), m: (f32, f32), e: (f32, f32), width: f32) {
    let ctrl = (m.0 + 0.55 * (m.0 - (s.0 + e.0) / 2.0), m.1 + 0.55 * (m.1 - (s.1 + e.1) / 2.0));
    let p: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let u = 1.0 - t;
            (u * u * s.0 + 2.0 * u * t * ctrl.0 + t * t * e.0, u * u * s.1 + 2.0 * u * t * ctrl.1 + t * t * e.1)
        })
        .collect();
    let half = (width - PEN) / 2.0;
    let side = |sgn: f32| -> Vec<(f32, f32)> {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(p.len() - 1)]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let l = dx.hypot(dy).max(1e-6);
                (p[i].0 - dy / l * half * sgn, p[i].1 + dx / l * half * sgn)
            })
            .collect()
    };
    let (l, r) = (side(1.0), side(-1.0));
    let mut outline = l.clone();
    outline.extend(r.iter().rev());
    c.body(&outline, false);
    c.pen(&l[..l.len() - 1], PEN);
    c.pen(&r[..r.len() - 2], PEN);
}

/// One frame of a walking figure with a striped coat, a hat and a ground line, in figure units
/// (feet on y = 120). `w`×`h` pixels, the figure `scale` pixels per unit.
fn render(w: usize, h: usize, scale: f32) -> Rgba8 {
    let (ox, oy) = (w as f32 / 2.0 - 40.0 * scale, h as f32 / 2.0 - 70.0 * scale);
    let mut c = Canvas::new(w, h, scale, ox, oy);
    // ground
    c.pen(&[(-20.0, 121.0), (30.0, 121.4), (70.0, 120.8), (100.0, 121.2)], PEN);
    // back arm and back leg, then the coat over them, then the front leg and arm
    limb(&mut c, (40.0, 50.0), (34.0, 60.0), (30.0, 70.0), 4.4);
    limb(&mut c, (40.0, 80.0), (34.0, 100.0), (28.0, 119.0), 5.2);
    c.pen(&[(24.5, 119.4), (28.5, 118.2), (33.0, 119.2), (33.0, 120.4), (24.5, 120.4)], PEN * 1.6);
    c.body(&[(34.0, 46.0), (47.0, 46.0), (50.0, 66.0), (49.0, 84.0), (31.0, 84.0), (31.5, 66.0)], true);
    c.pen(&[(34.0, 46.0), (31.5, 66.0), (31.0, 84.0), (49.0, 84.0), (50.0, 66.0), (47.0, 46.0)], PEN);
    limb(&mut c, (40.0, 80.0), (46.0, 100.0), (53.0, 118.0), 5.2);
    c.pen(&[(52.0, 118.4), (57.0, 118.2), (59.0, 119.6), (58.0, 120.4), (51.0, 120.4)], PEN * 1.6);
    limb(&mut c, (42.0, 50.0), (47.0, 60.0), (49.0, 72.0), 4.4);
    // head and hat
    let head: Vec<(f32, f32)> = (0..=24)
        .map(|i| {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            (40.5 + 5.2 * a.cos(), 38.0 + 6.0 * a.sin())
        })
        .collect();
    c.body(&head, false);
    c.pen(&head, PEN);
    c.pen(&[(33.0, 33.0), (48.0, 33.0)], PEN);
    c.pen(&[(36.0, 33.0), (37.0, 27.0), (44.0, 27.0), (45.0, 33.0)], PEN);
    let mut px = Vec::with_capacity(w * h * 4);
    for p in &c.rgb {
        px.extend([p[0].round() as u8, p[1].round() as u8, p[2].round() as u8, 255]);
    }
    Rgba8::new(w as u32, h as u32, px)
}

/// A `w`×`h` window at (`x`, `y`). Goldens stay under 50 KB, so the full frame is rendered and
/// only a window of it (head, hat and striped coat, where every primitive meets) is committed.
fn crop(img: &Rgba8, x: u32, y: u32, w: u32, h: u32) -> Rgba8 {
    let mut px = Vec::with_capacity(w as usize * h as usize * 4);
    for row in y..y + h {
        let a = (row as usize * img.w as usize + x as usize) * 4;
        px.extend_from_slice(&img.px[a..a + w as usize * 4]);
    }
    Rgba8::new(w, h, px)
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens").join(format!("{name}.png"))
}

const TITLE: &str = "Line-art pen: open strokes with round caps and joins, ink wobble, stripe hatch, paper-filled limbs";

#[test]
fn pen_1080p() {
    // figure x 20..100 and y 22..67 at 8 px per unit: the window starts at the head's left
    let img = crop(&render(1920, 1080, 8.0), 640, 100, 640, 360);
    let d = assert_golden(&golden("lineart_pen_1080p"), &img, Tolerance::RENDER, TITLE, "crates/golden/tests/pen.rs (lineart_pen_1080p)");
    eprintln!("lineart_pen_1080p: {d}");
}

#[test]
fn pen_4k() {
    // the 4K frame's window around the head, hat and the top of the coat (16 px per unit)
    let img = crop(&render(3840, 2160, 16.0), 1620, 480, 640, 360);
    let d = assert_golden(&golden("lineart_pen_4k"), &img, Tolerance::RENDER, TITLE, "crates/golden/tests/pen.rs (lineart_pen_4k)");
    eprintln!("lineart_pen_4k: {d}");
}

/// Resolution independence: the 4K frame, averaged 2×2, matches the 1080p frame; the drawing is
/// the same, not merely similar (the wobble lives in figure units, not in pixels).
#[test]
fn pen_is_resolution_independent() {
    let small = render(1920, 1080, 8.0);
    let big = render(3840, 2160, 16.0);
    let mut px = Vec::with_capacity(small.px.len());
    for y in 0..1080usize {
        for x in 0..1920usize {
            for k in 0..3 {
                let at = |dx: usize, dy: usize| u32::from(big.px[((2 * y + dy) * 3840 + 2 * x + dx) * 4 + k]);
                px.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
            px.push(255);
        }
    }
    let down = Rgba8::new(1920, 1080, px);
    let d = diff(&small, &down).expect("same size");
    eprintln!("1080p vs 4K down: {d}");
    assert!(d.psnr >= 32.0 && d.mean_abs < 1.0, "{d}");
}

#[test]
fn pen_frame_is_not_blank_and_deterministic() {
    let a = render(480, 270, 2.0);
    assert_eq!(a, render(480, 270, 2.0), "deterministic");
    let ink = a.px.chunks(4).filter(|p| p[0] < 100).count();
    assert!(ink > 500, "something is drawn: {ink} ink pixels");
    let paper = a.px.chunks(4).filter(|p| p[0] > 245).count();
    assert!(paper > a.px.len() / 8, "paper remains");
}
