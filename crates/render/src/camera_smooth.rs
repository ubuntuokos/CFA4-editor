//! Smoothing of the 3-D camera path: step S7c of the "3-D Camera" method of Warp Stabilizer
//! (CFA4-STABILIZER-001 §4b).
//!
//! The rotation is smoothed on the rotation group: every frame's smoothed rotation is its own
//! rotation turned by the Gaussian-weighted mean of the relative rotations to its neighbours,
//! taken in the log (axis-angle) space, `R̃ᵢ = Rᵢ · exp(Σⱼ wⱼ · log(Rᵢᵀ·Rⱼ))`. The relative
//! rotations within a smoothing window are small, where this local mean is the exact mean to the
//! precision of the footage. The camera centre is smoothed per axis with the same Gaussian
//! (`crate::subspace`'s kernel, the ends extended by their last value). Both use the same
//! `sigma` (frames) that the Subspace Warp path uses, so "Smoothness" means the same in both.
//!
//! "No Motion" (a locked-off camera) replaces the path by one fixed pose: the mean rotation
//! about the middle frame's and the mean centre.
//!
//! The numbers in and out are plain; nothing is indexed by input data without `get` (R2.4).

use crate::camera_path::CameraPath;
use crate::epipolar::{M3, dot, mat_mul, transpose};
use crate::subspace::{gaussian_kernel, smooth_1d};

/// The smoothed path; same length as the input.
#[derive(Clone, Debug, PartialEq)]
pub struct SmoothPath {
    pub rotations: Vec<M3>,
    pub centers: Vec<[f64; 3]>,
}

/// Largest sigma (frames) honoured (a kernel of ~600 taps): the Subspace Warp path keeps sigma under 30.
const MAX_SIGMA: f64 = 100.0;

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Smooth `path` with a Gaussian of `sigma` frames; `no_motion` fixes the pose instead.
pub fn smooth(path: &CameraPath, sigma: f64, no_motion: bool) -> SmoothPath {
    let n = path.rotations.len().min(path.centers.len());
    if n == 0 {
        return SmoothPath { rotations: Vec::new(), centers: Vec::new() };
    }
    let rotations: Vec<M3> = path.rotations.iter().take(n).copied().collect();
    let centers: Vec<[f64; 3]> = path.centers.iter().take(n).copied().collect();
    if no_motion {
        let mid = n / 2;
        let base = rotations.get(mid).copied().unwrap_or(IDENTITY);
        let mean = mean_log(&base, rotations.iter());
        let r = mat_mul(&base, &exp(mean));
        let c = (0..3).map(|a| centers.iter().map(|c| c[a]).sum::<f64>() / n as f64).collect::<Vec<_>>();
        let c = [c[0], c[1], c[2]];
        return SmoothPath { rotations: vec![r; n], centers: vec![c; n] };
    }
    let sigma = if sigma.is_finite() { sigma.clamp(0.0, MAX_SIGMA) } else { 0.0 };
    if sigma < 1e-3 || n < 2 {
        return SmoothPath { rotations, centers };
    }
    let kernel = gaussian_kernel(sigma);
    let radius = kernel.len() / 2;
    let smoothed_rotations = (0..n)
        .map(|i| {
            let Some(base) = rotations.get(i) else { return IDENTITY };
            let mut acc = [0.0; 3];
            for (j, w) in kernel.iter().enumerate() {
                // the neighbour at offset j − radius, the ends extended by their last value
                let k = (i + j).saturating_sub(radius).min(n - 1);
                let Some(other) = rotations.get(k) else { continue };
                let l = log(&mat_mul(&transpose(base), other));
                for (a, v) in acc.iter_mut().zip(l.iter()) {
                    *a += w * v;
                }
            }
            mat_mul(base, &exp(acc))
        })
        .collect();
    let axis = |a: usize| -> Vec<f64> { smooth_1d(&centers.iter().map(|c| c[a]).collect::<Vec<_>>(), &kernel) };
    let (cx, cy, cz) = (axis(0), axis(1), axis(2));
    let smoothed_centers = (0..n).map(|i| [cx.get(i).copied().unwrap_or(0.0), cy.get(i).copied().unwrap_or(0.0), cz.get(i).copied().unwrap_or(0.0)]).collect();
    SmoothPath { rotations: smoothed_rotations, centers: smoothed_centers }
}

/// The mean of the logs of `base`ᵀ·`Rⱼ`.
fn mean_log<'a>(base: &M3, rs: impl Iterator<Item = &'a M3>) -> [f64; 3] {
    let mut acc = [0.0; 3];
    let mut n = 0.0;
    for r in rs {
        let l = log(&mat_mul(&transpose(base), r));
        for (a, v) in acc.iter_mut().zip(l.iter()) {
            *a += v;
        }
        n += 1.0;
    }
    if n > 0.0 { acc.map(|v| v / n) } else { acc }
}

/// The axis-angle vector of a rotation matrix (angle in `[0, π]`).
pub fn log(r: &M3) -> [f64; 3] {
    let tr = r[0][0] + r[1][1] + r[2][2];
    let cos = ((tr - 1.0) / 2.0).clamp(-1.0, 1.0);
    let theta = cos.acos();
    let v = [r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1]];
    if theta < 1e-8 {
        return v.map(|x| x / 2.0);
    }
    if std::f64::consts::PI - theta > 1e-4 {
        let s = theta / (2.0 * theta.sin());
        return v.map(|x| x * s);
    }
    // near a half turn the antisymmetric part vanishes: the axis is the column of R + I with the largest norm
    let cols =
        [0, 1, 2].map(|c| [r[0][c] + if c == 0 { 1.0 } else { 0.0 }, r[1][c] + if c == 1 { 1.0 } else { 0.0 }, r[2][c] + if c == 2 { 1.0 } else { 0.0 }]);
    let best = cols.iter().copied().max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b))).unwrap_or([1.0, 0.0, 0.0]);
    let n = dot(best, best).sqrt();
    if n.is_nan() || n <= 1e-12 {
        return [0.0; 3];
    }
    let mut axis = best.map(|x| x / n);
    if dot(axis, v) < 0.0 {
        axis = axis.map(|x| -x);
    }
    axis.map(|x| x * theta)
}

/// The rotation matrix of an axis-angle vector (Rodrigues).
pub fn exp(w: [f64; 3]) -> M3 {
    let theta = dot(w, w).sqrt();
    let k = if theta < 1e-12 { [0.0; 3] } else { w.map(|x| x / theta) };
    let (s, c) = if theta < 1e-12 { (theta, 1.0 - theta * theta / 2.0) } else { (theta.sin(), theta.cos()) };
    let kx: M3 = [[0.0, -k[2], k[1]], [k[2], 0.0, -k[0]], [-k[1], k[0], 0.0]];
    let kk = mat_mul(&kx, &kx);
    let mut r = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] += s * kx[i][j] + (1.0 - c) * kk[i][j];
        }
    }
    r
}

#[cfg(test)]
#[path = "camera_smooth_tests.rs"]
mod tests;
