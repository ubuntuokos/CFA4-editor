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

fn orthonormalize_r(r: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c0 = normalize3([r[0][0], r[1][0], r[2][0]])?;
    let mut c1 = [r[0][1], r[1][1], r[2][1]];
    let d = c0[0] * c1[0] + c0[1] * c1[1] + c0[2] * c1[2];
    c1 = [c1[0] - d * c0[0], c1[1] - d * c0[1], c1[2] - d * c0[2]];
    let c1 = normalize3(c1)?;
    let c2 = normalize3(cross(c0, c1))?;
    Some([[c0[0], c1[0], c2[0]], [c0[1], c1[1], c2[1]], [c0[2], c1[2], c2[2]]])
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

/// Non-planar PnP (DLT) with known intrinsics. Needs ≥ 6 points.
pub fn solve_pnp(k: &IntrinsicsK, object: &[[f64; 3]], image: &[(f64, f64)]) -> Option<Pose> {
    if object.len() != image.len() || object.len() < 6 {
        return solve_pnp_planar(k, object, image);
    }
    if object.iter().flatten().any(|v| !v.is_finite()) || image.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
        return None;
    }
    let mut rows = Vec::new();
    for (p, uv) in object.iter().zip(image.iter()) {
        let dir = crate::pinhole::unproject_ray(k, uv.0, uv.1)?;
        // Normalised camera: dir × (R X + t) = 0.
        let x = p[0];
        let y = p[1];
        let z = p[2];
        // Unknowns: r00 r01 r02 tx, r10 r11 r12 ty, r20 r21 r22 tz (12).
        rows.push(vec![0.0, 0.0, 0.0, 0.0, -dir[2] * x, -dir[2] * y, -dir[2] * z, -dir[2], dir[1] * x, dir[1] * y, dir[1] * z, dir[1]]);
        rows.push(vec![dir[2] * x, dir[2] * y, dir[2] * z, dir[2], 0.0, 0.0, 0.0, 0.0, -dir[0] * x, -dir[0] * y, -dir[0] * z, -dir[0]]);
    }
    let ata = crate::linalg::ata_from_rows(&rows, 12)?;
    let h = crate::linalg::smallest_eigenvec(&ata, 12)?;
    let mut r = [[*h.first()?, *h.get(1)?, *h.get(2)?], [*h.get(4)?, *h.get(5)?, *h.get(6)?], [*h.get(8)?, *h.get(9)?, *h.get(10)?]];
    let mut t = [*h.get(3)?, *h.get(7)?, *h.get(11)?];
    let n0 = crate::linalg::norm3([r[0][0], r[0][1], r[0][2]]);
    let n1 = crate::linalg::norm3([r[1][0], r[1][1], r[1][2]]);
    let n2 = crate::linalg::norm3([r[2][0], r[2][1], r[2][2]]);
    let mean_n = (n0 + n1 + n2) / 3.0;
    if mean_n < 1e-12 {
        return None;
    }
    let mut scale = 1.0 / mean_n;
    let score = |s: f64, r: &[[f64; 3]; 3], t: [f64; 3]| -> usize {
        object.iter().filter(|p| s * (r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + t[2]) > 0.0).count()
    };
    if score(-scale, &r, t) > score(scale, &r, t) {
        scale = -scale;
    }
    for row in &mut r {
        for v in row {
            *v *= scale;
        }
    }
    t = [t[0] * scale, t[1] * scale, t[2] * scale];
    let r = orthonormalize_r(r)?;
    if t.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let pose = Pose { r, t };
    let dlt_err = pose_mean_err(k, &pose, object, image);
    let refined = refine_pnp(k, object, image, pose).unwrap_or(pose);
    let ref_err = pose_mean_err(k, &refined, object, image);
    if ref_err <= dlt_err { Some(refined) } else { Some(pose) }
}

fn pose_mean_err(k: &IntrinsicsK, pose: &Pose, object: &[[f64; 3]], image: &[(f64, f64)]) -> f64 {
    let mut acc = 0.0;
    let mut n = 0.0;
    for (p, uv) in object.iter().zip(image.iter()) {
        match crate::pinhole::project(k, pose, *p) {
            Some((u, v)) => {
                acc += (u - uv.0).hypot(v - uv.1);
                n += 1.0;
            }
            None => {
                acc += 1.0e3;
                n += 1.0;
            }
        }
    }
    if n == 0.0 { f64::INFINITY } else { acc / n }
}

