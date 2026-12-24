//! Tests of the relative pose: a synthetic 3-D scene seen from two known cameras.

use super::*;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

fn rot(yaw: f64, pitch: f64, roll: f64) -> M3 {
    let (y, p, r) = (yaw.to_radians(), pitch.to_radians(), roll.to_radians());
    let ry: M3 = [[y.cos(), 0.0, y.sin()], [0.0, 1.0, 0.0], [-y.sin(), 0.0, y.cos()]];
    let rx: M3 = [[1.0, 0.0, 0.0], [0.0, p.cos(), -p.sin()], [0.0, p.sin(), p.cos()]];
    let rz: M3 = [[r.cos(), -r.sin(), 0.0], [r.sin(), r.cos(), 0.0], [0.0, 0.0, 1.0]];
    mat_mul(&mat_mul(&ry, &rx), &rz)
}

fn cam() -> Camera {
    Camera::from_fov(1280.0, 720.0, 60.0).unwrap()
}

fn project(c: &Camera, p: [f64; 3]) -> Vec2 {
    Vec2::new(c.focal * p[0] / p[2] + c.cx, c.focal * p[1] / p[2] + c.cy)
}

/// Points in front of camera 1 (depth 4..14), projected by camera 1 and by camera 2 `(R, t)`;
/// `noise` pixels of Gaussian-ish noise, `outliers` of them replaced by random points.
fn scene(n: usize, r: &M3, t: [f64; 3], noise: f64, outliers: usize, seed: u64) -> (Vec<Vec2>, Vec<Vec2>) {
    let mut g = Lcg(seed);
    let c = cam();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for i in 0..n {
        let z = g.range(4.0, 14.0);
        let x = g.range(-0.5, 0.5) * z;
        let y = g.range(-0.3, 0.3) * z;
        let q = [x, y, z];
        let rq = mat_vec(r, q);
        let q2 = [rq[0] + t[0], rq[1] + t[1], rq[2] + t[2]];
        let mut pa = project(&c, q);
        let mut pb = project(&c, q2);
        let jitter = |g: &mut Lcg| (g.next() + g.next() + g.next() - 1.5) * noise * 1.15;
        pa = Vec2::new(pa.x + jitter(&mut g), pa.y + jitter(&mut g));
        pb = Vec2::new(pb.x + jitter(&mut g), pb.y + jitter(&mut g));
        if i < outliers {
            pb = Vec2::new(g.range(0.0, 1280.0), g.range(0.0, 720.0));
        }
        a.push(pa);
        b.push(pb);
    }
    (a, b)
}

fn rotation_error_deg(a: &M3, b: &M3) -> f64 {
    let d = mat_mul(&transpose(a), b);
    let tr = d[0][0] + d[1][1] + d[2][2];
    ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees()
}

fn direction_error_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (a, b) = (unit3(a).unwrap(), unit3(b).unwrap());
    dot(a, b).clamp(-1.0, 1.0).acos().to_degrees()
}

const T: [f64; 3] = [0.35, 0.05, 0.12];

#[test]
fn five_points_give_the_true_essential_matrix_among_the_solutions() {
    let r = rot(3.0, -1.0, 0.5);
    let (a, b) = scene(5, &r, T, 0.0, 0, 7);
    let c = cam();
    let q1: [[f64; 2]; 5] = std::array::from_fn(|i| {
        let p = c.ray(a[i]);
        [p[0], p[1]]
    });
    let q2: [[f64; 2]; 5] = std::array::from_fn(|i| {
        let p = c.ray(b[i]);
        [p[0], p[1]]
    });
    let sols = five_point(&q1, &q2);
    assert!(!sols.is_empty() && sols.len() <= 10, "{} solutions", sols.len());
    // the true E = [t]x R, unit norm
    let t = T;
    let tx: M3 = [[0.0, -t[2], t[1]], [t[2], 0.0, -t[0]], [-t[1], t[0], 0.0]];
    let mut e = mat_mul(&tx, &r);
    let n = e.iter().flatten().map(|v| v * v).sum::<f64>().sqrt();
    e = e.map(|row| row.map(|v| v / n));
    let best = sols
        .iter()
        .map(|s| {
            let d: f64 = s.iter().flatten().zip(e.iter().flatten()).map(|(x, y)| (x - y).powi(2)).sum();
            let dn: f64 = s.iter().flatten().zip(e.iter().flatten()).map(|(x, y)| (x + y).powi(2)).sum();
            d.min(dn).sqrt()
        })
        .fold(f64::INFINITY, f64::min);
    assert!(best < 1e-6, "closest solution is {best} away");
}

#[test]
fn a_noise_free_scene_gives_the_pose_within_a_tenth_of_a_degree() {
    for (i, (yaw, pitch, roll)) in [(3.0, -1.0, 0.5), (-4.0, 2.0, -1.0), (0.5, 0.2, 2.0)].into_iter().enumerate() {
        let r = rot(yaw, pitch, roll);
        let (a, b) = scene(120, &r, T, 0.0, 0, 11 + i as u64);
        let p = relative_pose(&a, &b, cam()).unwrap();
        assert_eq!(p.inlier_count, 120);
        let (re, te) = (rotation_error_deg(&p.rotation, &r), direction_error_deg(p.translation, T));
        assert!(re < 0.1, "rotation error {re}° at yaw {yaw}");
        assert!(te < 0.5, "translation direction error {te}°");
    }
}

