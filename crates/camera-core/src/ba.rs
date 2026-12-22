//! Sparse bundle adjustment (Levenberg–Marquardt, CPU).
//!
//! Gauge: camera 0 stays at the identity pose; camera 1 translation length is held
//! after each accepted step so the reconstruction scale stays fixed.

use crate::linalg::{inv_rodrigues, normalize3, rodrigues, solve};
use crate::pinhole::{IntrinsicsK, Pose, project};

/// Maximum cameras / points accepted by BA (R2.4).
pub const MAX_BA_CAMERAS: usize = 64;
pub const MAX_BA_POINTS: usize = 2048;
pub const MAX_BA_ITERS: usize = 20;

#[derive(Clone, Debug)]
pub struct BaObs {
    pub cam: usize,
    pub pt: usize,
    pub uv: (f64, f64),
}

fn pose_params(pose: &Pose) -> Option<[f64; 6]> {
    let w = inv_rodrigues(&pose.r)?;
    Some([w[0], w[1], w[2], pose.t[0], pose.t[1], pose.t[2]])
}

fn params_pose(p: &[f64]) -> Option<Pose> {
    if p.len() < 6 {
        return None;
    }
    let r = rodrigues([*p.first()?, *p.get(1)?, *p.get(2)?])?;
    Some(Pose { r, t: [*p.get(3)?, *p.get(4)?, *p.get(5)?] })
}

fn pack(poses: &[Pose], points: &[[f64; 3]]) -> Option<Vec<f64>> {
    // Camera 0 is fixed. Remaining cameras: 6 each. Points: 3 each.
    let mut x = Vec::new();
    for pose in poses.iter().skip(1) {
        let p = pose_params(pose)?;
        x.extend_from_slice(&p);
    }
    for pt in points {
        x.extend_from_slice(pt);
    }
    Some(x)
}

fn unpack(x: &[f64], n_cams: usize, n_pts: usize) -> Option<(Vec<Pose>, Vec<[f64; 3]>)> {
    let n_free = n_cams.saturating_sub(1);
    let need = n_free.checked_mul(6)?.checked_add(n_pts.checked_mul(3)?)?;
    if x.len() != need {
        return None;
    }
    let mut poses = vec![Pose::identity(); n_cams];
    for i in 1..n_cams {
        let off = (i - 1) * 6;
        *poses.get_mut(i)? = params_pose(x.get(off..off + 6)?)?;
    }
    let base = n_free * 6;
    let mut points = Vec::with_capacity(n_pts);
    for i in 0..n_pts {
        let off = base + i * 3;
        points.push([*x.get(off)?, *x.get(off + 1)?, *x.get(off + 2)?]);
    }
    Some((poses, points))
}

fn residuals(k: &IntrinsicsK, poses: &[Pose], points: &[[f64; 3]], obs: &[BaObs]) -> Option<Vec<f64>> {
    let mut r = Vec::with_capacity(obs.len().saturating_mul(2));
    for o in obs {
        let pose = poses.get(o.cam)?;
        let pt = *points.get(o.pt)?;
        match project(k, pose, pt) {
            Some((u, v)) => {
                r.push(u - o.uv.0);
                r.push(v - o.uv.1);
            }
            None => {
                r.push(1.0e3);
                r.push(1.0e3);
            }
        }
    }
    Some(r)
}

fn rms_of(r: &[f64]) -> f64 {
    if r.is_empty() {
        return f64::INFINITY;
    }
    (r.iter().map(|v| v * v).sum::<f64>() / r.len() as f64).sqrt()
}

