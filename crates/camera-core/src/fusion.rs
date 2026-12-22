//! Multi-view triangulation, pose fusion and multi-view pose estimation (F6).
//!
//! This is calibrated multi-view geometry in a shared frame. It is not SfM
//! (no feature matching, no bundle adjustment, no sparse reconstruction).

use crate::CameraError;
use crate::ids::CameraId;
use crate::linalg::{jacobi_eigen, mat3_transpose, mat3_vec, normalize3, quat_angle_deg, rot_to_quat};
use crate::pinhole::{IntrinsicsK, Pose, project, unproject_ray};
use crate::units::quat_normalize;

/// One camera used for fusion: id, intrinsics, pose in the shared vision frame.
#[derive(Clone, Copy, Debug)]
pub struct FusionCamera {
    pub id: CameraId,
    pub k: IntrinsicsK,
    pub pose: Pose,
}

/// One 2D observation of a world point.
#[derive(Clone, Copy, Debug)]
pub struct Observation {
    pub camera: CameraId,
    pub uv: (f64, f64),
}

/// A pose estimate of the same body, with a positive weight.
#[derive(Clone, Copy, Debug)]
pub struct PoseEstimate {
    pub pose: Pose,
    pub weight: f64,
}

fn finite_uv(uv: (f64, f64)) -> bool {
    uv.0.is_finite() && uv.1.is_finite()
}

fn camera_by_id(cams: &[FusionCamera], id: CameraId) -> Option<&FusionCamera> {
    cams.iter().find(|c| c.id == id)
}

/// Linear triangulation of one point from two or more calibrated views (DLT).
pub fn triangulate_point(cams: &[FusionCamera], obs: &[Observation]) -> Result<[f64; 3], CameraError> {
    if obs.len() < 2 {
        return Err(CameraError::Invalid("need at least two observations".into()));
    }
    if obs.len() > 32 || cams.len() > 64 {
        return Err(CameraError::Invalid("too many views".into()));
    }
    // Build A (2n × 4) then A^T A (4 × 4) and take the smallest eigenvector.
    let mut ata = [0.0; 16];
    let mut rows = 0usize;
    for o in obs {
        if !finite_uv(o.uv) {
            return Err(CameraError::Invalid("non-finite observation".into()));
        }
        let cam = camera_by_id(cams, o.camera).ok_or_else(|| CameraError::Invalid("observation camera missing".into()))?;
        let p = projection_rows(&cam.k, &cam.pose)?;
        let r0 = p[0];
        let r1 = p[1];
        let r2 = p[2];
        let row_u = [o.uv.0 * r2[0] - r0[0], o.uv.0 * r2[1] - r0[1], o.uv.0 * r2[2] - r0[2], o.uv.0 * r2[3] - r0[3]];
        let row_v = [o.uv.1 * r2[0] - r1[0], o.uv.1 * r2[1] - r1[1], o.uv.1 * r2[2] - r1[2], o.uv.1 * r2[3] - r1[3]];
        add_outer(&mut ata, &row_u);
        add_outer(&mut ata, &row_v);
        rows = rows.saturating_add(2);
    }
    if rows < 4 {
        return Err(CameraError::Invalid("degenerate triangulation".into()));
    }
    let v = smallest_eigenvec4(&ata).ok_or_else(|| CameraError::Invalid("triangulation solve failed".into()))?;
    if v[3].abs() < 1e-12 {
        return Err(CameraError::Invalid("point at infinity".into()));
    }
    let p = [v[0] / v[3], v[1] / v[3], v[2] / v[3]];
    if p.iter().any(|x| !x.is_finite()) {
        return Err(CameraError::Invalid("non-finite triangulated point".into()));
    }
    // Point must sit in front of every observing camera.
    for o in obs {
        let cam = camera_by_id(cams, o.camera).ok_or_else(|| CameraError::Invalid("observation camera missing".into()))?;
        let pc = mat3_vec(&cam.pose.r, p);
        let z = pc[2] + cam.pose.t[2];
        if !z.is_finite() || z <= 1e-9 {
            return Err(CameraError::Invalid("triangulated point behind a camera".into()));
        }
    }
    Ok(p)
}

