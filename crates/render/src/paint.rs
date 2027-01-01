//! The Paint effect (CFA4-IMAGE-INTELLIGENCE-001 K2, K3): clone, heal and erase strokes, drawn on
//! the CPU. Healing is in [`heal`]; strokes that follow a track are moved with it by [`Motion`].
//! The reference for preview and export alike.
//!
//! The dabs of a stroke accumulate (`flow`) into one coverage map whose ceiling is the stroke's
//! `opacity`; the picture is then `dst·(1−f) + src·f` on premultiplied pixels. Clone strokes read
//! outside the picture as "nothing": they leave the destination alone there.
//!
//! The strokes come from a project file, so every number is clamped, non-finite points are
//! skipped and the total work of one effect is bounded.

use cfa4_project::EffectInstance;
use cfa4_project::paint::{
    CloneSource, CloneTime, MAX_COORD, MAX_DIAMETER, MAX_POINTS_PER_STROKE, MAX_STROKES, MAX_TAPER, MAX_TRACK_KEYS, MAX_TRACKS, PRESSURE_CURVE, PaintData,
    PaintPoint, PaintStroke, PaintTool, PaintTrack, RADIAL_COPIES, Symmetry, SymmetryMode,
};
use cfa4_time::Tick;
use rayon::prelude::*;

use crate::Image;
use crate::effects::FxCtx;
use crate::homography::Homography;

mod heal;

/// Dab pixels one effect may visit in one frame (about 500 full 4K frames).
const WORK_LIMIT: u64 = 1 << 32;
/// Other frames one effect may render for time-offset clones in one frame.
const MAX_FRAMES: usize = 8;
/// Points on each side the smoothing averages over at its strongest.
const SMOOTH_WINDOW: f32 = 16.0;
/// A dab smaller than this (a tapered tip, no pressure) paints nothing.
const MIN_RADIUS: f32 = 0.05;

