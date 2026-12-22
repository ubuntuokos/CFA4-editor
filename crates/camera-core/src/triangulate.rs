//! Linear (DLT) and nonlinear triangulation of a 3D point from multi-view rays.

use crate::linalg::{ata_from_rows, mat3_vec, smallest_eigenvec};
use crate::pinhole::{IntrinsicsK, Pose, project, unproject_ray};

fn camera_centre(pose: &Pose) -> [f64; 3] {
    pose.center_world()
}

fn ray_world(pose: &Pose, dir_c: [f64; 3]) -> [f64; 3] {
    let rt = crate::linalg::mat3_transpose(&pose.r);
    mat3_vec(&rt, dir_c)
}

/// Mid-point of the two viewing rays (fallback) plus DLT.
pub fn linear_two_view(k: &IntrinsicsK, p1: &Pose, p2: &Pose, uv1: (f64, f64), uv2: (f64, f64)) -> Option<[f64; 3]> {
    linear_multi(k, &[*p1, *p2], &[uv1, uv2])
}

/// DLT triangulation from N ≥ 2 views.
pub fn linear_multi(k: &IntrinsicsK, poses: &[Pose], uvs: &[(f64, f64)]) -> Option<[f64; 3]> {
    if poses.len() != uvs.len() || poses.len() < 2 {
        return None;
    }
    let mut rows = Vec::new();
    for (pose, uv) in poses.iter().zip(uvs.iter()) {
        if !uv.0.is_finite() || !uv.1.is_finite() {
            return None;
        }
        let dir = unproject_ray(k, uv.0, uv.1)?;
        // Pixel projection rows: u (P2 · X) = P0 · X, etc. Use normalised rays:
        // dir × (R X + t) = 0 → two independent equations.
        let r = pose.r;
        let t = pose.t;
        // Row: dir.y * P2 - dir.z * P1  (cross)
        let p0 = [r[0][0], r[0][1], r[0][2], t[0]];
        let p1 = [r[1][0], r[1][1], r[1][2], t[1]];
        let p2 = [r[2][0], r[2][1], r[2][2], t[2]];
        let mut row_a = vec![0.0; 4];
        let mut row_b = vec![0.0; 4];
        for j in 0..4 {
            row_a[j] = dir[1] * p2[j] - dir[2] * p1[j];
            row_b[j] = dir[2] * p0[j] - dir[0] * p2[j];
        }
        rows.push(row_a);
        rows.push(row_b);
    }
    let ata = ata_from_rows(&rows, 4)?;
    let x = smallest_eigenvec(&ata, 4)?;
    let w = *x.get(3)?;
    if !w.is_finite() || w.abs() < 1e-12 {
        return midpoint_fallback(k, poses, uvs);
    }
    let p = [*x.first()? / w, *x.get(1)? / w, *x.get(2)? / w];
    if p.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(p)
}

fn midpoint_fallback(k: &IntrinsicsK, poses: &[Pose], uvs: &[(f64, f64)]) -> Option<[f64; 3]> {
    let pose0 = poses.first()?;
    let pose1 = poses.get(1)?;
    let uv0 = *uvs.first()?;
    let uv1 = *uvs.get(1)?;
    let c0 = camera_centre(pose0);
    let c1 = camera_centre(pose1);
    let d0 = normalize_or(ray_world(pose0, unproject_ray(k, uv0.0, uv0.1)?))?;
    let d1 = normalize_or(ray_world(pose1, unproject_ray(k, uv1.0, uv1.1)?))?;
    // Closest points of two skew lines.
    let w0 = [c0[0] - c1[0], c0[1] - c1[1], c0[2] - c1[2]];
    let a = d0[0] * d0[0] + d0[1] * d0[1] + d0[2] * d0[2];
    let b = d0[0] * d1[0] + d0[1] * d1[1] + d0[2] * d1[2];
    let c = d1[0] * d1[0] + d1[1] * d1[1] + d1[2] * d1[2];
    let d = d0[0] * w0[0] + d0[1] * w0[1] + d0[2] * w0[2];
    let e = d1[0] * w0[0] + d1[1] * w0[1] + d1[2] * w0[2];
    let denom = a * c - b * b;
    if !denom.is_finite() || denom.abs() < 1e-18 {
        return None;
    }
    let s = (b * e - c * d) / denom;
    let t = (a * e - b * d) / denom;
    let p0 = [c0[0] + s * d0[0], c0[1] + s * d0[1], c0[2] + s * d0[2]];
    let p1 = [c1[0] + t * d1[0], c1[1] + t * d1[1], c1[2] + t * d1[2]];
    let p = [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1]), 0.5 * (p0[2] + p1[2])];
    p.iter().all(|v| v.is_finite()).then_some(p)
}

