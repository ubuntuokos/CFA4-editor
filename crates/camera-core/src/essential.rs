//! Two-view essential matrix: normalised 8-point, RANSAC, pose recovery.

use crate::linalg::{ata_from_rows, mat3_mul, mat3_transpose, mat3_vec, normalize3, skew3, smallest_eigenvec, svd3};
use crate::pinhole::{IntrinsicsK, Pose, unproject_ray};

/// Maximum RANSAC trials for the essential matrix.
pub const MAX_RANSAC: usize = 256;
/// Minimum correspondences for a two-view solve.
pub const MIN_TWO_VIEW: usize = 8;

fn pix_to_norm(k: &IntrinsicsK, uv: (f64, f64)) -> Option<[f64; 3]> {
    unproject_ray(k, uv.0, uv.1)
}

fn eight_point(n1: &[[f64; 3]], n2: &[[f64; 3]]) -> Option<[[f64; 3]; 3]> {
    if n1.len() != n2.len() || n1.len() < MIN_TWO_VIEW {
        return None;
    }
    let mut rows = Vec::with_capacity(n1.len());
    for (a, b) in n1.iter().zip(n2.iter()) {
        rows.push(vec![b[0] * a[0], b[0] * a[1], b[0] * a[2], b[1] * a[0], b[1] * a[1], b[1] * a[2], b[2] * a[0], b[2] * a[1], b[2] * a[2]]);
    }
    let ata = ata_from_rows(&rows, 9)?;
    let evec = smallest_eigenvec(&ata, 9)?;
    let mut e = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            e[i][j] = *evec.get(i * 3 + j)?;
        }
    }
    enforce_rank2(&e)
}

fn enforce_rank2(e: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let (u, mut s, v) = svd3(e)?;
    s[2] = 0.0;
    // Average the first two singular values (essential matrix constraint).
    let m = 0.5 * (s[0].abs() + s[1].abs());
    s[0] = m;
    s[1] = m;
    let mut sigma = [[0.0; 3]; 3];
    sigma[0][0] = s[0];
    sigma[1][1] = s[1];
    let vt = mat3_transpose(&v);
    Some(mat3_mul(&u, &mat3_mul(&sigma, &vt)))
}

fn sampson(e: &[[f64; 3]; 3], x1: [f64; 3], x2: [f64; 3]) -> Option<f64> {
    let ex1 = mat3_vec(e, x1);
    let etx2 = mat3_vec(&mat3_transpose(e), x2);
    let x2e = x2[0] * ex1[0] + x2[1] * ex1[1] + x2[2] * ex1[2];
    let denom = ex1[0] * ex1[0] + ex1[1] * ex1[1] + etx2[0] * etx2[0] + etx2[1] * etx2[1];
    if !denom.is_finite() || denom < 1e-18 {
        return None;
    }
    let v = (x2e * x2e) / denom;
    v.is_finite().then_some(v)
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.0
    }
    fn usize(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() as usize) % n }
    }
}

fn sample8(n: usize, rng: &mut Lcg) -> Option<[usize; 8]> {
    if n < 8 {
        return None;
    }
    let mut idx = [0usize; 8];
    for i in 0..8 {
        let mut tries = 0;
        loop {
            let c = rng.usize(n);
            if !idx[..i].contains(&c) {
                idx[i] = c;
                break;
            }
            tries += 1;
            if tries > 64 {
                return None;
            }
        }
    }
    Some(idx)
}

