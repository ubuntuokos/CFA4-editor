//! Planar homography (DLT + Hartley normalisation). Own Rust, textbook equations.

use crate::linalg::{smallest_eigenvec, solve};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Homography(pub [[f64; 3]; 3]);

impl Homography {
    pub const IDENTITY: Self = Self([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    pub fn is_finite(&self) -> bool {
        self.0.iter().flatten().all(|v| v.is_finite())
    }

    pub fn apply(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let m = &self.0;
        let w = m[2][0] * x + m[2][1] * y + m[2][2];
        if !w.is_finite() || w.abs() < 1e-12 {
            return None;
        }
        let u = (m[0][0] * x + m[0][1] * y + m[0][2]) / w;
        let v = (m[1][0] * x + m[1][1] * y + m[1][2]) / w;
        (u.is_finite() && v.is_finite()).then_some((u, v))
    }

    pub fn inverse(&self) -> Option<Self> {
        crate::linalg::mat3_inv(&self.0).map(Self)
    }
}

fn hartley(pts: &[(f64, f64)]) -> Option<(Vec<(f64, f64)>, [[f64; 3]; 3])> {
    if pts.len() < 4 {
        return None;
    }
    let n = pts.len() as f64;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for &(x, y) in pts {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        cx += x;
        cy += y;
    }
    cx /= n;
    cy /= n;
    let mut mean = 0.0;
    for &(x, y) in pts {
        mean += ((x - cx).hypot(y - cy)).max(0.0);
    }
    mean /= n;
    if mean < 1e-12 {
        return None;
    }
    let s = std::f64::consts::SQRT_2 / mean;
    let t = [[s, 0.0, -s * cx], [0.0, s, -s * cy], [0.0, 0.0, 1.0]];
    let out: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| ((x - cx) * s, (y - cy) * s)).collect();
    Some((out, t))
}

fn mat3_mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    crate::linalg::mat3_mul(a, b)
}

/// Least-squares homography from ≥ 4 correspondences.
pub fn fit_homography(src: &[(f64, f64)], dst: &[(f64, f64)]) -> Option<Homography> {
    if src.len() != dst.len() || src.len() < 4 {
        return None;
    }
    let (ns, ts) = hartley(src)?;
    let (nd, td) = hartley(dst)?;
    let n = ns.len();
    let mut ata = vec![0.0; 81];
    for i in 0..n {
        let (x, y) = *ns.get(i)?;
        let (u, v) = *nd.get(i)?;
        let rows = [[-x, -y, -1.0, 0.0, 0.0, 0.0, u * x, u * y, u], [0.0, 0.0, 0.0, -x, -y, -1.0, v * x, v * y, v]];
        for row in rows {
            for r in 0..9 {
                for c in 0..9 {
                    ata[r * 9 + c] += row[r] * row[c];
                }
            }
        }
    }
    let h = smallest_eigenvec(&ata, 9)?;
    let hn = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], h[8]]];
    let td_inv = crate::linalg::mat3_inv(&td)?;
    let h_denorm = mat3_mul(&td_inv, &mat3_mul(&hn, &ts));
    let scale = h_denorm[2][2];
    let mut out = h_denorm;
    if scale.abs() > 1e-12 {
        for row in &mut out {
            for v in row {
                *v /= scale;
            }
        }
    }
    let hg = Homography(out);
    hg.is_finite().then_some(hg)
}

/// Mean transfer error in pixels.
pub fn transfer_rms(h: &Homography, src: &[(f64, f64)], dst: &[(f64, f64)]) -> Option<f64> {
    if src.len() != dst.len() || src.is_empty() {
        return None;
    }
    let mut acc = 0.0;
    for (s, d) in src.iter().zip(dst.iter()) {
        let (u, v) = h.apply(s.0, s.1)?;
        acc += (u - d.0).hypot(v - d.1).powi(2);
    }
    Some((acc / src.len() as f64).sqrt())
}

/// Keep `solve` referenced for callers that still use 8-parameter DLT fallbacks.
#[allow(dead_code)]
fn _keep_solve() {
    let _ = solve;
}
