//! Evaluates an [`Animation`] at one frame into a tree of nodes in composition pixels.
//!
//! Every path is already transformed (layer, parent chain, precomp, group transforms); the
//! renderer only fills, strokes, masks, mattes and blends. Nodes are listed bottom to top.

use std::cell::Cell;

use cfa4_geom::{Affine, Vec2};
use cfa4_time::{TICKS_PER_SECOND, Tick};

use crate::model::*;
use crate::parse::color4;
/// Most layers, contours and repeater copies one frame produces (bounds nested precomps and
/// repeaters on hostile input); past it the rest of the frame is left out.
pub const FRAME_BUDGET: usize = 2_000_000;

use crate::{MAX_GROUP_DEPTH, MAX_PARENT_CHAIN, MAX_PRECOMP_DEPTH, MAX_REPEAT};

/// One cubic outline: a start point and cubic segments `[control 1, control 2, end]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub closed: bool,
    pub start: [f64; 2],
    pub cubics: Vec<[[f64; 2]; 3]>,
}

/// A trim path as fractions of the outline length (0..1), with the offset in turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trim {
    pub start: f64,
    pub end: f64,
    pub offset: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid([f64; 4]),
    Linear { start: [f64; 2], end: [f64; 2], stops: Vec<(f64, [f64; 4])> },
    Radial { center: [f64; 2], radius: f64, focal: [f64; 2], stops: Vec<(f64, [f64; 4])> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Style {
    Fill(FillRule),
    Stroke { width: f64, cap: LineCap, join: LineJoin, miter: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeNode {
    pub path: Vec<Contour>,
    pub paint: Paint,
    pub style: Style,
    /// 0..1.
    pub opacity: f64,
    pub trim: Option<Trim>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageNode {
    pub id: String,
    /// Image pixels → composition pixels.
    pub transform: Affine,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextNode {
    pub text: String,
    pub font: String,
    pub size: f64,
    pub color: [f64; 4],
    pub justify: u8,
    pub line_height: f64,
    /// Text space (baseline of the first line at 0, 0) → composition pixels.
    pub transform: Affine,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaskNode {
    pub mode: MaskMode,
    pub inverted: bool,
    pub path: Vec<Contour>,
    pub opacity: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerNode {
    pub name: String,
    pub opacity: f64,
    /// Lottie blend mode number (0 normal … 15 luminosity).
    pub blend: u8,
    /// Applied in order; a precomp's bounds come first as an `Add` mask.
    pub masks: Vec<MaskNode>,
    pub matte: Option<(MatteMode, Vec<Node>)>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Layer(LayerNode),
    Shape(ShapeNode),
    Image(ImageNode),
    Text(TextNode),
}

/// The animation at one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub width: f64,
    pub height: f64,
    pub nodes: Vec<Node>,
}

/// The Lottie frame shown `t` after the animation's start.
pub fn frame_at(anim: &Animation, t: Tick) -> f64 {
    anim.in_frame + t.0 as f64 / TICKS_PER_SECOND as f64 * anim.frame_rate
}

/// The animation at Lottie frame `frame` (clamped to the animation's range).
pub fn frame(anim: &Animation, frame: f64) -> Frame {
    let last = (anim.out_frame - 1.0).max(anim.in_frame);
    let t = if frame.is_finite() { frame.clamp(anim.in_frame, last) } else { anim.in_frame };
    let budget = Cell::new(FRAME_BUDGET);
    let nodes = layers(anim, &anim.layers, t, &Affine::IDENTITY, 0, &budget);
    Frame { width: anim.width, height: anim.height, nodes }
}

// ---- property values -------------------------------------------------------------------------

fn bezier_ease(x: f64, (x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> f64 {
    let bez = |t: f64, a: f64, b: f64| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let mut t = x;
    for _ in 0..40 {
        let v = bez(t, x1, x2);
        if (v - x).abs() < 1e-7 {
            break;
        }
        if v < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
    }
    bez(t, y1, y2)
}

fn segment<K>(keys: &[K], t: f64, time: impl Fn(&K) -> f64) -> Option<(&K, Option<(&K, f64)>)> {
    let first = keys.first()?;
    if keys.len() == 1 || t <= time(first) {
        return Some((first, None));
    }
    let idx = keys.partition_point(|k| time(k) <= t);
    let a = keys.get(idx.saturating_sub(1))?;
    let Some(b) = keys.get(idx) else { return Some((a, None)) };
    let span = time(b) - time(a);
    let u = if span > 1e-9 { ((t - time(a)) / span).clamp(0.0, 1.0) } else { 1.0 };
    Some((a, Some((b, u))))
}

/// The value of `p` at frame `t`.
pub fn value(p: &Prop, t: f64) -> Vec<f64> {
    let Some((a, next)) = segment(&p.keys, t, |k| k.time) else { return Vec::new() };
    let Some((b, u)) = next else { return a.value.clone() };
    if a.hold {
        return a.value.clone();
    }
    let n = a.value.len().min(b.value.len());
    let mut out = Vec::with_capacity(n);
    let spatial = a.tangent_out.is_some() || b.tangent_in.is_some();
    let eased = |i: usize| -> f64 {
        let o = a.ease_out.get(i).or(a.ease_out.first()).copied();
        let e = a.ease_in.get(i).or(a.ease_in.first()).copied();
        match (o, e) {
            (Some(o), Some(e)) => bezier_ease(u, o, e),
            _ => u,
        }
    };
    if spatial && n >= 2 {
        let s = eased(0);
        let to = a.tangent_out.clone().unwrap_or_default();
        let ti = b.tangent_in.clone().unwrap_or_default();
        for i in 0..n {
            let p0 = a.value.get(i).copied().unwrap_or(0.0);
            let p3 = b.value.get(i).copied().unwrap_or(0.0);
            let p1 = p0 + to.get(i).copied().unwrap_or(0.0);
            let p2 = p3 + ti.get(i).copied().unwrap_or(0.0);
            let m = 1.0 - s;
            out.push(m * m * m * p0 + 3.0 * m * m * s * p1 + 3.0 * m * s * s * p2 + s * s * s * p3);
        }
        return out;
    }
    for i in 0..n {
        let s = eased(i);
        let (x, y) = (a.value.get(i).copied().unwrap_or(0.0), b.value.get(i).copied().unwrap_or(0.0));
        out.push(x + (y - x) * s);
    }
    out
}

fn v1(p: &Prop, t: f64, d: f64) -> f64 {
    value(p, t).first().copied().unwrap_or(d)
}

fn v2(p: &Prop, t: f64, d: [f64; 2]) -> [f64; 2] {
    let v = value(p, t);
    [v.first().copied().unwrap_or(d[0]), v.get(1).copied().unwrap_or(d[1])]
}

/// The outline of `p` at frame `t`.
pub fn shape_value(p: &ShapeProp, t: f64) -> Bezier {
    let Some((a, next)) = segment(&p.keys, t, |k| k.time) else { return Bezier::default() };
    let Some((b, u)) = next else { return a.value.clone() };
    if a.hold || a.value.vertices.len() != b.value.vertices.len() {
        return a.value.clone();
    }
    let s = if a.linear { u } else { bezier_ease(u, a.ease_out, a.ease_in) };
    let mix = |x: &[[f64; 2]], y: &[[f64; 2]]| x.iter().zip(y).map(|(p, q)| [p[0] + (q[0] - p[0]) * s, p[1] + (q[1] - p[1]) * s]).collect::<Vec<_>>();
    Bezier {
        closed: a.value.closed,
        vertices: mix(&a.value.vertices, &b.value.vertices),
        in_tangents: mix(&a.value.in_tangents, &b.value.in_tangents),
        out_tangents: mix(&a.value.out_tangents, &b.value.out_tangents),
    }
}

/// The matrix of a transform at frame `t`, and its opacity (0..1).
pub fn matrix(tr: &Transform, t: f64) -> (Affine, f64) {
    let anchor = v2(&tr.anchor, t, [0.0, 0.0]);
    let pos = match &tr.position {
        Position::Combined(p) => v2(p, t, [0.0, 0.0]),
        Position::Split(x, y) => [v1(x, t, 0.0), v1(y, t, 0.0)],
    };
    let scale = v2(&tr.scale, t, [100.0, 100.0]);
    let rot = v1(&tr.rotation, t, 0.0);
    let skew = v1(&tr.skew, t, 0.0).clamp(-85.0, 85.0);
    let axis = v1(&tr.skew_axis, t, 0.0);
    let shear = if skew.abs() > 1e-9 {
        let sh = Affine { a: 1.0, b: 0.0, c: (-skew).to_radians().tan(), d: 1.0, e: 0.0, f: 0.0 };
        Affine::rotate_deg(axis).then_apply(&sh).then_apply(&Affine::rotate_deg(-axis))
    } else {
        Affine::IDENTITY
    };
    let m = Affine::translate(pos[0], pos[1])
        .then_apply(&Affine::rotate_deg(rot))
        .then_apply(&shear)
        .then_apply(&Affine::scale(scale[0] / 100.0, scale[1] / 100.0))
        .then_apply(&Affine::translate(-anchor[0], -anchor[1]));
    (m, (v1(&tr.opacity, t, 100.0) / 100.0).clamp(0.0, 1.0))
}

// ---- geometry --------------------------------------------------------------------------------

fn ap(m: &Affine, p: [f64; 2]) -> [f64; 2] {
    let v = m.apply(Vec2::new(p[0], p[1]));
    [v.x, v.y]
}

fn transformed(c: &Contour, m: &Affine) -> Contour {
    Contour { closed: c.closed, start: ap(m, c.start), cubics: c.cubics.iter().map(|s| [ap(m, s[0]), ap(m, s[1]), ap(m, s[2])]).collect() }
}

fn line(a: [f64; 2], b: [f64; 2]) -> [[f64; 2]; 3] {
    [a, b, b]
}

fn bezier_contour(b: &Bezier) -> Option<Contour> {
    let n = b.vertices.len();
    let first = *b.vertices.first()?;
    let mut cubics = Vec::with_capacity(n);
    let segs = if b.closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let j = (i + 1) % n;
        let (Some(p0), Some(p1)) = (b.vertices.get(i), b.vertices.get(j)) else { break };
        let o = b.out_tangents.get(i).copied().unwrap_or([0.0, 0.0]);
        let ii = b.in_tangents.get(j).copied().unwrap_or([0.0, 0.0]);
        cubics.push([[p0[0] + o[0], p0[1] + o[1]], [p1[0] + ii[0], p1[1] + ii[1]], *p1]);
    }
    Some(Contour { closed: b.closed, start: first, cubics })
}

const KAPPA: f64 = 0.552_284_749_830_793_4;

fn ellipse(c: [f64; 2], s: [f64; 2]) -> Contour {
    let (rx, ry) = (s[0].abs() / 2.0, s[1].abs() / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let [x, y] = c;
    Contour {
        closed: true,
        start: [x, y - ry],
        cubics: vec![
            [[x + kx, y - ry], [x + rx, y - ky], [x + rx, y]],
            [[x + rx, y + ky], [x + kx, y + ry], [x, y + ry]],
            [[x - kx, y + ry], [x - rx, y + ky], [x - rx, y]],
            [[x - rx, y - ky], [x - kx, y - ry], [x, y - ry]],
        ],
    }
}

fn rect(c: [f64; 2], s: [f64; 2], r: f64) -> Contour {
    let (w, h) = (s[0].abs() / 2.0, s[1].abs() / 2.0);
    let r = r.clamp(0.0, w.min(h));
    let (l, t, rr, b) = (c[0] - w, c[1] - h, c[0] + w, c[1] + h);
    if r <= 1e-9 {
        return Contour {
            closed: true,
            start: [rr, t],
            cubics: vec![line([rr, t], [rr, b]), line([rr, b], [l, b]), line([l, b], [l, t]), line([l, t], [rr, t])],
        };
    }
    let k = r * KAPPA;
    Contour {
        closed: true,
        start: [rr, t + r],
        cubics: vec![
            line([rr, t + r], [rr, b - r]),
            [[rr, b - r + k], [rr - r + k, b], [rr - r, b]],
            line([rr - r, b], [l + r, b]),
            [[l + r - k, b], [l, b - r + k], [l, b - r]],
            line([l, b - r], [l, t + r]),
            [[l, t + r - k], [l + r - k, t], [l + r, t]],
            line([l + r, t], [rr - r, t]),
            [[rr - r + k, t], [rr, t + r - k], [rr, t + r]],
        ],
    }
}

fn star(star: bool, c: [f64; 2], points: f64, rot: f64, outer: f64, inner: f64) -> Option<Contour> {
    let n = points.round().clamp(0.0, 1000.0) as usize;
    if n < 2 {
        return None;
    }
    let mut pts = Vec::with_capacity(n * 2);
    let steps = if star { n * 2 } else { n };
    for i in 0..steps {
        let r = if star && i % 2 == 1 { inner } else { outer };
        let a = (rot - 90.0).to_radians() + std::f64::consts::TAU * i as f64 / steps as f64;
        pts.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
    }
    let first = *pts.first()?;
    let mut cubics = Vec::with_capacity(steps);
    for i in 0..steps {
        let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % steps)) else { break };
        cubics.push(line(*a, *b));
    }
    Some(Contour { closed: true, start: first, cubics })
}

// ---- shapes ----------------------------------------------------------------------------------

struct Geo {
    contour: Contour,
    trim: Option<Trim>,
}

fn stops(g: &Gradient, t: f64, opacity_scale: f64) -> Vec<(f64, [f64; 4])> {
    let raw = value(&g.stops, t);
    let n = g.count.min(raw.len() / 4);
    let mut out: Vec<(f64, [f64; 4])> = (0..n)
        .filter_map(|i| {
            let s = raw.get(i * 4..i * 4 + 4)?;
            Some((s.first()?.clamp(0.0, 1.0), color4(&[*s.get(1)?, *s.get(2)?, *s.get(3)?, 1.0])))
        })
        .collect();
    let alpha = raw.get(n * 4..).unwrap_or(&[]);
    if alpha.len() >= 4 {
        let pairs: Vec<(f64, f64)> = alpha.chunks_exact(2).filter_map(|c| Some((*c.first()?, *c.get(1)?))).collect();
        for (off, col) in &mut out {
            col[3] = alpha_at(&pairs, *off);
        }
    }
    for (_, c) in &mut out {
        c[3] = (c[3] * opacity_scale).clamp(0.0, 1.0);
    }
    out
}

fn alpha_at(pairs: &[(f64, f64)], x: f64) -> f64 {
    let Some(first) = pairs.first() else { return 1.0 };
    if x <= first.0 {
        return first.1.clamp(0.0, 1.0);
    }
    for w in pairs.windows(2) {
        let (Some(a), Some(b)) = (w.first(), w.get(1)) else { continue };
        if x <= b.0 {
            let span = b.0 - a.0;
            let u = if span > 1e-9 { (x - a.0) / span } else { 1.0 };
            return (a.1 + (b.1 - a.1) * u).clamp(0.0, 1.0);
        }
    }
    pairs.last().map(|p| p.1.clamp(0.0, 1.0)).unwrap_or(1.0)
}

fn gradient_paint(g: &Gradient, t: f64, m: &Affine) -> Paint {
    let s = v2(&g.start, t, [0.0, 0.0]);
    let e = v2(&g.end, t, [100.0, 0.0]);
    let st = stops(g, t, 1.0);
    match g.kind {
        GradientKind::Linear => Paint::Linear { start: ap(m, s), end: ap(m, e), stops: st },
        GradientKind::Radial => {
            let r = ((e[0] - s[0]).powi(2) + (e[1] - s[1]).powi(2)).sqrt();
            let hl = (v1(&g.highlight_length, t, 0.0) / 100.0).clamp(-0.99, 0.99);
            let ha = v1(&g.highlight_angle, t, 0.0).to_radians() + (e[1] - s[1]).atan2(e[0] - s[0]);
            let focal = [s[0] + r * hl * ha.cos(), s[1] + r * hl * ha.sin()];
            let scale = m.determinant().abs().sqrt();
            Paint::Radial { center: ap(m, s), radius: r * scale, focal: ap(m, focal), stops: st }
        }
    }
}

struct ShapeCx<'a> {
    /// Contours and copies still allowed in this frame (bounds nested repeaters).
    budget: &'a Cell<usize>,
    t: f64,
    opacity: f64,
    matrix: &'a Affine,
}

/// Evaluates one shape list: returns the draws (top first) and the geometry for styles above.
fn shape_list(items: &[Shape], cx: &ShapeCx<'_>, depth: usize) -> (Vec<Node>, Vec<Geo>) {
    let mut draws: Vec<Node> = Vec::new();
    let mut geo: Vec<Geo> = Vec::new();
    if depth > MAX_GROUP_DEPTH {
        return (draws, geo);
    }
    let t = cx.t;
    let (local, group_opacity) = match items.iter().rev().find_map(|s| if let Shape::Transform(tr) = s { Some(tr) } else { None }) {
        Some(tr) => {
            let (m, o) = matrix(tr, t);
            (cx.matrix.then_apply(&m), o)
        }
        None => (*cx.matrix, 1.0),
    };
    let opacity = cx.opacity * group_opacity;
    let inner = ShapeCx { budget: cx.budget, t, opacity, matrix: &local };
    for (idx, item) in items.iter().enumerate() {
        if cx.budget.get() == 0 {
            break;
        }
        if matches!(item, Shape::Rect { .. } | Shape::Ellipse { .. } | Shape::Star { .. } | Shape::Path { .. } | Shape::Repeater { .. }) {
            cx.budget.set(cx.budget.get().saturating_sub(1));
        }
        match item {
            Shape::Group { items, .. } => {
                let (d, g) = shape_list(items, &inner, depth + 1);
                draws.extend(d);
                geo.extend(g);
            }
            Shape::Rect { position, size, roundness } => {
                let c = rect(v2(position, t, [0.0, 0.0]), v2(size, t, [0.0, 0.0]), v1(roundness, t, 0.0));
                push_geo(&mut geo, transformed(&c, &local), cx.budget);
            }
            Shape::Ellipse { position, size } => {
                let c = ellipse(v2(position, t, [0.0, 0.0]), v2(size, t, [0.0, 0.0]));
                push_geo(&mut geo, transformed(&c, &local), cx.budget);
            }
            Shape::Star { star: is_star, position, points, rotation, outer_radius, inner_radius } => {
                if let Some(c) =
                    star(*is_star, v2(position, t, [0.0, 0.0]), v1(points, t, 5.0), v1(rotation, t, 0.0), v1(outer_radius, t, 0.0), v1(inner_radius, t, 0.0))
                {
                    push_geo(&mut geo, transformed(&c, &local), cx.budget);
                }
            }
            Shape::Path { shape } => {
                if let Some(c) = bezier_contour(&shape_value(shape, t)) {
                    push_geo(&mut geo, transformed(&c, &local), cx.budget);
                }
            }
            Shape::Fill { color, opacity: o, rule, .. } => {
                let c = color4(&value(color, t));
                draws.push(draw(&geo, Paint::Solid(c), Style::Fill(*rule), opacity * (v1(o, t, 100.0) / 100.0).clamp(0.0, 1.0), cx.budget));
            }
            Shape::GradientFill { gradient, opacity: o, rule, .. } => {
                draws.push(draw(&geo, gradient_paint(gradient, t, &local), Style::Fill(*rule), opacity * (v1(o, t, 100.0) / 100.0).clamp(0.0, 1.0), cx.budget));
            }
            Shape::Stroke { color, opacity: o, style, .. } => {
                let c = color4(&value(color, t));
                draws.push(draw(&geo, Paint::Solid(c), stroke(style, t, &local), opacity * (v1(o, t, 100.0) / 100.0).clamp(0.0, 1.0), cx.budget));
            }
            Shape::GradientStroke { gradient, opacity: o, style, .. } => {
                draws.push(draw(
                    &geo,
                    gradient_paint(gradient, t, &local),
                    stroke(style, t, &local),
                    opacity * (v1(o, t, 100.0) / 100.0).clamp(0.0, 1.0),
                    cx.budget,
                ));
            }
            Shape::Trim { start, end, offset } => {
                let tr = Trim {
                    start: (v1(start, t, 0.0) / 100.0).clamp(0.0, 1.0),
                    end: (v1(end, t, 100.0) / 100.0).clamp(0.0, 1.0),
                    offset: v1(offset, t, 0.0) / 360.0,
                };
                for g in &mut geo {
                    if g.trim.is_none() {
                        g.trim = Some(tr);
                    }
                }
            }
            Shape::Repeater { copies, offset, transform, start_opacity, end_opacity } => {
                let n = v1(copies, t, 1.0).round().clamp(0.0, MAX_REPEAT as f64) as usize;
                let off = v1(offset, t, 0.0).clamp(-(MAX_REPEAT as f64), MAX_REPEAT as f64);
                let before: Vec<Shape> = items.get(..idx).unwrap_or(&[]).iter().filter(|s| !matches!(s, Shape::Transform(_))).cloned().collect();
                let (so, eo) = ((v1(start_opacity, t, 100.0) / 100.0).clamp(0.0, 1.0), (v1(end_opacity, t, 100.0) / 100.0).clamp(0.0, 1.0));
                let mut rdraws = Vec::new();
                let mut rgeo = Vec::new();
                // Copies: the first copy is on the bottom (Lottie's default "above" composite).
                for i in (0..n).rev() {
                    if cx.budget.get() == 0 {
                        break;
                    }
                    cx.budget.set(cx.budget.get().saturating_sub(1));
                    let k = i as f64 + off;
                    let step = repeat_matrix(transform, t, k);
                    let m = local.then_apply(&step);
                    let f = if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
                    let cx_i = ShapeCx { budget: cx.budget, t, opacity: opacity * (so + (eo - so) * f), matrix: &m };
                    let (d, g) = shape_list(&before, &cx_i, depth + 1);
                    rdraws.extend(d);
                    rgeo.extend(g);
                }
                draws = rdraws;
                geo = rgeo;
            }
            Shape::Transform(_) => {}
        }
    }
    (draws, geo)
}

fn repeat_matrix(tr: &Transform, t: f64, k: f64) -> Affine {
    let anchor = v2(&tr.anchor, t, [0.0, 0.0]);
    let pos = match &tr.position {
        Position::Combined(p) => v2(p, t, [0.0, 0.0]),
        Position::Split(x, y) => [v1(x, t, 0.0), v1(y, t, 0.0)],
    };
    let scale = v2(&tr.scale, t, [100.0, 100.0]);
    let rot = v1(&tr.rotation, t, 0.0);
    let sx = (scale[0] / 100.0).powf(k);
    let sy = (scale[1] / 100.0).powf(k);
    let (sx, sy) = (if sx.is_finite() { sx } else { 0.0 }, if sy.is_finite() { sy } else { 0.0 });
    Affine::translate(pos[0] * k, pos[1] * k)
        .then_apply(&Affine::translate(anchor[0], anchor[1]))
        .then_apply(&Affine::rotate_deg(rot * k))
        .then_apply(&Affine::scale(sx, sy))
        .then_apply(&Affine::translate(-anchor[0], -anchor[1]))
}

fn stroke(s: &StrokeStyle, t: f64, m: &Affine) -> Style {
    let w = v1(&s.width, t, 1.0).max(0.0) * m.determinant().abs().sqrt();
    Style::Stroke { width: w.min(100_000.0), cap: s.cap, join: s.join, miter: s.miter }
}

fn push_geo(geo: &mut Vec<Geo>, contour: Contour, budget: &Cell<usize>) {
    let cost = contour.cubics.len().saturating_add(1);
    if budget.get() < cost {
        budget.set(0);
        return;
    }
    budget.set(budget.get() - cost);
    geo.push(Geo { contour, trim: None });
}

fn draw(geo: &[Geo], paint: Paint, style: Style, opacity: f64, budget: &Cell<usize>) -> Node {
    let cost = geo.iter().map(|g| g.contour.cubics.len().saturating_add(1)).fold(0usize, usize::saturating_add);
    if budget.get() < cost {
        budget.set(0);
        return Node::Shape(ShapeNode { path: Vec::new(), trim: None, paint, style, opacity });
    }
    budget.set(budget.get() - cost);
    Node::Shape(ShapeNode { path: geo.iter().map(|g| g.contour.clone()).collect(), trim: geo.iter().find_map(|g| g.trim), paint, style, opacity })
}

// ---- layers ----------------------------------------------------------------------------------

fn layer_time(l: &Layer, t: f64) -> f64 {
    (t - l.start) / l.stretch
}

fn layer_matrix(list: &[Layer], l: &Layer, t: f64) -> Affine {
    let (mut m, _) = matrix(&l.transform, layer_time(l, t));
    let mut parent = l.parent;
    for _ in 0..MAX_PARENT_CHAIN {
        let Some(pi) = parent else { break };
        let Some(p) = list.iter().find(|x| x.index == Some(pi)) else { break };
        let (pm, _) = matrix(&p.transform, layer_time(p, t));
        m = pm.then_apply(&m);
        parent = p.parent;
    }
    m
}

fn layers(anim: &Animation, list: &[Layer], t: f64, base: &Affine, depth: usize, budget: &Cell<usize>) -> Vec<Node> {
    let mut out = Vec::new();
    if depth > MAX_PRECOMP_DEPTH {
        return out;
    }
    // The first layer in the list is on top: draw from the last.
    for (i, l) in list.iter().enumerate().rev() {
        if l.matte_source || t < l.in_frame || t >= l.out_frame {
            continue;
        }
        if budget.get() == 0 {
            break;
        }
        budget.set(budget.get().saturating_sub(1));
        let Some(mut node) = layer_node(anim, list, l, t, base, depth, budget) else { continue };
        if let Some(mode) = l.matte {
            let src = match l.matte_parent {
                Some(ind) => list.iter().find(|x| x.index == Some(ind)),
                None => i.checked_sub(1).and_then(|j| list.get(j)),
            };
            let matte = src.and_then(|s| layer_node(anim, list, s, t, base, depth, budget)).map(|n| vec![Node::Layer(n)]).unwrap_or_default();
            node.matte = Some((mode, matte));
        }
        out.push(Node::Layer(node));
    }
    out
}

fn layer_node(anim: &Animation, list: &[Layer], l: &Layer, t: f64, base: &Affine, depth: usize, budget: &Cell<usize>) -> Option<LayerNode> {
    let lt = layer_time(l, t);
    let m = base.then_apply(&layer_matrix(list, l, t));
    let (_, opacity) = matrix(&l.transform, lt);
    let mut masks: Vec<MaskNode> = l
        .masks
        .iter()
        .filter_map(|mk| {
            let c = bezier_contour(&shape_value(&mk.shape, lt))?;
            Some(MaskNode {
                mode: mk.mode,
                inverted: mk.inverted,
                path: vec![transformed(&c, &m)],
                opacity: (v1(&mk.opacity, lt, 100.0) / 100.0).clamp(0.0, 1.0),
            })
        })
        .collect();
    let children = match &l.kind {
        LayerKind::Null => return None,
        LayerKind::Precomp { id, width, height, time_remap } => {
            let inner = anim.precomps.get(id)?;
            let pt = match time_remap {
                Some(tm) => v1(tm, lt, 0.0) * anim.frame_rate,
                None => lt,
            };
            if *width > 0.0 && *height > 0.0 {
                masks.insert(
                    0,
                    MaskNode {
                        mode: MaskMode::Add,
                        inverted: false,
                        path: vec![transformed(&rect([width / 2.0, height / 2.0], [*width, *height], 0.0), &m)],
                        opacity: 1.0,
                    },
                );
            }
            layers(anim, inner, pt, &m, depth + 1, budget)
        }
        LayerKind::Solid { color, width, height } => {
            let c = rect([width / 2.0, height / 2.0], [*width, *height], 0.0);
            vec![Node::Shape(ShapeNode {
                path: vec![transformed(&c, &m)],
                paint: Paint::Solid(*color),
                style: Style::Fill(FillRule::NonZero),
                opacity: 1.0,
                trim: None,
            })]
        }
        LayerKind::Image { id } => {
            let img = anim.images.get(id)?;
            vec![Node::Image(ImageNode { id: id.clone(), transform: m, width: img.width, height: img.height })]
        }
        LayerKind::Shapes(items) => {
            let (mut d, _) = shape_list(items, &ShapeCx { budget, t: lt, opacity: 1.0, matrix: &m }, 0);
            d.reverse();
            d
        }
        LayerKind::Text(docs) => {
            let doc = docs.iter().rev().find(|(ft, _)| *ft <= lt).or(docs.first()).map(|(_, d)| d)?;
            vec![Node::Text(TextNode {
                text: doc.text.clone(),
                font: doc.font.clone(),
                size: doc.size,
                color: doc.color,
                justify: doc.justify,
                line_height: doc.line_height,
                transform: m,
            })]
        }
    };
    Some(LayerNode { name: l.name.clone(), opacity, blend: l.blend, masks, matte: None, children })
}
