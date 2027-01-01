//! Lines, arrows and connectors in graphic clips (CFA4-EXPLAINER-VIDEO-001 EX-1).
//!
//! A line is a shape layer with an open polyline. Its ink is a filled outline (thickness, round
//! joints, arrow or dot ends), so fill, strokes, shadow, glow and reveal work as for any shape.
//! A tied end ([`Connector`](cfa4_project::graphic_design::Connector)) is put on its target
//! layer's box by [`resolve_connectors`], after pins, groups and the camera, so it follows the
//! target as it moves. Every number here comes from project data: what is not finite is dropped,
//! coordinates and vertex counts are bounded.

use cfa4_geom::Vec2;
use cfa4_project::graphic::{LINE_MAX_POINTS, LayerContent, LayerSpec, SHAPE_LINE, ShapeProps};
use cfa4_project::graphic_design::LineEnd;

use crate::graphic_clip::{layer_local_bounds, layer_matrix};

/// Coordinates further from the layer origin than this are clamped.
const LIMIT: f32 = 1.0e6;
/// Sides of the polygon drawn for a joint or a dot.
const ROUND: usize = 24;

/// The line's vertices in layer pixels: its finite points (a horizontal line across Size when it
/// has fewer than two), turned at right angles when it is an untied two-point elbow line.
pub fn line_points(s: &ShapeProps) -> Vec<[f32; 2]> {
    let mut pts: Vec<[f32; 2]> = s
        .points
        .iter()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .take(LINE_MAX_POINTS)
        .map(|p| [p[0].clamp(-LIMIT, LIMIT), p[1].clamp(-LIMIT, LIMIT)])
        .collect();
    if pts.len() < 2 {
        let w = if s.size.0.is_finite() { (s.size.0 / 2.0).clamp(0.0, LIMIT) } else { 0.0 };
        pts = vec![[-w, 0.0], [w, 0.0]];
    }
    match pts.as_slice() {
        &[a, b] if s.line.elbow => {
            let horizontal = (b[0] - a[0]).abs() >= (b[1] - a[1]).abs();
            elbow(a, b, horizontal, horizontal)
        }
        _ => pts,
    }
}

/// A right-angled route from `a` to `b` that leaves `a` and enters `b` horizontally or not.
fn elbow(a: [f32; 2], b: [f32; 2], from_h: bool, to_h: bool) -> Vec<[f32; 2]> {
    let mut v = match (from_h, to_h) {
        (true, true) => {
            let x = (a[0] + b[0]) / 2.0;
            vec![a, [x, a[1]], [x, b[1]], b]
        }
        (false, false) => {
            let y = (a[1] + b[1]) / 2.0;
            vec![a, [a[0], y], [b[0], y], b]
        }
        (true, false) => vec![a, [b[0], a[1]], b],
        (false, true) => vec![a, [a[0], b[1]], b],
    };
    v.dedup();
    v
}

/// A closed contour wound clockwise on screen, so overlapping parts add up under non-zero winding.
fn add(path: &mut cfa4_text::Path, mut pts: Vec<(f32, f32)>) {
    if cfa4_text::Path::polygon(&pts).signed_area() < 0.0 {
        pts.reverse();
    }
    path.extend(&cfa4_text::Path::polygon(&pts));
}

fn dot(path: &mut cfa4_text::Path, c: [f32; 2], r: f32) {
    let pts = (0..ROUND)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / ROUND as f32;
            (c[0] + a.cos() * r, c[1] + a.sin() * r)
        })
        .collect();
    add(path, pts);
}

