//! Sparse Structure-from-Motion pipeline (CFA4-CAMERA-INTELLIGENCE-001 F3).
//!
//! Ingests F2 2D tracks, estimates two-view and incremental poses, triangulates,
//! runs bundle adjustment, and reports reprojection error and path drift.
//! Dense reconstruction is out of scope.

use crate::CameraError;
use crate::ba::{BaObs, bundle_adjust, reconstruction_rms};
use crate::entity::{CameraEntity, Extrinsics, Motion, MotionKeyframe, PointCloudRef, Reconstruction, Timeline};
use crate::essential::{MIN_TWO_VIEW, estimate_essential, recover_pose};
use crate::pinhole::{IntrinsicsK, Pose, pose_to_entity, project};
use crate::pnp::solve_pnp_ransac;
use crate::tracking::TrackRun;
use crate::triangulate::triangulate;
use cfa4_time::Tick;

/// Hard limits against hostile input (R2.4).
pub const MAX_VIEWS: usize = 64;
pub const MAX_TRACKS: usize = 4096;
pub const MAX_OBS: usize = 65_536;

/// One 2D observation of a track in a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackObs {
    pub view: usize,
    pub uv: (f64, f64),
}

/// Correspondences ingested from F2 tracks (same `track_id` across views).
#[derive(Clone, Debug, PartialEq)]
pub struct CorrTrack {
    pub track_id: u64,
    pub obs: Vec<TrackObs>,
}

/// Result of the sparse reconstruction.
#[derive(Clone, Debug)]
pub struct SfmResult {
    pub poses: Vec<Pose>,
    pub points: Vec<[f64; 3]>,
    pub point_ids: Vec<u64>,
    pub reprojection_rms_px: f64,
    pub drift_frac: f64,
    pub inlier_tracks: usize,
}

/// Camera path sample compatible with `scene3d` node overrides (column-major 4×4).
#[derive(Clone, Debug, PartialEq)]
pub struct Scene3dCameraSample {
    pub time: Tick,
    pub position: [f64; 3],
    pub rotation: [f64; 4],
    pub matrix_col_major: [f64; 16],
}

/// Ingest F2 track runs: each frame index is a view, each run is a correspondence.
pub fn correspondences_from_tracks(runs: &[TrackRun], n_views: usize) -> Result<Vec<CorrTrack>, CameraError> {
    if n_views < 2 {
        return Err(CameraError::Invalid("need at least two views".into()));
    }
    if n_views > MAX_VIEWS {
        return Err(CameraError::Invalid("view count exceeds limit".into()));
    }
    if runs.len() > MAX_TRACKS {
        return Err(CameraError::Invalid("track count exceeds limit".into()));
    }
    let mut out = Vec::new();
    let mut obs_n = 0usize;
    for run in runs {
        let mut obs = Vec::new();
        for s in &run.samples {
            if s.frame >= n_views {
                return Err(CameraError::Invalid("track sample frame out of range".into()));
            }
            if let Some((x, y)) = s.xy {
                if !x.is_finite() || !y.is_finite() {
                    return Err(CameraError::Invalid("non-finite track sample".into()));
                }
                obs.push(TrackObs { view: s.frame, uv: (x, y) });
                obs_n = obs_n.saturating_add(1);
                if obs_n > MAX_OBS {
                    return Err(CameraError::Invalid("observation count exceeds limit".into()));
                }
            }
        }
        if obs.len() >= 2 {
            out.push(CorrTrack { track_id: run.track_id, obs });
        }
    }
    if out.len() < MIN_TWO_VIEW {
        return Err(CameraError::Invalid("not enough multi-view tracks".into()));
    }
    Ok(out)
}

/// Pairwise match: tracks observed in both views.
pub fn match_views(tracks: &[CorrTrack], a: usize, b: usize) -> (Vec<(f64, f64)>, Vec<(f64, f64)>, Vec<u64>) {
    let mut p1 = Vec::new();
    let mut p2 = Vec::new();
    let mut ids = Vec::new();
    for t in tracks {
        let ua = t.obs.iter().find(|o| o.view == a).map(|o| o.uv);
        let ub = t.obs.iter().find(|o| o.view == b).map(|o| o.uv);
        if let (Some(u), Some(v)) = (ua, ub) {
            p1.push(u);
            p2.push(v);
            ids.push(t.track_id);
        }
    }
    (p1, p2, ids)
}

fn obs_in_view(track: &CorrTrack, view: usize) -> Option<(f64, f64)> {
    track.obs.iter().find(|o| o.view == view).map(|o| o.uv)
}

