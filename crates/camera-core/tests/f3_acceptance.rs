//! F3 Reconstruction / sparse SfM acceptance tests (synthetic, known geometry).

use cfa4_camera_core::*;
use cfa4_time::Tick;
use std::time::Instant;

fn scene() -> (IntrinsicsK, Vec<Pose>, Vec<[f64; 3]>, Vec<TrackRun>) {
    let w = 640;
    let h = 480;
    let k = synth::default_k(w, h);
    let poses = synth::sfm_arc_poses(6, 2.4);
    let cloud = synth::sfm_cloud(36);
    let tracks = synth::tracks_from_views(&k, &poses, &cloud).expect("project");
    (k, poses, cloud, tracks)
}

#[test]
fn ground_truth_pose_reprojection_and_drift() {
    let (k, gt, _cloud, tracks) = scene();
    let result = reconstruct_from_tracks(&k, &tracks, gt.len()).expect("sfm");
    assert!(result.reprojection_rms_px <= RECON_RMS_PX, "rms {}", result.reprojection_rms_px);
    let (pos, ori, drift) = pose_errors_against_gt(&result.poses, &gt).expect("align");
    assert!(pos <= RECON_POS_FRAC, "pos frac {pos}");
    assert!(ori <= RECON_ORI_DEG, "ori {ori}");
    assert!(drift <= RECON_DRIFT_FRAC, "drift {drift}");
    let corr = correspondences_from_tracks(&tracks, gt.len()).unwrap();
    let mean = mean_reprojection(&k, &result, &corr).expect("mean reproj");
    assert!(mean <= RECON_RMS_PX, "mean reproj {mean}");
}

#[test]
fn two_view_essential_and_triangulation() {
    let (k, gt, cloud, tracks) = scene();
    let corr = correspondences_from_tracks(&tracks, gt.len()).unwrap();
    let (p1, p2, _) = match_views(&corr, 0, 2);
    let (e, inliers) = estimate_essential(&k, &p1, &p2, 1e-4).expect("E");
    let rel = recover_pose(&e, &k, &p1, &p2, &inliers).expect("pose");
    let cam0 = Pose::identity();
    let mut ok = 0;
    for p in &cloud {
        if let (Some(a), Some(b)) = (project(&k, &gt[0], *p), project(&k, &gt[2], *p))
            && triangulate(&k, &[cam0, rel], &[a, b]).is_some()
        {
            ok += 1;
        }
    }
    assert!(ok >= 8, "triangulated {ok}");
}