pub fn apply(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let Some(data) = e.paint.as_deref() else { return };
    let scale = cx.mask_scale;
    if img.w == 0 || img.h == 0 || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    // the effect's input, kept once something has been painted over it
    let mut input: Option<Image> = None;
    let mut frames: Vec<(CloneTime, Option<Image>)> = Vec::new();
    let mut work = WORK_LIMIT;
    for s in data.strokes.iter().take(MAX_STROKES) {
        if !s.enabled || s.range.is_some_and(|r| !r.contains(cx.t)) {
            continue;
        }
        // a stroke that follows a track is not drawn where the track knows nothing
        let (track, motion) = match s.follow {
            None => (None, None),
            Some(id) => {
                let Some(track) = track_of(data, id) else { continue };
                let Some(motion) = Motion::new(track, cx.t, scale) else { continue };
                (Some(track), Some(motion))
            }
        };
        let path = path(s, scale);
        // a later copy of a symmetric stroke must not read the earlier copies
        let copies = copies(s.symmetry, scale);
        let reads_strokes = s.clone.is_some_and(|c| c.include_strokes);
        let before = (copies.len() > 1 && reads_strokes).then(|| img.clone());
        for copy in &copies {
            // where this copy lands in the current frame, and how much the track scaled it
            let moved;
            let (drawn, place, grow) = match &motion {
                None => (&path, *copy, 1.0),
                Some(m) => {
                    moved = path
                        .iter()
                        .filter_map(|p| {
                            let (x, y) = copy.apply(p.0, p.1);
                            m.forward(x, y).map(|(x, y)| (x, y, p.2))
                        })
                        .collect::<Vec<_>>();
                    (&moved, Placement::IDENTITY, m.scale)
                }
            };
            let Some(cov) = coverage(s, drawn, &place, scale * grow, img.w, img.h, &mut work) else { continue };
            match (s.tool, s.clone) {
                (PaintTool::Erase, _) => {
                    // nothing painted yet: there is nothing to bring back
                    if let Some(orig) = &input {
                        blend(img, &cov, |x, y| Some(orig.get(x, y)));
                    }
                }
                (PaintTool::Clone | PaintTool::Heal, Some(c)) => {
                    // the source moves with the track too: at the current frame, or at the fixed
                    // source frame. A frame offset has no known source time to follow.
                    let source_motion = match (track, c.time) {
                        (None, _) => None,
                        (Some(_), CloneTime::Same) => motion,
                        (Some(tr), CloneTime::Frame(t)) => match Motion::new(tr, t, scale) {
                            Some(m) => Some(m),
                            None => continue,
                        },
                        (Some(_), CloneTime::Offset(_)) => continue,
                    };
                    if input.is_none() {
                        input = Some(img.clone());
                    }
                    let map = CloneMap::new(&c, scale);
                    // destination pixel centre to source pixel coordinates
                    let read = |x: f32, y: f32| {
                        let (x, y) = match &motion {
                            Some(m) => m.back(x, y)?,
                            None => (x, y),
                        };
                        // a copy reads what the drawn stroke reads, mirrored or turned with it
                        let (x, y) = copy.invert(x, y);
                        let (x, y) = map.at(x, y);
                        match &source_motion {
                            Some(m) => m.forward(x, y),
                            None => Some((x, y)),
                        }
                    };
                    let other = if c.time == CloneTime::Same {
                        None
                    } else {
                        let i = match frames.iter().position(|(t, _)| *t == c.time) {
                            Some(i) => i,
                            None if frames.len() < MAX_FRAMES => {
                                frames.push((c.time, other_frame(c.time, e, cx, img.w, img.h)));
                                frames.len() - 1
                            }
                            None => continue,
                        };
                        let Some((_, Some(from))) = frames.get(i) else { continue };
                        Some(from)
                    };
                    let from = match other {
                        Some(from) => from,
                        None if c.include_strokes => before.as_ref().unwrap_or(img),
                        None => input.as_ref().unwrap_or(img),
                    };
                    if s.tool == PaintTool::Heal {
                        let Some((ring, patch)) = heal::patch(img, from, &cov, &read, &mut work) else { continue };
                        paste_in(img, &cov, &ring, &patch);
                    } else {
                        let patch = sample(from, &cov, &read);
                        paste(img, &cov, &patch);
                    }
                }
                (PaintTool::Clone | PaintTool::Heal, None) => {}
            }
        }
    }
}

fn track_of(data: &PaintData, id: u32) -> Option<&PaintTrack> {
    data.tracks.iter().take(MAX_TRACKS).find(|t| t.id == id).map(|t| &**t).filter(|t| t.keys.len() <= MAX_TRACK_KEYS)
}

/// The motion of a followed track from where the strokes were drawn to one frame, in working
/// pixels.
#[derive(Clone, Copy)]
struct Motion {
    to: Homography,
    from: Homography,
    /// Mean linear scale, for the brush size.
    scale: f32,
}

impl Motion {
    fn new(track: &PaintTrack, t: Tick, scale: f32) -> Option<Self> {
        let usable = |q: [[f32; 2]; 4]| {
            let ok = q.iter().flatten().all(|v| v.is_finite() && v.abs() <= MAX_COORD);
            ok.then(|| q.map(|p| cfa4_geom::Vec2::new(f64::from(p[0] * scale), f64::from(p[1] * scale))))
        };
        let (a, b) = (usable(track.reference)?, usable(track.quad_at(t)?)?);
        let area = |q: &[cfa4_geom::Vec2; 4]| (0..4).map(|i| q[i].x * q[(i + 1) % 4].y - q[(i + 1) % 4].x * q[i].y).sum::<f64>().abs() * 0.5;
        let (before, after) = (area(&a), area(&b));
        if !(before > 1e-6 && after > 1e-6) {
            return None;
        }
        let to = Homography::from_points(&a, &b)?;
        let from = to.inverse()?;
        Some(Self { to, from, scale: finite((after / before).sqrt() as f32, 0.05, 20.0, 1.0) })
    }

