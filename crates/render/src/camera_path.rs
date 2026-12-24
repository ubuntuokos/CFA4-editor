//! The 3-D camera path of a clip, from its feature trajectories: step S7b of the "3-D Camera"
//! method of Warp Stabilizer (CFA4-STABILIZER-001 §4b).
//!
//! 1. **Relative poses.** For every pair of consecutive frames the trajectories alive in both give
//!    correspondences; [`crate::epipolar::relative_pose`] returns the rotation and the unit
//!    translation direction between the two cameras. A pair that has no pose (too few points,
//!    no consistent geometry) is marked `ok = false`; the path then assumes no motion for that step
//!    and later stages must not trust it.
//! 2. **A common scale.** A translation direction has no length. The first step is set to length
//!    one; every later step takes its length from the points seen in three consecutive frames: the
//!    depth of such a point in the middle camera, triangulated from the step before and from the
//!    step after, must agree (`τₖ = τₖ₋₁ · median(dₐ / d_b)`).
//! 3. **A bounded refinement.** Each length is then polished by at most [`REFINE_STEPS`] golden-
//!    section steps on the truncated reprojection error of the points triangulated one step
//!    earlier, seen in the next frame; the median estimate is kept when the search does not lower
//!    the cost. No full bundle adjustment (R1.14c; the measurement decides whether one is needed).
//! 4. **Low parallax.** A step whose correspondences a single homography explains as well as the
//!    essential matrix (the camera mostly turned, or the scene is flat) has an unreliable
//!    translation: it is flagged `low_parallax`, which makes the 3-D stabilizer fall back to the
//!    Subspace Warp path (plan step 7).
//!
//! Conventions as in [`crate::epipolar`]: camera `i` sees a world point `X` (the frame of camera 0)
//! as `Rᵢ·X + tᵢ`; the camera centre is `Cᵢ = −Rᵢᵀ·tᵢ`. The path is in the units of the first
//! step. Pure arithmetic on plain numbers (R2.4): bounded loops, no indexing by input data.

use cfa4_geom::Vec2;

use crate::epipolar::{Camera, M3, RelativePose, depths, dot, mat_mul, mat_vec, relative_pose, transpose};
use crate::homography;
use crate::trajectories::Trajectories;

/// Golden-section steps spent on each step's length.
pub const REFINE_STEPS: usize = 20;
/// A step's length may differ from the one before by at most this factor (either way).
const MAX_RATIO: f64 = 5.0;
/// Fewest points seen in three consecutive frames that a scale estimate rests on.
const MIN_SCALE_POINTS: usize = 6;
/// A reprojection error is capped at this many pixels, so one bad track cannot pull the length.
const ERROR_CAP_PX: f64 = 3.0;
/// The homography explaining this share of the essential matrix' inliers flags low parallax.
const FLAT_SHARE: f64 = 0.92;

/// One step between two consecutive frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// A pose was found; when false the step is "no motion" and must not be trusted.
    pub ok: bool,
    /// Too little parallax for a reliable translation.
    pub low_parallax: bool,
    /// Correspondences that agree with the essential matrix.
    pub inliers: usize,
    /// The length of the step's translation, in the units of the first step.
    pub scale: f64,
}

/// The estimated camera path.
#[derive(Clone, Debug)]
pub struct CameraPath {
    /// `rotations[i]`: world (camera 0) to camera `i`.
    pub rotations: Vec<M3>,
    /// `centers[i]`: the centre of camera `i`, in the frame of camera 0.
    pub centers: Vec<[f64; 3]>,
    /// `steps[i]`: from frame `i` to frame `i + 1`.
    pub steps: Vec<Step>,
}

