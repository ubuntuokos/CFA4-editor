//! Tests of the camera path: a synthetic 3-D scene seen by a camera that moves and turns.

use super::*;
use crate::trajectories::Track;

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

const W: usize = 1280;
const H: usize = 720;
const FOV: f64 = 60.0;

fn rot(yaw: f64, pitch: f64, roll: f64) -> M3 {
    let (y, p, r) = (yaw.to_radians(), pitch.to_radians(), roll.to_radians());
    let ry: M3 = [[y.cos(), 0.0, y.sin()], [0.0, 1.0, 0.0], [-y.sin(), 0.0, y.cos()]];
    let rx: M3 = [[1.0, 0.0, 0.0], [0.0, p.cos(), -p.sin()], [0.0, p.sin(), p.cos()]];
    let rz: M3 = [[r.cos(), -r.sin(), 0.0], [r.sin(), r.cos(), 0.0], [0.0, 0.0, 1.0]];
    mat_mul(&mat_mul(&ry, &rx), &rz)
}

/// The true camera `i`: a gentle sway and a drift forward and sideways.
fn truth(i: usize) -> (M3, [f64; 3]) {
    let f = i as f64;
    let r = rot(0.8 * (f * 0.5).sin() + 0.1 * f, 0.5 * (f * 0.37).cos(), 0.3 * (f * 0.21).sin());
    let c = [0.12 * f + 0.05 * (f * 0.7).sin(), 0.04 * (f * 0.4).cos(), 0.08 * f];
    (r, c)
}

/// `n` frames of 300 points (depth 5..16) seen by the true cameras, `noise` px jitter; tracks
/// start at frame 0 and live through the clip, except `drop_every`-th ones which end half way.
fn scene(n: usize, noise: f64, seed: u64, pose: impl Fn(usize) -> (M3, [f64; 3])) -> Trajectories {
    let mut g = Lcg(seed);
    let cam = Camera::from_fov(W as f64, H as f64, FOV).unwrap();
    let mut tracks = Vec::new();
    for _ in 0..300 {
        let z = g.range(5.0, 16.0);
        let x = [g.range(-0.5, 0.5) * z, g.range(-0.3, 0.3) * z, z];
        let mut pts = Vec::new();
        for i in 0..n {
            let (r, c) = pose(i);
            let d = [x[0] - c[0], x[1] - c[1], x[2] - c[2]];
            let q = mat_vec(&r, d);
            let jx = (g.next() + g.next() + g.next() - 1.5) * noise * 1.15;
            let jy = (g.next() + g.next() + g.next() - 1.5) * noise * 1.15;
            pts.push(Vec2::new(cam.focal * q[0] / q[2] + cam.cx + jx, cam.focal * q[1] / q[2] + cam.cy + jy));
        }
        tracks.push(Track { start: 0, pts });
    }
    Trajectories { w: W, h: H, frames: n, tracks }
}