fn normalize_or(v: [f64; 3]) -> Option<[f64; 3]> {
    crate::linalg::normalize3(v)
}

/// Gauss–Newton refinement of a triangulated point (reprojection residuals).
pub fn refine_point(k: &IntrinsicsK, poses: &[Pose], uvs: &[(f64, f64)], mut x: [f64; 3]) -> Option<[f64; 3]> {
    if poses.len() != uvs.len() || poses.len() < 2 {
        return None;
    }
    for _ in 0..8 {
        let mut jtj = [0.0; 9];
        let mut jtr = [0.0; 3];
        let mut used = 0usize;
        for (pose, uv) in poses.iter().zip(uvs.iter()) {
            let pc = mat3_vec(&pose.r, x);
            let xc = pc[0] + pose.t[0];
            let yc = pc[1] + pose.t[1];
            let zc = pc[2] + pose.t[2];
            if !zc.is_finite() || zc <= 1e-9 {
                continue;
            }
            let u = k.fx * (xc / zc) + k.skew * (yc / zc) + k.cx;
            let v = k.fy * (yc / zc) + k.cy;
            let ru = u - uv.0;
            let rv = v - uv.1;
            // du/dX = fx * (Rrow0 * z - Rrow2 * x) / z^2 ...
            let invz = 1.0 / zc;
            let invz2 = invz * invz;
            let mut ju = [0.0; 3];
            let mut jv = [0.0; 3];
            for j in 0..3 {
                let dx = pose.r[0][j];
                let dy = pose.r[1][j];
                let dz = pose.r[2][j];
                ju[j] = k.fx * (dx * zc - xc * dz) * invz2 + k.skew * (dy * zc - yc * dz) * invz2;
                jv[j] = k.fy * (dy * zc - yc * dz) * invz2;
            }
            for a in 0..3 {
                jtr[a] += ju[a] * ru + jv[a] * rv;
                for b in 0..3 {
                    jtj[a * 3 + b] += ju[a] * ju[b] + jv[a] * jv[b];
                }
            }
            used += 1;
        }
        if used < 2 {
            return None;
        }
        let mut a = jtj.to_vec();
        let mut b = [-jtr[0], -jtr[1], -jtr[2]];
        let delta = crate::linalg::solve(&mut a, &mut b, 3)?;
        x[0] += *delta.first()?;
        x[1] += *delta.get(1)?;
        x[2] += *delta.get(2)?;
        if delta.iter().all(|d| d.abs() < 1e-12) {
            break;
        }
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// Linear triangulation followed by nonlinear refinement.
pub fn triangulate(k: &IntrinsicsK, poses: &[Pose], uvs: &[(f64, f64)]) -> Option<[f64; 3]> {
    let x = linear_multi(k, poses, uvs)?;
    refine_point(k, poses, uvs, x).or(Some(x))
}

/// RMS reprojection of one point.
pub fn point_reproj_rms(k: &IntrinsicsK, poses: &[Pose], uvs: &[(f64, f64)], x: [f64; 3]) -> Option<f64> {
    if poses.len() != uvs.len() || poses.is_empty() {
        return None;
    }
    let mut acc = 0.0;
    let mut n = 0.0;
    for (pose, uv) in poses.iter().zip(uvs.iter()) {
        let (u, v) = project(k, pose, x)?;
        acc += (u - uv.0).hypot(v - uv.1).powi(2);
        n += 1.0;
    }
    (n > 0.0).then_some((acc / n).sqrt())
}
