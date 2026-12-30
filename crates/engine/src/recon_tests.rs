//! `recon.estimate` and `recon.import` on a small dataset and a small result written here.

use std::path::{Path, PathBuf};

use cfa4_recon::manifest::*;
use cfa4_recon::ply::check_splat;
use cfa4_recon::pose::{Quat, WorldPose};
use cfa4_spatial_model::{CoordinateFrame, FrameId, FrameKind, Unit, Vec3};
use serde_json::{Value, json};

use crate::Session;

struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("cfa4-recon-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn write(&self, name: &str, data: &[u8]) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dataset(dir: &Temp) {
    dir.write("sparse/0/cameras.txt", b"1 PINHOLE 64 48 50 50 32 24\n");
    dir.write("sparse/0/images.txt", b"1 1 0 0 0 0 0 0 1 a.png\n\n2 1 0 0 0 1 0 0 1 b.png\n\n");
    dir.write("sparse/0/points3D.txt", b"1 0 0 1 10 20 30 0.5\n");
    dir.write("images/a.png", b"12345");
    dir.write("images/b.png", b"123");
}

fn splat() -> Vec<u8> {
    let names = ["x", "y", "z", "f_dc_0", "f_dc_1", "f_dc_2", "opacity", "scale_0", "scale_1", "scale_2", "rot_0", "rot_1", "rot_2", "rot_3"];
    let mut out = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\n".to_vec();
    for n in names {
        out.extend(format!("property float {n}\n").bytes());
    }
    out.extend(b"end_header\n");
    for _ in 0..3 {
        for n in names {
            out.extend(if n == "rot_0" { 1f32 } else { 0.5 }.to_le_bytes());
        }
    }
    out
}

fn result(dir: &Temp) -> ReconManifest {
    dir.write("splat.ply", &splat());
    let file = check_splat(&dir.0.join("splat.ply")).unwrap();
    let sha = "ab".repeat(32);
    let manifest = ReconManifest {
        manifest_version: MANIFEST_VERSION,
        result_id: "0190a8d4-1111-7222-8333-444455556666".into(),
        job_id: "recon-1".into(),
        sources: vec![Source { sha256: sha.clone(), media: SourceMedia::Image { name: "a.png".into() }, rights: None }],
        cameras: vec![UsedCamera {
            image: "a.png".into(),
            width: 64,
            height: 48,
            fx: 50.0,
            fy: 50.0,
            cx: 32.0,
            cy: 24.0,
            pose: WorldPose { position: Vec3::new(0.0, 0.0, 0.0), rotation: Quat::IDENTITY },
            camera_id: None,
        }],
        world: CoordinateFrame { id: FrameId(0), kind: FrameKind::World, unit: Unit::Unscaled, parent: None },
        file_axes: FileAxes::Colmap,
        colour_space: "sRGB".into(),
        sh_degree: 0,
        engine: Engine {
            name: "Brush".into(),
            version: "0.3.0".into(),
            sha256: sha,
            licence: "Apache-2.0".into(),
            backend: "vulkan".into(),
            device: "GPU".into(),
            driver: None,
        },
        profile: Profile { name: "balanced".into(), settings: Default::default() },
        seed: 1,
        measured: Measured::default(),
        outputs: vec![Output { file: "splat.ply".into(), artifact: file.artifact }],
        limitations: vec!["The scale is not known.".into()],
    };
    manifest.write(&dir.0).unwrap();
    manifest
}

fn run(s: &mut Session, id: &str, key: &str, path: &Path) -> crate::Result<Value> {
    s.execute(id, json!({ key: path }))
}

fn refusal(s: &mut Session, id: &str, key: &str, path: &Path) -> String {
    run(s, id, key, path).unwrap_err().to_string()
}

#[test]
fn a_dataset_is_checked_and_a_run_is_not_offered() {
    let (dir, mut s) = (Temp::new("estimate"), Session::default());
    dataset(&dir);
    let r = run(&mut s, "recon.estimate", "dataset", &dir.0).unwrap();
    assert_eq!((r["images"].as_u64(), r["cameras"].as_u64(), r["points"].as_u64()), (Some(2), Some(1), Some(1)));
    assert_eq!((r["imageBytes"].as_u64(), r["longestSide"].as_u64()), (Some(8), Some(64)));
    assert_eq!((r["seconds"].is_null(), r["runnable"].as_bool()), (true, Some(false)));
    assert_eq!(r["reason"], crate::recon::NOT_RUNNABLE);
    std::fs::remove_file(dir.0.join("images/b.png")).unwrap();
    assert!(refusal(&mut s, "recon.estimate", "dataset", &dir.0).contains("b.png"));
    assert!(refusal(&mut s, "recon.estimate", "dataset", Path::new("relative")).contains("full path"));
    let empty = Temp::new("estimate-empty");
    assert!(refusal(&mut s, "recon.estimate", "dataset", &empty.0).contains("no COLMAP dataset"));
}

#[test]
fn a_finished_result_is_added_once_and_can_be_undone() {
    let (dir, mut s) = (Temp::new("import"), Session::default());
    result(&dir);
    let r = run(&mut s, "recon.import", "dir", &dir.0).unwrap();
    assert_eq!((r["splats"].as_u64(), r["unit"].as_str(), r["filesPresent"].as_bool()), (Some(3), Some("unscaled"), Some(true)));
    assert_eq!(s.project.reconstructions.len(), 1);
    assert!(refusal(&mut s, "recon.import", "dir", &dir.0).contains("already"));
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.project.reconstructions.is_empty());
    s.execute("edit.redo", json!({})).unwrap();
    std::fs::remove_file(dir.0.join("splat.ply")).unwrap();
    let list = s.execute("recon.list", json!({})).unwrap();
    assert_eq!(list["reconstructions"][0]["filesPresent"], false);
    assert!(dir.0.join("recon-manifest.json").exists(), "nothing of the result is deleted");
}

#[test]
fn a_result_that_does_not_match_its_manifest_is_refused() {
    let (dir, mut s) = (Temp::new("damaged"), Session::default());
    result(&dir);
    let mut bytes = splat();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    dir.write("splat.ply", &bytes);
    assert!(refusal(&mut s, "recon.import", "dir", &dir.0).contains("SHA-256"));
    // a link out of the result folder
    let outside = Temp::new("damaged-outside");
    outside.write("splat.ply", &splat());
    std::fs::remove_file(dir.0.join("splat.ply")).unwrap();
    std::os::unix::fs::symlink(outside.0.join("splat.ply"), dir.0.join("splat.ply")).unwrap();
    assert!(refusal(&mut s, "recon.import", "dir", &dir.0).contains("inside the result folder"));
    dir.write("recon-manifest.json", b"{}");
    assert!(refusal(&mut s, "recon.import", "dir", &dir.0).contains("manifest"));
    assert!(s.project.reconstructions.is_empty());
}