fn triangulate_track(k: &IntrinsicsK, poses: &[Option<Pose>], track: &CorrTrack) -> Option<[f64; 3]> {
    let mut ps = Vec::new();
    let mut uvs = Vec::new();
    for o in &track.obs {
        if let Some(pose) = poses.get(o.view).copied().flatten() {
            ps.push(pose);
            uvs.push(o.uv);
        }
    }
    if ps.len() < 2 {
        return None;
    }
    triangulate(k, &ps, &uvs)
}

fn parallax_ok(pts1: &[(f64, f64)], pts2: &[(f64, f64)]) -> bool {
    if pts1.len() != pts2.len() || pts1.is_empty() {
        return false;
    }
    let mut acc = 0.0;
    for (a, b) in pts1.iter().zip(pts2.iter()) {
        acc += (a.0 - b.0).hypot(a.1 - b.1);
    }
    acc / pts1.len() as f64 >= 1.0
}

/// Sparse incremental SfM from F2 tracks and known intrinsics.
pub fn reconstruct(k: &IntrinsicsK, tracks: &[CorrTrack], n_views: usize) -> Result<SfmResult, CameraError> {
    if !(2..=MAX_VIEWS).contains(&n_views) {
        return Err(CameraError::Invalid("invalid view count".into()));
    }
    if tracks.len() < MIN_TWO_VIEW {
        return Err(CameraError::Invalid("not enough tracks".into()));
    }
    if k.fx <= 0.0 || k.fy <= 0.0 || !k.fx.is_finite() {
        return Err(CameraError::Invalid("invalid intrinsics".into()));
    }

    // Two-view initialisation: first pair with enough matches and parallax.
    let mut init = None;
    'pair: for a in 0..n_views {
        for b in (a + 1)..n_views {
            let (p1, p2, ids) = match_views(tracks, a, b);
            if p1.len() >= MIN_TWO_VIEW && parallax_ok(&p1, &p2) {
                init = Some((a, b, p1, p2, ids));
                break 'pair;
            }
        }
    }
    let (ia, ib, p1, p2, ids) = init.ok_or_else(|| CameraError::Invalid("no two-view pair with parallax".into()))?;
    let thresh = 1e-4; // Sampson on normalised rays
    let (e, inliers) = estimate_essential(k, &p1, &p2, thresh).ok_or_else(|| CameraError::Invalid("essential matrix failed".into()))?;
    let rel = recover_pose(&e, k, &p1, &p2, &inliers).ok_or_else(|| CameraError::Invalid("two-view pose failed".into()))?;

    let mut poses: Vec<Option<Pose>> = vec![None; n_views];
    poses[ia] = Some(Pose::identity());
    poses[ib] = Some(rel);

    let mut points: Vec<Option<[f64; 3]>> = vec![None; tracks.len()];
    for (ti, track) in tracks.iter().enumerate() {
        if !ids.contains(&track.track_id) {
            continue;
        }
        if let Some(x) = triangulate_track(k, &poses, track) {
            let z0 = poses[ia].map(|p| crate::linalg::mat3_vec(&p.r, x)[2] + p.t[2]).unwrap_or(-1.0);
            let z1 = poses[ib].map(|p| crate::linalg::mat3_vec(&p.r, x)[2] + p.t[2]).unwrap_or(-1.0);
            if z0 > 0.0 && z1 > 0.0 {
                points[ti] = Some(x);
            }
        }
    }
    if points.iter().filter(|p| p.is_some()).count() < MIN_TWO_VIEW {
        return Err(CameraError::Invalid("two-view triangulation produced too few points".into()));
    }

    // Incremental registration of remaining views.
    for v in 0..n_views {
        if poses.get(v).copied().flatten().is_some() {
            continue;
        }
        let mut obj = Vec::new();
        let mut img = Vec::new();
        for (ti, track) in tracks.iter().enumerate() {
            if let (Some(x), Some(uv)) = (points.get(ti).copied().flatten(), obs_in_view(track, v)) {
                obj.push(x);
                img.push(uv);
            }
        }
        if obj.len() < 6 {
            continue;
        }
        let (pose, _) = solve_pnp_ransac(k, &obj, &img, 3.0).ok_or_else(|| CameraError::Invalid(format!("PnP failed for view {v}")))?;
        poses[v] = Some(pose);
        for (ti, track) in tracks.iter().enumerate() {
            if points.get(ti).copied().flatten().is_some() {
                continue;
            }
            if let Some(x) = triangulate_track(k, &poses, track) {
                points[ti] = Some(x);
            }
        }
    }

    if poses.iter().any(|p| p.is_none()) {
        return Err(CameraError::Invalid("could not register every view".into()));
    }
    let mut pose_vec: Vec<Pose> = poses.iter().map(|p| p.unwrap_or(Pose::identity())).collect();
    // Keep camera `ia` as identity by rebasing if needed.
    if ia != 0 {
        rebase_to_first(&mut pose_vec, &mut points, ia)?;
    }

    let mut compact_pts = Vec::new();
    let mut compact_ids = Vec::new();
    let mut index_of = vec![None; tracks.len()];
    for (ti, track) in tracks.iter().enumerate() {
        if let Some(x) = points.get(ti).copied().flatten() {
            index_of[ti] = Some(compact_pts.len());
            compact_pts.push(x);
            compact_ids.push(track.track_id);
        }
    }
    if compact_pts.len() < MIN_TWO_VIEW {
        return Err(CameraError::Invalid("too few reconstructed points".into()));
    }

    let mut ba_obs = Vec::new();
    for (ti, track) in tracks.iter().enumerate() {
        let Some(pi) = index_of.get(ti).copied().flatten() else {
            continue;
        };
        for o in &track.obs {
            ba_obs.push(BaObs { cam: o.view, pt: pi, uv: o.uv });
        }
    }
    let rms_before = reconstruction_rms(k, &pose_vec, &compact_pts, &ba_obs).unwrap_or(f64::INFINITY);
    let (pose_ba, pts_ba, rms) = match bundle_adjust(k, &pose_vec, &compact_pts, &ba_obs) {
        Some((p, x, r)) if r.is_finite() && r <= rms_before => (p, x, r),
        _ => (pose_vec, compact_pts, rms_before),
    };
    if !rms.is_finite() {
        return Err(CameraError::Invalid("non-finite reprojection RMS".into()));
    }

    let drift = path_drift(&pose_ba);
    let inlier_tracks = compact_ids.len();
    Ok(SfmResult { poses: pose_ba, points: pts_ba, point_ids: compact_ids, reprojection_rms_px: rms, drift_frac: drift, inlier_tracks })
}

