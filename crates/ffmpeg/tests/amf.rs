//! AMD AMF hardware decoding through the FFmpeg backend (FFmpeg upgrade plan, part F2e-1).
//!
//! On a machine without a working AMF decoder (every CI machine and the reference machine), this
//! checks what must hold everywhere: when the AMF decoder is tried and cannot start, the source
//! falls back to FFmpeg's software decoder and its pictures are the same bytes as without the
//! attempt; the attempt is counted; Hardware decoding Off means no attempt. On an AMD GPU with
//! AMD's AMF runtime the same test checks the real thing: an AMF session per clip and the same
//! pictures as the software decoder (the deferred physical test in
//! docs/development/deferred-physical-tests.md runs it there).
//!
//! One test function only: the AMF switches are process-wide.

#![cfg(feature = "ffmpeg")]

use std::path::{Path, PathBuf};
use std::process::Command;

use cfa4_frame::PixelData;
use cfa4_media::FrameRequest;
use cfa4_time::{TICKS_PER_SECOND, Tick};

const FPS: i64 = 25;

/// The physical acceptance run on an AMD machine (`CFA4_AMF_ACCEPTANCE=1`, see
/// docs/development/deferred-physical-tests.md): every clip must be made and decoded by AMF.
fn acceptance() -> bool {
    std::env::var_os("CFA4_AMF_ACCEPTANCE").is_some_and(|v| v == "1")
}

/// An oracle-made clip of `codec` (8-bit 4:2:0), or `None` after a skip.
fn fixture(name: &str, args: &[&str]) -> Option<PathBuf> {
    let ff = cfa4_testkit::oracle::ffmpeg_or_skip("cfa4-ffmpeg AMF fixture")?;
    let dir = cfa4_testkit::fixtures_dir("ffmpeg/amf");
    let path = dir.join(name);
    if path.exists() {
        return Some(path);
    }
    if !cfa4_testkit::oracle::fixture_encoders_or_skip("cfa4-ffmpeg AMF fixture", &ff, args) {
        return None;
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
        .unwrap_or_else(|e| panic!("{name}: starting {}: {e}", ff.display()));
    // the encoder is there (checked above): a failed run is a test failure, not a skip
    assert!(out.status.success(), "{name}: ffmpeg failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    std::fs::rename(&tmp, &path).unwrap_or_else(|e| panic!("{name}: rename {} -> {}: {e}", tmp.display(), path.display()));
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
fn amf_pictures_equal_the_software_pictures() {
    match cfa4_ffmpeg::probe() {
        Ok(s) if s.refusal().is_none() => {}
        Ok(s) => {
            let why = s.refusal().unwrap_or_default();
            assert!(!acceptance(), "CFA4_AMF_ACCEPTANCE=1: the FFmpeg backend is not usable: {why}");
            return cfa4_testkit::oracle::skip("cfa4-ffmpeg", &why);
        }
        Err(e) => {
            assert!(!acceptance(), "CFA4_AMF_ACCEPTANCE=1: the FFmpeg backend is not usable: {e}");
            return cfa4_testkit::oracle::skip("cfa4-ffmpeg", &e.to_string());
        }
    }
    let status = cfa4_ffmpeg::amf::status();
    assert!(!status.summary().is_empty());
    eprintln!("{}", status.summary());
    let clips = [("h264.mp4", "h264_amf", ["-c:v", "libx264"]), ("vp9.webm", "vp9_amf", ["-c:v", "libvpx-vp9"])];
    for (name, decoder, args) in clips {
        let Some(path) = fixture(name, &args) else {
            assert!(!acceptance(), "{name}: CFA4_AMF_ACCEPTANCE=1 needs this clip (an ffmpeg with {} via CFA4_FFMPEG)", args[1]);
            continue;
        };
        // the reference: FFmpeg's software decoder (Hardware decoding Off: no AMF attempt)
        cfa4_ffmpeg::amf::force_attempt(false);
        cfa4_codecs::hw::set_hardware_decoding(false);
        let before = cfa4_codecs::hw::hw_stats();
        let software = frames(&path);
        let after = cfa4_codecs::hw::hw_stats();
        assert_eq!((after.declined, after.sessions), (before.declined, before.sessions), "{name}: Hardware decoding Off: no AMF attempt");

        // with Hardware decoding Auto, the attempt forced: independent of the user's routing table
        cfa4_codecs::hw::set_hardware_decoding(true);
        cfa4_ffmpeg::amf::force_attempt(true);
        let before = cfa4_codecs::hw::hw_stats();
        let tried = frames(&path);
        let after = cfa4_codecs::hw::hw_stats();
        assert!(tried == software, "{name}: the same pictures with and without the AMF attempt");
        let opened = after.sessions > before.sessions;
        assert!(opened || !acceptance(), "{name}: CFA4_AMF_ACCEPTANCE=1: {decoder} did not start ({})", status.summary());
        if opened {
            // this clip's AMF decoder started (an AMD machine): its pictures were counted
            assert!(after.frames > before.frames, "{name}: AMF pictures are counted");
            assert_eq!(after.fallbacks, before.fallbacks, "{name}: the AMF decoder made every picture (no fallback to software)");
        } else {
            assert!(after.declined > before.declined, "{name}: the AMF attempt is counted");
            assert!(!status.ready() || !status.decoders.contains(&decoder), "{name}: AMF is ready but {decoder} did not start");
        }
        cfa4_ffmpeg::amf::force_attempt(false);
    }
}