    fn map(h: &Homography, x: f32, y: f32) -> Option<(f32, f32)> {
        let p = h.apply(cfa4_geom::Vec2::new(f64::from(x), f64::from(y)))?;
        let (x, y) = (p.x as f32, p.y as f32);
        (x.is_finite() && y.is_finite() && x.abs() <= 1.0e7 && y.abs() <= 1.0e7).then_some((x, y))
    }

    fn forward(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        Self::map(&self.to, x, y)
    }

    fn back(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        Self::map(&self.from, x, y)
    }
}

/// One copy of a symmetric stroke: a mirroring or a turn around `c`, in working pixels. The map is
/// orthogonal, so its inverse is its transpose.
#[derive(Clone, Copy)]
struct Placement {
    m: [f32; 4],
    c: (f32, f32),
}

impl Placement {
    const IDENTITY: Self = Self { m: [1.0, 0.0, 0.0, 1.0], c: (0.0, 0.0) };

    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.c.0, y - self.c.1);
        (self.c.0 + self.m[0] * dx + self.m[1] * dy, self.c.1 + self.m[2] * dx + self.m[3] * dy)
    }

    fn invert(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.c.0, y - self.c.1);
        (self.c.0 + self.m[0] * dx + self.m[2] * dy, self.c.1 + self.m[1] * dx + self.m[3] * dy)
    }
}

/// The stroke as drawn and its symmetric copies.
fn copies(symmetry: Option<Symmetry>, scale: f32) -> Vec<Placement> {
    let mut out = vec![Placement::IDENTITY];
    let Some(s) = symmetry else { return out };
    let c = (finite(s.center[0], -MAX_COORD, MAX_COORD, 0.0) * scale, finite(s.center[1], -MAX_COORD, MAX_COORD, 0.0) * scale);
    match s.mode {
        SymmetryMode::Horizontal => out.push(Placement { m: [-1.0, 0.0, 0.0, 1.0], c }),
        SymmetryMode::Vertical => out.push(Placement { m: [1.0, 0.0, 0.0, -1.0], c }),
        SymmetryMode::Radial(n) => {
            let n = n.clamp(RADIAL_COPIES.0, RADIAL_COPIES.1);
            for i in 1..n {
                let (sin, cos) = (std::f32::consts::TAU * i as f32 / n as f32).sin_cos();
                out.push(Placement { m: [cos, -sin, sin, cos], c });
            }
        }
    }
    out
}

/// The stroke's usable points in working pixels as `(x, y, pressure)`: bad ones skipped, the
/// path evened out and the pressure curve applied.
fn path(s: &PaintStroke, scale: f32) -> Vec<(f32, f32, f32)> {
    let curve = finite(s.brush.pressure_curve, PRESSURE_CURVE.0, PRESSURE_CURVE.1, 1.0);
    let point = |p: &PaintPoint| {
        let ok = p.x.is_finite() && p.y.is_finite() && p.x.abs() <= MAX_COORD && p.y.abs() <= MAX_COORD;
        ok.then(|| {
            let pressure = finite(p.pressure, 0.0, 1.0, 1.0);
            (p.x * scale, p.y * scale, if curve == 1.0 { pressure } else { pressure.powf(curve) })
        })
    };
    let points: Vec<_> = s.points.iter().take(MAX_POINTS_PER_STROKE).filter_map(point).collect();
    let window = (finite(s.brush.smoothing, 0.0, 1.0, 0.0) * SMOOTH_WINDOW).round() as usize;
    if window == 0 || points.len() < 3 {
        return points;
    }
    // a moving average whose window shrinks towards the ends, so they stay where they were drawn
    let mut sums = Vec::with_capacity(points.len() + 1);
    let mut sum = (0.0f64, 0.0f64);
    sums.push(sum);
    for p in &points {
        sum = (sum.0 + f64::from(p.0), sum.1 + f64::from(p.1));
        sums.push(sum);
    }
    let last = points.len() - 1;
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let k = window.min(i).min(last - i);
            let (Some(a), Some(b)) = (sums.get(i - k), sums.get(i + k + 1)) else { return *p };
            let n = (2 * k + 1) as f64;
            (((b.0 - a.0) / n) as f32, ((b.1 - a.1) / n) as f32, p.2)
        })
        .collect()
}