fn rebase_to_first(poses: &mut [Pose], points: &mut [Option<[f64; 3]>], ia: usize) -> Result<(), CameraError> {
    let origin = *poses.get(ia).ok_or_else(|| CameraError::Invalid("missing init view".into()))?;
    // World' = R0 X + t0  (camera ia becomes identity)
    for p in poses.iter_mut() {
        // Xc = R X + t = R R0^T (R0 X + t0) + (t − R R0^T t0)
        let r0t = crate::linalg::mat3_transpose(&origin.r);
        let r = crate::linalg::mat3_mul(&p.r, &r0t);
        let r_t0 = crate::linalg::mat3_vec(&r, origin.t);
        p.r = r;
        p.t = [p.t[0] - r_t0[0], p.t[1] - r_t0[1], p.t[2] - r_t0[2]];
    }
    for x in points.iter_mut().flatten() {
        let q = crate::linalg::mat3_vec(&origin.r, *x);
        *x = [q[0] + origin.t[0], q[1] + origin.t[1], q[2] + origin.t[2]];
    }
    Ok(())
}

fn path_drift(poses: &[Pose]) -> f64 {
    if poses.len() < 2 {
        return 0.0;
    }
    let mut prev = poses[0].center_world();
    let mut step = 0.0;
    let mut n = 0.0;
    for p in poses.iter().skip(1) {
        let c = p.center_world();
        step += crate::linalg::norm3([c[0] - prev[0], c[1] - prev[1], c[2] - prev[2]]);
        prev = c;
        n += 1.0;
    }
    let mean_step = if n > 0.0 { step / n } else { 0.0 };
    let first = poses[0].center_world();
    let last = poses[poses.len() - 1].center_world();
    let span = crate::linalg::norm3([last[0] - first[0], last[1] - first[1], last[2] - first[2]]);
    if span < 1e-12 { mean_step } else { (mean_step / span).min(mean_step) }
}

