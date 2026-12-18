//! Planar tracker: follow a flat surface (a screen, a sign, a wall) as it moves and changes
//! perspective, and report where its four corners are in every frame — the path a corner-pin
//! effect needs.
//!
//! Each step tracks the corner features inside the plane's quad from one frame to the next with
//! the pyramidal Lucas–Kanade tracker of [`crate::track`] (forward–backward checked), fits a
//! homography to the surviving point pairs with the robust fit of [`crate::homography`]
//! (RANSAC + least squares, Hartley & Zisserman §4.8) and moves the four corners with it. A
//! step is refused (the track ends) when too few features agree, or the moved quad is no longer
//! a sane quadrilateral: not convex, almost no area, or its area changed by more than a factor
//! of two in one frame.

use crate::homography::{Homography, fit_robust};
use crate::track::{Prepared, track_pairs};
use cfa4_geom::Vec2;

/// Smallest area of the quad, in pixels² of the analysis frame.
const MIN_AREA: f64 = 64.0;
/// Most the quad's area may change in one frame (factor).
const MAX_AREA_STEP: f64 = 2.0;
/// Corner coordinates beyond this are nonsense (pixels of the analysis frame).
const FAR: f64 = 1.0e6;

/// One step's result.
#[derive(Clone, Debug)]
pub struct PlaneStep {
    /// Maps the previous frame's pixels to this frame's.
    pub homography: Homography,
    /// The four corners in this frame, in the order they were given.
    pub corners: [Vec2; 4],
    /// Point pairs the homography rests on, and how many were tracked.
    pub inliers: usize,
    pub tracked: usize,
}

/// Signed area of a quad (shoelace); the sign is its winding.
fn signed_area(q: &[Vec2; 4]) -> f64 {
    (0..4).map(|i| q[i].x * q[(i + 1) % 4].y - q[(i + 1) % 4].x * q[i].y).sum::<f64>() * 0.5
}

/// Whether `q` is a convex quadrilateral with a usable area (finite, near, not folded over).
pub fn is_sane(q: &[Vec2; 4]) -> bool {
    if q.iter().any(|p| !p.x.is_finite() || !p.y.is_finite() || p.x.abs() > FAR || p.y.abs() > FAR) {
        return false;
    }
    let area = signed_area(q);
    if area.abs() < MIN_AREA {
        return false;
    }
    // every turn goes the same way as the winding
    (0..4).all(|i| {
        let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        cross * area > 0.0
    })
}