/// The frame a time-offset clone reads, at the working size; `None` outside a clip render.
fn other_frame(time: CloneTime, e: &EffectInstance, cx: &FxCtx<'_>, w: usize, h: usize) -> Option<Image> {
    let env = cx.env?;
    let img = match time {
        CloneTime::Same => return None,
        CloneTime::Offset(n) => {
            let fps = env.frame_rate();
            if !(fps.is_finite() && fps > 0.0) {
                return None;
            }
            env.frame(f64::from(n) / fps, e)
        }
        CloneTime::Frame(t) => env.frame_at_source(t, e),
    }?;
    (img.w == w && img.h == h).then_some(img)
}

/// Coverage of one stroke inside its bounding box.
struct Coverage {
    x0: usize,
    y0: usize,
    w: usize,
    a: Vec<f32>,
}

#[derive(Clone, Copy)]
struct Dab {
    x: f32,
    y: f32,
    r: f32,
    flow: f32,
}

fn finite(v: f32, lo: f32, hi: f32, or: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { or }
}

fn coverage(s: &PaintStroke, path: &[(f32, f32, f32)], copy: &Placement, scale: f32, w: usize, h: usize, work: &mut u64) -> Option<Coverage> {
    let size = finite(s.brush.size, 0.0, MAX_DIAMETER, 0.0) * scale;
    let hardness = finite(s.brush.hardness, 0.0, 1.0, 1.0);
    let opacity = finite(s.brush.opacity, 0.0, 1.0, 0.0);
    let flow = finite(s.brush.flow, 0.0, 1.0, 0.0);
    let spacing = finite(s.brush.spacing, 0.01, 10.0, 0.15);
    if size <= 0.0 || opacity <= 0.0 || flow <= 0.0 {
        return None;
    }
    let taper = (finite(s.brush.taper_in, 0.0, MAX_TAPER, 0.0) * scale, finite(s.brush.taper_out, 0.0, MAX_TAPER, 0.0) * scale);
    let dabs = dabs(s, path, copy, size, spacing, flow, taper, (w, h), *work);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for d in dabs.iter().filter(|d| d.r >= MIN_RADIUS) {
        let [dx0, dy0, dx1, dy1] = dab_box(d, w, h);
        (x0, y0, x1, y1) = (x0.min(dx0), y0.min(dy0), x1.max(dx1), y1.max(dy1));
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let bw = x1 - x0;
    let mut a = vec![0.0f32; bw * (y1 - y0)];
    for d in dabs.iter().filter(|d| d.r >= MIN_RADIUS) {
        let [dx0, dy0, dx1, dy1] = dab_box(d, w, h);
        let area = (dx1 - dx0) as u64 * (dy1 - dy0) as u64;
        if area > *work {
            *work = 0;
            break;
        }
        *work -= area;
        let inner = d.r * hardness;
        for y in dy0..dy1 {
            let fy = y as f32 + 0.5 - d.y;
            let Some(row) = a.get_mut((y - y0) * bw + (dx0 - x0)..(y - y0) * bw + (dx1 - x0)) else { continue };
            for (x, c) in (dx0..dx1).zip(row) {
                let fx = x as f32 + 0.5 - d.x;
                let dist = (fx * fx + fy * fy).sqrt();
                // one pixel of antialiasing at the rim, a smooth fall-off inside a soft brush
                let edge = (d.r + 0.5 - dist).clamp(0.0, 1.0);
                let soft = if dist > inner && d.r > inner {
                    let t = ((d.r - dist) / (d.r - inner)).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                } else {
                    1.0
                };
                let add = d.flow * if hardness >= 1.0 { edge } else { soft.min(edge) };
                *c += add * (1.0 - *c);
            }
        }
    }
    for c in &mut a {
        *c = c.min(1.0) * opacity;
    }
    Some(Coverage { x0, y0, w: bw, a })
}

/// The pixels a dab touches, clipped to the picture: `[x0, y0, x1, y1]`, half open.
fn dab_box(d: &Dab, w: usize, h: usize) -> [usize; 4] {
    let cl = |v: f32, max: usize| if v > 0.0 { (v as usize).min(max) } else { 0 };
    let r = d.r + 1.0;
    [cl((d.x - r).floor(), w), cl((d.y - r).floor(), h), cl((d.x + r).ceil(), w), cl((d.y + r).ceil(), h)]
}

/// Dabs along the stroke's path, `spacing` apart, only those that can touch the picture. Stops
/// once their area would pass `work`.
#[allow(clippy::too_many_arguments)]
fn dabs(
    s: &PaintStroke,
    path: &[(f32, f32, f32)],
    copy: &Placement,
    size: f32,
    spacing: f32,
    flow: f32,
    (taper_in, taper_out): (f32, f32),
    (w, h): (usize, usize),
    work: u64,
) -> Vec<Dab> {
    let distance = |a: (f32, f32, f32), b: (f32, f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len.is_finite() { len } else { 0.0 }
    };
    let total: f32 = if taper_in > 0.0 || taper_out > 0.0 { path.windows(2).map(|p| distance(p[0], p[1])).sum() } else { 0.0 };
    // `at`: the dab's distance from the start of the stroke. A single click is not tapered.
    let taper = |at: f32| {
        let end = |d: f32, over: f32| if over > 0.0 && total > 0.0 { (d / over).clamp(0.0, 1.0) } else { 1.0 };
        end(at, taper_in) * end(total - at, taper_out)
    };
    let dab = |(x, y, p): (f32, f32, f32), at: f32| {
        let (x, y) = copy.apply(x, y);
        Dab { x, y, r: size * 0.5 * if s.brush.pressure_size { p } else { 1.0 } * taper(at), flow: flow * if s.brush.pressure_opacity { p } else { 1.0 } }
    };
    let step = (size * spacing).max(0.5);
    let reach = size * 0.5 + 1.0;
    let area = f64::from(size + 2.0) * f64::from(size + 2.0);
    let max = ((work as f64 / area.min(w as f64 * h as f64).max(1.0)) as usize).min(1_000_000);
    let mut out = Vec::new();
    let mut pts = path.iter().copied();
    let Some(mut last) = pts.next() else { return out };
    out.push(dab(last, 0.0));
    // length of the path before the current segment
    let mut before = 0.0f32;
    // distance already walked since the last dab
    let mut walked = 0.0f32;
    for next in pts {
        let (dx, dy) = (next.0 - last.0, next.1 - last.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 0.0 || !len.is_finite() {
            last = next;
            continue;
        }
        // the part of the segment near the picture (slab clipping), so a far point costs nothing
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        let (from, to) = (copy.apply(last.0, last.1), copy.apply(next.0, next.1));
        for (p, d, hi) in [(from.0, to.0 - from.0, w as f32), (from.1, to.1 - from.1, h as f32)] {
            let (lo, hi) = (-reach, hi + reach);
            if d == 0.0 {
                if p < lo || p > hi {
                    t1 = -1.0;
                }
            } else {
                let (a, b) = ((lo - p) / d, (hi - p) / d);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        let first = step - walked;
        if t1 >= t0 {
            let mut k = ((t0 * len - first) / step).ceil().max(0.0);
            while out.len() < max {
                let at = first + k * step;
                if at > len || at > t1 * len + step {
                    break;
                }
                let t = at / len;
                out.push(dab((last.0 + dx * t, last.1 + dy * t, last.2 + (next.2 - last.2) * t), before + at));
                k += 1.0;
            }
        }
        walked = (walked + len) % step;
        before += len;
        last = next;
    }
    out
}

/// Destination pixel centre to source pixel coordinates.
struct CloneMap {
    anchor: (f32, f32),
    source: (f32, f32),
    m: [f32; 4],
}

impl CloneMap {
    fn new(c: &CloneSource, scale: f32) -> Self {
        let p = |v: [f32; 2]| (finite(v[0], -MAX_COORD, MAX_COORD, 0.0) * scale, finite(v[1], -MAX_COORD, MAX_COORD, 0.0) * scale);
        let zoom = finite(c.scale, cfa4_project::paint::CLONE_SCALE.0, cfa4_project::paint::CLONE_SCALE.1, 1.0);
        let deg = finite(c.rotation, -36_000.0, 36_000.0, 0.0);
        // destination offsets go back through the inverse: a source shown twice as large is read
        // half as fast
        let (sin, cos) = if deg == 0.0 { (0.0, 1.0) } else { (-deg.to_radians()).sin_cos() };
        let k = 1.0 / zoom;
        let flip = if c.mirror { -1.0 } else { 1.0 };
        Self { anchor: p(c.anchor), source: p(c.source), m: [flip * cos * k, flip * -sin * k, sin * k, cos * k] }
    }

    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.anchor.0, y - self.anchor.1);
        (self.source.0 + self.m[0] * dx + self.m[1] * dy, self.source.1 + self.m[2] * dx + self.m[3] * dy)
    }
}

/// Bilinear sample at continuous coordinates (pixel centres at `.5`); `None` outside the picture.
fn bilinear(img: &Image, x: f32, y: f32) -> Option<[f32; 4]> {
    if !(x >= 0.0 && y >= 0.0 && x <= img.w as f32 && y <= img.h as f32) {
        return None;
    }
    let (fx, fy) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
    let (x0, y0) = ((fx as usize).min(img.w - 1), (fy as usize).min(img.h - 1));
    let (x1, y1) = ((x0 + 1).min(img.w - 1), (y0 + 1).min(img.h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let (a, b, c, d) = (img.get(x0, y0), img.get(x1, y0), img.get(x0, y1), img.get(x1, y1));
    Some(std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * tx;
        let bottom = c[i] + (d[i] - c[i]) * tx;
        top + (bottom - top) * ty
    }))
}

/// What a clone stroke reads for every pixel of its box, taken before anything is written.
fn sample(from: &Image, cov: &Coverage, read: &(impl Fn(f32, f32) -> Option<(f32, f32)> + Sync)) -> Vec<Option<[f32; 4]>> {
    let mut out = vec![None; cov.a.len()];
    out.par_chunks_mut(cov.w).zip(cov.a.par_chunks(cov.w)).enumerate().for_each(|(row, (out, a))| {
        for (i, (o, &f)) in out.iter_mut().zip(a).enumerate() {
            if f > 0.0 {
                *o = read((cov.x0 + i) as f32 + 0.5, (cov.y0 + row) as f32 + 0.5).and_then(|(x, y)| bilinear(from, x, y));
            }
        }
    });
    out
}

fn paste(img: &mut Image, cov: &Coverage, patch: &[Option<[f32; 4]>]) {
    blend(img, cov, |x, y| patch.get((y - cov.y0) * cov.w + (x - cov.x0)).copied().flatten());
}

/// [`paste`] of a patch laid out over `area`, a box that holds `cov`'s.
fn paste_in(img: &mut Image, cov: &Coverage, area: &Coverage, patch: &[Option<[f32; 4]>]) {
    blend(img, cov, |x, y| patch.get((y - area.y0) * area.w + (x - area.x0)).copied().flatten());
}

fn blend(img: &mut Image, cov: &Coverage, src: impl Fn(usize, usize) -> Option<[f32; 4]> + Sync) {
    let stride = img.w * 4;
    let rows = cov.a.len() / cov.w;
    img.px.par_chunks_mut(stride).enumerate().skip(cov.y0).take(rows).for_each(|(y, row)| {
        let Some(a) = cov.a.get((y - cov.y0) * cov.w..(y - cov.y0 + 1) * cov.w) else { return };
        for (i, (px, &f)) in row.chunks_exact_mut(4).skip(cov.x0).zip(a).enumerate() {
            if f <= 0.0 {
                continue;
            }
            if let Some(s) = src(cov.x0 + i, y) {
                for (d, s) in px.iter_mut().zip(s) {
                    *d = if f >= 1.0 { s } else { *d + (s - *d) * f };
                }
            }
        }
    });
}

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "paint_heal_tests.rs"]
mod heal_tests;