fn projection_rows(k: &IntrinsicsK, pose: &Pose) -> Result<[[f64; 4]; 3], CameraError> {
    let r = pose.r;
    let t = pose.t;
    // P = K [R | t]
    let mut m = [[0.0; 4]; 3];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = k.matrix()[i][0] * r[0][j] + k.matrix()[i][1] * r[1][j] + k.matrix()[i][2] * r[2][j];
        }
        m[i][3] = k.matrix()[i][0] * t[0] + k.matrix()[i][1] * t[1] + k.matrix()[i][2] * t[2];
    }
    if m.iter().flatten().any(|v| !v.is_finite()) {
        return Err(CameraError::Invalid("non-finite projection".into()));
    }
    Ok(m)
}

fn add_outer(ata: &mut [f64; 16], row: &[f64; 4]) {
    for i in 0..4 {
        for j in 0..4 {
            ata[i * 4 + j] += row[i] * row[j];
        }
    }
}

fn smallest_eigenvec4(ata: &[f64; 16]) -> Option<[f64; 4]> {
    let (evals, vecs) = jacobi_eigen(ata, 4)?;
    let mut best = 0usize;
    let mut best_v = *evals.first()?;
    for (i, e) in evals.iter().enumerate().skip(1) {
        if *e < best_v {
            best_v = *e;
            best = i;
        }
    }
    let mut out = [0.0; 4];
    for r in 0..4 {
        out[r] = *vecs.get(r * 4 + best)?;
    }
    let n = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2] + out[3] * out[3]).sqrt();
    if !n.is_finite() || n < 1e-18 {
        return None;
    }
    for v in &mut out {
        *v /= n;
    }
    Some(out)
}

/// Weighted fusion of pose estimates of the same body in the shared frame.
pub fn fuse_poses(estimates: &[PoseEstimate]) -> Result<Pose, CameraError> {
    if estimates.is_empty() {
        return Err(CameraError::Invalid("no pose estimates".into()));
    }
    if estimates.len() > 64 {
        return Err(CameraError::Invalid("too many pose estimates".into()));
    }
    let mut wsum = 0.0;
    let mut c = [0.0; 3];
    let mut qacc = [0.0; 4];
    let mut first_q: Option<[f64; 4]> = None;
    for e in estimates {
        if !e.weight.is_finite() || e.weight <= 0.0 {
            return Err(CameraError::Invalid("pose weight must be positive and finite".into()));
        }
        let center = e.pose.center_world();
        if center.iter().any(|v| !v.is_finite()) {
            return Err(CameraError::Invalid("non-finite pose centre".into()));
        }
        let r_wc = mat3_transpose(&e.pose.r);
        let mut q = rot_to_quat(&r_wc).ok_or_else(|| CameraError::Invalid("pose rotation is not a quaternion".into()))?;
        if let Some(f) = first_q {
            let d = f[0] * q[0] + f[1] * q[1] + f[2] * q[2] + f[3] * q[3];
            if d < 0.0 {
                q = [-q[0], -q[1], -q[2], -q[3]];
            }
        } else {
            first_q = Some(q);
        }
        wsum += e.weight;
        for i in 0..3 {
            c[i] += e.weight * center[i];
        }
        for i in 0..4 {
            qacc[i] += e.weight * q[i];
        }
    }
    if wsum <= 0.0 {
        return Err(CameraError::Invalid("zero total weight".into()));
    }
    for v in &mut c {
        *v /= wsum;
    }
    let q = quat_normalize(qacc).ok_or_else(|| CameraError::Invalid("fused quaternion vanished".into()))?;
    pose_from_center_quat(c, q)
}

fn pose_from_center_quat(center: [f64; 3], q_wc: [f64; 4]) -> Result<Pose, CameraError> {
    let r_wc = crate::linalg::quat_to_rot(q_wc).ok_or_else(|| CameraError::Invalid("fused rotation".into()))?;
    let r = mat3_transpose(&r_wc);
    let rc = mat3_vec(&r, center);
    let t = [-rc[0], -rc[1], -rc[2]];
    if t.iter().any(|v| !v.is_finite()) {
        return Err(CameraError::Invalid("fused translation".into()));
    }
    Ok(Pose { r, t })
}

