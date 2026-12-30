//! Pen drawing for the animated line-art layer (CFA4-LINEART-001, phase L2): open strokes with
//! round caps and joins, ink wobble in the geometry, and the stripe hatch.
//!
//! The original line-art look is built from open pen lines, which a closed-outline rasteriser
//! cannot draw, and it wobbles them with a raster filter. Both are redone here as geometry, so
//! they are resolution independent, deterministic and identical on the CPU and GPU paths (the
//! compositor only ever sees the finished coverage mask).
//!
//! Everything is pure and total: non-finite points are dropped, sizes are bounded, and no input
//! panics (docs/rules/never-crash.md).

use crate::raster::{Mask, Path};

/// Upper bound on the points of one polyline after resampling.
pub const MAX_POINTS: usize = 100_000;

fn finite(p: (f32, f32)) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

/// The polyline without non-finite points and without consecutive duplicates.
fn clean(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::with_capacity(points.len().min(MAX_POINTS));
    for &p in points.iter().filter(|&&p| finite(p)).take(MAX_POINTS) {
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    out
}

fn area(c: &[(f32, f32)]) -> f32 {
    let n = c.len();
    (0..n)
        .map(|i| {
            let (a, b) = (c[i], c[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f32>()
        / 2.0
}

/// Add `c` as a contour with positive orientation, so that overlapping contours add up to a
/// union under the rasteriser's non-zero winding rule.
fn push_oriented(path: &mut Path, mut c: Vec<(f32, f32)>) {
    if area(&c) < 0.0 {
        c.reverse();
    }
    path.contours.push(c);
}

/// A disc as a polygon, with a vertex count that keeps the chord error below about 0.05 px.
fn disc(c: (f32, f32), r: f32) -> Vec<(f32, f32)> {
    let n = if r > 0.05 { ((std::f32::consts::PI / (1.0 - 0.05 / r).clamp(-1.0, 0.999).acos()).ceil() as usize).clamp(8, 96) } else { 8 };
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect()
}

/// An open stroke of `width` along `points`, with round caps and round joins: each segment is a
/// rectangle and each vertex a disc, all unioned by the non-zero fill. A single point is a dot;
/// an empty polyline or a non-positive or non-finite `width` is an empty path. Fill the result
/// with [`crate::raster::fill`].
pub fn stroke_polyline(points: &[(f32, f32)], width: f32) -> Path {
    let mut path = Path::new();
    let pts = clean(points);
    if pts.is_empty() || !(width.is_finite() && width > 0.0) {
        return path;
    }
    let r = width / 2.0;
    for &p in &pts {
        push_oriented(&mut path, disc(p, r));
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy);
        if l <= f32::EPSILON {
            continue;
        }
        let (nx, ny) = (-dy / l * r, dx / l * r);
        push_oriented(&mut path, vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]);
    }
    path
}

/// An open stroke whose width changes along it (a pressure-sensitive pen): `points` are
/// `(x, y, width)`. Each point is a disc of its own width and each segment a trapezoid between
/// the two end discs, all unioned by the non-zero fill, so the stroke has round caps and joins and
/// no gaps. With the same width at every point the result is exactly [`stroke_polyline`]'s.
/// Points with a non-finite coordinate are dropped, a non-finite or negative width counts as 0
/// (no disc at that point, the stroke tapers to nothing there); an empty input is an empty path.
pub fn stroke_polyline_var(points: &[(f32, f32, f32)]) -> Path {
    let mut path = Path::new();
    let mut pts: Vec<(f32, f32, f32)> = Vec::with_capacity(points.len().min(MAX_POINTS));
    for &(x, y, w) in points.iter().filter(|p| p.0.is_finite() && p.1.is_finite()).take(MAX_POINTS) {
        let w = if w.is_finite() && w > 0.0 { w } else { 0.0 };
        if pts.last().is_none_or(|l| (l.0, l.1) != (x, y)) {
            pts.push((x, y, w));
        }
    }
    if pts.iter().all(|p| p.2 <= 0.0) {
        return path;
    }
    for &(x, y, w) in &pts {
        if w > 0.0 {
            push_oriented(&mut path, disc((x, y), w / 2.0));
        }
    }
    for q in pts.windows(2) {
        let (a, b) = (q[0], q[1]);
        if a.2 <= 0.0 && b.2 <= 0.0 {
            continue;
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy);
        if l <= f32::EPSILON {
            continue;
        }
        let (ux, uy) = (-dy / l, dx / l);
        let (ra, rb) = (a.2 / 2.0, b.2 / 2.0);
        push_oriented(
            &mut path,
            vec![(a.0 + ux * ra, a.1 + uy * ra), (b.0 + ux * rb, b.1 + uy * rb), (b.0 - ux * rb, b.1 - uy * rb), (a.0 - ux * ra, a.1 - uy * ra)],
        );
    }
    path
}

/// Insert points so that no segment is longer than `max_step` (so the wobble can follow the
/// line). Returns at most [`MAX_POINTS`] points; a non-positive `max_step` returns the cleaned
/// polyline unchanged.
pub fn resample(points: &[(f32, f32)], max_step: f32) -> Vec<(f32, f32)> {
    let pts = clean(points);
    if !(max_step.is_finite() && max_step > 0.0) || pts.len() < 2 {
        return pts;
    }
    let mut out = Vec::with_capacity(pts.len());
    out.push(pts[0]);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let room = MAX_POINTS.saturating_sub(out.len() + 1);
        let n = ((l / max_step).ceil() as usize).clamp(1, room.max(1));
        for i in 1..=n {
            let t = i as f32 / n as f32;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
        if out.len() >= MAX_POINTS {
            break;
        }
    }
    out
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth 2-D value noise in 0..1, deterministic for a `seed`; the lattice has unit spacing.
/// Non-finite input gives 0.5.
pub fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    if !(x.is_finite() && y.is_finite()) || x.abs() > 1.0e6 || y.abs() > 1.0e6 {
        return 0.5;
    }
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (xi as i32, yi as i32);
    let top = hash(xi, yi, seed) + (hash(xi + 1, yi, seed) - hash(xi, yi, seed)) * sx;
    let bot = hash(xi, yi + 1, seed) + (hash(xi + 1, yi + 1, seed) - hash(xi, yi + 1, seed)) * sx;
    top + (bot - top) * sy
}

/// Ink wobble: displace each point by smooth noise sampled at its own position (`frequency`
/// lattice cells per unit), by at most `amplitude / 2` along each axis. The same drawing space
/// position always moves the same way, so a given `seed` is stable between frames and at any
/// resolution, and neighbouring lines wobble together as they do under a displacement filter.
/// The original uses `amplitude` 0.45 and `frequency` 0.6 in figure units.
pub fn wobble(points: &[(f32, f32)], seed: u32, amplitude: f32, frequency: f32) -> Vec<(f32, f32)> {
    let (a, f) = if amplitude.is_finite() && frequency.is_finite() { (amplitude, frequency) } else { (0.0, 0.0) };
    clean(points)
        .into_iter()
        .map(|(x, y)| {
            let dx = (value_noise(x * f, y * f, seed) - 0.5) * a;
            let dy = (value_noise(x * f, y * f, seed.wrapping_add(1)) - 0.5) * a;
            (x + dx, y + dy)
        })
        .collect()
}

/// The stripe hatch of striped clothes as a coverage mask: bands of ink 1.0 high every 2.2 units,
/// rotated by -12 degrees (the original pattern, in figure units). The pixel (`px`, `py`) is at
/// figure position `((px - ox) / scale, (py - oy) / scale)`. Each pixel averages 4x4 samples, so
/// the edges are anti-aliased. A non-positive or non-finite `scale` gives an empty mask.
pub fn hatch(w: usize, h: usize, scale: f32, ox: f32, oy: f32) -> Mask {
    let mut m = Mask::new(w, h);
    if !(scale.is_finite() && scale > 0.0 && ox.is_finite() && oy.is_finite()) {
        return m;
    }
    let (sin, cos) = (12.0f32.to_radians().sin(), 12.0f32.to_radians().cos());
    for y in 0..h {
        for x in 0..w {
            let mut hit = 0u32;
            for j in 0..4 {
                for i in 0..4 {
                    let fx = (x as f32 + (i as f32 + 0.5) / 4.0 - ox) / scale;
                    let fy = (y as f32 + (j as f32 + 0.5) / 4.0 - oy) / scale;
                    // rotate(-12) in pattern space: the pattern's y of a point is the point
                    // rotated by +12 degrees
                    let py = -fx * sin + fy * cos;
                    if py.rem_euclid(2.2) < 1.0 {
                        hit += 1;
                    }
                }
            }
            m.a[y * w + x] = hit as f32 / 16.0;
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::fill;

    fn cover(path: &Path, w: usize, h: usize) -> Mask {
        fill(path, w, h, 0.0, 0.0)
    }

    #[test]
    fn open_stroke_has_round_caps_and_no_square_corner() {
        // horizontal line from x=10 to x=30 at y=20, width 6 (radius 3)
        let m = cover(&stroke_polyline(&[(10.0, 20.0), (30.0, 20.0)], 6.0), 40, 40);
        assert!(m.get(20, 20) > 0.99, "body");
        assert!(m.get(20, 22) > 0.99 && m.get(20, 17) > 0.99, "within the radius across the line");
        assert!(m.get(20, 24) < 0.01 && m.get(20, 15) < 0.01, "outside the radius");
        assert!(m.get(8, 20) > 0.99, "cap extends one radius past the end");
        assert!(m.get(6, 20) < 0.01, "but not further");
        // a square cap would cover the corner pixel (7, 17) (centre 2.5 px off on both axes,
        // 3.5 px from the end point, outside the radius of 3); a round one does not
        assert!(m.get(7, 17) < 0.2, "round, not square: corner {}", m.get(7, 17));
        assert!(m.get(32, 22) < 0.2);
    }

    #[test]
    fn joins_are_round_and_the_union_never_exceeds_one() {
        // an L: right then down, width 8 (radius 4), corner at (20, 10)
        let m = cover(&stroke_polyline(&[(5.0, 10.0), (20.0, 10.0), (20.0, 25.0)], 8.0), 40, 40);
        assert!(m.a.iter().all(|&v| (0.0..=1.0).contains(&v)), "coverage in range (no double counting)");
        assert!(m.get(20, 10) > 0.99);
        assert!(m.get(22, 8) > 0.99, "outer corner is round, inside the radius: {}", m.get(22, 8));
        assert!(m.get(23, 6) < 0.2, "a mitred corner would reach (23, 6); a round join does not: {}", m.get(23, 6));
        assert!(m.get(16, 14) > 0.99, "inner corner covered once");
    }

    #[test]
    fn orientation_of_the_input_does_not_matter() {
        let a = cover(&stroke_polyline(&[(5.0, 5.0), (30.0, 12.0), (10.0, 30.0)], 5.0), 40, 40);
        let b = cover(&stroke_polyline(&[(10.0, 30.0), (30.0, 12.0), (5.0, 5.0)], 5.0), 40, 40);
        let worst = a.a.iter().zip(&b.a).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
        assert!(worst < 0.02, "reversed polyline draws the same line: {worst}");
    }

    #[test]
    fn a_point_is_a_dot_and_nonsense_is_empty() {
        let dot = cover(&stroke_polyline(&[(20.0, 20.0)], 8.0), 40, 40);
        assert!(dot.get(20, 20) > 0.99 && dot.get(22, 20) > 0.99 && dot.get(26, 20) < 0.01);
        for bad in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            assert!(stroke_polyline(&[(1.0, 1.0), (9.0, 9.0)], bad).contours.is_empty());
        }
        assert!(stroke_polyline(&[], 3.0).contours.is_empty());
        let junk = stroke_polyline(&[(f32::NAN, 1.0), (4.0, f32::INFINITY), (2.0, 2.0), (2.0, 2.0)], 2.0);
        assert_eq!(junk.contours.len(), 1, "only the one finite point survives");
        let _ = cover(&stroke_polyline(&[(1e30, 1e30), (-1e30, 5.0)], 2.0), 8, 8);
    }

    #[test]
    fn resample_bounds_the_step_and_the_size() {
        let r = resample(&[(0.0, 0.0), (10.0, 0.0), (10.0, 4.0)], 0.8);
        assert!(r.windows(2).all(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) <= 0.8 + 1e-4));
        assert_eq!(r.first(), Some(&(0.0, 0.0)));
        assert_eq!(r.last(), Some(&(10.0, 4.0)));
        assert!(resample(&[(0.0, 0.0), (1e9, 0.0)], 0.001).len() <= MAX_POINTS);
        assert_eq!(resample(&[(0.0, 0.0), (5.0, 0.0)], 0.0).len(), 2);
        assert_eq!(resample(&[(1.0, 2.0)], 1.0), vec![(1.0, 2.0)]);
    }

    #[test]
    fn wobble_is_bounded_deterministic_and_position_based() {
        let line = resample(&[(0.0, 0.0), (40.0, 10.0)], 0.5);
        let a = wobble(&line, 7, 0.45, 0.6);
        assert_eq!(a, wobble(&line, 7, 0.45, 0.6), "deterministic");
        assert_ne!(a, wobble(&line, 8, 0.45, 0.6), "the seed changes it");
        assert!(a.iter().zip(&line).all(|(p, q)| (p.0 - q.0).abs() <= 0.225 + 1e-5 && (p.1 - q.1).abs() <= 0.225 + 1e-5));
        assert!(a.iter().zip(&line).any(|(p, q)| (p.0 - q.0).abs() > 0.01), "it does move");
        // two lines through the same place move identically there
        let b = wobble(&[(20.0, 5.0)], 7, 0.45, 0.6);
        let c = wobble(&[(20.0, 5.0), (3.0, 3.0)], 7, 0.45, 0.6);
        assert_eq!(b[0], c[0]);
        // smooth: neighbouring points differ little
        assert!(a.windows(2).all(|w| (w[1].0 - w[0].0 - 0.5 * 40.0 / 41.2).abs() < 0.2));
        assert_eq!(wobble(&[(1.0, 2.0)], 1, f32::NAN, 1.0), vec![(1.0, 2.0)]);
        assert_eq!(wobble(&[(1.0, 2.0)], 1, 0.0, 0.6), vec![(1.0, 2.0)]);
    }

    #[test]
    fn value_noise_is_in_range_and_smooth() {
        let mut lo = 1.0f32;
        let mut hi = 0.0f32;
        for i in 0..2000 {
            let v = value_noise(i as f32 * 0.137, i as f32 * 0.071, 3);
            assert!((0.0..=1.0).contains(&v));
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!(hi - lo > 0.5, "uses the range");
        assert!((value_noise(1.0, 1.0, 5) - value_noise(1.0001, 1.0, 5)).abs() < 0.01, "continuous");
        assert_eq!(value_noise(f32::NAN, 0.0, 1), 0.5);
        assert_eq!(value_noise(1e12, 0.0, 1), 0.5);
    }

    #[test]
    fn hatch_has_the_original_duty_and_is_antialiased() {
        let m = hatch(220, 220, 10.0, 0.0, 0.0); // 10 px per unit: 22 px period, 10 px band
        let mean = m.a.iter().sum::<f32>() / m.a.len() as f32;
        assert!((mean - 1.0 / 2.2).abs() < 0.02, "ink fraction 1.0/2.2: {mean}");
        assert!(m.a.iter().any(|&v| v > 0.0 && v < 1.0), "soft edges");
        assert!(m.a.iter().all(|&v| (0.0..=1.0).contains(&v)));
        // bands run 12 degrees off horizontal: moving along x the phase drifts
        let col0: f32 = (0..220).map(|y| m.get(0, y)).sum();
        let col200: f32 = (0..220).map(|y| m.get(200, y)).sum();
        assert!((col0 - col200).abs() < 12.0, "duty is the same everywhere");
        assert!((0..220).any(|y| (m.get(0, y) > 0.5) != (m.get(200, y) > 0.5)), "bands are tilted");
        assert!(hatch(8, 8, 0.0, 0.0, 0.0).a.iter().all(|&v| v == 0.0));
        assert!(hatch(8, 8, f32::NAN, 0.0, 0.0).a.iter().all(|&v| v == 0.0));
        assert!(hatch(0, 5, 1.0, 0.0, 0.0).a.is_empty());
    }
}

#[cfg(test)]
mod var_tests {
    use super::*;
    use crate::raster::fill;

    #[test]
    fn constant_width_equals_the_plain_stroke() {
        let pts = [(5.0f32, 5.0f32), (30.0, 12.0), (10.0, 30.0), (10.0, 30.0), (22.0, 35.0)];
        let var: Vec<(f32, f32, f32)> = pts.iter().map(|&(x, y)| (x, y, 5.0)).collect();
        assert_eq!(stroke_polyline_var(&var).contours, stroke_polyline(&pts, 5.0).contours);
    }

    #[test]
    fn width_follows_the_points_with_round_ends_and_no_gap() {
        // 4 -> 12 wide over 40 units along y = 20
        let m = fill(&stroke_polyline_var(&[(10.0, 20.0, 4.0), (50.0, 20.0, 12.0)]), 70, 40, 0.0, 0.0);
        assert!(m.get(11, 21) > 0.99 && m.get(11, 23) < 0.01, "thin end: radius 2");
        assert!(m.get(49, 24) > 0.99 && m.get(49, 27) < 0.01, "thick end: radius 6");
        assert!(m.get(30, 20) > 0.99 && (24..=41).all(|x| m.get(x, 20) > 0.99), "continuous");
        assert!(m.get(54, 20) > 0.99 && m.get(58, 20) < 0.01, "round cap of the thick end");
    }

    #[test]
    fn hostile_input_is_an_empty_or_bounded_path() {
        assert!(stroke_polyline_var(&[]).contours.is_empty());
        assert!(stroke_polyline_var(&[(f32::NAN, 1.0, 3.0), (1.0, f32::INFINITY, 3.0)]).contours.is_empty());
        assert!(stroke_polyline_var(&[(1.0, 1.0, 0.0), (5.0, 5.0, -2.0), (9.0, 9.0, f32::NAN)]).contours.is_empty());
        assert!(!stroke_polyline_var(&[(1.0, 1.0, 3.0)]).contours.is_empty(), "a single point is a dot");
        let many: Vec<(f32, f32, f32)> = (0..(MAX_POINTS + 50)).map(|i| (i as f32, 0.0, 2.0)).collect();
        assert!(stroke_polyline_var(&many).contours.len() <= 2 * MAX_POINTS);
    }
}
