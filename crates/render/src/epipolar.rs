//! Relative camera pose from two views: the essential matrix by Nistér's five-point algorithm,
//! robustly (RANSAC), decomposed into a rotation and a unit translation. This is step S7a of the
//! "3-D Camera" method of Warp Stabilizer (CFA4-STABILIZER-001 §4b).
//!
//! - **Five-point solver** — D. Nistér, "An efficient solution to the five-point relative pose
//!   problem", TPAMI 26(6), 2004, in H. Stewénius' action-matrix form (Stewénius, Engels, Nistér,
//!   "Recent developments on direct relative orientation", 2006): the four-dimensional null space
//!   of the epipolar constraints gives `E = xX + yY + zZ + W`; the ten cubic constraints
//!   (`det E = 0`, `2·E·Eᵀ·E − tr(E·Eᵀ)·E = 0`) are reduced by Gauss–Jordan elimination to the
//!   action matrix of multiplication by `x`, whose real eigenvectors are the solutions. The
//!   roots of its characteristic polynomial come from Durand–Kerner iteration. Written from the
//!   papers' equations, no code taken (R3.1).
//! - **Robust fit** — RANSAC over 5-point samples scored by the Sampson distance (Fischler &
//!   Bolles 1981; Hartley & Zisserman, *Multiple View Geometry*, §11.4), fixed seed
//!   (deterministic), then a linear refit on the inliers with the essential constraint enforced.
//! - **Decomposition** — `E = U·diag(1,1,0)·Vᵀ` gives four `(R, t)` pairs; the one that puts most
//!   inliers in front of both cameras wins (the cheirality test).
//!
//! Conventions: a point `X` in camera 1 is `R·X + t` in camera 2; image points are pixels, turned
//! into rays by the [`Camera`] (focal length and principal point). The translation is a unit
//! direction; its length is not observable from two views.
//!
//! Every input is hostile (R2.4): lengths, non-finite numbers and degenerate sets are errors, the
//! sample count and the iteration count are bounded, and nothing panics.

use cfa4_geom::Vec2;

use crate::subspace::eigen_sym;

/// Pinhole camera: square pixels, no skew; `focal` in pixels, the principal point in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub focal: f64,
    pub cx: f64,
    pub cy: f64,
}

impl Camera {
    /// A camera for a `width × height` picture with the given horizontal field of view (degrees).
    pub fn from_fov(width: f64, height: f64, fov_degrees: f64) -> Option<Camera> {
        let half = fov_degrees.to_radians() / 2.0;
        let focal = width / 2.0 / half.tan();
        let ok = width > 0.0 && height > 0.0 && fov_degrees > 0.0 && fov_degrees < 180.0 && focal.is_finite() && focal > 0.0;
        ok.then_some(Camera { focal, cx: width / 2.0, cy: height / 2.0 })
    }

    pub(crate) fn ray(&self, p: Vec2) -> [f64; 3] {
        [(p.x - self.cx) / self.focal, (p.y - self.cy) / self.focal, 1.0]
    }

    fn valid(&self) -> bool {
        self.focal.is_finite() && self.focal > 1e-6 && self.cx.is_finite() && self.cy.is_finite()
    }
}

/// Why no pose came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoseError {
    /// Fewer than [`MIN_POINTS`] correspondences, or the two lists differ in length.
    TooFewPoints,
    /// A coordinate or the camera is not a usable number.
    BadInput,
    /// No essential matrix explained enough points (a flat, static or random set).
    NoSolution,
}

/// The relative pose of camera 2 from camera 1, and which correspondences agreed with it.
#[derive(Clone, Debug)]
pub struct RelativePose {
    /// Row-major rotation, `det = +1`.
    pub rotation: [[f64; 3]; 3],
    /// Unit translation direction.
    pub translation: [f64; 3],
    pub inliers: Vec<bool>,
    pub inlier_count: usize,
}

