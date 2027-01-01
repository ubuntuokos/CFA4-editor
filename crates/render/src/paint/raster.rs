//! Brush strokes of the Paint effect (CFA4-IMAGE-INTELLIGENCE-001 K2.3), painted with the raster
//! engine of `cfa4-brush` on a canvas of their own and composited over the picture.
//!
//! A stroke does not read the picture, so what it paints is kept from frame to frame.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use cfa4_brush::{Brush, Point, Stroke, TILE_SIZE};
use cfa4_project::paint::{MAX_DIAMETER, MAX_PRESETS, MAX_TAPER, PaintData, PaintStroke};
use rayon::prelude::*;

use super::{Placement, finite};
use crate::Image;

/// Most engine events of one stroke.
const MAX_EVENTS: f32 = 100_000.0;
/// Seconds assumed between two samples that carry no time.
const DEFAULT_DT: f64 = 0.01;
/// Pixels of all kept patches.
const CACHE_PIXELS: usize = 16 << 20;

/// What one stroke (or one symmetric copy of it) paints: premultiplied linear light.
pub(super) struct Patch {
    x0: usize,
    y0: usize,
    w: usize,
    px: Vec<[f32; 4]>,
}

impl Patch {
    pub(super) fn composite(&self, img: &mut Image) {
        if self.w == 0 {
            return;
        }
        let stride = img.w * 4;
        let rows = self.px.len() / self.w;
        img.px.par_chunks_mut(stride).skip(self.y0).take(rows).zip(self.px.par_chunks(self.w)).for_each(|(row, patch)| {
            for (d, s) in row.chunks_exact_mut(4).skip(self.x0).zip(patch) {
                if s[3] > 0.0 {
                    let under = 1.0 - s[3];
                    for (d, s) in d.iter_mut().zip(s) {
                        *d = s + *d * under;
                    }
                }
            }
        });
    }
}

struct Kept {
    stroke: Weak<PaintStroke>,
    preset: Weak<String>,
    key: (u32, usize, usize, usize),
    cost: u64,
    patch: Arc<Patch>,
}

static CACHE: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

/// The patch of copy `n` of a brush stroke, `None` when it paints nothing. `work` is charged the
/// same whether the patch was kept or painted anew, so the limit does not depend on the cache.
#[allow(clippy::too_many_arguments)]
pub(super) fn patch(
    data: &PaintData,
    s: &Arc<PaintStroke>,
    path: &[(f32, f32, f32)],
    copy: &Placement,
    n: usize,
    scale: f32,
    w: usize,
    h: usize,
    work: &mut u64,
) -> Option<Arc<Patch>> {
    let raster = s.raster?;
    let preset = data.presets.iter().take(MAX_PRESETS).nth(usize::try_from(raster.preset).ok()?)?;
    let key = (scale.to_bits(), w, h, n);
    let same = |k: &Kept| k.key == key && std::ptr::eq(k.stroke.as_ptr(), Arc::as_ptr(s)) && std::ptr::eq(k.preset.as_ptr(), Arc::as_ptr(preset));
    let kept = CACHE.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|k| same(k)).map(|k| (k.cost, k.patch.clone()));
    if let Some((cost, patch)) = kept {
        *work = work.checked_sub(cost)?;
        return Some(patch);
    }
    let mut brush = Brush::from_myb(preset.as_bytes()).ok()?;
    brush.set_color(hsv(raster.color)).ok()?;
    let b = &s.brush;
    let size = finite(b.size, 0.0, MAX_DIAMETER, 0.0) * scale;
    let opacity = finite(b.opacity, 0.0, 1.0, 0.0);
    let flow = finite(b.flow, 0.0, 1.0, 0.0) * brush.opacity();
    let spacing = finite(b.spacing, 0.01, 10.0, 0.15);
    if size <= 0.0 || opacity <= 0.0 || flow <= 0.0 || path.is_empty() {
        return None;
    }
    brush.set_hardness(finite(b.hardness, 0.0, 1.0, 1.0));
    brush.set_spacing(spacing);

    let points = events(s, path, copy, size, scale);
    let length: f32 = points.windows(2).map(|p| distance((p[0].x, p[0].y), (p[1].x, p[1].y))).sum();
    // dab pixels this stroke will visit, roughly
    let dab = f64::from(size + 2.0).powi(2).min(w as f64 * h as f64);
    let cost = (f64::from(length / (size * spacing).max(0.5) + 1.0) * dab).min(u64::MAX as f64) as u64;
    *work = work.checked_sub(cost)?;

    let mut stroke = Stroke::new(brush, u32::try_from(w).ok()?, u32::try_from(h).ok()?).ok()?;
    for p in &points {
        let pressed = |on: bool| if on { p.pressure } else { 1.0 };
        stroke.set_dab(size * 0.5 * pressed(b.pressure_size) * p.taper, flow * pressed(b.pressure_opacity) * if p.taper > 0.0 { 1.0 } else { 0.0 });
        stroke.push(Point { x: p.x, y: p.y, pressure: p.pressure, tilt: [0.0, 0.0], dt: p.dt }).ok()?;
    }
    let canvas = stroke.finish().ok()?;

    // the painted box, clipped to the picture
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for ((tx, ty), _) in canvas.tiles() {
        let (x, y) = (tx as usize * TILE_SIZE, ty as usize * TILE_SIZE);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max((x + TILE_SIZE).min(w)), y1.max((y + TILE_SIZE).min(h)));
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let bw = x1 - x0;
    let mut px = vec![[0.0f32; 4]; bw * (y1 - y0)];
    let k = opacity / f32::from(1u16 << 15);
    for ((tx, ty), tile) in canvas.tiles() {
        let (ox, oy) = (tx as usize * TILE_SIZE, ty as usize * TILE_SIZE);
        for (y, row) in (oy..y1).zip(tile.iter()) {
            for (x, v) in (ox..x1).zip(row.iter()) {
                if let Some(out) = px.get_mut((y - y0) * bw + (x - x0)) {
                    *out = v.map(|c| (f32::from(c) * k).min(1.0));
                }
            }
        }
    }
    let patch = Arc::new(Patch { x0, y0, w: bw, px });
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache.retain(|k| k.stroke.strong_count() > 0 && k.preset.strong_count() > 0 && !same(k));
    let mut held: usize = cache.iter().map(|k| k.patch.px.len()).sum::<usize>() + patch.px.len();
    while held > CACHE_PIXELS && !cache.is_empty() {
        held -= cache.remove(0).patch.px.len();
    }
    if held <= CACHE_PIXELS {
        cache.push(Kept { stroke: Arc::downgrade(s), preset: Arc::downgrade(preset), key, cost, patch: patch.clone() });
    }
    Some(patch)
}