/// The correspondences of one frame pair and its pose.
struct Pair {
    /// Indices into `Trajectories::tracks`; `pose.inliers` is aligned with them.
    ids: Vec<usize>,
    pose: Option<RelativePose>,
    low_parallax: bool,
}

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Estimate the camera path of `tr` for a camera with the given horizontal field of view
/// (degrees, in the analysis frame). `None` when `cancelled` fired, or the input is unusable
/// (fewer than two frames, a bad field of view).
pub fn estimate(tr: &Trajectories, fov_degrees: f64, cancelled: &dyn Fn() -> bool) -> Option<CameraPath> {
    let cam = Camera::from_fov(tr.w as f64, tr.h as f64, fov_degrees)?;
    let n = tr.frames;
    if n < 2 {
        return None;
    }
    // 1. the relative pose of every consecutive pair
    let mut pairs: Vec<Pair> = Vec::with_capacity(n - 1);
    for k in 0..n - 1 {
        if cancelled() {
            return None;
        }
        pairs.push(pair(tr, k, cam));
    }
    // 2./3. chain them with a common scale
    let mut rotations = vec![IDENTITY];
    let mut translations: Vec<[f64; 3]> = vec![[0.0; 3]];
    let mut steps: Vec<Step> = Vec::with_capacity(n - 1);
    let mut tau_prev = 1.0;
    for k in 0..n - 1 {
        let (Some(&r_k), Some(&t_k)) = (rotations.last(), translations.last()) else { return None };
        let Some(pose) = pairs.get(k).and_then(|p| p.pose.as_ref()) else {
            // no pose: no motion, the length carries over
            rotations.push(r_k);
            translations.push(t_k);
            steps.push(Step { ok: false, low_parallax: true, inliers: 0, scale: tau_prev });
            continue;
        };
        let tau0 = if k == 0 {
            1.0
        } else {
            scale_from_depths(tr, &pairs, k, cam).map_or(tau_prev, |r| (tau_prev * r).clamp(tau_prev / MAX_RATIO, tau_prev * MAX_RATIO))
        };
        let next = |tau: f64| -> (M3, [f64; 3]) {
            let r = mat_mul(&pose.rotation, &r_k);
            let t = mat_vec(&pose.rotation, t_k);
            (r, [t[0] + tau * pose.translation[0], t[1] + tau * pose.translation[1], t[2] + tau * pose.translation[2]])
        };
        let tau = if k == 0 { tau0 } else { refine(tr, &pairs, k, cam, &rotations, &translations, &next, tau0) };
        let (r, t) = next(tau);
        rotations.push(r);
        translations.push(t);
        let low = pairs.get(k).is_some_and(|p| p.low_parallax);
        steps.push(Step { ok: true, low_parallax: low, inliers: pose.inlier_count, scale: tau });
        tau_prev = tau;
    }
    let centers = rotations.iter().zip(translations.iter()).map(|(r, t)| neg(mat_vec(&transpose(r), *t))).collect();
    Some(CameraPath { rotations, centers, steps })
}

fn neg(v: [f64; 3]) -> [f64; 3] {
    [-v[0], -v[1], -v[2]]
}

/// The relative pose of frames `k` and `k + 1`.
fn pair(tr: &Trajectories, k: usize, cam: Camera) -> Pair {
    let mut ids = Vec::new();
    let (mut a, mut b): (Vec<Vec2>, Vec<Vec2>) = (Vec::new(), Vec::new());
    for (i, t) in tr.tracks.iter().enumerate() {
        if let (Some(p), Some(q)) = (t.at(k), t.at(k + 1)) {
            ids.push(i);
            a.push(p);
            b.push(q);
        }
    }
    let pose = relative_pose(&a, &b, cam).ok();
    let low_parallax = match &pose {
        Some(p) => {
            let (sa, sb): (Vec<Vec2>, Vec<Vec2>) = a.iter().zip(b.iter()).zip(p.inliers.iter()).filter(|(_, m)| **m).map(|((x, y), _)| (*x, *y)).unzip();
            homography::fit_robust(&sa, &sb).is_none_or(|(_, count)| count as f64 >= FLAT_SHARE * p.inlier_count as f64)
        }
        None => true,
    };
    Pair { ids, pose, low_parallax }
}

/// The points that are inliers of both step `k − 1` and step `k`: `(pixel at k−1, at k, at k+1)`.
fn common(tr: &Trajectories, pairs: &[Pair], k: usize, cam: Camera) -> Vec<([f64; 3], [f64; 3], [f64; 3], usize, usize)> {
    let (Some(pa), Some(pb)) = (k.checked_sub(1).and_then(|j| pairs.get(j)), pairs.get(k)) else { return Vec::new() };
    let (Some(ra), Some(rb)) = (&pa.pose, &pb.pose) else { return Vec::new() };
    let mut out = Vec::new();
    for (ia, &id) in pa.ids.iter().enumerate() {
        if !ra.inliers.get(ia).copied().unwrap_or(false) {
            continue;
        }
        let Some(ib) = pb.ids.iter().position(|&j| j == id) else { continue };
        if !rb.inliers.get(ib).copied().unwrap_or(false) {
            continue;
        }
        let Some(t) = tr.tracks.get(id) else { continue };
        if let (Some(p0), Some(p1), Some(p2)) = (t.at(k - 1), t.at(k), t.at(k + 1)) {
            out.push((cam.ray(p0), cam.ray(p1), cam.ray(p2), ia, ib));
        }
    }
    out
}

