use cfa4_camera_core::{CameraEntity, CameraId, RECON_ORI_DEG, RECON_POS_FRAC, RECON_RMS_PX, pose_errors_against_gt, synth};

use crate::camera_f3::{apply_camera_reconstruction, reconstruct_camera};

#[test]
fn camera_f3_reconstructs_synthetic_path() {
    let k = synth::default_k(640, 480);
    let gt = synth::sfm_arc_poses(6, 2.4);
    let cloud = synth::sfm_cloud(36);
    let tracks = synth::tracks_from_views(&k, &gt, &cloud).unwrap();
    let result = reconstruct_camera(&k, &tracks, gt.len()).expect("f3");
    assert!(result.reprojection_rms_px <= RECON_RMS_PX, "rms {}", result.reprojection_rms_px);
    let (pos, ori, _) = pose_errors_against_gt(&result.poses, &gt).expect("align");
    assert!(pos <= RECON_POS_FRAC, "pos {pos}");
    assert!(ori <= RECON_ORI_DEG, "ori {ori}");

    let mut cam = CameraEntity::new(CameraId(1));
    cam.provenance.source.path = "clip.mov".into();
    let path = apply_camera_reconstruction(&mut cam, &result, cfa4_time::Tick(3), cfa4_time::Tick(0), 1000).unwrap();
    assert_eq!(path.len(), gt.len());
    assert_eq!(cam.reconstruction.solver.as_deref(), Some("cfa4-sparse-sfm"));
    assert_eq!(cam.provenance.source.path, "clip.mov");
}

#[test]
fn camera_f3_rejects_empty_tracks() {
    let k = synth::default_k(320, 240);
    assert!(reconstruct_camera(&k, &[], 2).is_err());
}
