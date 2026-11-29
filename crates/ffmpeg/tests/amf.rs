//! AMD AMF hardware decoding through the FFmpeg backend (FFmpeg upgrade plan, part F2e-1).
//!
//! No CI machine and no reference machine has an AMD GPU with AMD's AMF runtime, so this checks
//! what must hold everywhere: when the AMF decoder is tried and cannot start, the source falls back
//! to FFmpeg's software decoder and its pictures are the same bytes as without the attempt; the
//! attempt is counted; Hardware decoding Off means no attempt. The real AMD test is listed in
//! docs/development/deferred-physical-tests.md.
//!
//! One test function only: the AMF switches are process-wide.

#![cfg(feature = "ffmpeg")]

use std::path::{Path, PathBuf};
use std::process::Command;

use cfa4_frame::PixelData;
use cfa4_media::FrameRequest;
use cfa4_time::{TICKS_PER_SECOND, Tick};

const FPS: i64 = 25;

/// An oracle-made clip of `codec` (8-bit 4:2:0), or `None` after a skip.
fn fixture(name: &str, args: &[&str]) -> Option<PathBuf> {
    let ff = cfa4_testkit::oracle::ffmpeg_or_skip("cfa4-ffmpeg AMF fixture")?;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cfa4-ffmpeg-amf");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(name);
    if path.exists() {
        return Some(path);
    }
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("bin");
    let tmp = dir.join(format!("{name}.{}.part.{ext}", std::process::id()));
    let source = format!("testsrc2=size=320x240:rate={FPS}:duration=1");
    let out = Command::new(&ff)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &source])
        .args(args)
        .args(["-pix_fmt", "yuv420p", "-an"])
        .arg(&tmp)
        .output()
        .ok()?;
    if !out.status.success() {
        cfa4_testkit::oracle::skip("cfa4-ffmpeg AMF fixture", &format!("{name}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        return None;
    }
    std::fs::rename(&tmp, &path).ok()?;
    Some(path)
}

/// The Y'CbCr planes of the frames at 0, 0.2 … 0.8 s.
fn frames(path: &Path) -> Vec<[Vec<u8>; 3]> {
    let src = cfa4_ffmpeg::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    (0..5)
        .map(|k| {
            let f = src.video_frame(FrameRequest::full(Tick(k * TICKS_PER_SECOND / 5))).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            match &f.data {
                PixelData::Yuv8 { planes, .. } => planes.clone().map(|p| p.as_ref().clone()),
                _ => panic!("{}: {}", path.display(), f.format_label()),
            }
        })
        .collect()
}

#[test]
fn a_failed_amf_attempt_gives_the_software_pictures() {
    match cfa4_ffmpeg::probe() {
        Ok(s) if s.refusal().is_none() => {}
        Ok(s) => return cfa4_testkit::oracle::skip("cfa4-ffmpeg", &s.refusal().unwrap_or_default()),
        Err(e) => return cfa4_testkit::oracle::skip("cfa4-ffmpeg", &e.to_string()),
    }
    let status = cfa4_ffmpeg::amf::status();
    if status.ready() {
        // a machine with AMD's AMF runtime: this test is about the fallback, the real check is manual
        return cfa4_testkit::oracle::skip("AMF fallback", "this machine can decode with AMF");
    }
    assert!(!status.summary().is_empty());
    let clips = [("h264.mp4", ["-c:v", "libx264"]), ("vp9.webm", ["-c:v", "libvpx-vp9"])];
    for (name, args) in clips {
        let Some(path) = fixture(name, &args) else { continue };
        cfa4_ffmpeg::amf::force_attempt(false);
        let software = frames(&path);

        cfa4_ffmpeg::amf::force_attempt(true);
        cfa4_codecs::hw::set_hardware_decoding(true);
        let before = cfa4_codecs::hw::hw_stats();
        let tried = frames(&path);
        let after = cfa4_codecs::hw::hw_stats();
        assert!(after.declined > before.declined, "{name}: the AMF attempt is counted");
        assert_eq!(after.sessions, before.sessions, "{name}: no AMF session without the runtime");
        assert!(tried == software, "{name}: the software pictures after a failed AMF attempt");

        cfa4_codecs::hw::set_hardware_decoding(false);
        let before = cfa4_codecs::hw::hw_stats();
        assert!(frames(&path) == software, "{name}");
        assert_eq!(cfa4_codecs::hw::hw_stats().declined, before.declined, "{name}: Hardware decoding Off: no AMF attempt");
        cfa4_codecs::hw::set_hardware_decoding(true);
        cfa4_ffmpeg::amf::force_attempt(false);
    }
}