fn centroid(pts: &[[f64; 3]]) -> Option<[f64; 3]> {
    if pts.is_empty() {
        return None;
    }
    let mut c = [0.0; 3];
    for p in pts {
        if p.iter().any(|v| !v.is_finite()) {
            return None;
        }
        c[0] += p[0];
        c[1] += p[1];
        c[2] += p[2];
    }
    let n = pts.len() as f64;
    Some([c[0] / n, c[1] / n, c[2] / n])
}

/// Kabsch / polar rotation taking `src` onto `dst` (both in the same frame).
pub fn kabsch(src: &[[f64; 3]], dst: &[[f64; 3]]) -> Result<Pose, CameraError> {
    if src.len() != dst.len() || src.len() < 3 {
        return Err(CameraError::Invalid("Kabsch needs at least three paired points".into()));
    }
    if src.len() > 4096 {
        return Err(CameraError::Invalid("too many Kabsch points".into()));
    }
    let cs = centroid(src).ok_or_else(|| CameraError::Invalid("empty source".into()))?;
    let cd = centroid(dst).ok_or_else(|| CameraError::Invalid("empty dest".into()))?;
    let mut h = [[0.0; 3]; 3];
    for (a, b) in src.iter().zip(dst.iter()) {
        let as_ = [a[0] - cs[0], a[1] - cs[1], a[2] - cs[2]];
        let bd = [b[0] - cd[0], b[1] - cd[1], b[2] - cd[2]];
        for i in 0..3 {
            for j in 0..3 {
                h[i][j] += as_[i] * bd[j];
            }
        }
    }
    let r = kabsch_rotation(&h).ok_or_else(|| CameraError::Invalid("Kabsch rotation failed".into()))?;
    // dst ≈ R src + t  ⇒  t = cd − R cs. Pose.r/t map src → dst: p' = R p + t.
    let rcs = mat3_vec(&r, cs);
    let t = [cd[0] - rcs[0], cd[1] - rcs[1], cd[2] - rcs[2]];
    Ok(Pose { r, t })
}

fn mat3_det_local(a: &[[f64; 3]; 3]) -> f64 {
    crate::linalg::mat3_det(a)
}

/// Kabsch rotation from covariance `h`: `dst ≈ R src`. SVD via `H^T H`.
fn kabsch_rotation(h: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let ht = mat3_transpose(h);
    let hth = mat3_mul_local(&ht, h);
    let mut ata = [0.0; 9];
    for i in 0..3 {
        for j in 0..3 {
            ata[i * 3 + j] = hth[i][j];
        }
    }
    let (evals, vecs) = jacobi_eigen(&ata, 3)?;
    // Columns of V are eigenvectors of H^T H.
    let mut v = [[0.0; 3]; 3];
    let mut s = [0.0; 3];
    for col in 0..3 {
        s[col] = evals.get(col).copied()?.max(0.0).sqrt();
        for row in 0..3 {
            v[row][col] = *vecs.get(row * 3 + col)?;
        }
    }
    // U = H V S^{-1}
    let hv = mat3_mul_local(h, &v);
    let mut u = [[0.0; 3]; 3];
    for col in 0..3 {
        let scale = if s[col] > 1e-12 { 1.0 / s[col] } else { 0.0 };
        for row in 0..3 {
            u[row][col] = hv[row][col] * scale;
        }
    }
    // Orthonormalize U columns if a singular value vanished.
    for col in 0..3 {
        if s[col] <= 1e-12 {
            let mut c = [u[0][col], u[1][col], u[2][col]];
            if col == 2 {
                c = crate::linalg::cross([u[0][0], u[1][0], u[2][0]], [u[0][1], u[1][1], u[2][1]]);
            }
            let n = normalize3(c)?;
            u[0][col] = n[0];
            u[1][col] = n[1];
            u[2][col] = n[2];
        }
    }
    let mut r = mat3_mul_local(&v, &mat3_transpose(&u));
    if mat3_det_local(&r) < 0.0 {
        let mut vfix = v;
        vfix[0][2] = -vfix[0][2];
        vfix[1][2] = -vfix[1][2];
        vfix[2][2] = -vfix[2][2];
        r = mat3_mul_local(&vfix, &mat3_transpose(&u));
    }
    r.iter().flatten().all(|x| x.is_finite()).then_some(r)
}