fn numerical_jacobian(k: &IntrinsicsK, x: &[f64], n_cams: usize, n_pts: usize, obs: &[BaObs]) -> Option<(Vec<f64>, Vec<f64>)> {
    let (poses, points) = unpack(x, n_cams, n_pts)?;
    let r0 = residuals(k, &poses, &points, obs)?;
    let m = r0.len();
    let n = x.len();
    let mut j = vec![0.0; m.checked_mul(n)?];
    let eps = 1e-6;
    for c in 0..n {
        let mut xp = x.to_vec();
        let mut xm = x.to_vec();
        *xp.get_mut(c)? += eps;
        *xm.get_mut(c)? -= eps;
        let (pp, ptp) = unpack(&xp, n_cams, n_pts)?;
        let (pm, ptm) = unpack(&xm, n_cams, n_pts)?;
        let rp = residuals(k, &pp, &ptp, obs)?;
        let rm = residuals(k, &pm, &ptm, obs)?;
        for i in 0..m {
            let cell = j.get_mut(i * n + c)?;
            *cell = (*rp.get(i)? - *rm.get(i)?) / (2.0 * eps);
        }
    }
    Some((j, r0))
}

fn hold_scale(poses: &mut [Pose], scale: f64) {
    if let Some(p1) = poses.get_mut(1)
        && let Some(t) = normalize3(p1.t)
    {
        p1.t = [t[0] * scale, t[1] * scale, t[2] * scale];
    }
}

/// Run BA. Returns refined poses, points and final residual RMS (pixels).
pub fn bundle_adjust(k: &IntrinsicsK, poses: &[Pose], points: &[[f64; 3]], obs: &[BaObs]) -> Option<(Vec<Pose>, Vec<[f64; 3]>, f64)> {
    if poses.len() < 2 || poses.len() > MAX_BA_CAMERAS || points.is_empty() || points.len() > MAX_BA_POINTS {
        return None;
    }
    if obs.len() < 8 {
        return None;
    }
    for o in obs {
        if o.cam >= poses.len() || o.pt >= points.len() || !o.uv.0.is_finite() || !o.uv.1.is_finite() {
            return None;
        }
    }
    let scale = crate::linalg::norm3(poses.get(1)?.t).max(1e-9);
    let mut x = pack(poses, points)?;
    let n_cams = poses.len();
    let n_pts = points.len();
    let mut lambda: f64 = 1e-3;
    let mut best_rms = f64::INFINITY;
    for _ in 0..MAX_BA_ITERS {
        let (j, r) = numerical_jacobian(k, &x, n_cams, n_pts, obs)?;
        let rms = rms_of(&r);
        if rms < best_rms {
            best_rms = rms;
        }
        if rms < 1e-9 {
            break;
        }
        let n = x.len();
        let m = r.len();
        let mut jtj = vec![0.0; n * n];
        let mut jtr = vec![0.0; n];
        for i in 0..m {
            for a in 0..n {
                let jia = *j.get(i * n + a)?;
                jtr[a] += jia * *r.get(i)?;
                for b in 0..n {
                    jtj[a * n + b] += jia * *j.get(i * n + b)?;
                }
            }
        }
        for d in 0..n {
            jtj[d * n + d] += lambda;
        }
        let mut rhs = vec![0.0; n];
        for i in 0..n {
            rhs[i] = -jtr[i];
        }
        let Some(delta) = solve(&mut jtj, &mut rhs, n) else {
            lambda *= 4.0;
            continue;
        };
        let mut x_new = x.clone();
        for i in 0..n {
            x_new[i] += *delta.get(i)?;
        }
        let (mut poses_n, points_n) = unpack(&x_new, n_cams, n_pts)?;
        hold_scale(&mut poses_n, scale);
        x_new = pack(&poses_n, &points_n)?;
        let r_new = residuals(k, &poses_n, &points_n, obs)?;
        let rms_new = rms_of(&r_new);
        if rms_new < rms {
            x = x_new;
            lambda = (lambda * 0.5).max(1e-9);
            best_rms = rms_new;
        } else {
            lambda = (lambda * 4.0).min(1e6);
        }
    }
    let (mut poses_o, points_o) = unpack(&x, n_cams, n_pts)?;
    hold_scale(&mut poses_o, scale);
    let r = residuals(k, &poses_o, &points_o, obs)?;
    Some((poses_o, points_o, rms_of(&r)))
}

/// Reprojection RMS of a reconstruction.
pub fn reconstruction_rms(k: &IntrinsicsK, poses: &[Pose], points: &[[f64; 3]], obs: &[BaObs]) -> Option<f64> {
    let r = residuals(k, poses, points, obs)?;
    Some(rms_of(&r))
}