/// Draw the cap at `tip`, coming from `prev`; returns where the line's body should end.
fn cap(path: &mut cfa4_text::Path, kind: u32, tip: [f32; 2], prev: [f32; 2], width: f32) -> [f32; 2] {
    let (dx, dy) = (tip[0] - prev[0], tip[1] - prev[1]);
    let len = dx.hypot(dy);
    match kind {
        1 if len > 0.0 => {
            let (ux, uy) = (dx / len, dy / len);
            let head = (width * 3.0).max(10.0);
            let half = (width * 1.8).max(6.0);
            let base = [tip[0] - ux * head, tip[1] - uy * head];
            add(path, vec![(tip[0], tip[1]), (base[0] - uy * half, base[1] + ux * half), (base[0] + uy * half, base[1] - ux * half)]);
            // the body stops inside the head, so its square end does not show past the tip
            let back = (head * 0.8).min(len);
            [tip[0] - ux * back, tip[1] - uy * back]
        }
        2 => {
            dot(path, tip, (width * 1.5).max(5.0));
            tip
        }
        _ => tip,
    }
}

/// The filled outline of a line layer in layer pixels.
pub fn line_path(s: &ShapeProps) -> cfa4_text::Path {
    let mut pts = line_points(s);
    let width = if s.line.width.is_finite() { s.line.width.max(0.0) } else { 0.0 };
    let mut path = cfa4_text::Path::new();
    if width <= 0.0 {
        return path;
    }
    let n = pts.len();
    if let (Some(&first), Some(&second), Some(&last), Some(&before)) = (pts.first(), pts.get(1), pts.last(), pts.get(n.saturating_sub(2))) {
        let start = cap(&mut path, s.line.start_cap, first, second, width);
        let end = cap(&mut path, s.line.end_cap, last, before, width);
        if let Some(p) = pts.first_mut() {
            *p = start;
        }
        if let Some(p) = pts.last_mut() {
            *p = end;
        }
    }
    let half = width / 2.0;
    for seg in pts.windows(2) {
        let &[a, b] = seg else { continue };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len <= 0.0 {
            continue;
        }
        let (nx, ny) = (-dy / len * half, dx / len * half);
        add(&mut path, vec![(a[0] + nx, a[1] + ny), (b[0] + nx, b[1] + ny), (b[0] - nx, b[1] - ny), (a[0] - nx, a[1] - ny)]);
    }
    for &joint in pts.iter().skip(1).take(pts.len().saturating_sub(2)) {
        dot(&mut path, joint, half);
    }
    path
}

/// The layer a tied end may follow: another layer with a box that is not itself a line (so ties
/// cannot go round in a circle).
pub fn connectable(spec: &LayerSpec) -> bool {
    match &spec.content {
        LayerContent::Shape(s) => s.shape != SHAPE_LINE,
        LayerContent::Text(_) | LayerContent::Media(_) => true,
        LayerContent::Group(_) | LayerContent::Camera(_) | LayerContent::Ink(_) => false,
    }
}

/// The edge middles (left, top, right, bottom) and the centre of a layer's box on the canvas.
fn anchors(spec: &LayerSpec) -> ([Vec2; 4], Vec2) {
    // a text's background card is part of its box: a line ends at the card, not under it
    let pad = match (&spec.content, spec.appearance.background) {
        (LayerContent::Text(_), Some((_, pad, _))) if pad.is_finite() => pad.max(0.0),
        _ => 0.0,
    };
    let [x0, y0, x1, y1] = layer_local_bounds(spec);
    let m = layer_matrix(spec);
    let at = |x: f32, y: f32| m.apply(Vec2::new(f64::from(x), f64::from(y)));
    let [tl, tr, br, bl] = [at(x0 - pad, y0 - pad), at(x1 + pad, y0 - pad), at(x1 + pad, y1 + pad), at(x0 - pad, y1 + pad)];
    let mid = |a: Vec2, b: Vec2| Vec2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    ([mid(tl, bl), mid(tl, tr), mid(tr, br), mid(bl, br)], mid(tl, br))
}

/// Where a tied end may go: one edge when it names one, else all four.
fn candidates(end: LineEnd, specs: &[LayerSpec]) -> Option<(Vec<Vec2>, Vec2)> {
    if end.uid == 0 {
        return None;
    }
    let target = specs.iter().find(|s| s.uid == end.uid && connectable(s))?;
    let (mids, centre) = anchors(target);
    let list = match end.side {
        side @ 1..=4 => mids.get(side as usize - 1).copied().into_iter().collect(),
        _ => mids.to_vec(),
    };
    Some((list, centre))
}

