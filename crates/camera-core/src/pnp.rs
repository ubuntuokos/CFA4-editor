//! Planar pose from a homography and known intrinsics (Zhang decomposition).

use crate::homography::{Homography, fit_homography};
use crate::linalg::{cross, mat3_transpose, mat3_vec, normalize3};
use crate::pinhole::{IntrinsicsK, Pose, invert_k};

fn orthonormalize(r1: [f64; 3], r2: [f64; 3]) -> Option<[[f64; 3]; 3]> {
    let r1 = normalize3(r1)?;
    let mut r2 = [
        r2[0] - r1[0] * (r1[0] * r2[0] + r1[1] * r2[1] + r1[2] * r2[2]),
        r2[1] - r1[1] * (r1[0] * r2[0] + r1[1] * r2[1] + r1[2] * r2[2]),
        r2[2] - r1[2] * (r1[0] * r2[0] + r1[1] * r2[1] + r1[2] * r2[2]),
    ];
    r2 = normalize3(r2)?;
    let r3 = normalize3(cross(r1, r2))?;
    // Columns of R.
    Some([[r1[0], r2[0], r3[0]], [r1[1], r2[1], r3[1]], [r1[2], r2[2], r3[2]]])
}

/// Recover camera pose from a plane-to-image homography.
pub fn pose_from_homography(k: &IntrinsicsK, h: &Homography) -> Option<Pose> {
    let kinv = invert_k(k)?;
    let b = crate::linalg::mat3_mul(&kinv, &h.0);
    let c1 = [b[0][0], b[1][0], b[2][0]];
    let c2 = [b[0][1], b[1][1], b[2][1]];
    let c3 = [b[0][2], b[1][2], b[2][2]];
    let n1 = crate::linalg::norm3(c1);
    let n2 = crate::linalg::norm3(c2);
    if n1 < 1e-12 || n2 < 1e-12 {
        return None;
    }
    let lambda = 2.0 / (n1 + n2);
    let mut r1 = [c1[0] * lambda, c1[1] * lambda, c1[2] * lambda];
    let mut r2 = [c2[0] * lambda, c2[1] * lambda, c2[2] * lambda];
    let mut t = [c3[0] * lambda, c3[1] * lambda, c3[2] * lambda];
    if t[2] < 0.0 {
        r1 = [-r1[0], -r1[1], -r1[2]];
        r2 = [-r2[0], -r2[1], -r2[2]];
        t = [-t[0], -t[1], -t[2]];
    }
    let r = orthonormalize(r1, r2)?;
    if t.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(Pose { r, t })
}

/// Planar PnP: object XY (Z ignored) and image points.
pub fn solve_pnp_planar(k: &IntrinsicsK, object: &[[f64; 3]], image: &[(f64, f64)]) -> Option<Pose> {
    if object.len() != image.len() || object.len() < 4 {
        return None;
    }
    let src: Vec<(f64, f64)> = object.iter().map(|p| (p[0], p[1])).collect();
    let h = fit_homography(&src, image)?;
    pose_from_homography(k, &h)
}

/// Camera centre distance from the origin of the object frame.
pub fn camera_distance(pose: &Pose) -> f64 {
    let c = pose.center_world();
    crate::linalg::norm3(c)
}

pub fn world_from_camera_rotation(pose: &Pose) -> [[f64; 3]; 3] {
    mat3_transpose(&pose.r)
}

pub fn transform_point(pose: &Pose, p: [f64; 3]) -> [f64; 3] {
    let q = mat3_vec(&pose.r, p);
    [q[0] + pose.t[0], q[1] + pose.t[1], q[2] + pose.t[2]]
}
