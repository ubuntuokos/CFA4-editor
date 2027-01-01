//! F3-9 (CFA4-RENDER-INTEGRATION-PLAN-001): fault injection on the wired path. A numbered-stills
//! export with the render graph flag (`CFA4_RENDER_GRAPH=1`) is killed with SIGKILL in the middle
//! and started again: it must continue from its checkpoint, skip the finished frames, and end with
//! exactly the files an uninterrupted export without the flag gives. The flag reaches the export
//! through a child process, so no test has to change its own environment.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::*;

const CHILD_DIR: &str = "CFA4_F3_WIRED_CHILD_DIR";

fn settings(dir: &Path) -> ExportSettings {
    ExportSettings {
        format: Format::PngSequence,
        path: dir.join("shot.png").to_string_lossy().into_owned(),
        // big enough that a kill lands in the middle
        frame_size: Some((1920, 1080)),
        ..Default::default()
    }
}

fn run_export(dir: &Path) -> Result<Report> {
    let (p, seq, m) = crate::tests::project();
    export(&p, seq, &settings(dir), &m, &Progress::default())
}

/// The export the parent starts as a child process (with the flag in its environment). A normal
/// test run (variable unset) does nothing here.
#[test]
fn wired_stills_child_export() {
    let Ok(dir) = std::env::var(CHILD_DIR) else { return };
    let _ = run_export(Path::new(&dir));
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "png")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn child(dir: &Path) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "f3_wired_fault_tests::wired_stills_child_export", "--test-threads=1", "--nocapture"])
        .env(CHILD_DIR, dir)
        .env("CFA4_RENDER_GRAPH", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_killed_stills_export_resumes_and_ends_with_the_same_files() {
    let base = std::env::temp_dir().join(format!("cfa4-f3-wired-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let reference = base.join("ref");
    std::fs::create_dir_all(&reference).unwrap();
    run_export(&reference).unwrap();
    let want = files(&reference);
    let n = want.len() as u64;
    assert!(n >= 12, "the test project has only {n} frames");

    let mut resumed_after_kill = false;
    for attempt in 0..25 {
        let dir = base.join(format!("run{attempt}"));
        std::fs::create_dir_all(&dir).unwrap();
        let ckpt = PathBuf::from(format!("{}.cfa4ckpt", settings(&dir).path));
        let mut c = child(&dir);
        // kill as soon as a checkpoint exists, i.e. in the middle of the export
        let t = Instant::now();
        while !ckpt.exists() && t.elapsed() < Duration::from_secs(60) && c.try_wait().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let _ = c.kill(); // SIGKILL on Linux
        c.wait().unwrap();
        let done = cfa4_render::checkpoint::load(&ckpt).ok().flatten().map(|cp| cp.frames_done);
        let Some(done) = done.filter(|&d| d > 0 && d < n) else { continue };
        // the kill landed in the middle: the finished frames are on disk now
        let before: Vec<_> = files(&dir).into_iter().take(done as usize).map(|p| (std::fs::metadata(&p).unwrap().modified().unwrap(), p)).collect();
        assert!(before.len() as u64 == done, "{done} frames are finished but only {} files exist", before.len());
        // start again: it continues, it does not begin anew
        let mut c2 = child(&dir);
        assert!(c2.wait().unwrap().success());
        for (mtime, p) in &before {
            assert_eq!(std::fs::metadata(p).unwrap().modified().unwrap(), *mtime, "{} was rendered again after the restart", p.display());
        }
        let got = files(&dir);
        assert_eq!(got.len(), want.len(), "the resumed export has another number of files");
        for (a, b) in got.iter().zip(&want) {
            assert_eq!(std::fs::read(a).unwrap(), std::fs::read(b).unwrap(), "{} differs from the uninterrupted export", a.display());
        }
        assert!(!ckpt.exists(), "the checkpoint is not removed after a finished export");
        resumed_after_kill = true;
        break;
    }
    let _ = std::fs::remove_dir_all(&base);
    assert!(resumed_after_kill, "no kill landed in the middle of an export in 25 attempts; the test is not exercising the resume");
}