fn nearest(a: &[Vec2], b: &[Vec2]) -> Option<(usize, usize)> {
    let mut best = None;
    for (i, p) in a.iter().enumerate() {
        for (j, q) in b.iter().enumerate() {
            let d = (*p - *q).length();
            if d.is_finite() && best.is_none_or(|(_, _, bd)| d < bd) {
                best = Some((i, j, d));
            }
        }
    }
    best.map(|(i, j, _)| (i, j))
}

/// The tied line at `spec` as layer-pixel points, or `None` when neither target is there (the
/// line is then drawn where its own points are).
fn tied_points(spec: &LayerSpec, shape: &ShapeProps, specs: &[LayerSpec]) -> Option<Vec<[f32; 2]>> {
    let from = shape.line.connect.from.and_then(|e| candidates(e, specs));
    let to = shape.line.connect.to.and_then(|e| candidates(e, specs));
    if from.is_none() && to.is_none() {
        return None;
    }
    let m = layer_matrix(spec);
    let inv = m.inverse()?;
    let mut untied = shape.clone();
    untied.line.elbow = false;
    let mut pts: Vec<Vec2> = line_points(&untied).iter().map(|p| m.apply(Vec2::new(f64::from(p[0]), f64::from(p[1])))).collect();
    let (first, last) = (*pts.first()?, *pts.last()?);
    // the end it heads for: the next vertex, or the other end's candidates for a plain line
    let two = pts.len() == 2;
    let a_list = from.as_ref().map_or_else(|| vec![first], |f| f.0.clone());
    let b_list = to.as_ref().map_or_else(|| vec![last], |t| t.0.clone());
    let (a, b) = if two {
        let (i, j) = nearest(&a_list, &b_list)?;
        (*a_list.get(i)?, *b_list.get(j)?)
    } else {
        let (i, _) = nearest(&a_list, pts.get(1..2)?)?;
        let (j, _) = nearest(&b_list, pts.get(pts.len() - 2..pts.len() - 1)?)?;
        (*a_list.get(i)?, *b_list.get(j)?)
    };
    if let Some(p) = pts.first_mut() {
        *p = a;
    }
    if let Some(p) = pts.last_mut() {
        *p = b;
    }
    if two && shape.line.elbow {
        // leave and enter square to the edge used; a free end along the longer distance
        let across = (b.x - a.x).abs() >= (b.y - a.y).abs();
        let horizontal = |p: Vec2, centre: Option<Vec2>| centre.map_or(across, |c| (p.x - c.x).abs() >= (p.y - c.y).abs());
        let from_h = horizontal(a, from.as_ref().map(|f| f.1));
        let to_h = horizontal(b, to.as_ref().map(|t| t.1));
        let f = |v: Vec2| [v.x as f32, v.y as f32];
        pts = elbow(f(a), f(b), from_h, to_h).iter().map(|p| Vec2::new(f64::from(p[0]), f64::from(p[1]))).collect();
    }
    let local: Vec<[f32; 2]> = pts
        .iter()
        .map(|p| {
            let q = inv.apply(*p);
            [q.x as f32, q.y as f32]
        })
        .collect();
    local.iter().all(|p| p[0].is_finite() && p[1].is_finite()).then_some(local)
}

/// Put every tied line end on its target.
pub(crate) fn resolve_connectors(specs: &mut [LayerSpec]) {
    for i in 0..specs.len() {
        let Some(spec) = specs.get(i) else { continue };
        let LayerContent::Shape(shape) = &spec.content else { continue };
        if shape.shape != SHAPE_LINE || !shape.line.connect.any() {
            continue;
        }
        let Some(points) = tied_points(spec, shape, specs) else { continue };
        if let Some(LayerContent::Shape(s)) = specs.get_mut(i).map(|s| &mut s.content) {
            s.points = points;
            // routed already
            s.line.elbow = false;
        }
    }
}
