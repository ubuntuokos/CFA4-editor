//! Where every tracked point has to go in the stabilized picture, from the smoothed 3-D camera:
//! step S7d of the "3-D Camera" method of Warp Stabilizer (CFA4-STABILIZER-001 §4b).
//!
//! The method is the one of Liu, Gleicher, Jin, Agarwala, "Content-Preserving Warps for 3D Video
//! Stabilization" (SIGGRAPH 2009), in the form this crate needs: the 3-D points are the
//! triangulated feature tracks, the target positions are their projections by the *smoothed*
//! camera, and the picture is then warped by the mesh that fits those source → target pairs. The
//! mesh fit is the Subspace Warp's own (`vfx::subspace_warp`), which is why this module returns
//! the same [`Smoothed`] pairs the subspace smoothing does: the two methods differ only in where
//! the targets come from.
//!
//! - **Triangulation.** A track seen by cameras `Rₖ, Cₖ` (the [`CameraPath`]) around a frame (±[`WINDOW`]
//!   frames, so the slow drift of the pose chain stays out of it) has the point `X` that
//!   minimises the squared distance to all its rays: `Σ (I − dₖdₖᵀ)(X − Cₖ) = 0`, a 3 × 3 system. A
//!   point is kept when it lies in front of every camera and reprojects within
//!   [`MAX_REPROJECTION`] of the picture width.
//! - **Targets.** `Xs = R̃ₖ (X − C̃ₖ)` projected with the camera. A track that cannot be triangulated
//!   (too little parallax, behind a camera) is moved by the rotation correction alone, as a point
//!   at infinity would be: `R̃ₖ Rₖᵀ` applied to its ray.
//! - **Fall back.** When most steps of the path have no pose or too little parallax, the 3-D path
//!   is not to be trusted: [`Outcome::Fallback`] tells the caller to use the Subspace Warp.
//!   It never returns a bad picture quietly (plan step 7).
//!
//! Everything is arithmetic on plain numbers; nothing is indexed by input data without `get`.

use cfa4_geom::Vec2;

use crate::camera_path::CameraPath;
use crate::camera_smooth::SmoothPath;
use crate::epipolar::{Camera, dot, mat_vec, transpose};
use crate::subspace::Smoothed;
use crate::trajectories::Trajectories;

/// A triangulated point may reproject at most this share of the picture width off its track.
pub const MAX_REPROJECTION: f64 = 0.01;
/// Fewest observations of a track that a triangulation rests on.
const MIN_OBSERVATIONS: usize = 3;
/// Rays must differ by at least this angle (degrees) for a point to be triangulated.
const MIN_PARALLAX_DEG: f64 = 0.3;
/// Frames either side of a frame whose observations triangulate a point.
pub const WINDOW: usize = 10;
/// The 3-D path is used when at least this share of its steps has a pose and enough parallax.
pub const MIN_RELIABLE_STEPS: f64 = 0.5;

/// Why the 3-D path is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Most steps have too little parallax (the camera mostly turned, or the scene is flat).
    LowParallax,
    /// Most steps have no pose at all, or the path does not match the trajectories.
    NoPose,
}

/// The targets, or the order to fall back.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Pairs(Smoothed),
    Fallback(Reason),
}

/// Source → target pairs for every frame, from the camera path `path`, its smoothing `smooth`,
/// and the tracks they came from (`fov_degrees` as in [`crate::camera_path::estimate`]).
pub fn target_pairs(tr: &Trajectories, path: &CameraPath, smooth: &SmoothPath, fov_degrees: f64) -> Outcome {
    let n = tr.frames;
    let Some(cam) = Camera::from_fov(tr.w as f64, tr.h as f64, fov_degrees) else { return Outcome::Fallback(Reason::NoPose) };
    if n < 2 || path.rotations.len() != n || path.centers.len() != n || smooth.rotations.len() != n || smooth.centers.len() != n || path.steps.len() + 1 != n {
        return Outcome::Fallback(Reason::NoPose);
    }
    let good = path.steps.iter().filter(|s| s.ok && !s.low_parallax).count();
    if (good as f64) < MIN_RELIABLE_STEPS * path.steps.len() as f64 {
        let missing = path.steps.iter().filter(|s| !s.ok).count();
        return Outcome::Fallback(if missing * 2 > path.steps.len() { Reason::NoPose } else { Reason::LowParallax });
    }
    let mut frames: Vec<Vec<(Vec2, Vec2)>> = vec![Vec::new(); n];
    for track in &tr.tracks {
        for (k, &p) in track.pts.iter().enumerate() {
            let f = track.start + k;
            // the point is triangulated from the frames around this one only: the chain of poses
            // drifts slowly, but within a few frames it is consistent
            let lo = k.saturating_sub(WINDOW);
            let hi = (k + WINDOW + 1).min(track.pts.len());
            let point = track.pts.get(lo..hi).and_then(|part| triangulate(track.start + lo, part, path, cam, tr.w as f64));
            let (Some(r), Some(rs), Some(cs)) = (path.rotations.get(f), smooth.rotations.get(f), smooth.centers.get(f)) else { continue };
            if !(p.x.is_finite() && p.y.is_finite()) {
                continue;
            }
            let target = match point {
                Some(x) => project(&cam, &mat_vec(rs, [x[0] - cs[0], x[1] - cs[1], x[2] - cs[2]])),
                None => None,
            }
            .or_else(|| {
                // a point at infinity: only the rotation moves it
                let world = mat_vec(&transpose(r), cam.ray(p));
                project(&cam, &mat_vec(rs, world))
            });
            if let (Some(t), Some(slot)) = (target, frames.get_mut(f)) {
                slot.push((p, t));
            }
        }
    }
    Outcome::Pairs(Smoothed { frames })
}