/// Fewest correspondences a pose may be asked for.
pub const MIN_POINTS: usize = 10;
/// Most correspondences looked at (the rest are ignored, in order).
pub const MAX_POINTS: usize = 4096;
/// Sampson distance, in pixels, under which a correspondence agrees with an essential matrix.
const INLIER_PX: f64 = 1.0;
const MAX_ITERS: usize = 400;
/// Fewest inliers a pose may rest on.
const MIN_INLIERS: usize = 8;

pub(crate) type M3 = [[f64; 3]; 3];

// ------------------------------------------------------------------ polynomials in x, y, z

/// The monomials of degree ≤ 3 in Nistér's order: x³ x²y xy² y³ x²z xyz y²z xz² yz² z³ x² xy y²
/// xz yz z² x y z 1.
const MONOMIALS: [(u8, u8, u8); 20] = [
    (3, 0, 0),
    (2, 1, 0),
    (1, 2, 0),
    (0, 3, 0),
    (2, 0, 1),
    (1, 1, 1),
    (0, 2, 1),
    (1, 0, 2),
    (0, 1, 2),
    (0, 0, 3),
    (2, 0, 0),
    (1, 1, 0),
    (0, 2, 0),
    (1, 0, 1),
    (0, 1, 1),
    (0, 0, 2),
    (1, 0, 0),
    (0, 1, 0),
    (0, 0, 1),
    (0, 0, 0),
];

/// Index of a monomial by its exponents; `None` above degree three.
fn mono_index(i: usize, j: usize, k: usize) -> Option<usize> {
    MONOMIALS.iter().position(|&(a, b, c)| (a as usize, b as usize, c as usize) == (i, j, k))
}

#[derive(Clone, Copy)]
struct Poly([f64; 20]);

struct Table {
    /// `idx[i][j][k]` for exponents up to 3, `usize::MAX` for degree > 3.
    idx: [[[usize; 4]; 4]; 4],
}

impl Table {
    fn new() -> Table {
        let mut idx = [[[usize::MAX; 4]; 4]; 4];
        for i in 0..4 {
            for j in 0..4 {
                for k in 0..4 {
                    if let Some(n) = mono_index(i, j, k) {
                        idx[i][j][k] = n;
                    }
                }
            }
        }
        Table { idx }
    }
}

impl Poly {
    const ZERO: Poly = Poly([0.0; 20]);

    fn mul(&self, o: &Poly, t: &Table) -> Poly {
        let mut r = Poly::ZERO;
        for (a, &ca) in self.0.iter().enumerate() {
            if ca == 0.0 {
                continue;
            }
            let (ai, aj, ak) = MONOMIALS[a];
            for (b, &cb) in o.0.iter().enumerate() {
                if cb == 0.0 {
                    continue;
                }
                let (bi, bj, bk) = MONOMIALS[b];
                let (i, j, k) = ((ai + bi) as usize, (aj + bj) as usize, (ak + bk) as usize);
                if i < 4 && j < 4 && k < 4 {
                    let n = t.idx[i][j][k];
                    if n != usize::MAX {
                        r.0[n] += ca * cb;
                    }
                }
            }
        }
        r
    }

    fn add(&self, o: &Poly) -> Poly {
        let mut r = *self;
        for (a, b) in r.0.iter_mut().zip(o.0.iter()) {
            *a += b;
        }
        r
    }

    fn scale(&self, s: f64) -> Poly {
        let mut r = *self;
        for a in &mut r.0 {
            *a *= s;
        }
        r
    }
}

// ------------------------------------------------------------------ the five-point solver

/// The essential matrices (up to ten, unit Frobenius norm) that satisfy `q2ᵀ·E·q1 = 0` for five
/// correspondences of normalised image points. Empty when the sample is degenerate.
pub fn five_point(q1: &[[f64; 2]; 5], q2: &[[f64; 2]; 5]) -> Vec<M3> {
    five_point_with(q1, q2, &Table::new())
}