/// `d_a / d_b` (median): the depth of the common points in camera `k` from the step before over
/// the depth from the step after, both for unit translations.
fn scale_from_depths(tr: &Trajectories, pairs: &[Pair], k: usize, cam: Camera) -> Option<f64> {
    let (Some(Some(ra)), Some(Some(rb))) = (k.checked_sub(1).and_then(|j| pairs.get(j)).map(|p| p.pose.as_ref()), pairs.get(k).map(|p| p.pose.as_ref())) else {
        return None;
    };
    let mut ratios: Vec<f64> = common(tr, pairs, k, cam)
        .iter()
        .filter_map(|(p0, p1, p2, _, _)| {
            let (_, da) = depths(&ra.rotation, ra.translation, *p0, *p1)?;
            let (db, _) = depths(&rb.rotation, rb.translation, *p1, *p2)?;
            (da > 0.0 && db > 0.0).then(|| da / db)
        })
        .filter(|r| r.is_finite())
        .collect();
    if ratios.len() < MIN_SCALE_POINTS {
        return None;
    }
    ratios.sort_by(f64::total_cmp);
    ratios.get(ratios.len() / 2).copied()
}

/// Polish the length of step `k`: golden-section search of the truncated reprojection error of
/// the points triangulated from step `k − 1`, seen in frame `k + 1`. Keeps `tau0` unless a length
/// within a factor of two of it does better.
#[allow(clippy::too_many_arguments)]
fn refine(
    tr: &Trajectories,
    pairs: &[Pair],
    k: usize,
    cam: Camera,
    rotations: &[M3],
    translations: &[[f64; 3]],
    next: &dyn Fn(f64) -> (M3, [f64; 3]),
    tau0: f64,
) -> f64 {
    let Some(j) = k.checked_sub(1) else { return tau0 };
    let (Some(Some(ra)), Some(r_prev), Some(t_prev)) = (pairs.get(j).map(|p| p.pose.as_ref()), rotations.get(j), translations.get(j)) else {
        return tau0;
    };
    let pts = common(tr, pairs, k, cam);
    if pts.len() < MIN_SCALE_POINTS {
        return tau0;
    }
    // the step before's own length: |t_k − R'·t_{k−1}| in the chain, i.e. the translation we used
    let len_prev = {
        let Some(t_k) = translations.get(k) else { return tau0 };
        let rt = mat_vec(&ra.rotation, *t_prev);
        let d = [t_k[0] - rt[0], t_k[1] - rt[1], t_k[2] - rt[2]];
        dot(d, d).sqrt()
    };
    // world points from step k − 1 (depth along the ray in camera k − 1, in the common units)
    let world: Vec<([f64; 3], Vec2)> = pts
        .iter()
        .filter_map(|(p0, p1, p2, _, _)| {
            let (l1, l2) = depths(&ra.rotation, ra.translation, *p0, *p1)?;
            (l1 > 0.0 && l2 > 0.0).then(|| {
                let x_prev = [p0[0] * l1 * len_prev, p0[1] * l1 * len_prev, p0[2] * l1 * len_prev];
                let d = [x_prev[0] - t_prev[0], x_prev[1] - t_prev[1], x_prev[2] - t_prev[2]];
                let obs = Vec2::new(p2[0] * cam.focal + cam.cx, p2[1] * cam.focal + cam.cy);
                (mat_vec(&transpose(r_prev), d), obs)
            })
        })
        .collect();
    if world.len() < MIN_SCALE_POINTS {
        return tau0;
    }
    let cap2 = ERROR_CAP_PX * ERROR_CAP_PX;
    let cost = |tau: f64| -> f64 {
        let (r, t) = next(tau);
        world
            .iter()
            .map(|(x, obs)| {
                let c = mat_vec(&r, *x);
                let z = c[2] + t[2];
                if z <= 1e-9 {
                    return cap2;
                }
                let (u, v) = (cam.focal * (c[0] + t[0]) / z + cam.cx, cam.focal * (c[1] + t[1]) / z + cam.cy);
                ((u - obs.x).powi(2) + (v - obs.y).powi(2)).min(cap2)
            })
            .sum()
    };
    let (mut lo, mut hi) = (tau0 * 0.5, tau0 * 2.0);
    let g = (5.0_f64.sqrt() - 1.0) / 2.0;
    let (mut x1, mut x2) = (hi - g * (hi - lo), lo + g * (hi - lo));
    let (mut f1, mut f2) = (cost(x1), cost(x2));
    for _ in 0..REFINE_STEPS {
        if f1 < f2 {
            hi = x2;
            x2 = x1;
            f2 = f1;
            x1 = hi - g * (hi - lo);
            f1 = cost(x1);
        } else {
            lo = x1;
            x1 = x2;
            f1 = f2;
            x2 = lo + g * (hi - lo);
            f2 = cost(x2);
        }
    }
    let best = if f1 < f2 { x1 } else { x2 };
    let fb = f1.min(f2);
    if fb.is_finite() && fb < cost(tau0) { best } else { tau0 }
}

#[cfg(test)]
#[path = "camera_path_tests.rs"]
mod tests;