fn project(cam: &Camera, c: &[f64; 3]) -> Option<Vec2> {
    (c[2] > 1e-9).then(|| Vec2::new(cam.focal * c[0] / c[2] + cam.cx, cam.focal * c[1] / c[2] + cam.cy)).filter(|p| p.x.is_finite() && p.y.is_finite())
}

/// The point (in the frame of camera 0) closest to all rays of a track; `None` when it cannot be
/// trusted.
fn triangulate(start: usize, pts: &[Vec2], path: &CameraPath, cam: Camera, width: f64) -> Option<[f64; 3]> {
    if pts.len() < MIN_OBSERVATIONS {
        return None;
    }
    let mut a = [[0.0; 3]; 3];
    let mut b = [0.0; 3];
    let mut rays: Vec<([f64; 3], [f64; 3], usize)> = Vec::with_capacity(pts.len());
    for (k, &p) in pts.iter().enumerate() {
        let f = start + k;
        let (Some(r), Some(c)) = (path.rotations.get(f), path.centers.get(f)) else { return None };
        if !(p.x.is_finite() && p.y.is_finite()) {
            return None;
        }
        let d = mat_vec(&transpose(r), cam.ray(p));
        let n = dot(d, d).sqrt();
        if !(n.is_finite() && n > 1e-12) {
            return None;
        }
        let d = d.map(|v| v / n);
        for i in 0..3 {
            for j in 0..3 {
                let m = if i == j { 1.0 } else { 0.0 } - d[i] * d[j];
                a[i][j] += m;
                b[i] += m * c[j];
            }
        }
        rays.push((d, *c, f));
    }
    // the rays must fan out
    let first = rays.first()?.0;
    let widest = rays.iter().map(|(d, _, _)| dot(first, *d).clamp(-1.0, 1.0).acos().to_degrees()).fold(0.0_f64, f64::max);
    if widest < MIN_PARALLAX_DEG {
        return None;
    }
    let x = solve3(&a, b)?;
    // in front of every camera, and reprojecting onto the track
    let mut err = 0.0;
    for (k, &p) in pts.iter().enumerate() {
        let f = start + k;
        let (r, c) = (path.rotations.get(f)?, path.centers.get(f)?);
        let q = mat_vec(r, [x[0] - c[0], x[1] - c[1], x[2] - c[2]]);
        let pr = project(&cam, &q)?;
        err += ((pr.x - p.x).powi(2) + (pr.y - p.y).powi(2)).sqrt();
    }
    let mean = err / pts.len() as f64;
    (mean.is_finite() && mean <= MAX_REPROJECTION * width && x.iter().all(|v| v.is_finite())).then_some(x)
}

/// `a·x = b` for a 3 × 3 system by Cramer's rule; `None` when (nearly) singular.
fn solve3(a: &[[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(a);
    let scale = a.iter().flatten().map(|v| v.abs()).fold(0.0_f64, f64::max).powi(3);
    if d.is_nan() || d.abs() <= 1e-12 * scale.max(1e-300) {
        return None;
    }
    let mut out = [0.0; 3];
    for (col, o) in out.iter_mut().enumerate() {
        let mut m = *a;
        for (row, r) in m.iter_mut().enumerate() {
            r[col] = b[row];
        }
        *o = det(&m) / d;
    }
    Some(out)
}

#[cfg(test)]
#[path = "camera_warp_tests.rs"]
mod tests;