fn five_point_with(q1: &[[f64; 2]; 5], q2: &[[f64; 2]; 5], t: &Table) -> Vec<M3> {
    // the epipolar constraints, E row-major: [x2x1 x2y1 x2 y2x1 y2y1 y2 x1 y1 1] · e = 0
    let mut ata = vec![0.0; 81];
    for (a, b) in q1.iter().zip(q2.iter()) {
        let row = [b[0] * a[0], b[0] * a[1], b[0], b[1] * a[0], b[1] * a[1], b[1], a[0], a[1], 1.0];
        if row.iter().any(|v| !v.is_finite()) {
            return Vec::new();
        }
        for i in 0..9 {
            for j in 0..9 {
                ata[i * 9 + j] += row[i] * row[j];
            }
        }
    }
    let (_vals, vecs) = eigen_sym(ata, 9);
    // the four smallest eigenvalues' eigenvectors span the null space
    let basis: Vec<&Vec<f64>> = vecs.iter().skip(5).collect();
    if basis.len() != 4 {
        return Vec::new();
    }
    // E = x·X + y·Y + z·Z + W as a matrix of linear polynomials
    let mut e = [[Poly::ZERO; 3]; 3];
    let (ix, iy, iz, i1) = (16, 17, 18, 19);
    for r in 0..3 {
        for c in 0..3 {
            let n = r * 3 + c;
            e[r][c].0[ix] = basis[0][n];
            e[r][c].0[iy] = basis[1][n];
            e[r][c].0[iz] = basis[2][n];
            e[r][c].0[i1] = basis[3][n];
        }
    }
    let m = |a: &Poly, b: &Poly| a.mul(b, t);
    // det(E)
    let det = m(&e[0][0], &m(&e[1][1], &e[2][2]).add(&m(&e[1][2], &e[2][1]).scale(-1.0)))
        .add(&m(&e[0][1], &m(&e[1][2], &e[2][0]).add(&m(&e[1][0], &e[2][2]).scale(-1.0))))
        .add(&m(&e[0][2], &m(&e[1][0], &e[2][1]).add(&m(&e[1][1], &e[2][0]).scale(-1.0))));
    // E·Eᵀ
    let mut eet = [[Poly::ZERO; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            let mut s = Poly::ZERO;
            for k in 0..3 {
                s = s.add(&m(&e[r][k], &e[c][k]));
            }
            eet[r][c] = s;
        }
    }
    let tr = eet[0][0].add(&eet[1][1]).add(&eet[2][2]);
    let mut rows: Vec<Poly> = vec![det];
    for r in 0..3 {
        for c in 0..3 {
            let mut s = Poly::ZERO;
            for k in 0..3 {
                s = s.add(&m(&eet[r][k], &e[k][c]));
            }
            rows.push(s.scale(2.0).add(&m(&tr, &e[r][c]).scale(-1.0)));
        }
    }
    // Gauss–Jordan on the first ten columns (the degree-3 monomials)
    let mut a: Vec<[f64; 20]> = rows.iter().map(|p| p.0).collect();
    for col in 0..10 {
        let Some(piv) = (col..10).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs())) else {
            return Vec::new();
        };
        if a[piv][col].is_nan() || a[piv][col].abs() <= 1e-10 {
            return Vec::new();
        }
        a.swap(piv, col);
        let d = a[col][col];
        for v in &mut a[col] {
            *v /= d;
        }
        let pivot_row = a[col];
        for (r, row) in a.iter_mut().enumerate() {
            if r != col {
                let f = row[col];
                if f != 0.0 {
                    for (v, p) in row.iter_mut().zip(pivot_row.iter()) {
                        *v -= f * p;
                    }
                }
            }
        }
    }
    // action matrix of multiplication by x on the basis x² xy y² xz yz z² x y z 1
    let neg = |i: usize| -> [f64; 10] {
        let mut r = [0.0; 10];
        for (j, v) in r.iter_mut().enumerate() {
            *v = -a[i][10 + j];
        }
        r
    };
    let unit = |j: usize| -> [f64; 10] {
        let mut r = [0.0; 10];
        r[j] = 1.0;
        r
    };
    let action: [[f64; 10]; 10] = [neg(0), neg(1), neg(2), neg(4), neg(5), neg(7), unit(0), unit(1), unit(3), unit(6)];
    if action.iter().flatten().any(|v| !v.is_finite()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for lambda in real_eigenvalues(&action) {
        let Some(b) = null_vector(&action, lambda) else { continue };
        if b[9].is_nan() || b[9].abs() <= 1e-9 {
            continue;
        }
        let (x, y, z) = (b[6] / b[9], b[7] / b[9], b[8] / b[9]);
        let mut em = [[0.0; 3]; 3];
        for (r, row) in em.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                let n = r * 3 + c;
                *v = x * basis[0][n] + y * basis[1][n] + z * basis[2][n] + basis[3][n];
            }
        }
        let norm = em.iter().flatten().map(|v| v * v).sum::<f64>().sqrt();
        if norm.is_finite() && norm > 1e-12 {
            for v in em.iter_mut().flatten() {
                *v /= norm;
            }
            out.push(em);
        }
    }
    out
}