fn refine_pnp(k: &IntrinsicsK, object: &[[f64; 3]], image: &[(f64, f64)], mut pose: Pose) -> Option<Pose> {
    let mut best = pose_mean_err(k, &pose, object, image);
    let mut lambda: f64 = 1e-3;
    for _ in 0..24 {
        let w = crate::linalg::inv_rodrigues(&pose.r)?;
        let params = [w[0], w[1], w[2], pose.t[0], pose.t[1], pose.t[2]];
        let mut jtj = vec![0.0; 36];
        let mut jtr = [0.0; 6];
        let mut used = 0usize;
        for (p, uv) in object.iter().zip(image.iter()) {
            let Some((u, v)) = crate::pinhole::project(k, &pose, *p) else {
                continue;
            };
            let ru = u - uv.0;
            let rv = v - uv.1;
            let mut ju = [0.0; 6];
            let mut jv = [0.0; 6];
            let eps = 1e-6;
            let mut ok = true;
            for j in 0..6 {
                let mut pp = params;
                pp[j] += eps;
                let Some(rp) = pose_from_params(&pp) else {
                    ok = false;
                    break;
                };
                let Some((u2, v2)) = crate::pinhole::project(k, &rp, *p) else {
                    ok = false;
                    break;
                };
                ju[j] = (u2 - u) / eps;
                jv[j] = (v2 - v) / eps;
            }
            if !ok {
                continue;
            }
            for a in 0..6 {
                jtr[a] += ju[a] * ru + jv[a] * rv;
                for b in 0..6 {
                    jtj[a * 6 + b] += ju[a] * ju[b] + jv[a] * jv[b];
                }
            }
            used += 1;
        }
        if used < 4 {
            return Some(pose);
        }
        let mut rhs = vec![0.0; 6];
        for i in 0..6 {
            rhs[i] = -jtr[i];
        }
        for d in 0..6 {
            jtj[d * 6 + d] += lambda;
        }
        let Some(delta) = crate::linalg::solve(&mut jtj, &mut rhs, 6) else {
            lambda *= 4.0;
            continue;
        };
        let mut next = params;
        for i in 0..6 {
            next[i] += *delta.get(i)?;
        }
        let cand = pose_from_params(&next)?;
        let err = pose_mean_err(k, &cand, object, image);
        if err < best {
            pose = cand;
            best = err;
            lambda = (lambda * 0.5).max(1e-9);
            if best < 1e-6 {
                break;
            }
        } else {
            lambda = (lambda * 4.0).min(1e6);
        }
        if delta.iter().all(|d| d.abs() < 1e-12) {
            break;
        }
    }
    Some(pose)
}

fn pose_from_params(p: &[f64; 6]) -> Option<Pose> {
    let r = crate::linalg::rodrigues([p[0], p[1], p[2]])?;
    Some(Pose { r, t: [p[3], p[4], p[5]] })
}

/// RANSAC wrapper around [`solve_pnp`].
pub fn solve_pnp_ransac(k: &IntrinsicsK, object: &[[f64; 3]], image: &[(f64, f64)], thresh_px: f64) -> Option<(Pose, Vec<bool>)> {
    if object.len() != image.len() || object.len() < 6 {
        return None;
    }
    let n = object.len();
    let mut rng = 0xBADC0FFE_u64 ^ n as u64;
    let mut best_pose = None;
    let mut best_in = vec![false; n];
    let mut best_c = 0usize;
    let trials = 64.min(16 + n);
    for _ in 0..trials {
        let mut idx = Vec::new();
        let mut guard = 0;
        while idx.len() < 6 && guard < 64 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let c = (rng as usize) % n;
            if !idx.contains(&c) {
                idx.push(c);
            }
            guard += 1;
        }
        if idx.len() < 6 {
            continue;
        }
        let mut obj = Vec::new();
        let mut img = Vec::new();
        for i in &idx {
            obj.push(*object.get(*i)?);
            img.push(*image.get(*i)?);
        }
        let Some(pose) = solve_pnp(k, &obj, &img) else {
            continue;
        };
        let mut inliers = vec![false; n];
        let mut c = 0usize;
        for i in 0..n {
            if let Some((u, v)) = crate::pinhole::project(k, &pose, *object.get(i)?) {
                let p = *image.get(i)?;
                if (u - p.0).hypot(v - p.1) <= thresh_px {
                    inliers[i] = true;
                    c += 1;
                }
            }
        }
        if c > best_c {
            best_c = c;
            best_in = inliers;
            best_pose = Some(pose);
        }
    }
    if best_c < 6 {
        return None;
    }
    let mut obj = Vec::new();
    let mut img = Vec::new();
    for i in 0..n {
        if best_in.get(i).copied().unwrap_or(false) {
            obj.push(*object.get(i)?);
            img.push(*image.get(i)?);
        }
    }
    let pose = solve_pnp(k, &obj, &img).or(best_pose)?;
    Some((pose, best_in))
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