fn angle_between(a: &M3, b: &M3) -> f64 {
    let d = mat_mul(&transpose(a), b);
    (((d[0][0] + d[1][1] + d[2][2]) - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The path error against the truth: the worst rotation error (deg) and the centres' relative
/// error after the best common scale (the path's unit is free).
fn errors(path: &CameraPath, n: usize) -> (f64, f64) {
    let mut worst_rot = 0.0_f64;
    // the truth in camera 0's frame: X_0 = x; camera i sees R_i (x − c_i); the path's world is camera 0
    let (r0, c0) = truth(0);
    let mut est = Vec::new();
    let mut tru = Vec::new();
    for i in 0..n {
        let (ri, ci) = truth(i);
        // relative to camera 0: R_i0 = R_i R_0ᵀ ; centre in camera 0's frame = R_0 (c_i − c_0)
        let rel = mat_mul(&ri, &transpose(&r0));
        worst_rot = worst_rot.max(angle_between(&path.rotations[i], &rel));
        let d = [ci[0] - c0[0], ci[1] - c0[1], ci[2] - c0[2]];
        tru.push(mat_vec(&r0, d));
        est.push(path.centers[i]);
    }
    let num: f64 = est.iter().zip(tru.iter()).map(|(e, t)| dot(*e, *t)).sum();
    let den: f64 = est.iter().map(|e| dot(*e, *e)).sum();
    let k = num / den.max(1e-300);
    let resid: f64 = est.iter().zip(tru.iter()).map(|(e, t)| (0..3).map(|a| (k * e[a] - t[a]).powi(2)).sum::<f64>()).sum::<f64>().sqrt();
    let total: f64 = tru.iter().map(|t| dot(*t, *t)).sum::<f64>().sqrt();
    (worst_rot, resid / total.max(1e-300))
}

#[test]
fn a_noise_free_moving_camera_gives_its_path() {
    let tr = scene(12, 0.0, 3, truth);
    let path = estimate(&tr, FOV, &|| false).unwrap();
    assert_eq!((path.rotations.len(), path.centers.len(), path.steps.len()), (12, 12, 11));
    assert!(path.steps.iter().all(|s| s.ok && !s.low_parallax), "{:?}", path.steps);
    let (rot_err, centre_err) = errors(&path, 12);
    assert!(rot_err < 0.3, "rotation error {rot_err}°");
    assert!(centre_err < 0.05, "path error {centre_err}");
}

#[test]
fn noise_and_a_longer_clip_keep_the_drift_small_and_measured() {
    let n = 40;
    let tr = scene(n, 0.4, 8, truth);
    let path = estimate(&tr, FOV, &|| false).unwrap();
    assert!(path.steps.iter().filter(|s| s.ok).count() >= n - 3, "{:?}", path.steps);
    let (rot_err, centre_err) = errors(&path, n);
    // measured over 40 frames at 0.4 px noise: 0.29° rotation drift, 1.5 % path error (bounds with margin)
    assert!(rot_err < 1.0, "rotation drift {rot_err}° over {n} frames");
    assert!(centre_err < 0.08, "path error {centre_err} over {n} frames");
}

#[test]
fn a_camera_that_only_turns_is_flagged_low_parallax() {
    let turn = |i: usize| -> (M3, [f64; 3]) { (rot(0.6 * i as f64, 0.2 * (i as f64 * 0.3).sin(), 0.0), [0.0; 3]) };
    let tr = scene(10, 0.0, 5, turn);
    let path = estimate(&tr, FOV, &|| false).unwrap();
    assert!(path.steps.iter().all(|s| s.low_parallax), "{:?}", path.steps);
}

#[test]
fn a_step_without_correspondences_is_marked_and_the_chain_goes_on() {
    let mut tr = scene(8, 0.0, 9, truth);
    // every track ends at frame 4: the step 4 → 5 has nothing to stand on
    for t in &mut tr.tracks {
        t.pts.truncate(5);
    }
    let path = estimate(&tr, FOV, &|| false).unwrap();
    assert_eq!(path.steps.len(), 7);
    assert!(path.steps[..4].iter().all(|s| s.ok));
    assert!(path.steps[4..].iter().all(|s| !s.ok && s.low_parallax));
    // "no motion" across the gap
    assert_eq!(path.rotations[5], path.rotations[4]);
    assert_eq!(path.centers[7], path.centers[4]);
}

#[test]
fn hostile_input_is_none_or_a_harmless_path() {
    let tr = scene(6, 0.0, 1, truth);
    assert!(estimate(&tr, 0.0, &|| false).is_none() && estimate(&tr, 180.0, &|| false).is_none() && estimate(&tr, f64::NAN, &|| false).is_none());
    assert!(estimate(&Trajectories::default(), FOV, &|| false).is_none());
    assert!(estimate(&Trajectories { w: 0, h: 0, frames: 5, tracks: Vec::new() }, FOV, &|| false).is_none());
    assert!(estimate(&Trajectories { w: W, h: H, frames: 1, tracks: tr.tracks.clone() }, FOV, &|| false).is_none());
    // no tracks at all: every step is "no motion"
    let empty = Trajectories { w: W, h: H, frames: 4, tracks: Vec::new() };
    let p = estimate(&empty, FOV, &|| false).unwrap();
    assert!(p.steps.iter().all(|s| !s.ok));
    // not a number in a track
    let mut bad = tr.clone();
    bad.tracks[0].pts[2] = Vec2::new(f64::NAN, f64::INFINITY);
    assert!(estimate(&bad, FOV, &|| false).is_some());
    // cancelled before the first pair
    assert!(estimate(&tr, FOV, &|| true).is_none());
}