#[test]
fn apply_reconstruction_fills_entity_and_scene3d_path() {
    let (k, gt, _cloud, tracks) = scene();
    let result = reconstruct_from_tracks(&k, &tracks, gt.len()).unwrap();
    let mut cam = CameraEntity::new(CameraId(4));
    cam.provenance.source.path = "shot.mov".into();
    cam.provenance.revision = 1;
    cam.intrinsics.focal_length_mm = 35.0;
    let path = apply_sfm(&mut cam, &result, Tick(12), Tick(0), 1000).expect("apply");
    assert_eq!(cam.provenance.source.path, "shot.mov");
    assert_eq!(cam.provenance.revision, 2);
    assert_eq!(cam.reconstruction.solver.as_deref(), Some("cfa4-sparse-sfm"));
    assert!(cam.reconstruction.reprojection_rms_px.unwrap() <= RECON_RMS_PX);
    assert_eq!(cam.reconstruction.point_count, result.points.len() as u64);
    assert_eq!(path.len(), gt.len());
    assert_eq!(cam.motion.keyframes.len(), gt.len());
    assert_eq!(cam.timeline.start, Tick(0));
    assert!(cam.timeline.end.is_some());
    assert!(cam.checked());
    for s in &path {
        assert!(s.matrix_col_major[15] == 1.0);
        assert!(s.position.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn reconstructor_trait_and_pnp() {
    let (k, gt, cloud, tracks) = scene();
    let rec = SparseReconstructor { k, tracks: tracks.clone(), n_views: gt.len() };
    let out = rec.reconstruct(&ReconInput { images: vec![] }).expect("trait");
    assert!(out.point_count >= 8);
    let empty = SparseReconstructor { k, tracks: vec![], n_views: 2 };
    assert!(empty.reconstruct(&ReconInput { images: vec![] }).is_err());

    let mut img = Vec::new();
    for p in &cloud {
        img.push(project(&k, &gt[1], *p).unwrap());
    }
    let pose = solve_pnp(&k, &cloud, &img).expect("pnp");
    let rms = reprojection_rms(&k, &pose, &cloud, &img).unwrap();
    assert!(rms < 1.0, "pnp rms {rms}");
}

#[test]
fn runtime_and_memory_smoke() {
    let (k, gt, _cloud, tracks) = scene();
    let rss0 = vm_rss_kb();
    let t0 = Instant::now();
    let result = reconstruct_from_tracks(&k, &tracks, gt.len()).expect("sfm");
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let rss1 = vm_rss_kb();
    let growth = rss1.saturating_sub(rss0);
    eprintln!("F3 smoke: {ms:.1} ms, RSS {rss0} -> {rss1} KiB (Δ {growth} KiB), rms {}", result.reprojection_rms_px);
    assert!(ms < 15_000.0, "reconstruction took {ms} ms");
    assert!(growth < 512 * 1024, "RSS grew by {growth} KiB");
    assert!(result.points.len() >= 8);
}

fn vm_rss_kb() -> u64 {
    let Ok(s) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in s.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let n = rest.split_whitespace().next().unwrap_or("0");
            return n.parse().unwrap_or(0);
        }
    }
    0
}

#[test]
fn hostile_empty_nan_degenerate_and_truncated_inputs() {
    let k = synth::default_k(320, 240);
    assert!(correspondences_from_tracks(&[], 2).is_err());
    assert!(reconstruct_from_tracks(&k, &[], 2).is_err());
    assert!(reconstruct(&k, &[], 2).is_err());
    assert!(camera_path_scene3d(&[], Tick(0), 1).is_err());
    assert!(camera_path_scene3d(&[Pose::identity()], Tick(0), 0).is_err());

    let mut nan_run = TrackRun {
        track_id: 1,
        method: "bad".into(),
        samples: vec![TrackSample { frame: 0, xy: Some((f64::NAN, 1.0)), confidence: 1.0 }, TrackSample { frame: 1, xy: Some((2.0, 2.0)), confidence: 1.0 }],
        status: TrackStatus::Active,
        confidence: 1.0,
        drift_px_per_frame: 0.0,
        survival: 1.0,
    };
    assert!(correspondences_from_tracks(&[nan_run.clone()], 2).is_err());
    nan_run.samples[0].xy = Some((1.0, 1.0));
    nan_run.samples[0].frame = 9;
    assert!(correspondences_from_tracks(&[nan_run], 2).is_err());

    // Planar / zero-parallax tracks: same pixels in every view.
    let mut planar = Vec::new();
    for i in 0..12 {
        planar.push(TrackRun {
            track_id: i,
            method: "planar".into(),
            samples: vec![
                TrackSample { frame: 0, xy: Some((10.0 + i as f64, 20.0)), confidence: 1.0 },
                TrackSample { frame: 1, xy: Some((10.0 + i as f64, 20.0)), confidence: 1.0 },
            ],
            status: TrackStatus::Finished,
            confidence: 1.0,
            drift_px_per_frame: 0.0,
            survival: 1.0,
        });
    }
    assert!(reconstruct_from_tracks(&k, &planar, 2).is_err());

    let too_few: Vec<TrackRun> = planar.into_iter().take(3).collect();
    assert!(reconstruct_from_tracks(&k, &too_few, 2).is_err());

    assert!(estimate_essential(&k, &[(0.0, 0.0); 3], &[(1.0, 1.0); 3], 1e-3).is_none());
    assert!(solve_pnp(&k, &[[0.0, 0.0, 0.0]; 2], &[(1.0, 1.0); 2]).is_none());
    assert!(linear_two_view(&k, &Pose::identity(), &Pose::identity(), (f64::INFINITY, 0.0), (1.0, 1.0)).is_none());
    assert!(bundle_adjust(&k, &[Pose::identity()], &[[0.0, 0.0, 1.0]], &[]).is_none());
}

#[test]
fn corrupted_observation_does_not_panic() {
    let (k, gt, _cloud, mut tracks) = scene();
    if let Some(run) = tracks.get_mut(0)
        && let Some(s) = run.samples.get_mut(1)
    {
        s.xy = Some((1.0e9, -1.0e9));
    }
    let outcome = reconstruct_from_tracks(&k, &tracks, gt.len());
    match outcome {
        Ok(r) => assert!(r.reprojection_rms_px.is_finite()),
        Err(e) => assert!(!e.to_string().is_empty()),
    }
}
