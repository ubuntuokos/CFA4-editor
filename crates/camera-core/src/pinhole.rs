//! Pinhole camera with Brown–Conrady distortion.
//!
//! Internal vision convention: X right, Y down, Z forward (camera looks +Z).
//! Camera Entity convention (F1): right-handed, Y up, metres. Conversion is a
//! 180° rotation about X: `(x, y, z)_entity = (x, −y, −z)_vision`.

use crate::entity::{Distortion, Intrinsics};
use crate::linalg::{mat3_inv, mat3_mul, mat3_transpose, mat3_vec, normalize3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntrinsicsK {
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
    pub skew: f64,
    pub k1: f64,
    pub k2: f64,
    pub k3: f64,
    pub p1: f64,
    pub p2: f64,
}

impl IntrinsicsK {
    pub fn from_k(k: [[f64; 3]; 3]) -> Option<Self> {
        if k.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        let fx = k[0][0];
        let fy = k[1][1];
        if fx <= 0.0 || fy <= 0.0 {
            return None;
        }
        Some(Self { fx, fy, cx: k[0][2], cy: k[1][2], skew: k[0][1], k1: 0.0, k2: 0.0, k3: 0.0, p1: 0.0, p2: 0.0 })
    }

    pub fn matrix(&self) -> [[f64; 3]; 3] {
        [[self.fx, self.skew, self.cx], [0.0, self.fy, self.cy], [0.0, 0.0, 1.0]]
    }

    pub fn from_entity(i: &Intrinsics, width_px: f64, height_px: f64) -> Option<Self> {
        if i.sensor_width_mm <= 0.0 || i.sensor_height_mm <= 0.0 || width_px <= 0.0 || height_px <= 0.0 {
            return None;
        }
        let fx = i.focal_length_mm / i.sensor_width_mm * width_px;
        let fy = i.focal_length_mm / i.sensor_height_mm * height_px;
        let (k1, k2, k3, p1, p2) = match i.distortion {
            Distortion::None => (0.0, 0.0, 0.0, 0.0, 0.0),
            Distortion::BrownConrady { k1, k2, k3, p1, p2 } => (k1, k2, k3, p1, p2),
            Distortion::Rational { .. } => (0.0, 0.0, 0.0, 0.0, 0.0),
        };
        Some(Self { fx, fy, cx: i.principal_point_px[0], cy: i.principal_point_px[1], skew: i.skew, k1, k2, k3, p1, p2 })
    }

    pub fn to_entity(&self, width_px: f64, height_px: f64, sensor_width_mm: f64, sensor_height_mm: f64) -> Option<Intrinsics> {
        if width_px <= 0.0 || height_px <= 0.0 || sensor_width_mm <= 0.0 || sensor_height_mm <= 0.0 {
            return None;
        }
        let focal = self.fx * sensor_width_mm / width_px;
        let distortion = if self.k1 == 0.0 && self.k2 == 0.0 && self.k3 == 0.0 && self.p1 == 0.0 && self.p2 == 0.0 {
            Distortion::None
        } else {
            Distortion::BrownConrady { k1: self.k1, k2: self.k2, k3: self.k3, p1: self.p1, p2: self.p2 }
        };
        Some(Intrinsics { focal_length_mm: focal, sensor_width_mm, sensor_height_mm, principal_point_px: [self.cx, self.cy], distortion, skew: self.skew })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Camera-from-world rotation, vision convention.
    pub r: [[f64; 3]; 3],
    /// Camera-from-world translation, vision convention, metres.
    pub t: [f64; 3],
}

impl Pose {
    pub fn identity() -> Self {
        Self { r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0, 0.0, 0.0] }
    }

    /// Camera centre in world coordinates (vision).
    pub fn center_world(&self) -> [f64; 3] {
        let rt = mat3_transpose(&self.r);
        let c = mat3_vec(&rt, self.t);
        [-c[0], -c[1], -c[2]]
    }
}

pub fn distort(k: &IntrinsicsK, x: f64, y: f64) -> (f64, f64) {
    let r2 = x * x + y * y;
    let r4 = r2 * r2;
    let r6 = r4 * r2;
    let radial = 1.0 + k.k1 * r2 + k.k2 * r4 + k.k3 * r6;
    let xd = x * radial + 2.0 * k.p1 * x * y + k.p2 * (r2 + 2.0 * x * x);
    let yd = y * radial + k.p1 * (r2 + 2.0 * y * y) + 2.0 * k.p2 * x * y;
    (xd, yd)
}

pub fn undistort(k: &IntrinsicsK, xd: f64, yd: f64) -> (f64, f64) {
    let mut x = xd;
    let mut y = yd;
    for _ in 0..8 {
        let (fx, fy) = distort(k, x, y);
        x -= fx - xd;
        y -= fy - yd;
    }
    (x, y)
}

pub fn project(k: &IntrinsicsK, pose: &Pose, p: [f64; 3]) -> Option<(f64, f64)> {
    let pc = mat3_vec(&pose.r, p);
    let x = pc[0] + pose.t[0];
    let y = pc[1] + pose.t[1];
    let z = pc[2] + pose.t[2];
    if !z.is_finite() || z <= 1e-9 {
        return None;
    }
    let xn = x / z;
    let yn = y / z;
    let (xd, yd) = distort(k, xn, yn);
    let u = k.fx * xd + k.skew * yd + k.cx;
    let v = k.fy * yd + k.cy;
    (u.is_finite() && v.is_finite()).then_some((u, v))
}

pub fn unproject_ray(k: &IntrinsicsK, u: f64, v: f64) -> Option<[f64; 3]> {
    let yd = (v - k.cy) / k.fy;
    let xd = (u - k.cx - k.skew * yd) / k.fx;
    let (x, y) = undistort(k, xd, yd);
    normalize3([x, y, 1.0])
}

/// Vision pose → Camera Entity extrinsics (Y-up).
pub fn pose_to_entity(pose: &Pose) -> Option<([f64; 3], [f64; 4])> {
    // World-from-camera rotation in vision: R^T. Convert axes: S = diag(1,-1,-1).
    let s = [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];
    let r_wc = mat3_transpose(&pose.r);
    let r_ent = mat3_mul(&s, &mat3_mul(&r_wc, &s));
    let c = pose.center_world();
    let pos = [c[0], -c[1], -c[2]];
    let q = crate::linalg::rot_to_quat(&r_ent)?;
    Some((pos, q))
}

/// Camera Entity extrinsics → vision pose.
pub fn entity_to_pose(position: [f64; 3], rotation: [f64; 4]) -> Option<Pose> {
    let r_ent = crate::linalg::quat_to_rot(rotation)?;
    let s = [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];
    let r_wc = mat3_mul(&s, &mat3_mul(&r_ent, &s));
    let r = mat3_transpose(&r_wc);
    let c_vis = [position[0], -position[1], -position[2]];
    let rc = mat3_vec(&r, c_vis);
    Some(Pose { r, t: [-rc[0], -rc[1], -rc[2]] })
}

pub fn invert_k(k: &IntrinsicsK) -> Option<[[f64; 3]; 3]> {
    mat3_inv(&k.matrix())
}

pub fn reprojection_rms(k: &IntrinsicsK, pose: &Pose, world: &[[f64; 3]], image: &[(f64, f64)]) -> Option<f64> {
    if world.len() != image.len() || world.is_empty() {
        return None;
    }
    let mut acc = 0.0;
    for (p, uv) in world.iter().zip(image.iter()) {
        let (u, v) = project(k, pose, *p)?;
        acc += (u - uv.0).hypot(v - uv.1).powi(2);
    }
    Some((acc / world.len() as f64).sqrt())
}