fn mat3_mul_local(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    crate::linalg::mat3_mul(a, b)
}

/// Multi-view object pose: triangulate model points, then Kabsch into the shared frame.
///
/// `model` is in the object frame. `views[i]` lists observations of `model[i]`
/// (same length as `model`). Needs at least three model points and two cameras.
pub fn estimate_multiview_pose(cams: &[FusionCamera], model: &[[f64; 3]], views: &[Vec<Observation>]) -> Result<Pose, CameraError> {
    if model.len() != views.len() || model.len() < 3 {
        return Err(CameraError::Invalid("need at least three model points with views".into()));
    }
    if cams.len() < 2 {
        return Err(CameraError::Invalid("need at least two calibrated cameras".into()));
    }
    let mut world = Vec::with_capacity(model.len());
    for obs in views {
        world.push(triangulate_point(cams, obs)?);
    }
    kabsch(model, &world)
}

/// Mean reprojection RMS of a world point set.
pub fn fusion_reprojection_rms(cams: &[FusionCamera], world: &[[f64; 3]], views: &[Vec<Observation>]) -> Result<f64, CameraError> {
    if world.len() != views.len() || world.is_empty() {
        return Err(CameraError::Invalid("world/view length mismatch".into()));
    }
    let mut acc = 0.0;
    let mut n = 0usize;
    for (p, obs) in world.iter().zip(views.iter()) {
        for o in obs {
            let cam = camera_by_id(cams, o.camera).ok_or_else(|| CameraError::Invalid("observation camera missing".into()))?;
            let (u, v) = project(&cam.k, &cam.pose, *p).ok_or_else(|| CameraError::Invalid("reprojection failed".into()))?;
            acc += (u - o.uv.0).hypot(v - o.uv.1).powi(2);
            n = n.saturating_add(1);
        }
    }
    if n == 0 {
        return Err(CameraError::Invalid("no observations".into()));
    }
    Ok((acc / n as f64).sqrt())
}

/// Position error as a fraction of the distance from the origin, and orientation error in degrees.
pub fn pose_error(gt: &Pose, est: &Pose) -> Result<(f64, f64), CameraError> {
    let c0 = gt.center_world();
    let c1 = est.center_world();
    let dist = (c0[0] * c0[0] + c0[1] * c0[1] + c0[2] * c0[2]).sqrt();
    if !dist.is_finite() || dist < 1e-9 {
        return Err(CameraError::Invalid("ground-truth camera is at the origin".into()));
    }
    let perr = ((c0[0] - c1[0]).powi(2) + (c0[1] - c1[1]).powi(2) + (c0[2] - c1[2]).powi(2)).sqrt();
    let q0 = rot_to_quat(&mat3_transpose(&gt.r)).ok_or_else(|| CameraError::Invalid("gt rotation".into()))?;
    let q1 = rot_to_quat(&mat3_transpose(&est.r)).ok_or_else(|| CameraError::Invalid("est rotation".into()))?;
    let ori = quat_angle_deg(q0, q1).ok_or_else(|| CameraError::Invalid("orientation error".into()))?;
    Ok((perr / dist, ori))
}

/// Ray of a pixel in world coordinates (origin = camera centre).
pub fn world_ray(cam: &FusionCamera, uv: (f64, f64)) -> Result<([f64; 3], [f64; 3]), CameraError> {
    if !finite_uv(uv) {
        return Err(CameraError::Invalid("non-finite pixel".into()));
    }
    let dir_c = unproject_ray(&cam.k, uv.0, uv.1).ok_or_else(|| CameraError::Invalid("unproject failed".into()))?;
    let rt = mat3_transpose(&cam.pose.r);
    let dir_w = normalize3(mat3_vec(&rt, dir_c)).ok_or_else(|| CameraError::Invalid("ray direction".into()))?;
    Ok((cam.pose.center_world(), dir_w))
}