struct Event {
    x: f32,
    y: f32,
    pressure: f32,
    /// Size factor of the tapered ends.
    taper: f32,
    dt: f64,
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len.is_finite() { len } else { 0.0 }
}

/// The stroke as engine events: the path cut into short steps, so that taper and pressure change
/// smoothly and no single event asks for too many dabs.
fn events(s: &PaintStroke, path: &[(f32, f32, f32)], copy: &Placement, size: f32, scale: f32) -> Vec<Event> {
    let taper_in = finite(s.brush.taper_in, 0.0, MAX_TAPER, 0.0) * scale;
    let taper_out = finite(s.brush.taper_out, 0.0, MAX_TAPER, 0.0) * scale;
    let total: f32 = path.windows(2).map(|p| distance((p[0].0, p[0].1), (p[1].0, p[1].1))).sum();
    let taper = |at: f32| {
        let end = |d: f32, over: f32| if over > 0.0 && total > 0.0 { (d / over).clamp(0.0, 1.0) } else { 1.0 };
        end(at, taper_in) * end(total - at, taper_out)
    };
    let step = (size * 0.25).max(1.0).max(total / MAX_EVENTS);
    // the time between the two samples a segment joins, split over its steps
    let times: Vec<f64> = s
        .points
        .iter()
        .take(path.len())
        .zip(s.points.iter().skip(1))
        .map(|(a, b)| (b.time.0.saturating_sub(a.time.0).max(0) as f64 / cfa4_time::TICKS_PER_SECOND as f64).min(1.0))
        .collect();
    let event = |x: f32, y: f32, pressure: f32, at: f32, dt: f64| {
        let (x, y) = copy.apply(x, y);
        Event { x, y, pressure, taper: taper(at), dt }
    };
    let Some(&first) = path.first() else { return Vec::new() };
    let mut out = vec![event(first.0, first.1, first.2, 0.0, DEFAULT_DT)];
    let mut before = 0.0;
    for (i, pair) in path.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let len = distance((a.0, a.1), (b.0, b.1));
        let steps = (len / step).ceil().clamp(1.0, MAX_EVENTS);
        let dt = times.get(i).copied().filter(|t| *t > 0.0).unwrap_or(DEFAULT_DT) / f64::from(steps);
        for k in 1..=steps as usize {
            if out.len() >= MAX_EVENTS as usize {
                return out;
            }
            let t = k as f32 / steps;
            out.push(event(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t, before + len * t, dt));
        }
        before += len;
    }
    // a click: a very short line leaves a dot
    if total <= 0.0 {
        out.push(event(first.0 + (size * s.brush.spacing.clamp(0.01, 10.0) * 1.5).max(1.0), first.1, first.2, 0.0, 0.1));
    }
    out
}

/// sRGB to the hue, saturation and value the engine's colour settings take.
fn hsv(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| finite(v, 0.0, 1.0, 0.0));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [(h / 6.0).clamp(0.0, 1.0), if max > 0.0 { d / max } else { 0.0 }, max]
}
