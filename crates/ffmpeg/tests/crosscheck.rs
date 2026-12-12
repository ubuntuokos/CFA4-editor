//! FFmpeg as Media QC's second opinion (plan `MEDIA-QC-FFMPEG-KERESZTELLENORZES`, X2), against the
//! FFmpeg this test binary links (`--features ffmpeg`). Fixtures are made by the ffmpeg CLI oracle
//! (`cfa4_testkit::oracle`) into Cargo's temporary directory; a machine without the oracle skips
//! with a message (`CFA4_REQUIRE_ORACLES=1` turns skips into failures).

#![cfg(feature = "ffmpeg")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use cfa4_media::reader::FileReader;
use cfa4_qc::expect::Rate;
use cfa4_qc::{CheckResult, Expectation, Options, QcProfile, QcReport, Status};

/// The backend's on/off switch is global to the process: the tests take turns.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

const FPS: i64 = 25;
const IDS: [&str; 4] = ["crosscheck.streams", "crosscheck.duration", "crosscheck.frameCount", "crosscheck.loudness"];

fn usable_ffmpeg() -> bool {
    match cfa4_ffmpeg::register() {
        Ok(_) => true,
        Err(e) => {
            cfa4_testkit::oracle::skip("cfa4-ffmpeg crosscheck", &e.to_string());
            false
        }
    }
}

/// An MP4 made by the oracle (H.264 + AAC), or `None` after a skip.
fn fixture(name: &str) -> Option<PathBuf> {
    fixture_with(name, &["-c:v", "libx264", "-pix_fmt", "yuv420p"])
}

/// The same fixture with the given video encoder arguments.
fn fixture_with(name: &str, video: &[&str]) -> Option<PathBuf> {
    if !usable_ffmpeg() {
        return None;
    }
    let ff = cfa4_testkit::oracle::ffmpeg_or_skip("cfa4-ffmpeg crosscheck fixture")?;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cfa4-ffmpeg-crosscheck");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(name);
    let out = Command::new(&ff)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size=320x180:rate={FPS}:duration=2"))
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=2:sample_rate=48000"])
        .args(video)
        .args(["-c:a", "aac", "-shortest"])
        .arg(&path)
        .output()
        .ok()?;
    if !out.status.success() || !path.exists() {
        cfa4_testkit::oracle::skip("cfa4-ffmpeg crosscheck fixture", &format!("{name}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        return None;
    }
    Some(path)
}

fn qc(path: &Path) -> QcReport {
    let profile = QcProfile::builtin("delivery-web").unwrap_or_else(|e| panic!("{e}"));
    let plan = Expectation { video: Some(true), frame_rate: Some(Rate { num: FPS, den: 1 }), ..Expectation::default() };
    let reader = std::sync::Arc::new(FileReader::open(path).unwrap_or_else(|e| panic!("{e}")));
    cfa4_qc::check(&path.to_string_lossy(), reader, &profile, &plan, Options::default(), &AtomicBool::new(false)).unwrap_or_else(|e| panic!("{e}"))
}

fn get<'a>(r: &'a QcReport, id: &str) -> &'a CheckResult {
    r.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no result for {id}"))
}

#[test]
fn ffmpeg_agrees_with_the_own_reading_of_an_mp4_and_a_mov() {
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for name in ["agree.mp4", "agree.mov"] {
        let Some(path) = fixture(name) else { return };
        let r = qc(&path);
        for id in IDS {
            let c = get(&r, id);
            assert!(matches!(c.status, Status::Pass | Status::Warn), "{name} {id}: {c:?}");
        }
        assert_eq!(get(&r, "crosscheck.streams").status, Status::Pass, "{name}");
        assert_eq!(get(&r, "crosscheck.frameCount").status, Status::Pass, "{name}");
        let version = r.tools.ffmpeg.clone().unwrap_or_default();
        assert!(version.starts_with("9."), "{name}: the report names the FFmpeg that read the file: {version:?}");
    }
}

#[test]
fn a_switched_off_ffmpeg_is_not_run_never_pass() {
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(path) = fixture("off.mp4") else { return };
    cfa4_ffmpeg::set_enabled(false);
    let r = qc(&path);
    cfa4_ffmpeg::set_enabled(true);
    for id in IDS {
        assert_eq!(get(&r, id).status, Status::NotRun, "{id}");
    }
    assert!(r.tools.ffmpeg.is_none());
}

#[test]
fn a_cut_off_file_shows_the_difference_between_the_two_readings() {
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(path) = fixture("cut.mp4") else { return };
    // a container whose last bytes are gone: the two engines recover different amounts
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{e}"));
    let cut = path.with_file_name("cut-short.mp4");
    std::fs::write(&cut, &bytes[..bytes.len() * 3 / 4]).unwrap_or_else(|e| panic!("{e}"));
    let r = qc(&cut);
    let statuses: Vec<_> = IDS.iter().map(|id| get(&r, id).status).collect();
    assert!(statuses.iter().any(|s| *s != Status::Pass), "a damaged file must not pass the cross-check unnoticed: {statuses:?}");
}

/// MPEG-2 video in an MP4 (`mp4v`, `esds` object type 0x61): CFA4's own reader names it, so the
/// stream comparison agrees (it once read `unknown` and `crosscheck.streams` failed).
#[test]
fn mpeg2_video_in_an_mp4_is_named_by_the_own_reader_and_agrees() {
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(path) = fixture_with("mpeg2.mp4", &["-c:v", "mpeg2video", "-g", "10"]) else { return };
    let r = qc(&path);
    for id in IDS {
        let c = get(&r, id);
        assert!(matches!(c.status, Status::Pass | Status::Warn), "mpeg2.mp4 {id}: {c:?}");
    }
}
