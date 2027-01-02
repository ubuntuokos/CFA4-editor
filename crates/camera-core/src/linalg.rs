//! Small dense linear algebra for calibration (CPU, no BLAS).

/// Solve `A x = b` in place with partial pivoting. `a` is n×n row-major.
pub fn solve(a: &mut [f64], b: &mut [f64], n: usize) -> Option<Vec<f64>> {
    if n == 0 || a.len() != n.checked_mul(n)? || b.len() != n {
        return None;
    }
    if a.iter().chain(b.iter()).any(|v| !v.is_finite()) {
        return None;
    }
    for k in 0..n {
        let mut piv = k;
        let mut best = a.get(k * n + k).copied()?.abs();
        for i in (k + 1)..n {
            let v = a.get(i * n + k).copied()?.abs();
            if v > best {
                best = v;
                piv = i;
            }
        }
        if best < 1e-14 {
            return None;
        }
        if piv != k {
            for j in 0..n {
                a.swap(k * n + j, piv * n + j);
            }
            b.swap(k, piv);
        }
        let akk = *a.get(k * n + k)?;
        for i in (k + 1)..n {
            let f = *a.get(i * n + k)? / akk;
            if !f.is_finite() {
                return None;
            }
            a[i * n + k] = 0.0;
            for j in (k + 1)..n {
                let aikj = *a.get(k * n + j)?;
                let cell = a.get_mut(i * n + j)?;
                *cell -= f * aikj;
            }
            b[i] -= f * b[k];
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = *b.get(i)?;
        for j in (i + 1)..n {
            s -= *a.get(i * n + j)? * *x.get(j)?;
        }
        let d = *a.get(i * n + i)?;
        if d.abs() < 1e-18 {
            return None;
        }
        let v = s / d;
        if !v.is_finite() {
            return None;
        }
        x[i] = v;
    }
    Some(x)
}

pub fn mat3_mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    o
}

pub fn mat3_vec(a: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [a[0][0] * v[0] + a[0][1] * v[1] + a[0][2] * v[2], a[1][0] * v[0] + a[1][1] * v[1] + a[1][2] * v[2], a[2][0] * v[0] + a[2][1] * v[1] + a[2][2] * v[2]]
}

pub fn mat3_transpose(a: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [[a[0][0], a[1][0], a[2][0]], [a[0][1], a[1][1], a[2][1]], [a[0][2], a[1][2], a[2][2]]]
}

pub fn mat3_det(a: &[[f64; 3]; 3]) -> f64 {
    a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
}

pub fn mat3_inv(a: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let d = mat3_det(a);
    if !d.is_finite() || d.abs() < 1e-18 {
        return None;
    }
    let inv = [
        [(a[1][1] * a[2][2] - a[1][2] * a[2][1]) / d, (a[0][2] * a[2][1] - a[0][1] * a[2][2]) / d, (a[0][1] * a[1][2] - a[0][2] * a[1][1]) / d],
        [(a[1][2] * a[2][0] - a[1][0] * a[2][2]) / d, (a[0][0] * a[2][2] - a[0][2] * a[2][0]) / d, (a[0][2] * a[1][0] - a[0][0] * a[1][2]) / d],
        [(a[1][0] * a[2][1] - a[1][1] * a[2][0]) / d, (a[0][1] * a[2][0] - a[0][0] * a[2][1]) / d, (a[0][0] * a[1][1] - a[0][1] * a[1][0]) / d],
    ];
    inv.iter().flatten().all(|v| v.is_finite()).then_some(inv)
}

pub fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

pub fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm3(v);
    if !n.is_finite() || n < 1e-18 {
        return None;
    }
    Some([v[0] / n, v[1] / n, v[2] / n])
}

pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Jacobi eigen-decomposition of a symmetric n×n matrix. Returns eigenvalues and
/// eigenvectors as columns of `vecs` (row-major n×n).
pub fn jacobi_eigen(sym: &[f64], n: usize) -> Option<(Vec<f64>, Vec<f64>)> {
    if n == 0 || n > 16 || sym.len() != n.checked_mul(n)? {
        return None;
    }
    let mut a = sym.to_vec();
    let mut v = vec![0.0; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }
    for _ in 0..64 {
        let mut p = 0;
        let mut q = 1;
        let mut max = 0.0;
        for i in 0..n {
            for j in (i + 1)..n {
                let val = a.get(i * n + j).copied()?.abs();
                if val > max {
                    max = val;
                    p = i;
                    q = j;
                }
            }
        }
        if max < 1e-14 {
            break;
        }
        let app = *a.get(p * n + p)?;
        let aqq = *a.get(q * n + q)?;
        let apq = *a.get(p * n + q)?;
        let tau = (aqq - app) / (2.0 * apq);
        let t = tau.signum() / (tau.abs() + (1.0 + tau * tau).sqrt());
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        for k in 0..n {
            if k != p && k != q {
                let akp = *a.get(k * n + p)?;
                let akq = *a.get(k * n + q)?;
                a[k * n + p] = c * akp - s * akq;
                a[p * n + k] = a[k * n + p];
                a[k * n + q] = s * akp + c * akq;
                a[q * n + k] = a[k * n + q];
            }
        }
        a[p * n + p] = c * c * app - 2.0 * s * c * apq + s * s * aqq;
        a[q * n + q] = s * s * app + 2.0 * s * c * apq + c * c * aqq;
        a[p * n + q] = 0.0;
        a[q * n + p] = 0.0;
        for k in 0..n {
            let vkp = *v.get(k * n + p)?;
            let vkq = *v.get(k * n + q)?;
            v[k * n + p] = c * vkp - s * vkq;
            v[k * n + q] = s * vkp + c * vkq;
        }
    }
    let mut evals = Vec::with_capacity(n);
    for i in 0..n {
        evals.push(*a.get(i * n + i)?);
    }
    Some((evals, v))
}

/// Smallest-eigenvalue eigenvector of a symmetric n×n matrix.
pub fn smallest_eigenvec(sym: &[f64], n: usize) -> Option<Vec<f64>> {
    let (evals, vecs) = jacobi_eigen(sym, n)?;
    let mut best = 0;
    let mut best_v = *evals.first()?;
    for (i, e) in evals.iter().enumerate().skip(1) {
        if *e < best_v {
            best_v = *e;
            best = i;
        }
    }
    let mut out = Vec::with_capacity(n);
    for r in 0..n {
        out.push(*vecs.get(r * n + best)?);
    }
    let nrm = out.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !nrm.is_finite() || nrm < 1e-18 {
        return None;
    }
    for v in &mut out {
        *v /= nrm;
    }
    Some(out)
}

/// Rotation matrix to unit quaternion (w, x, y, z).
pub fn rot_to_quat(r: &[[f64; 3]; 3]) -> Option<[f64; 4]> {
    let t = r[0][0] + r[1][1] + r[2][2];
    let q = if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        [0.25 * s, (r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        [(r[2][1] - r[1][2]) / s, 0.25 * s, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s]
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        [(r[0][2] - r[2][0]) / s, (r[0][1] + r[1][0]) / s, 0.25 * s, (r[1][2] + r[2][1]) / s]
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        [(r[1][0] - r[0][1]) / s, (r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, 0.25 * s]
    };
    crate::units::quat_normalize(q)
}

pub fn quat_to_rot(q: [f64; 4]) -> Option<[[f64; 3]; 3]> {
    let q = crate::units::quat_normalize(q)?;
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    Some([
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ])
}

/// Angle in degrees between two unit quaternions.
pub fn quat_angle_deg(a: [f64; 4], b: [f64; 4]) -> Option<f64> {
    let a = crate::units::quat_normalize(a)?;
    let b = crate::units::quat_normalize(b)?;
    let mut d = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]).abs();
    d = d.clamp(0.0, 1.0);
    Some(crate::units::rad_to_deg(2.0 * d.acos()))
}
