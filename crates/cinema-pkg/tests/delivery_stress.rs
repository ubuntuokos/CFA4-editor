//! Delivery under stress (plan ch.8 item 8, CC-8c): a full disk and two deliveries to one target.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use cfa4_cinema_pkg::delivery::{self, INCOMPLETE};

fn scratch(tag: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("delivery-stress-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn package(root: &Path, megabytes: usize) -> PathBuf {
    let pkg = root.join("Demo_TST-1_F_EN-XX_INT-TL_51_2K_NULL_20261212_NUL_SMPTE_OV");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("ASSETMAP.xml"), b"<AssetMap/>").unwrap();
    for i in 0..megabytes {
        fs::write(pkg.join(format!("track{i}.mxf")), vec![i as u8 + 1; 1 << 20]).unwrap();
    }
    pkg
}

/// A tmpfs of `size`, or `None` where this process may not mount one (the test then does not run).
struct Tmpfs(PathBuf);

impl Tmpfs {
    fn mount(dir: &Path, size: &str) -> Option<Tmpfs> {
        let ok = Command::new("mount").args(["-t", "tmpfs", "-o", &format!("size={size}"), "tmpfs"]).arg(dir).status().is_ok_and(|s| s.success());
        ok.then(|| Tmpfs(dir.to_path_buf()))
    }

    fn resize(&self, size: &str) {
        assert!(Command::new("mount").args(["-o", &format!("remount,size={size}"), "tmpfs"]).arg(&self.0).status().unwrap().success());
    }
}

impl Drop for Tmpfs {
    fn drop(&mut self) {
        let _ = Command::new("umount").arg(&self.0).status();
    }
}

#[test]
fn a_full_disk_is_an_error_not_a_finished_package_and_delivery_resumes() {
    let root = scratch("space");
    let drive = root.join("drive");
    fs::create_dir_all(&drive).unwrap();
    let Some(fs_) = Tmpfs::mount(&drive, "3m") else {
        eprintln!("skipped: cannot mount a tmpfs here (needs root)");
        fs::remove_dir_all(&root).unwrap();
        return;
    };
    let pkg = package(&root.join("src"), 6);
    let name = pkg.file_name().unwrap().to_string_lossy().into_owned();
    let e = delivery::deliver(&pkg, &drive).expect_err("6 MiB do not fit in 3 MiB");
    assert!(!e.to_string().is_empty());
    assert!(!drive.join(&name).exists(), "a failed delivery never looks finished");
    assert!(drive.join(format!("{name}{INCOMPLETE}")).is_dir(), "it stays marked incomplete");
    // Make room: the same call resumes and ends bit-identical.
    fs_.resize("16m");
    let report = delivery::deliver(&pkg, &drive).expect("resumes once there is room");
    assert!(report.resumed > 0 || report.files > 0);
    assert!(drive.join(&name).is_dir() && !drive.join(format!("{name}{INCOMPLETE}")).exists());
    assert!(delivery::verify(&report.package, &report.manifest).unwrap().is_empty(), "bit identical after the resume");
    drop(fs_);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn two_deliveries_to_one_target_never_leave_a_damaged_package() {
    let root = scratch("race");
    let pkg = package(&root.join("src"), 8);
    let target = root.join("drive");
    fs::create_dir_all(&target).unwrap();
    let name = pkg.file_name().unwrap().to_string_lossy().into_owned();
    let results: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..2).map(|_| s.spawn(|| delivery::deliver(&pkg, &target))).collect();
        hs.into_iter().map(|h| h.join().expect("no panic")).collect()
    });
    let final_dir = target.join(&name);
    let manifest = target.join(format!("{name}.sha256"));
    if final_dir.exists() {
        // Whatever the outcome of each call, a finished package must be exactly the source.
        assert!(delivery::verify(&final_dir, &manifest).unwrap().is_empty(), "{results:?}");
        assert!(results.iter().any(|r| r.is_ok()), "{results:?}");
    } else {
        assert!(target.join(format!("{name}{INCOMPLETE}")).exists() || results.iter().all(|r| r.is_err()), "{results:?}");
    }
    // A third, sequential call completes (or reports that it is already delivered) and the result is valid.
    let _ = delivery::deliver(&pkg, &target);
    assert!(delivery::verify(&final_dir, &manifest).unwrap().is_empty());
    fs::remove_dir_all(&root).unwrap();
}
