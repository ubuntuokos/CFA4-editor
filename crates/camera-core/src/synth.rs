//! Synthetic ground-truth generators for F2 tests (no committed media).

use crate::CameraError;
use crate::apriltag::blit_tag;
use crate::board::{BoardSpec, blit_checkerboard};
use crate::image::GrayImage;
use crate::pinhole::{IntrinsicsK, Pose, project};

pub fn default_k(w: usize, h: usize) -> IntrinsicsK {
    IntrinsicsK { fx: 600.0, fy: 600.0, cx: w as f64 * 0.5, cy: h as f64 * 0.5, skew: 0.0, k1: 0.0, k2: 0.0, k3: 0.0, p1: 0.0, p2: 0.0 }
}

/// Render a checkerboard by projecting each pixel onto the board plane.
pub fn render_checkerboard(w: usize, h: usize, spec: &BoardSpec, k: &IntrinsicsK, pose: &Pose) -> Result<(GrayImage, Vec<(f64, f64)>), CameraError> {
    let mut img = GrayImage::filled(w, h, 0.7)?;
    let cols_sq = spec.cols + 1;
    let rows_sq = spec.rows + 1;
    let width_m = cols_sq as f64 * spec.square_m;
    let height_m = rows_sq as f64 * spec.square_m;
    for y in 0..h {
        for x in 0..w {
            // Ray in camera, intersect Z=0 plane of the board (object frame).
            let xn = (x as f64 - k.cx) / k.fx;
            let yn = (y as f64 - k.cy) / k.fy;
            // Camera ray dir (xn, yn, 1). World: R^T (d * z - t) wait: p_c = R p_w + t
            // p_w = R^T (p_c - t). Ray p_c = s * (xn, yn, 1).
            let rt = crate::linalg::mat3_transpose(&pose.r);
            let dir_c = [xn, yn, 1.0];
            let dir_w = crate::linalg::mat3_vec(&rt, dir_c);
            let c = pose.center_world();
            if dir_w[2].abs() < 1e-12 {
                continue;
            }
            let s = -c[2] / dir_w[2];
            if s <= 0.0 {
                continue;
            }
            let px = c[0] + s * dir_w[0];
            let py = c[1] + s * dir_w[1];
            if px >= 0.0 && py >= 0.0 && px < width_m && py < height_m {
                let cs = (px / spec.square_m).floor() as i32;
                let rs = (py / spec.square_m).floor() as i32;
                let white = (cs + rs) % 2 == 0;
                img.set(x, y, if white { 0.95 } else { 0.05 });
            }
        }
    }
    let obj = spec.object_points().ok_or_else(|| CameraError::Invalid("bad spec".into()))?;
    let mut corners = Vec::new();
    for p in obj {
        let uv = project(k, pose, p).ok_or_else(|| CameraError::Invalid("corner behind camera".into()))?;
        corners.push(uv);
    }
    Ok((img, corners))
}

pub fn render_tag(w: usize, h: usize, id: u32, size_m: f64, k: &IntrinsicsK, pose: &Pose) -> Result<(GrayImage, [(f64, f64); 4]), CameraError> {
    // Rasterise by sampling the tag texture through the inverse projection.
    let mut img = GrayImage::filled(w, h, 1.0)?;
    let half = size_m * 0.5;
    // Build a small canonical tag image.
    let cell = 8usize;
    let mut tag = GrayImage::filled(8 * cell, 8 * cell, 1.0)?;
    blit_tag(&mut tag, id, 0, 0, cell)?;
    for y in 0..h {
        for x in 0..w {
            let xn = (x as f64 - k.cx) / k.fx;
            let yn = (y as f64 - k.cy) / k.fy;
            let rt = crate::linalg::mat3_transpose(&pose.r);
            let dir_w = crate::linalg::mat3_vec(&rt, [xn, yn, 1.0]);
            let c = pose.center_world();
            if dir_w[2].abs() < 1e-12 {
                continue;
            }
            let s = -c[2] / dir_w[2];
            if s <= 0.0 {
                continue;
            }
            let px = c[0] + s * dir_w[0];
            let py = c[1] + s * dir_w[1];
            if px >= -half && py >= -half && px < half && py < half {
                let u = ((px + half) / size_m) * (tag.w as f64 - 1.0);
                let v = ((py + half) / size_m) * (tag.h as f64 - 1.0);
                img.set(x, y, tag.sample(u as f32, v as f32));
            }
        }
    }
    let obj = crate::apriltag::tag_object_corners(size_m).ok_or_else(|| CameraError::Invalid("tag size".into()))?;
    let mut corners = [(0.0, 0.0); 4];
    for i in 0..4 {
        corners[i] = project(k, pose, obj[i]).ok_or_else(|| CameraError::Invalid("tag corner behind camera".into()))?;
    }
    Ok((img, corners))
}

/// Axis-aligned checkerboard (frontoparallel) for detector unit tests.
pub fn axis_aligned_board(spec: &BoardSpec, sq: usize) -> Result<GrayImage, CameraError> {
    let w = (spec.cols + 1) * sq + 16;
    let h = (spec.rows + 1) * sq + 16;
    let mut img = GrayImage::filled(w, h, 0.8)?;
    blit_checkerboard(&mut img, spec, 8, 8, sq)?;
    Ok(img)
}