#[test]
fn half_a_pixel_of_noise_and_outliers_keeps_the_pose_within_half_a_degree() {
    let r = rot(3.0, -1.0, 0.5);
    let (a, b) = scene(150, &r, T, 0.5, 45, 5);
    let p = relative_pose(&a, &b, cam()).unwrap();
    let (re, te) = (rotation_error_deg(&p.rotation, &r), direction_error_deg(p.translation, T));
    assert!(re < 0.5, "rotation error {re}°");
    assert!(te < 6.0, "translation direction error {te}°");
    // the outliers (the first 45) are mostly excluded, the rest mostly kept
    let wrong = p.inliers[..45].iter().filter(|v| **v).count();
    let right = p.inliers[45..].iter().filter(|v| **v).count();
    assert!(wrong <= 4 && right >= 85, "{wrong} outliers kept, {right} inliers found");
}

#[test]
fn the_result_is_deterministic() {
    let r = rot(2.0, 1.0, 0.0);
    let (a, b) = scene(80, &r, T, 0.3, 10, 21);
    let p = relative_pose(&a, &b, cam()).unwrap();
    let q = relative_pose(&a, &b, cam()).unwrap();
    assert_eq!((p.rotation, p.translation, p.inliers), (q.rotation, q.translation, q.inliers));
}

#[test]
fn hostile_input_is_an_error_not_a_panic() {
    let r = rot(3.0, 0.0, 0.0);
    let (a, b) = scene(40, &r, T, 0.0, 0, 3);
    let c = cam();
    assert_eq!(relative_pose(&a[..5], &b[..5], c).unwrap_err(), PoseError::TooFewPoints);
    assert_eq!(relative_pose(&a, &b[..30], c).unwrap_err(), PoseError::TooFewPoints);
    let mut nan = a.clone();
    nan[7] = Vec2::new(f64::NAN, 1.0);
    assert_eq!(relative_pose(&nan, &b, c).unwrap_err(), PoseError::BadInput);
    let mut inf = b.clone();
    inf[0] = Vec2::new(1.0, f64::INFINITY);
    assert_eq!(relative_pose(&a, &inf, c).unwrap_err(), PoseError::BadInput);
    for bad in [Camera { focal: 0.0, ..c }, Camera { focal: f64::NAN, ..c }, Camera { cx: f64::INFINITY, ..c }] {
        assert_eq!(relative_pose(&a, &b, bad).unwrap_err(), PoseError::BadInput);
    }
    assert!(Camera::from_fov(0.0, 720.0, 50.0).is_none() && Camera::from_fov(1280.0, 720.0, 180.0).is_none());
    // identical points, one point repeated, a static view, random garbage: an error or a harmless pose
    let same = vec![Vec2::new(640.0, 360.0); 40];
    assert!(relative_pose(&same, &same, c).is_err());
    let line: Vec<Vec2> = (0..40).map(|i| Vec2::new(100.0 + 10.0 * f64::from(i), 360.0)).collect();
    let _ = relative_pose(&line, &line, c);
    let mut g = Lcg(99);
    let rand_a: Vec<Vec2> = (0..60).map(|_| Vec2::new(g.range(0.0, 1280.0), g.range(0.0, 720.0))).collect();
    let rand_b: Vec<Vec2> = (0..60).map(|_| Vec2::new(g.range(0.0, 1280.0), g.range(0.0, 720.0))).collect();
    assert!(relative_pose(&rand_a, &rand_b, c).is_err(), "random points have no epipolar geometry");
    let huge: Vec<Vec2> = (0..40).map(|i| Vec2::new(1e300 * f64::from(i), -1e300)).collect();
    let _ = relative_pose(&huge, &huge, c);
}

#[test]
fn a_flat_scene_gives_a_pose_that_explains_the_points() {
    // all points on one plane (z = 8): the epipolar geometry is then ambiguous (two physically
    // valid poses explain a plane equally well), so the rotation is not asserted here. The solver
    // must still return a pose that agrees with the points; the "is there enough parallax?"
    // decision (plan step 7: a homography explains the motion as well) is made by the caller.
    let r = rot(2.0, -1.0, 0.5);
    let mut g = Lcg(31);
    let c = cam();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for _ in 0..100 {
        let q = [g.range(-4.0, 4.0), g.range(-2.0, 2.0), 8.0];
        let rq = mat_vec(&r, q);
        a.push(project(&c, q));
        b.push(project(&c, [rq[0] + T[0], rq[1] + T[1], rq[2] + T[2]]));
    }
    let p = relative_pose(&a, &b, c).unwrap();
    assert!(p.inlier_count >= 95, "{} of 100 points agree", p.inlier_count);
    assert!((det3(&p.rotation) - 1.0).abs() < 1e-9);
    assert!((dot(p.translation, p.translation) - 1.0).abs() < 1e-9);
}