/// Similarity alignment (Umeyama) of reconstructed camera centres onto ground truth.
pub fn align_similarity(src: &[[f64; 3]], dst: &[[f64; 3]]) -> Option<(f64, [[f64; 3]; 3], [f64; 3])> {
    if src.len() != dst.len() || src.len() < 3 {
        return None;
    }
    let n = src.len() as f64;
    let mut cs = [0.0; 3];
    let mut cd = [0.0; 3];
    for (s, d) in src.iter().zip(dst.iter()) {
        for i in 0..3 {
            cs[i] += s[i];
            cd[i] += d[i];
        }
    }
    for i in 0..3 {
        cs[i] /= n;
        cd[i] /= n;
    }
    let mut cov = [[0.0; 3]; 3];
    let mut var_s = 0.0;
    for (s, d) in src.iter().zip(dst.iter()) {
        let xs = [s[0] - cs[0], s[1] - cs[1], s[2] - cs[2]];
        let xd = [d[0] - cd[0], d[1] - cd[1], d[2] - cd[2]];
        var_s += xs[0] * xs[0] + xs[1] * xs[1] + xs[2] * xs[2];
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += xd[i] * xs[j];
            }
        }
    }
    var_s /= n;
    if var_s < 1e-18 {
        return None;
    }
    for i in 0..3 {
        for j in 0..3 {
            cov[i][j] /= n;
        }
    }
    let (u, sig, v) = crate::linalg::svd3(&cov)?;
    let mut s_fix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if crate::linalg::mat3_det(&u) * crate::linalg::mat3_det(&v) < 0.0 {
        s_fix[2][2] = -1.0;
    }
    let r = crate::linalg::mat3_mul(&u, &crate::linalg::mat3_mul(&s_fix, &crate::linalg::mat3_transpose(&v)));
    let scale = (sig[0] * s_fix[0][0] + sig[1] * s_fix[1][1] + sig[2] * s_fix[2][2]) / var_s;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let rcs = crate::linalg::mat3_vec(&r, cs);
    let t = [cd[0] - scale * rcs[0], cd[1] - scale * rcs[1], cd[2] - scale * rcs[2]];
    Some((scale, r, t))
}

pub fn apply_similarity(p: [f64; 3], scale: f64, r: &[[f64; 3]; 3], t: [f64; 3]) -> [f64; 3] {
    let q = crate::linalg::mat3_vec(r, p);
    [scale * q[0] + t[0], scale * q[1] + t[1], scale * q[2] + t[2]]
}

/// Position / orientation error after similarity alignment, plus path drift.
pub fn pose_errors_against_gt(est: &[Pose], gt: &[Pose]) -> Option<(f64, f64, f64)> {
    if est.len() != gt.len() || est.len() < 3 {
        return None;
    }
    let src: Vec<[f64; 3]> = est.iter().map(Pose::center_world).collect();
    let dst: Vec<[f64; 3]> = gt.iter().map(Pose::center_world).collect();
    let (scale, r, t) = align_similarity(&src, &dst)?;
    let mut pos_acc = 0.0;
    let mut ori_acc = 0.0;
    let mut dist_acc = 0.0;
    let mut first_err = None;
    let mut last_err = 0.0;
    for i in 0..est.len() {
        let c_est = apply_similarity(src[i], scale, &r, t);
        let c_gt = dst[i];
        let err = crate::linalg::norm3([c_est[0] - c_gt[0], c_est[1] - c_gt[1], c_est[2] - c_gt[2]]);
        pos_acc += err;
        last_err = err;
        if first_err.is_none() {
            first_err = Some(err);
        }
        dist_acc += crate::linalg::norm3(c_gt);
        // Orientation: R_wc_est aligned by `r`.
        let r_wc_est = crate::linalg::mat3_transpose(&est[i].r);
        let r_wc_al = crate::linalg::mat3_mul(&r, &r_wc_est);
        let r_wc_gt = crate::linalg::mat3_transpose(&gt[i].r);
        let q_al = crate::linalg::rot_to_quat(&r_wc_al)?;
        let q_gt = crate::linalg::rot_to_quat(&r_wc_gt)?;
        ori_acc += crate::linalg::quat_angle_deg(q_al, q_gt)?;
    }
    let n = est.len() as f64;
    let mean_dist = (dist_acc / n).max(1e-9);
    let pos_frac = (pos_acc / n) / mean_dist;
    let ori = ori_acc / n;
    let drift = (last_err - first_err.unwrap_or(0.0)).max(0.0) / mean_dist;
    Some((pos_frac, ori, drift))
}

fn world_from_camera_matrix(position: [f64; 3], rotation: [f64; 4]) -> Option<[f64; 16]> {
    let r = crate::linalg::quat_to_rot(rotation)?;
    // Column-major 4×4, scene3d NodeOverride convention.
    Some([r[0][0], r[1][0], r[2][0], 0.0, r[0][1], r[1][1], r[2][1], 0.0, r[0][2], r[1][2], r[2][2], 0.0, position[0], position[1], position[2], 1.0])
}