/// Translating bright square on a textured background.
pub fn translating_square(
    frames: usize,
    w: usize,
    h: usize,
    x0: f64,
    y0: f64,
    dx: f64,
    dy: f64,
    size: f64,
) -> Result<(Vec<GrayImage>, Vec<(f64, f64)>), CameraError> {
    if frames == 0 {
        return Err(CameraError::Invalid("no frames".into()));
    }
    let mut out = Vec::new();
    let mut gt = Vec::new();
    for i in 0..frames {
        let mut img = GrayImage::filled(w, h, 0.15)?;
        // Weak background texture so correlation/patch has something outside the square.
        for y in 0..h {
            for x in 0..w {
                let t = 0.15 + 0.04 * (((x * 13 + y * 7) % 17) as f32 / 17.0);
                img.set(x, y, t);
            }
        }
        let cx = x0 + dx * i as f64;
        let cy = y0 + dy * i as f64;
        let half = size * 0.5;
        for y in 0..h {
            for x in 0..w {
                if (x as f64 - cx).abs() <= half && (y as f64 - cy).abs() <= half {
                    img.set(x, y, 0.9);
                }
            }
        }
        // Unique cross so a patch tracker has a distinct centre.
        for d in -2..=2 {
            let x = (cx.round() as i32 + d).clamp(0, w as i32 - 1) as usize;
            let y = cy.round().clamp(0.0, h as f64 - 1.0) as usize;
            img.set(x, y, 0.05);
            let x = cx.round().clamp(0.0, w as f64 - 1.0) as usize;
            let y = (cy.round() as i32 + d).clamp(0, h as i32 - 1) as usize;
            img.set(x, y, 0.05);
        }
        gt.push((cx, cy));
        out.push(img);
    }
    Ok((out, gt))
}

pub fn look_at_target(distance: f64, yaw_deg: f64, pitch_deg: f64, target: [f64; 3]) -> Pose {
    let yaw = crate::units::deg_to_rad(yaw_deg);
    let pitch = crate::units::deg_to_rad(pitch_deg);
    let cy = yaw.cos();
    let sy = yaw.sin();
    let cp = pitch.cos();
    let sp = pitch.sin();
    let r_wc = [[cy, sy * sp, sy * cp], [0.0, cp, -sp], [-sy, cy * sp, cy * cp]];
    let r = crate::linalg::mat3_transpose(&r_wc);
    // Camera looks +Z in vision; sit on the −Z side of the target.
    let offset = crate::linalg::mat3_vec(&r_wc, [0.0, 0.0, -distance]);
    let center = [target[0] + offset[0], target[1] + offset[1], target[2] + offset[2]];
    let rc = crate::linalg::mat3_vec(&r, center);
    Pose { r, t: [-rc[0], -rc[1], -rc[2]] }
}

pub fn look_at_board(distance: f64, yaw_deg: f64, pitch_deg: f64) -> Pose {
    look_at_target(distance, yaw_deg, pitch_deg, [0.10, 0.075, 0.0])
}

pub fn look_at_tag(distance: f64, yaw_deg: f64, pitch_deg: f64) -> Pose {
    look_at_target(distance, yaw_deg, pitch_deg, [0.0, 0.0, 0.0])
}

/// Deterministic non-planar 3D cloud for F3 SfM tests.
pub fn sfm_cloud(n: usize) -> Vec<[f64; 3]> {
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let u = (i as f64) * 0.37;
        let x = 0.35 * (u.sin());
        let y = 0.28 * ((u * 1.7).cos());
        let z = 0.22 * ((u * 0.9).sin()) + 0.08 * ((i % 5) as f64);
        pts.push([x, y, z]);
    }
    pts
}

/// Camera poses on an arc looking at the origin (vision convention).
pub fn sfm_arc_poses(n: usize, radius: f64) -> Vec<Pose> {
    let mut poses = Vec::with_capacity(n);
    if n == 0 {
        return poses;
    }
    for i in 0..n {
        let t = if n == 1 { 0.0 } else { i as f64 / (n - 1) as f64 };
        let yaw = -18.0 + 36.0 * t;
        let pitch = -6.0 + 8.0 * t;
        poses.push(look_at_target(radius, yaw, pitch, [0.0, 0.0, 0.0]));
    }
    poses
}

/// Project a 3D cloud into F2-style track runs (one run per point).
pub fn tracks_from_views(k: &IntrinsicsK, poses: &[Pose], cloud: &[[f64; 3]]) -> Result<Vec<crate::tracking::TrackRun>, CameraError> {
    if poses.len() < 2 || cloud.is_empty() {
        return Err(CameraError::Invalid("need views and points".into()));
    }
    let mut runs = Vec::with_capacity(cloud.len());
    for (ti, p) in cloud.iter().enumerate() {
        let mut samples = Vec::with_capacity(poses.len());
        for (fi, pose) in poses.iter().enumerate() {
            let uv = project(k, pose, *p).ok_or_else(|| CameraError::Invalid("point behind camera".into()))?;
            samples.push(crate::tracking::TrackSample { frame: fi, xy: Some(uv), confidence: 1.0 });
        }
        runs.push(crate::tracking::TrackRun {
            track_id: ti as u64 + 1,
            method: "synthetic".into(),
            samples,
            status: crate::entity::TrackStatus::Finished,
            confidence: 1.0,
            drift_px_per_frame: 0.0,
            survival: 1.0,
        });
    }
    Ok(runs)
}