/// Estimate E from pixel correspondences with known intrinsics.
pub fn estimate_essential(k: &IntrinsicsK, pts1: &[(f64, f64)], pts2: &[(f64, f64)], thresh: f64) -> Option<([[f64; 3]; 3], Vec<bool>)> {
    if pts1.len() != pts2.len() || pts1.len() < MIN_TWO_VIEW {
        return None;
    }
    if pts1.iter().chain(pts2.iter()).any(|p| !p.0.is_finite() || !p.1.is_finite()) {
        return None;
    }
    let mut n1 = Vec::with_capacity(pts1.len());
    let mut n2 = Vec::with_capacity(pts2.len());
    for (a, b) in pts1.iter().zip(pts2.iter()) {
        n1.push(pix_to_norm(k, *a)?);
        n2.push(pix_to_norm(k, *b)?);
    }
    let mut rng = Lcg(0xC0FFEE_u64 ^ (pts1.len() as u64));
    let mut best_inliers = vec![false; pts1.len()];
    let mut best_count = 0usize;
    let mut best_e = None;
    let trials = MAX_RANSAC.min(32 + pts1.len());
    for _ in 0..trials {
        let idx = sample8(pts1.len(), &mut rng)?;
        let mut s1 = Vec::with_capacity(8);
        let mut s2 = Vec::with_capacity(8);
        for i in idx {
            s1.push(*n1.get(i)?);
            s2.push(*n2.get(i)?);
        }
        let Some(e) = eight_point(&s1, &s2) else {
            continue;
        };
        let mut inliers = vec![false; pts1.len()];
        let mut count = 0usize;
        for i in 0..pts1.len() {
            if let Some(err) = sampson(&e, *n1.get(i)?, *n2.get(i)?)
                && err <= thresh
            {
                inliers[i] = true;
                count += 1;
            }
        }
        if count > best_count {
            best_count = count;
            best_inliers = inliers;
            best_e = Some(e);
        }
    }
    let e0 = best_e?;
    if best_count < MIN_TWO_VIEW {
        return None;
    }
    // Refit on inliers.
    let mut i1 = Vec::new();
    let mut i2 = Vec::new();
    for i in 0..pts1.len() {
        if best_inliers.get(i).copied().unwrap_or(false) {
            i1.push(*n1.get(i)?);
            i2.push(*n2.get(i)?);
        }
    }
    let e = eight_point(&i1, &i2).unwrap_or(e0);
    Some((e, best_inliers))
}

fn pose_from_rt(r: [[f64; 3]; 3], t: [f64; 3]) -> Pose {
    Pose { r, t }
}

fn camera_z(pose: &Pose, p: [f64; 3]) -> f64 {
    let pc = mat3_vec(&pose.r, p);
    pc[2] + pose.t[2]
}

/// Recover the relative pose of camera 2 given camera 1 at identity.
pub fn recover_pose(e: &[[f64; 3]; 3], k: &IntrinsicsK, pts1: &[(f64, f64)], pts2: &[(f64, f64)], inliers: &[bool]) -> Option<Pose> {
    let (u, _, v) = svd3(e)?;
    let w = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    let wt = mat3_transpose(&w);
    let mut r1 = mat3_mul(&u, &mat3_mul(&w, &mat3_transpose(&v)));
    let mut r2 = mat3_mul(&u, &mat3_mul(&wt, &mat3_transpose(&v)));
    if crate::linalg::mat3_det(&r1) < 0.0 {
        r1 = [[-r1[0][0], -r1[0][1], -r1[0][2]], [-r1[1][0], -r1[1][1], -r1[1][2]], [-r1[2][0], -r1[2][1], -r1[2][2]]];
    }
    if crate::linalg::mat3_det(&r2) < 0.0 {
        r2 = [[-r2[0][0], -r2[0][1], -r2[0][2]], [-r2[1][0], -r2[1][1], -r2[1][2]], [-r2[2][0], -r2[2][1], -r2[2][2]]];
    }
    let t = normalize3([u[0][2], u[1][2], u[2][2]])?;
    let candidates = [pose_from_rt(r1, t), pose_from_rt(r1, [-t[0], -t[1], -t[2]]), pose_from_rt(r2, t), pose_from_rt(r2, [-t[0], -t[1], -t[2]])];
    let cam1 = Pose::identity();
    let mut best = None;
    let mut best_n = 0usize;
    for cand in candidates {
        let mut n = 0usize;
        for i in 0..pts1.len() {
            if !inliers.get(i).copied().unwrap_or(false) {
                continue;
            }
            let (Some(a), Some(b)) = (pts1.get(i).copied(), pts2.get(i).copied()) else {
                continue;
            };
            if let Some(p) = crate::triangulate::linear_two_view(k, &cam1, &cand, a, b)
                && camera_z(&cam1, p) > 0.0
                && camera_z(&cand, p) > 0.0
            {
                n += 1;
            }
        }
        if n > best_n {
            best_n = n;
            best = Some(cand);
        }
    }
    if best_n < MIN_TWO_VIEW {
        return None;
    }
    best
}

/// Essential matrix from a known relative pose (for tests).
pub fn essential_from_pose(pose: &Pose) -> [[f64; 3]; 3] {
    mat3_mul(&skew3(pose.t), &pose.r)
}
