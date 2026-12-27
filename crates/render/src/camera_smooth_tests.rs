//! Tests of the camera-path smoothing.

use super::*;
use crate::camera_path::Step;
use crate::epipolar::mat_vec;

fn rot(yaw: f64, pitch: f64, roll: f64) -> M3 {
    let (y, p, r) = (yaw.to_radians(), pitch.to_radians(), roll.to_radians());
    let ry: M3 = [[y.cos(), 0.0, y.sin()], [0.0, 1.0, 0.0], [-y.sin(), 0.0, y.cos()]];
    let rx: M3 = [[1.0, 0.0, 0.0], [0.0, p.cos(), -p.sin()], [0.0, p.sin(), p.cos()]];
    let rz: M3 = [[r.cos(), -r.sin(), 0.0], [r.sin(), r.cos(), 0.0], [0.0, 0.0, 1.0]];
    mat_mul(&mat_mul(&ry, &rx), &rz)
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// A slow pan with a hand-held shake of `shake` degrees / units on top.
fn shaky(n: usize, shake: f64, seed: u64) -> CameraPath {
    let mut g = Lcg(seed);
    let mut rotations = Vec::new();
    let mut centers = Vec::new();
    for i in 0..n {
        let f = i as f64;
        let j = |g: &mut Lcg| (g.next() - 0.5) * 2.0 * shake;
        rotations.push(rot(0.3 * f + j(&mut g), 5.0 * (f * 0.05).sin() + j(&mut g), j(&mut g)));
        centers.push([0.05 * f + 0.1 * j(&mut g), 0.1 * j(&mut g), 0.04 * f + 0.1 * j(&mut g)]);
    }
    let steps = vec![Step { ok: true, low_parallax: false, inliers: 100, scale: 1.0 }; n.saturating_sub(1)];
    CameraPath { rotations, centers, steps }
}

fn angle(a: &M3, b: &M3) -> f64 {
    let l = log(&mat_mul(&transpose(a), b));
    dot(l, l).sqrt().to_degrees()
}

/// Mean angle of the second difference of a rotation sequence (degrees): the "jerk".
fn rotation_acceleration(rs: &[M3]) -> f64 {
    let t: Vec<f64> = rs
        .windows(3)
        .map(|w| {
            // R(i+1) turned by the step before and the step after: how far the path bends
            let d1 = mat_mul(&transpose(&w[0]), &w[1]);
            let d2 = mat_mul(&transpose(&w[1]), &w[2]);
            angle(&d1, &d2)
        })
        .collect();
    t.iter().sum::<f64>() / t.len().max(1) as f64
}

fn centre_acceleration(cs: &[[f64; 3]]) -> f64 {
    let t: Vec<f64> = cs.windows(3).map(|w| (0..3).map(|a| (w[0][a] - 2.0 * w[1][a] + w[2][a]).powi(2)).sum::<f64>().sqrt()).collect();
    t.iter().sum::<f64>() / t.len().max(1) as f64
}

#[test]
fn log_and_exp_are_inverse_everywhere() {
    for (y, p, r) in [(0.0, 0.0, 0.0), (1e-6, 0.0, 0.0), (3.0, -1.0, 0.5), (90.0, 40.0, -20.0), (179.9, 0.0, 0.0), (180.0, 0.0, 0.0), (120.0, 120.0, 0.0)] {
        let a = rot(y, p, r);
        let b = exp(log(&a));
        let err = (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).map(|(i, j)| (a[i][j] - b[i][j]).abs()).fold(0.0_f64, f64::max);
        assert!(err < 1e-6, "({y}, {p}, {r}): error {err}");
    }
}

#[test]
fn the_smoothed_path_bends_less_than_the_shaky_one() {
    let path = shaky(120, 0.6, 4);
    let s = smooth(&path, 8.0, false);
    assert_eq!((s.rotations.len(), s.centers.len()), (120, 120));
    let (raw_r, new_r) = (rotation_acceleration(&path.rotations), rotation_acceleration(&s.rotations));
    let (raw_c, new_c) = (centre_acceleration(&path.centers), centre_acceleration(&s.centers));
    assert!(new_r < raw_r / 4.0, "rotation acceleration {raw_r}° → {new_r}°");
    assert!(new_c < raw_c / 4.0, "centre acceleration {raw_c} → {new_c}");
    // and it is still the same camera: the slow pan survives (within a degree and a few percent)
    let mid = 60;
    assert!(angle(&path.rotations[mid], &s.rotations[mid]) < 1.5, "{}", angle(&path.rotations[mid], &s.rotations[mid]));
}

#[test]
fn a_longer_sigma_smooths_more() {
    let path = shaky(120, 0.6, 7);
    let a = rotation_acceleration(&smooth(&path, 3.0, false).rotations);
    let b = rotation_acceleration(&smooth(&path, 12.0, false).rotations);
    assert!(b < a, "sigma 3: {a}°, sigma 12: {b}°");
}

#[test]
fn a_steady_camera_is_not_changed() {
    let r = rot(10.0, -5.0, 2.0);
    let steps = vec![Step { ok: true, low_parallax: false, inliers: 50, scale: 1.0 }; 29];
    let path = CameraPath { rotations: vec![r; 30], centers: vec![[1.0, 2.0, 3.0]; 30], steps };
    let s = smooth(&path, 6.0, false);
    assert!(s.rotations.iter().all(|x| angle(x, &r) < 1e-6));
    assert!(s.centers.iter().all(|c| (0..3).all(|a| (c[a] - [1.0, 2.0, 3.0][a]).abs() < 1e-9)));
}

#[test]
fn no_motion_is_one_fixed_pose_near_the_middle() {
    let path = shaky(60, 0.5, 2);
    let s = smooth(&path, 8.0, true);
    assert!(s.rotations.windows(2).all(|w| w[0] == w[1]) && s.centers.windows(2).all(|w| w[0] == w[1]));
    // the mean of a slow pan is about the middle of it
    assert!(angle(&s.rotations[0], &path.rotations[30]) < 6.0, "{}", angle(&s.rotations[0], &path.rotations[30]));
}

#[test]
fn zero_sigma_empty_and_hostile_input_are_harmless() {
    let path = shaky(20, 0.5, 9);
    assert_eq!(smooth(&path, 0.0, false).rotations, path.rotations);
    assert_eq!(smooth(&path, f64::NAN, false).centers, path.centers);
    assert_eq!(smooth(&path, -3.0, false).centers, path.centers);
    let huge = smooth(&path, 1e300, false);
    assert_eq!(huge.rotations.len(), 20);
    assert!(huge.rotations.iter().flatten().flatten().all(|v| v.is_finite()));
    let none = CameraPath { rotations: Vec::new(), centers: Vec::new(), steps: Vec::new() };
    assert!(smooth(&none, 8.0, false).rotations.is_empty() && smooth(&none, 8.0, true).rotations.is_empty());
    let one = CameraPath { rotations: vec![rot(1.0, 0.0, 0.0)], centers: vec![[0.0; 3]], steps: Vec::new() };
    assert_eq!(smooth(&one, 8.0, false).rotations.len(), 1);
    // a rotation and a centre list of different lengths use the shorter
    let mut odd = shaky(10, 0.3, 1);
    odd.centers.truncate(6);
    assert_eq!(smooth(&odd, 4.0, false).rotations.len(), 6);
    let _ = mat_vec(&IDENTITY, [1.0, 0.0, 0.0]);
}

/// The performance gate (R5.5): a long clip at the largest sigma the Subspace Warp path uses is
/// smoothed in a small fraction of a second; the bound only catches a blow-up.
#[test]
fn smoothing_a_long_clip_is_cheap() {
    let path = shaky(5000, 0.5, 3);
    let t = std::time::Instant::now();
    let s = smooth(&path, 30.0, false);
    let secs = t.elapsed().as_secs_f64();
    eprintln!("camera_smooth: 5000 frames, sigma 30: {secs:.3} s");
    assert_eq!(s.rotations.len(), 5000);
    assert!(secs < 5.0, "{secs} s");
}
