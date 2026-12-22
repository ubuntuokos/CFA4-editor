//! Zhang camera calibration from planar targets (checkerboard / Charuco / AprilTag grids).

use crate::CameraError;
use crate::apriltag::detect_tags;
use crate::board::{BoardSpec, detect_charuco, detect_checkerboard};
use crate::entity::CalibrationMethod;
use crate::homography::{Homography, fit_homography};
use crate::image::GrayImage;
use crate::linalg::solve;
use crate::pinhole::{IntrinsicsK, Pose, project, reprojection_rms};
use crate::pnp::pose_from_homography;

#[derive(Clone, Debug, PartialEq)]
pub struct ViewObs {
    pub object: Vec<[f64; 3]>,
    pub image: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalibResult {
    pub method: CalibrationMethod,
    pub k: IntrinsicsK,
    pub poses: Vec<Pose>,
    pub residual_rms_px: f64,
}

fn v_ij(h: &Homography, i: usize, j: usize) -> [f64; 6] {
    let hi = [h.0[0][i], h.0[1][i], h.0[2][i]];
    let hj = [h.0[0][j], h.0[1][j], h.0[2][j]];
    [hi[0] * hj[0], hi[0] * hj[1] + hi[1] * hj[0], hi[1] * hj[1], hi[2] * hj[0] + hi[0] * hj[2], hi[2] * hj[1] + hi[1] * hj[2], hi[2] * hj[2]]
}

fn recover_k(b: [f64; 6]) -> Option<IntrinsicsK> {
    let (b11, b12, b22, b13, b23, b33) = (b[0], b[1], b[2], b[3], b[4], b[5]);
    let den = b11 * b22 - b12 * b12;
    if den.abs() < 1e-18 || b11.abs() < 1e-18 {
        return None;
    }
    let cy = (b12 * b13 - b11 * b23) / den;
    let lambda = b33 - (b13 * b13 + cy * (b12 * b13 - b11 * b23)) / b11;
    if lambda <= 0.0 {
        return None;
    }
    let fx = (lambda / b11).sqrt();
    let fy = (lambda * b11 / den).sqrt();
    let skew = -b12 * fx * fx * fy / lambda;
    let cx = skew * cy / fy - b13 * fx * fx / lambda;
    if ![fx, fy, cx, cy, skew].iter().all(|v| v.is_finite()) || fx <= 0.0 || fy <= 0.0 {
        return None;
    }
    Some(IntrinsicsK { fx, fy, cx, cy, skew, k1: 0.0, k2: 0.0, k3: 0.0, p1: 0.0, p2: 0.0 })
}

fn zhang(views: &[ViewObs]) -> Result<(IntrinsicsK, Vec<Homography>), CameraError> {
    if views.len() < 3 {
        return Err(CameraError::Invalid("calibration needs at least 3 views".into()));
    }
    let mut hs = Vec::new();
    for v in views {
        if v.object.len() != v.image.len() || v.object.len() < 4 {
            return Err(CameraError::Invalid("each calibration view needs ≥ 4 correspondences".into()));
        }
        let src: Vec<(f64, f64)> = v.object.iter().map(|p| (p[0], p[1])).collect();
        let h = fit_homography(&src, &v.image).ok_or_else(|| CameraError::Invalid("homography fit failed".into()))?;
        hs.push(h);
    }
    // Build V b = 0 with 2 rows per view, 6 unknowns. Solve via normal equations V^T V.
    let mut ata = [0.0; 36];
    for h in &hs {
        let v12 = v_ij(h, 0, 1);
        let v11 = v_ij(h, 0, 0);
        let v22 = v_ij(h, 1, 1);
        let vdiff = [v11[0] - v22[0], v11[1] - v22[1], v11[2] - v22[2], v11[3] - v22[3], v11[4] - v22[4], v11[5] - v22[5]];
        for row in [v12, vdiff] {
            for r in 0..6 {
                for c in 0..6 {
                    ata[r * 6 + c] += row[r] * row[c];
                }
            }
        }
    }
    let bvec = crate::linalg::smallest_eigenvec(&ata, 6).ok_or_else(|| CameraError::Invalid("intrinsic solve failed".into()))?;
    let mut b = [0.0; 6];
    for i in 0..6 {
        b[i] = *bvec.get(i).ok_or_else(|| CameraError::Invalid("intrinsic vector".into()))?;
    }
    if b[0] < 0.0 {
        for v in &mut b {
            *v = -*v;
        }
    }
    let k = recover_k(b).ok_or_else(|| CameraError::Invalid("could not recover K from B".into()))?;
    Ok((k, hs))
}

fn estimate_distortion(k: &IntrinsicsK, poses: &[Pose], views: &[ViewObs]) -> IntrinsicsK {
    // Linear LS for k1, k2 from radial residual, ignoring tangential terms first.
    let mut ata = [0.0; 4];
    let mut atb = [0.0; 2];
    for (pose, view) in poses.iter().zip(views.iter()) {
        for (obj, img) in view.object.iter().zip(view.image.iter()) {
            let Some((u, v)) = project(k, pose, *obj) else { continue };
            let xd = (img.0 - k.cx) / k.fx;
            let yd = (img.1 - k.cy) / k.fy;
            let xu = (u - k.cx) / k.fx;
            let yu = (v - k.cy) / k.fy;
            let r2 = xu * xu + yu * yu;
            let r4 = r2 * r2;
            // observed undistorted-ish vs model: use observed normalised coords
            let rx = xd - xu;
            let ry = yd - yu;
            let rowx = [xu * r2, xu * r4];
            let rowy = [yu * r2, yu * r4];
            for i in 0..2 {
                atb[i] += rowx[i] * rx + rowy[i] * ry;
                for j in 0..2 {
                    ata[i * 2 + j] += rowx[i] * rowx[j] + rowy[i] * rowy[j];
                }
            }
        }
    }
    let mut a = ata;
    let mut b = atb;
    let mut out = *k;
    if let Some(x) = solve(&mut a, &mut b, 2)
        && x[0].is_finite()
        && x[1].is_finite()
        && x[0].abs() < 2.0
        && x[1].abs() < 2.0
    {
        out.k1 = x[0];
        out.k2 = x[1];
    }
    out
}

fn refine(k: &IntrinsicsK, poses: &[Pose], views: &[ViewObs]) -> (IntrinsicsK, Vec<Pose>, f64) {
    let mut k = *k;
    let mut poses = poses.to_vec();
    for _ in 0..6 {
        // Re-estimate each pose from the current K.
        for (pose, view) in poses.iter_mut().zip(views.iter()) {
            let src: Vec<(f64, f64)> = view.object.iter().map(|p| (p[0], p[1])).collect();
            if let Some(h) = fit_homography(&src, &view.image)
                && let Some(p) = pose_from_homography(&k, &h)
            {
                *pose = p;
            }
        }
        k = estimate_distortion(&k, &poses, views);
    }
    let mut acc = 0.0;
    let mut n = 0.0;
    for (pose, view) in poses.iter().zip(views.iter()) {
        if let Some(rms) = reprojection_rms(&k, pose, &view.object, &view.image) {
            acc += rms * rms;
            n += 1.0;
        }
    }
    let residual = if n > 0.0 { (acc / n).sqrt() } else { f64::INFINITY };
    (k, poses, residual)
}

/// Calibrate from already-associated planar observations.
pub fn calibrate_views(method: CalibrationMethod, views: &[ViewObs]) -> Result<CalibResult, CameraError> {
    let (k0, hs) = zhang(views)?;
    let mut poses = Vec::new();
    for h in &hs {
        let p = pose_from_homography(&k0, h).ok_or_else(|| CameraError::Invalid("pose from homography failed".into()))?;
        poses.push(p);
    }
    let (k, poses, residual) = refine(&k0, &poses, views);
    if !residual.is_finite() {
        return Err(CameraError::Invalid("calibration residual is not finite".into()));
    }
    Ok(CalibResult { method, k, poses, residual_rms_px: residual })
}

pub fn views_from_checkerboard(images: &[GrayImage], spec: &BoardSpec) -> Result<Vec<ViewObs>, CameraError> {
    let obj = spec.object_points().ok_or_else(|| CameraError::Invalid("bad board spec".into()))?;
    let mut views = Vec::new();
    for img in images {
        let det = detect_checkerboard(img, spec)?;
        if det.corners.len() != obj.len() {
            return Err(CameraError::Invalid("checkerboard corner count mismatch".into()));
        }
        views.push(ViewObs { object: obj.clone(), image: det.corners });
    }
    Ok(views)
}

pub fn calibrate_checkerboard(images: &[GrayImage], spec: &BoardSpec) -> Result<CalibResult, CameraError> {
    if images.is_empty() {
        return Err(CameraError::Invalid("empty calibration sequence".into()));
    }
    let views = views_from_checkerboard(images, spec)?;
    calibrate_views(CalibrationMethod::Checkerboard, &views)
}

pub fn calibrate_charuco(images: &[GrayImage], spec: &BoardSpec) -> Result<CalibResult, CameraError> {
    if images.is_empty() {
        return Err(CameraError::Invalid("empty calibration sequence".into()));
    }
    let obj = spec.object_points().ok_or_else(|| CameraError::Invalid("bad board spec".into()))?;
    let mut views = Vec::new();
    for img in images {
        let det = detect_charuco(img, spec)?;
        if det.board.corners.len() != obj.len() {
            return Err(CameraError::Invalid("charuco corner count mismatch".into()));
        }
        views.push(ViewObs { object: obj.clone(), image: det.board.corners });
    }
    calibrate_views(CalibrationMethod::Charuco, &views)
}

/// AprilTag calibration: each view must contain the same tag; the four corners are the target.
pub fn calibrate_apriltag(images: &[GrayImage], tag_size_m: f64) -> Result<CalibResult, CameraError> {
    if images.is_empty() {
        return Err(CameraError::Invalid("empty calibration sequence".into()));
    }
    let obj = crate::apriltag::tag_object_corners(tag_size_m).ok_or_else(|| CameraError::Invalid("bad tag size".into()))?;
    let mut views = Vec::new();
    let mut expect_id = None;
    for img in images {
        let tags = detect_tags(img)?;
        let tag = tags.first().ok_or_else(|| CameraError::Invalid("AprilTag not found".into()))?;
        if let Some(id) = expect_id {
            if tag.id != id {
                return Err(CameraError::Invalid("AprilTag id changed between views".into()));
            }
        } else {
            expect_id = Some(tag.id);
        }
        views.push(ViewObs { object: obj.to_vec(), image: tag.corners.to_vec() });
    }
    calibrate_views(CalibrationMethod::AprilTag, &views)
}
