//! The Ink layer on the render path (CFA4-DIGITAL-DRAWING-001 D5): the pen strokes of a
//! `LayerContent::Ink` layer drawn with the open-line renderer of CFA4-LINEART-001 L2b
//! ([`crate::graphic_clip::raster_open_lines`]), so there is no second line renderer.
//!
//! Strokes are drawn in their order: a run of pen strokes with the same colour and opacity is one
//! open-line raster, an eraser run takes the ink away from what is drawn before it. The layer's
//! own opacity applies to the finished layer. Until the app-level brush profile exists (D4b), a
//! point's pressure sets its width linearly between 10 % and 100 % of the stroke's width; a stroke
//! with no pressure is drawn at its width.

use cfa4_project::graphic::{InkProps, LayerContent, LayerSpec};
use cfa4_project::graphic_ink::{InkBrush, InkStroke};
use cfa4_text::raster::Xform;

use crate::graphic_clip::{LayerRaster, composite_raster, raster_open_lines};
use crate::image::Image;
use crate::open_line::{OpenLines, OpenStroke, StrokePoint};

/// The smallest share of a stroke's width a point drawn with no pressure at all gets.
const MIN_WIDTH_SHARE: f32 = 0.1;

fn lines_of(run: &[&InkStroke]) -> OpenLines {
    let strokes = run
        .iter()
        .map(|s| {
            let pressed = s.has_pressure();
            OpenStroke {
                width: s.width,
                points: s
                    .points
                    .iter()
                    .map(|p| StrokePoint {
                        x: p.x,
                        y: p.y,
                        width: if pressed {
                            Some(s.width * (MIN_WIDTH_SHARE + (1.0 - MIN_WIDTH_SHARE) * p.pressure.unwrap_or(1.0).clamp(0.0, 1.0)))
                        } else {
                            None
                        },
                    })
                    .collect(),
            }
        })
        .collect();
    OpenLines { strokes, wobble: None }
}

/// The ink's box `[x0, y0, x1, y1]` in layer pixels; `[0; 4]` when there is none.
pub fn bounds(ink: &InkProps) -> [f32; 4] {
    let all: Vec<&InkStroke> = ink.strokes.iter().collect();
    lines_of(&all).bounds()
}

fn srgb_hex(c: &str) -> Option<[f32; 3]> {
    let h = c.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|x| cfa4_color::srgb_to_linear(f32::from(x) / 255.0));
    Some([v(0)?, v(2)?, v(4)?])
}

/// Rasterise an Ink layer with layer→device transform `m`, clipped to a `cw`×`ch` canvas.
pub fn raster_ink(spec: &LayerSpec, ink: &InkProps, m: &Xform, cw: usize, ch: usize) -> Option<LayerRaster> {
    if !spec.enabled || spec.transform.opacity <= 0.0 || ink.strokes.is_empty() {
        return None;
    }
    // runs of strokes that draw the same way
    let mut runs: Vec<(bool, [f32; 4], Vec<&InkStroke>)> = Vec::new();
    for s in &ink.strokes {
        let erase = s.brush == InkBrush::Eraser;
        let [r, g, b] = if erase { [1.0; 3] } else { srgb_hex(&s.color)? };
        let a = if erase { 1.0 } else { s.opacity.clamp(0.0, 1.0) };
        let key = [r, g, b, a];
        match runs.last_mut() {
            Some((e, k, v)) if *e == erase && *k == key => v.push(s),
            _ => runs.push((erase, key, vec![s])),
        }
    }
    let mut part = spec.clone();
    part.transform.opacity = 1.0;
    part.appearance.strokes.clear();
    part.appearance.background = None;
    part.appearance.shadow = None;
    part.appearance.glow = None;
    part.appearance.gradient = None;
    let mut rasters: Vec<(bool, LayerRaster)> = Vec::new();
    for (erase, key, run) in &runs {
        part.appearance.fill = Some(*key);
        if let Some(r) = raster_open_lines(&part, &lines_of(run), m, cw, ch) {
            rasters.push((*erase, r));
        }
    }
    // the box that holds every run, on the canvas
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for (_, r) in &rasters {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x.saturating_add(i32::try_from(r.img.w).unwrap_or(0)));
        y1 = y1.max(r.y.saturating_add(i32::try_from(r.img.h).unwrap_or(0)));
    }
    let (x0, y0) = (x0.max(0), y0.max(0));
    let (x1, y1) = (x1.min(i32::try_from(cw).unwrap_or(i32::MAX)), y1.min(i32::try_from(ch).unwrap_or(i32::MAX)));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut img = Image::new((x1 - x0) as usize, (y1 - y0) as usize);
    for (erase, r) in &rasters {
        if !erase {
            composite_raster(&mut img, r, -x0, -y0);
            continue;
        }
        // an eraser run takes away what is under its coverage
        let (rx, ry) = (r.x - x0, r.y - y0);
        for sy in 0..r.img.h {
            let y = ry + sy as i32;
            if y < 0 || y >= img.h as i32 {
                continue;
            }
            for sx in 0..r.img.w {
                let x = rx + sx as i32;
                if x < 0 || x >= img.w as i32 {
                    continue;
                }
                let a = r.img.px.get((sy * r.img.w + sx) * 4 + 3).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let at = (y as usize * img.w + x as usize) * 4;
                if let Some(d) = img.px.get_mut(at..at + 4) {
                    d.iter_mut().for_each(|v| *v *= 1.0 - a);
                }
            }
        }
    }
    let op = spec.transform.opacity.clamp(0.0, 1.0);
    if op < 1.0 {
        img.px.iter_mut().for_each(|v| *v *= op);
    }
    Some(LayerRaster { x: x0, y: y0, img })
}

/// `true` when `spec` is an Ink layer.
pub fn is_ink(spec: &LayerSpec) -> bool {
    matches!(spec.content, LayerContent::Ink(_))
}