/// Follow the plane whose corners are `corners` in frame `a` to frame `b`. `None` when the plane
/// is lost (see the module notes).
pub fn track_plane(a: &Prepared, b: &Prepared, corners: &[Vec2; 4]) -> Option<PlaneStep> {
    if !is_sane(corners) {
        return None;
    }
    let (src, dst, _) = track_pairs(a, b, corners)?;
    let (homography, inliers) = fit_robust(&src, &dst)?;
    let moved = [homography.apply(corners[0])?, homography.apply(corners[1])?, homography.apply(corners[2])?, homography.apply(corners[3])?];
    if !is_sane(&moved) {
        return None;
    }
    let ratio = signed_area(&moved).abs() / signed_area(corners).abs();
    if !ratio.is_finite() || !(1.0 / MAX_AREA_STEP..=MAX_AREA_STEP).contains(&ratio) {
        return None;
    }
    Some(PlaneStep { homography, corners: moved, inliers, tracked: src.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Gray;

    fn hash(x: i64, y: i64) -> f32 {
        let mut v = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        v ^= v >> 31;
        ((v >> 40) as f32) / (1u64 << 24) as f32
    }

    /// Smooth value noise: texture at two scales.
    fn texture(u: f64, v: f64, seed: i64) -> f32 {
        let octave = |cell: f64, off: i64| {
            let (fu, fv) = (u / cell, v / cell);
            let (iu, iv) = (fu.floor(), fv.floor());
            let (tu, tv) = ((fu - iu) as f32, (fv - iv) as f32);
            let (tu, tv) = (tu * tu * (3.0 - 2.0 * tu), tv * tv * (3.0 - 2.0 * tv));
            let h = |a: i64, b: i64| hash(iu as i64 + a + seed + off, iv as i64 + b + seed);
            let top = h(0, 0) + (h(1, 0) - h(0, 0)) * tu;
            let bot = h(0, 1) + (h(1, 1) - h(0, 1)) * tu;
            top + (bot - top) * tv
        };
        0.15 + 0.45 * octave(9.0, 0) + 0.25 * octave(4.0, 777) + 0.1 * octave(2.0, 1555)
    }

    const PLANE_W: f64 = 180.0;
    const PLANE_H: f64 = 120.0;

    /// A frame: a textured plane (`PLANE_W`×`PLANE_H` in its own coordinates) seen through `pose`
    /// (plane → frame), over a different static background.
    fn frame(pose: &Homography) -> Gray {
        let (w, h) = (360usize, 280usize);
        let inv = pose.inverse().expect("invertible pose");
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let p = inv.apply(Vec2::new(x as f64, y as f64));
                let v = match p {
                    Some(p) if p.x >= 0.0 && p.y >= 0.0 && p.x < PLANE_W && p.y < PLANE_H => texture(p.x, p.y, 0),
                    _ => 0.1 + 0.5 * texture(x as f64, y as f64, 5000) * 0.6,
                };
                px.push(v);
            }
        }
        Gray::new(w, h, px)
    }

    fn corners_of(pose: &Homography) -> [Vec2; 4] {
        [(0.0, 0.0), (PLANE_W, 0.0), (PLANE_W, PLANE_H), (0.0, PLANE_H)].map(|(x, y)| pose.apply(Vec2::new(x, y)).expect("corner"))
    }

    /// Pose at step `k`: a drift, a slight turn and a little perspective that grows.
    fn pose(k: usize) -> Homography {
        let t = k as f64;
        let (c, s) = ((0.01 * t).cos(), (0.01 * t).sin());
        Homography([[c, -s, 70.0 + 2.0 * t], [s, c, 60.0 + 1.0 * t], [0.00004 * t, 0.00002 * t, 1.0]])
    }

    #[test]
    fn follows_a_plane_through_a_changing_view() {
        let mut prev = Prepared::new(frame(&pose(0)));
        let mut corners = corners_of(&pose(0));
        for k in 1..=10 {
            let next = Prepared::new(frame(&pose(k)));
            let step = track_plane(&prev, &next, &corners).unwrap_or_else(|| panic!("lost at step {k}"));
            let truth = corners_of(&pose(k));
            for (got, want) in step.corners.iter().zip(&truth) {
                assert!((*got - *want).length() < 2.0, "step {k}: corner {got:?} should be {want:?}");
            }
            assert!(step.inliers >= 10 && step.inliers <= step.tracked);
            corners = step.corners;
            prev = next;
        }
    }

    #[test]
    fn a_flat_or_unrelated_picture_loses_the_plane() {
        let a = Prepared::new(frame(&pose(0)));
        let corners = corners_of(&pose(0));
        let flat = Prepared::new(Gray::new(360, 280, vec![0.5; 360 * 280]));
        assert!(track_plane(&a, &flat, &corners).is_none());
        let other = Prepared::new(Gray::new(360, 280, (0..360 * 280).map(|i| hash(i as i64, 3)).collect()));
        assert!(track_plane(&a, &other, &corners).is_none());
    }

    #[test]
    fn a_hostile_quad_is_refused_not_a_panic() {
        let a = Prepared::new(frame(&pose(0)));
        let good = corners_of(&pose(0));
        let mut nan = good;
        nan[2] = Vec2::new(f64::NAN, 1.0);
        assert!(track_plane(&a, &a, &nan).is_none());
        let mut far = good;
        far[1] = Vec2::new(1.0e12, 0.0);
        assert!(track_plane(&a, &a, &far).is_none());
        // a bow-tie (two corners swapped), a line, a point
        assert!(track_plane(&a, &a, &[good[0], good[2], good[1], good[3]]).is_none());
        assert!(track_plane(&a, &a, &[good[0], good[1], good[1], good[0]]).is_none());
        assert!(track_plane(&a, &a, &[good[0]; 4]).is_none());
        // tiny
        let tiny = [Vec2::new(5.0, 5.0), Vec2::new(9.0, 5.0), Vec2::new(9.0, 9.0), Vec2::new(5.0, 9.0)];
        assert!(track_plane(&a, &a, &tiny).is_none());
    }

    #[test]
    fn saneness_checks_winding_and_convexity() {
        let sq = [Vec2::new(0.0, 0.0), Vec2::new(20.0, 0.0), Vec2::new(20.0, 20.0), Vec2::new(0.0, 20.0)];
        assert!(is_sane(&sq));
        // either winding is fine
        assert!(is_sane(&[sq[3], sq[2], sq[1], sq[0]]));
        // a dart (one corner pushed inside) is not convex
        assert!(!is_sane(&[sq[0], sq[1], Vec2::new(5.0, 5.0), sq[3]]));
    }
}
