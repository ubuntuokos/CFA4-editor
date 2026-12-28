//! Tests of the 3-D targets: a synthetic scene with real parallax, against the ideal result.

use super::*;
use crate::camera_path::{self, Step};
use crate::camera_smooth;
use crate::epipolar::{M3, mat_mul};
use crate::subspace::{self, Params};
use crate::trajectories::Track;

const W: usize = 640;
const H: usize = 360;
const FOV: f64 = 60.0;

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

/// A hand-held walk forward and sideways with a shake: translation and rotation noise.
fn truth(n: usize, shake: f64, seed: u64) -> (Vec<M3>, Vec<[f64; 3]>) {
    let mut g = Lcg(seed);
    let mut rs = Vec::new();
    let mut cs = Vec::new();
    for i in 0..n {
        let f = i as f64;
        let mut j = || (g.next() - 0.5) * 2.0 * shake;
        rs.push(rot(0.15 * f + j(), 1.5 * (f * 0.08).sin() + j(), j()));
        cs.push([0.1 * f + 0.05 * j(), 0.05 * j(), 0.06 * f + 0.05 * j()]);
    }
    (rs, cs)
}

fn world_points(count: usize, seed: u64) -> Vec<[f64; 3]> {
    let mut g = Lcg(seed);
    (0..count)
        .map(|_| {
            let z = g.range(5.0, 16.0);
            [g.range(-0.5, 0.5) * z + 3.0, g.range(-0.3, 0.3) * z, z]
        })
        .collect()
}

fn cam() -> Camera {
    Camera::from_fov(W as f64, H as f64, FOV).unwrap()
}

fn observe(rs: &[M3], cs: &[[f64; 3]], pts: &[[f64; 3]], noise: f64, seed: u64) -> Trajectories {
    let mut g = Lcg(seed);
    let c = cam();
    let tracks = pts
        .iter()
        .map(|x| Track {
            start: 0,
            pts: rs
                .iter()
                .zip(cs.iter())
                .map(|(r, ce)| {
                    let q = mat_vec(r, [x[0] - ce[0], x[1] - ce[1], x[2] - ce[2]]);
                    let j = (g.next() + g.next() + g.next() - 1.5) * noise * 1.15;
                    let k = (g.next() + g.next() + g.next() - 1.5) * noise * 1.15;
                    Vec2::new(c.focal * q[0] / q[2] + c.cx + j, c.focal * q[1] / q[2] + c.cy + k)
                })
                .collect(),
        })
        .collect();
    Trajectories { w: W, h: H, frames: rs.len(), tracks }
}

fn true_path(rs: &[M3], cs: &[[f64; 3]]) -> CameraPath {
    let steps = vec![Step { ok: true, low_parallax: false, inliers: 100, scale: 1.0 }; rs.len() - 1];
    CameraPath { rotations: rs.to_vec(), centers: cs.to_vec(), steps }
}

/// Mean distance (px) between two sets of per-frame targets.
fn mean_error(a: &Smoothed, ideal: &[Vec<Vec2>]) -> f64 {
    let mut sum = 0.0;
    let mut n = 0.0_f64;
    for (frame, want) in a.frames.iter().zip(ideal.iter()) {
        for ((_, t), w) in frame.iter().zip(want.iter()) {
            sum += ((t.x - w.x).powi(2) + (t.y - w.y).powi(2)).sqrt();
            n += 1.0;
        }
    }
    sum / n.max(1.0)
}

#[test]
fn the_3d_targets_are_closer_to_the_ideal_than_the_subspace_ones_on_a_parallax_clip() {
    let n = 60;
    let (rs, cs) = truth(n, 0.5, 4);
    let pts = world_points(300, 8);
    let tr = observe(&rs, &cs, &pts, 0.3, 11);
    let sigma = 6.0;
    // the ideal: the true points seen by the smoothed true camera
    let truth_path = true_path(&rs, &cs);
    let ts = camera_smooth::smooth(&truth_path, sigma, false);
    let c = cam();
    let ideal: Vec<Vec<Vec2>> = (0..n)
        .map(|f| {
            pts.iter()
                .map(|x| {
                    let q = mat_vec(&ts.rotations[f], [x[0] - ts.centers[f][0], x[1] - ts.centers[f][1], x[2] - ts.centers[f][2]]);
                    Vec2::new(c.focal * q[0] / q[2] + c.cx, c.focal * q[1] / q[2] + c.cy)
                })
                .collect()
        })
        .collect();
    // the 3-D method from the estimated path
    let est = camera_path::estimate(&tr, FOV, &|| false).unwrap();
    let sm = camera_smooth::smooth(&est, sigma, false);
    let t0 = std::time::Instant::now();
    let out = target_pairs(&tr, &est, &sm, FOV);
    eprintln!("S7d: target_pairs for {n} frames x 300 tracks: {:.3} s", t0.elapsed().as_secs_f64());
    let Outcome::Pairs(p3d) = out else { panic!("fell back") };
    let sub = subspace::smooth(&tr, &Params { window: 40, rank: 6, sigma }).unwrap();
    let (e3, es) = (mean_error(&p3d, &ideal), mean_error(&sub, &ideal));
    eprintln!("S7d: 3-D targets {e3:.3} px, subspace targets {es:.3} px from the ideal");
    assert!(e3 < 1.5, "3-D error {e3} px");
    assert!(e3 < es, "3-D {e3} px is not closer than the Subspace Warp's {es} px");
    // every track lives through the clip, so every frame has them all
    assert!(p3d.frames.iter().all(|f| f.len() == 300));
}