/// Convert a reconstructed vision pose path into scene3d-compatible samples (Y-up metres).
pub fn camera_path_scene3d(poses: &[Pose], start: Tick, frame_ticks: i64) -> Result<Vec<Scene3dCameraSample>, CameraError> {
    if poses.is_empty() {
        return Err(CameraError::Invalid("empty camera path".into()));
    }
    if frame_ticks <= 0 {
        return Err(CameraError::Invalid("frame tick step must be positive".into()));
    }
    let mut out = Vec::with_capacity(poses.len());
    for (i, pose) in poses.iter().enumerate() {
        let (pos, q) = pose_to_entity(pose).ok_or_else(|| CameraError::Invalid("pose to entity failed".into()))?;
        let m = world_from_camera_matrix(pos, q).ok_or_else(|| CameraError::Invalid("matrix failed".into()))?;
        let t = start.0.saturating_add(frame_ticks.saturating_mul(i as i64));
        out.push(Scene3dCameraSample { time: Tick(t), position: pos, rotation: q, matrix_col_major: m });
    }
    Ok(out)
}

fn bounds_of(points: &[[f64; 3]]) -> Option<([f64; 3], [f64; 3])> {
    let first = *points.first()?;
    let mut mn = first;
    let mut mx = first;
    for p in points {
        for i in 0..3 {
            mn[i] = mn[i].min(p[i]);
            mx[i] = mx[i].max(p[i]);
        }
    }
    Some((mn, mx))
}

/// Write reconstruction, extrinsics, timeline, motion path and provenance onto the entity.
pub fn apply_reconstruction(
    entity: &mut CameraEntity,
    result: &SfmResult,
    at: Tick,
    start: Tick,
    frame_ticks: i64,
) -> Result<Vec<Scene3dCameraSample>, CameraError> {
    let path = camera_path_scene3d(&result.poses, start, frame_ticks)?;
    if let Some(last) = path.last() {
        entity.extrinsics = Extrinsics { position: last.position, rotation: last.rotation, parent: entity.extrinsics.parent };
    }
    entity.reconstruction = Reconstruction {
        solver: Some("cfa4-sparse-sfm".into()),
        solved_at: Some(at),
        reprojection_rms_px: Some(result.reprojection_rms_px),
        point_count: result.points.len() as u64,
        point_cloud: Some(PointCloudRef { path: String::new(), sha256: None, count: result.points.len() as u64 }),
        bounds: bounds_of(&result.points),
    };
    let end = path.last().map(|s| s.time);
    entity.timeline = Timeline {
        start,
        end,
        frame_rate: entity.timeline.frame_rate,
        timecode_format: entity.timeline.timecode_format,
        drop_frame: entity.timeline.drop_frame,
    };
    entity.motion = Motion {
        keyframes: path
            .iter()
            .map(|s| MotionKeyframe { time: s.time, position: s.position, rotation: s.rotation, focal_length_mm: Some(entity.intrinsics.focal_length_mm) })
            .collect(),
        interpolation: entity.motion.interpolation,
        smoothing: entity.motion.smoothing,
    };
    entity.provenance.revision = entity.provenance.revision.saturating_add(1);
    entity.provenance.derived.push(crate::entity::Derivation { op: "f3.reconstruct".into(), inputs: vec![entity.provenance.source.path.clone()], at });
    crate::validate::validate_entity(entity)?;
    Ok(path)
}

/// Reconstruct from F2 track runs.
pub fn reconstruct_from_tracks(k: &IntrinsicsK, runs: &[TrackRun], n_views: usize) -> Result<SfmResult, CameraError> {
    let tracks = correspondences_from_tracks(runs, n_views)?;
    reconstruct(k, &tracks, n_views)
}

/// Mean reprojection of reconstructed points (helper for tests).
pub fn mean_reprojection(k: &IntrinsicsK, result: &SfmResult, tracks: &[CorrTrack]) -> Option<f64> {
    let mut acc = 0.0;
    let mut n = 0.0;
    for (pi, id) in result.point_ids.iter().enumerate() {
        let track = tracks.iter().find(|t| t.track_id == *id)?;
        let x = *result.points.get(pi)?;
        for o in &track.obs {
            let pose = result.poses.get(o.view)?;
            let (u, v) = project(k, pose, x)?;
            acc += (u - o.uv.0).hypot(v - o.uv.1);
            n += 1.0;
        }
    }
    (n > 0.0).then_some(acc / n)
}