/// The real eigenvalues of a 10 × 10 matrix: roots of its characteristic polynomial
/// (Faddeev–LeVerrier), found by Durand–Kerner iteration.
fn real_eigenvalues(a: &[[f64; 10]; 10]) -> Vec<f64> {
    const N: usize = 10;
    // characteristic polynomial λⁿ + c1 λⁿ⁻¹ + … + cn
    let mut c = vec![1.0];
    let mut mk = [[0.0; N]; N];
    for (i, row) in mk.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for k in 1..=N {
        let mut am = [[0.0; N]; N];
        for i in 0..N {
            for j in 0..N {
                am[i][j] = (0..N).map(|l| a[i][l] * mk[l][j]).sum();
            }
        }
        let ck = -(0..N).map(|i| am[i][i]).sum::<f64>() / k as f64;
        c.push(ck);
        mk = am;
        for (i, row) in mk.iter_mut().enumerate() {
            row[i] += ck;
        }
    }
    if c.iter().any(|v| !v.is_finite()) {
        return Vec::new();
    }
    // Cauchy bound for the starting circle
    let radius = 1.0 + c.iter().skip(1).map(|v| v.abs()).fold(0.0_f64, f64::max);
    let mut z: Vec<(f64, f64)> = (0..N)
        .map(|k| {
            let ang = 0.4 + std::f64::consts::TAU * k as f64 / N as f64;
            let r = radius.min(10.0) * 0.5;
            (r * ang.cos(), r * ang.sin())
        })
        .collect();
    let eval = |x: (f64, f64)| -> (f64, f64) {
        let mut acc = (1.0, 0.0);
        for &ck in c.iter().skip(1) {
            acc = (acc.0 * x.0 - acc.1 * x.1 + ck, acc.0 * x.1 + acc.1 * x.0);
        }
        acc
    };
    for _ in 0..400 {
        let mut moved = 0.0_f64;
        for i in 0..N {
            let mut den = (1.0, 0.0);
            for j in 0..N {
                if j != i {
                    let d = (z[i].0 - z[j].0, z[i].1 - z[j].1);
                    den = (den.0 * d.0 - den.1 * d.1, den.0 * d.1 + den.1 * d.0);
                }
            }
            let num = eval(z[i]);
            let n2 = den.0 * den.0 + den.1 * den.1;
            if n2.is_nan() || n2 <= 1e-300 {
                continue;
            }
            let step = ((num.0 * den.0 + num.1 * den.1) / n2, (num.1 * den.0 - num.0 * den.1) / n2);
            z[i] = (z[i].0 - step.0, z[i].1 - step.1);
            moved = moved.max(step.0.abs() + step.1.abs());
        }
        if moved < 1e-13 {
            break;
        }
    }
    z.iter().filter(|r| r.0.is_finite() && r.1.is_finite() && r.1.abs() < 1e-6 * (1.0 + r.0.abs())).map(|r| r.0).collect()
}

