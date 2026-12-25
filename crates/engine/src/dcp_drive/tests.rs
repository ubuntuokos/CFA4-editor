//! `dcp.drive.scan` on small folder trees (ISDCF Doc 3).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::Session;

fn scratch(name: &str) -> PathBuf {
    let d = cfa4_testkit::workspace_root().join("target").join("export-tests").join(format!("dcp-drive-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
    d
}

fn put(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    let dir = p.parent().unwrap();
    std::fs::create_dir_all(dir).unwrap();
    if dir != root {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
}

const MAP: &str = "<AssetMap><Path>video.mxf</Path></AssetMap>";

#[test]
fn a_mixed_drive_is_found_and_clean() {
    let root = scratch("mixed");
    put(&root, "Smpte/ASSETMAP.xml", MAP);
    put(&root, "Interop/ASSETMAP", MAP);
    put(&root, "lost+found/ASSETMAP", MAP);
    let mut s = Session::default();
    let r = s.execute("dcp.drive.scan", json!({"root": root.to_string_lossy()})).unwrap();
    let v = r;
    assert_eq!(v["schema"], "cfa4-dcp-drive/1");
    assert_eq!(v["maps"], json!([{"dir": "Interop", "kind": "interop"}, {"dir": "Smpte", "kind": "smpte"}]));
    assert_eq!((v["ok"].as_bool(), v["findings"].as_array().map(Vec::len)), (Some(true), Some(0)), "{v}");
    assert!(v["device"].is_null());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn problems_are_listed_and_bad_input_is_refused() {
    let root = scratch("problems");
    put(&root, "Movie/video.mxf", "x");
    let mut s = Session::default();
    let v = s.execute("dcp.drive.scan", json!({"root": root.to_string_lossy()})).unwrap();
    assert_eq!(v["ok"], false);
    assert!(v["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().starts_with("DRIVE.NOMAP")), "{v}");
    assert!(s.execute("dcp.drive.scan", json!({})).is_err());
    assert!(s.execute("dcp.drive.scan", json!({"root": root.join("nope").to_string_lossy()})).is_err());
    assert!(s.execute("dcp.drive.scan", json!({"root": root.to_string_lossy(), "image": root.join("nope.img").to_string_lossy()})).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_disk_image_without_partition_table_is_checked_too() {
    let root = scratch("image");
    put(&root, "ASSETMAP.xml", MAP);
    let img = root.join("..").join(format!("dcp-drive-image-{}.img", std::process::id()));
    std::fs::write(&img, vec![0u8; 4096]).unwrap();
    let mut s = Session::default();
    let v = s.execute("dcp.drive.scan", json!({"root": root.to_string_lossy(), "image": img.to_string_lossy()})).unwrap();
    assert_eq!(v["device"]["table"], "none");
    assert!(v["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().starts_with("DRIVE.TABLE")), "{v}");
    assert_eq!(v["device"]["formatCommands"][2], "mkfs -t ext3 -I 128 -m 0 /dev/sdX1");
    let _ = std::fs::remove_file(&img);
    let _ = std::fs::remove_dir_all(&root);
}