#[test]
fn a_camera_that_only_turns_falls_back() {
    let n = 30;
    let rs: Vec<M3> = (0..n).map(|i| rot(0.5 * i as f64, 0.2 * (i as f64 * 0.3).sin(), 0.0)).collect();
    let cs = vec![[0.0; 3]; n];
    let tr = observe(&rs, &cs, &world_points(200, 3), 0.0, 5);
    let est = camera_path::estimate(&tr, FOV, &|| false).unwrap();
    let sm = camera_smooth::smooth(&est, 6.0, false);
    // pure rotation has no epipolar geometry: the step has no pose at all
    assert_eq!(target_pairs(&tr, &est, &sm, FOV), Outcome::Fallback(Reason::NoPose));
}

#[test]
fn a_flat_scene_falls_back_for_low_parallax() {
    // a wall: all points on one plane, the camera walks along it; a homography explains every step
    let n = 30;
    let (rs, cs) = truth(n, 0.0, 6);
    let mut g = Lcg(17);
    let wall: Vec<[f64; 3]> = (0..250).map(|_| [g.range(-4.0, 6.0), g.range(-2.5, 2.5), 9.0]).collect();
    let tr = observe(&rs, &cs, &wall, 0.0, 5);
    let est = camera_path::estimate(&tr, FOV, &|| false).unwrap();
    assert!(est.steps.iter().filter(|s| s.low_parallax).count() * 2 > est.steps.len(), "{:?}", est.steps);
    let sm = camera_smooth::smooth(&est, 6.0, false);
    assert!(matches!(target_pairs(&tr, &est, &sm, FOV), Outcome::Fallback(_)));
}

#[test]
fn a_path_without_poses_falls_back_with_no_pose() {
    let tr = Trajectories { w: W, h: H, frames: 8, tracks: Vec::new() };
    let est = camera_path::estimate(&tr, FOV, &|| false).unwrap();
    let sm = camera_smooth::smooth(&est, 6.0, false);
    assert_eq!(target_pairs(&tr, &est, &sm, FOV), Outcome::Fallback(Reason::NoPose));
}

#[test]
fn mismatched_or_hostile_input_falls_back_or_skips_the_bad_points() {
    let n = 20;
    let (rs, cs) = truth(n, 0.3, 2);
    let tr = observe(&rs, &cs, &world_points(200, 6), 0.0, 9);
    let est = camera_path::estimate(&tr, FOV, &|| false).unwrap();
    let sm = camera_smooth::smooth(&est, 4.0, false);
    // a path of the wrong length, a bad field of view
    let mut short = est.clone();
    short.rotations.pop();
    assert_eq!(target_pairs(&tr, &short, &sm, FOV), Outcome::Fallback(Reason::NoPose));
    assert_eq!(target_pairs(&tr, &est, &sm, 0.0), Outcome::Fallback(Reason::NoPose));
    let one = Trajectories { w: W, h: H, frames: 1, tracks: tr.tracks.clone() };
    assert_eq!(target_pairs(&one, &est, &sm, FOV), Outcome::Fallback(Reason::NoPose));
    // a track that is not a number: its points are left out, the others stay
    let mut bad = tr.clone();
    bad.tracks[0].pts[3] = Vec2::new(f64::NAN, f64::NAN);
    bad.tracks[1].pts.iter_mut().for_each(|p| *p = Vec2::new(1e300, -1e300));
    let Outcome::Pairs(p) = target_pairs(&bad, &est, &sm, FOV) else { panic!("fell back") };
    assert!(p.frames[3].len() < 200 && p.frames[3].len() >= 190, "{}", p.frames[3].len());
    assert!(p.frames.iter().flatten().all(|(a, b)| a.x.is_finite() && b.x.is_finite() && b.y.is_finite()));
    // a track too short to triangulate is moved by the rotation correction alone
    let mut short_tr = tr.clone();
    short_tr.tracks[2].pts.truncate(2);
    let Outcome::Pairs(q) = target_pairs(&short_tr, &est, &sm, FOV) else { panic!("fell back") };
    assert_eq!(q.frames[0].len(), 200);
}