/// The unit vector `v` with `(A − λI)·v ≈ 0`: the smallest eigenvector of the normal matrix.
fn null_vector(a: &[[f64; 10]; 10], lambda: f64) -> Option<[f64; 10]> {
    let mut s = [[0.0; 10]; 10];
    for i in 0..10 {
        for j in 0..10 {
            s[i][j] = a[i][j] - if i == j { lambda } else { 0.0 };
        }
    }
    let mut n = vec![0.0; 100];
    for i in 0..10 {
        for j in 0..10 {
            n[i * 10 + j] = (0..10).map(|k| s[k][i] * s[k][j]).sum();
        }
    }
    let (_vals, vecs) = eigen_sym(n, 10);
    let v = vecs.last()?;
    let mut out = [0.0; 10];
    for (o, x) in out.iter_mut().zip(v.iter()) {
        *o = *x;
    }
    out.iter().all(|v| v.is_finite()).then_some(out)
}

// ------------------------------------------------------------------ geometry helpers

pub(crate) fn mat_vec(e: &M3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| e[r][0] * v[0] + e[r][1] * v[1] + e[r][2] * v[2])
}

fn mat_t_vec(e: &M3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|c| e[0][c] * v[0] + e[1][c] * v[1] + e[2][c] * v[2])
}

pub(crate) fn mat_mul(a: &M3, b: &M3) -> M3 {
    let mut r = [[0.0; 3]; 3];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}

pub(crate) fn transpose(a: &M3) -> M3 {
    [[a[0][0], a[1][0], a[2][0]], [a[0][1], a[1][1], a[2][1]], [a[0][2], a[1][2], a[2][2]]]
}

pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn unit3(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = dot(v, v).sqrt();
    (n.is_finite() && n > 1e-12).then(|| [v[0] / n, v[1] / n, v[2] / n])
}

/// Squared Sampson distance of one correspondence to an essential matrix (normalised units).
fn sampson2(e: &M3, p1: [f64; 3], p2: [f64; 3]) -> f64 {
    let ex = mat_vec(e, p1);
    let etx = mat_t_vec(e, p2);
    let num = dot(p2, ex);
    let den = ex[0] * ex[0] + ex[1] * ex[1] + etx[0] * etx[0] + etx[1] * etx[1];
    if den > 1e-300 { num * num / den } else { f64::INFINITY }
}

/// `E = U·diag(1,1,0)·Vᵀ` → the four `(R, t)` candidates; empty for a rank-deficient `E`.
fn decompose(e: &M3) -> Vec<(M3, [f64; 3])> {
    // V from the eigenvectors of EᵀE (the two largest share the singular value, the third is the null direction)
    let ete = mat_mul(&transpose(e), e);
    let flat: Vec<f64> = ete.iter().flatten().copied().collect();
    let (vals, vecs) = eigen_sym(flat, 3);
    if vals.len() != 3 || vals[0] <= 1e-12 || vals[1] <= 1e-12 {
        return Vec::new();
    }
    let v1 = [vecs[0][0], vecs[0][1], vecs[0][2]];
    let v2 = [vecs[1][0], vecs[1][1], vecs[1][2]];
    let v3 = cross(v1, v2);
    // u_i = E·v_i / σ_i with σ the common singular value
    let s = ((vals[0] + vals[1]) / 2.0).sqrt();
    let u1 = mat_vec(e, v1).map(|x| x / s);
    let u2 = mat_vec(e, v2).map(|x| x / s);
    let u3 = cross(u1, u2);
    let v = [[v1[0], v2[0], v3[0]], [v1[1], v2[1], v3[1]], [v1[2], v2[2], v3[2]]];
    let u = [[u1[0], u2[0], u3[0]], [u1[1], u2[1], u3[1]], [u1[2], u2[2], u3[2]]];
    let w: M3 = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    let vt = transpose(&v);
    let r1 = mat_mul(&mat_mul(&u, &w), &vt);
    let r2 = mat_mul(&mat_mul(&u, &transpose(&w)), &vt);
    let Some(t) = unit3(u3) else { return Vec::new() };
    let neg = [-t[0], -t[1], -t[2]];
    vec![(r1, t), (r1, neg), (r2, t), (r2, neg)]
}

/// Depths of a point along both cameras' rays for the pose `(R, t)`; `None` if the rays are parallel.
pub(crate) fn depths(r: &M3, t: [f64; 3], p1: [f64; 3], p2: [f64; 3]) -> Option<(f64, f64)> {
    // λ1·R·p1 + t = λ2·p2 → least squares in (λ1, λ2)
    let a = mat_vec(r, p1);
    let (aa, ab, bb) = (dot(a, a), dot(a, p2), dot(p2, p2));
    let (ta, tb) = (dot(a, t), dot(p2, t));
    // minimise |λ1 a − λ2 p2 + t|²
    let det = aa * bb - ab * ab;
    if det.is_nan() || det.abs() <= 1e-14 * aa * bb {
        return None;
    }
    let l1 = (-ta * bb + tb * ab) / det;
    let l2 = (-ta * ab + tb * aa) / det;
    Some((l1, l2))
}

pub(crate) fn det3(m: &M3) -> f64 {
    dot(m[0], cross(m[1], m[2]))
}

// ------------------------------------------------------------------ the robust pose

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// The relative pose between two views from corresponding pixels (`a[i]` ↔ `b[i]`).
pub fn relative_pose(a: &[Vec2], b: &[Vec2], cam: Camera) -> Result<RelativePose, PoseError> {
    if a.len() != b.len() || a.len() < MIN_POINTS {
        return Err(PoseError::TooFewPoints);
    }
    let n = a.len().min(MAX_POINTS);
    if !cam.valid() || a.iter().chain(b.iter()).take(2 * n).any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return Err(PoseError::BadInput);
    }
    let p1: Vec<[f64; 3]> = a.iter().take(n).map(|&p| cam.ray(p)).collect();
    let p2: Vec<[f64; 3]> = b.iter().take(n).map(|&p| cam.ray(p)).collect();
    let thr2 = (INLIER_PX / cam.focal).powi(2);
    let table = Table::new();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut best: Option<(M3, usize)> = None;
    let mut iters = MAX_ITERS;
    let mut it = 0;
    while it < iters {
        it += 1;
        // five distinct correspondences
        let mut idx = [0usize; 5];
        let mut k = 0;
        let mut tries = 0;
        while k < 5 && tries < 100 {
            tries += 1;
            let c = rng.below(n);
            if !idx[..k].contains(&c) {
                idx[k] = c;
                k += 1;
            }
        }
        if k < 5 {
            break;
        }
        let q1 = idx.map(|i| [p1[i][0], p1[i][1]]);
        let q2 = idx.map(|i| [p2[i][0], p2[i][1]]);
        for e in five_point_with(&q1, &q2, &table) {
            let count = p1.iter().zip(p2.iter()).filter(|(x, y)| sampson2(&e, **x, **y) < thr2).count();
            if best.as_ref().is_none_or(|(_, c)| count > *c) {
                best = Some((e, count));
                // adaptive stop: enough iterations for 99 % confidence at this inlier ratio
                let w = count as f64 / n as f64;
                let p5 = w.powi(5);
                if p5 > 1e-9 && p5 < 1.0 {
                    let need = ((1.0_f64 - 0.99).ln() / (1.0 - p5).ln()).ceil();
                    if need.is_finite() {
                        iters = iters.min(need.max(20.0) as usize);
                    }
                } else if p5 >= 1.0 {
                    iters = iters.min(20);
                }
            }
        }
    }
    let (e0, count0) = best.ok_or(PoseError::NoSolution)?;
    if count0 < MIN_INLIERS {
        return Err(PoseError::NoSolution);
    }
    // refit on the inliers (linear least squares), then re-score
    let mut e = e0;
    let mut mask: Vec<bool> = p1.iter().zip(p2.iter()).map(|(x, y)| sampson2(&e0, *x, *y) < thr2).collect();
    if let Some(refit) = refit(&p1, &p2, &mask) {
        let m2: Vec<bool> = p1.iter().zip(p2.iter()).map(|(x, y)| sampson2(&refit, *x, *y) < thr2).collect();
        if m2.iter().filter(|v| **v).count() >= count0 {
            e = refit;
            mask = m2;
        }
    }
    // the decomposition that puts most inliers in front of both cameras
    let mut chosen: Option<(M3, [f64; 3], usize)> = None;
    for (r, t) in decompose(&e) {
        let r = if det3(&r) < 0.0 { r.map(|row| row.map(|v| -v)) } else { r };
        if det3(&r) < 0.0 {
            continue;
        }
        let front = p1
            .iter()
            .zip(p2.iter())
            .zip(mask.iter())
            .filter(|(_, m)| **m)
            .filter(|((x, y), _)| depths(&r, t, **x, **y).is_some_and(|(l1, l2)| l1 > 0.0 && l2 > 0.0))
            .count();
        if chosen.as_ref().is_none_or(|c| front > c.2) {
            chosen = Some((r, t, front));
        }
    }
    let (rotation, translation, front) = chosen.ok_or(PoseError::NoSolution)?;
    let inlier_count = mask.iter().filter(|v| **v).count();
    if front < MIN_INLIERS.min(inlier_count / 2 + 1) {
        return Err(PoseError::NoSolution);
    }
    let mut inliers = mask;
    inliers.resize(a.len(), false);
    Ok(RelativePose { rotation, translation, inliers, inlier_count })
}

/// Linear (eight-point style) least squares over the inliers, then the essential constraint
/// enforced by replacing the singular values with `(1, 1, 0)`.
fn refit(p1: &[[f64; 3]], p2: &[[f64; 3]], mask: &[bool]) -> Option<M3> {
    if mask.iter().filter(|v| **v).count() < 8 {
        return None;
    }
    let mut ata = vec![0.0; 81];
    for ((a, b), _) in p1.iter().zip(p2.iter()).zip(mask.iter()).filter(|(_, m)| **m) {
        let row = [b[0] * a[0], b[0] * a[1], b[0], b[1] * a[0], b[1] * a[1], b[1], a[0], a[1], 1.0];
        for i in 0..9 {
            for j in 0..9 {
                ata[i * 9 + j] += row[i] * row[j];
            }
        }
    }
    let (_vals, vecs) = eigen_sym(ata, 9);
    let v = vecs.last()?;
    let mut e = [[0.0; 3]; 3];
    for (n, x) in v.iter().enumerate() {
        e[n / 3][n % 3] = *x;
    }
    // E ← U·diag(1,1,0)·Vᵀ through the same factorisation the decomposition uses
    let ete = mat_mul(&transpose(&e), &e);
    let flat: Vec<f64> = ete.iter().flatten().copied().collect();
    let (vals, vecs) = eigen_sym(flat, 3);
    if vals.len() != 3 || vals[0] <= 1e-14 || vals[1] <= 1e-14 {
        return None;
    }
    let v1 = [vecs[0][0], vecs[0][1], vecs[0][2]];
    let v2 = [vecs[1][0], vecs[1][1], vecs[1][2]];
    let u1 = unit3(mat_vec(&e, v1))?;
    let u2 = unit3(mat_vec(&e, v2))?;
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = (u1[i] * v1[j] + u2[i] * v2[j]) / 2.0_f64.sqrt();
        }
    }
    out.iter().flatten().all(|v| v.is_finite()).then_some(out)
}

#[cfg(test)]
#[path = "epipolar_tests.rs"]
mod tests;
