//! H.266/VVC through the FFmpeg backend (ADR 0013, VVC-02): the tail of the decoding chain.
//! VVdeC in the `cfa4-restricted-extras` package is the first decoder; when it is not there (or
//! refuses a file) FFmpeg's native `vvc` decoder takes the file through the engine's fallback, and
//! its pictures equal the ffmpeg CLI oracle's decoding bit for bit.
//!
//! Fixtures come from `scripts/dev/vvc-decoder.py fixtures` (`target/fixtures/vvc`, made with
//! VVenC); without them, or without an FFmpeg that decodes VVC, the tests report SKIPPED (a
//! failure under `CFA4_REQUIRE_VVC_ORACLE=1`).

#![cfg(feature = "ffmpeg")]

use std::path::PathBuf;
use std::process::Command;

use cfa4_frame::PixelData;
use cfa4_media::{FrameRequest, MediaError};
use cfa4_time::{TICKS_PER_SECOND, Tick};

/// ffmpeg's frame rate for a raw Annex B stream without timing information.
const FPS: i64 = 25;

fn skip(ctx: &str, reason: &str) {
    if std::env::var("CFA4_REQUIRE_VVC_ORACLE").is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
        panic!("{ctx}: {reason}, and CFA4_REQUIRE_VVC_ORACLE=1 forbids skipping");
    }
    eprintln!("SKIPPED ({ctx}): {reason}");
}

/// The fixture and an oracle that decodes VVC, or `None` after a skip.
fn setup(ctx: &str, name: &str) -> Option<(PathBuf, PathBuf)> {
    let path = cfa4_testkit::workspace_root().join("target/fixtures/vvc").join(name);
    if !path.is_file() {
        skip(ctx, &format!("{name} is missing (scripts/dev/vvc-decoder.py fixtures)"));
        return None;
    }
    let Some(ff) = cfa4_testkit::oracle::ffmpeg() else {
        skip(ctx, "no ffmpeg oracle");
        return None;
    };
    let decodes_vvc =
        Command::new(&ff).args(["-hide_banner", "-decoders"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.contains(" vvc ")));
    if !decodes_vvc {
        skip(ctx, "the ffmpeg oracle has no vvc decoder");
        return None;
    }
    match cfa4_ffmpeg::probe() {
        Ok(s) if s.refusal().is_none() => Some((path, ff)),
        Ok(s) => {
            skip(ctx, &s.refusal().unwrap_or_default());
            None
        }
        Err(e) => {
            skip(ctx, &e.to_string());
            None
        }
    }
}

fn bytes_of(data: &PixelData) -> Vec<u8> {
    match data {
        PixelData::Yuv8 { planes, .. } => planes.iter().flat_map(|p| p.iter().copied()).collect(),
        PixelData::Yuv16 { planes, .. } => planes.iter().flat_map(|p| p.iter().flat_map(|s| s.to_le_bytes())).collect(),
        _ => Vec::new(),
    }
}

fn frame_time(n: i64) -> Tick {
    Tick(n * TICKS_PER_SECOND / FPS + TICKS_PER_SECOND / FPS / 2)
}

fn oracle_frame(ff: &std::path::Path, path: &std::path::Path, n: i64, pix_fmt: &str) -> Vec<u8> {
    let out = Command::new(ff)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-vf",
            &format!("select=eq(n\\,{n})"),
            "-fps_mode",
            "passthrough",
            "-frames:v",
            "1",
            "-pix_fmt",
            pix_fmt,
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .unwrap_or_else(|e| panic!("ffmpeg: {e}"));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

#[test]
fn the_backend_decodes_vvc_like_the_oracle() {
    let ctx = "vvc_fallback::the_backend_decodes_vvc_like_the_oracle";
    for (name, pix_fmt) in [("testsrc-330x202-24f-ip8.266", "yuv420p10le"), ("testsrc-330x202-24f-8bit.266", "yuv420p")] {
        let Some((path, ff)) = setup(ctx, name) else { return };
        let src = cfa4_ffmpeg::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(src.info().has_video(), "{name}: no video");
        // random order: forward, backward, the first and the last pictures
        for n in [10, 3, 4, 5, 20, 0, 23, 12] {
            let f = src.video_frame(FrameRequest::full(frame_time(n))).unwrap_or_else(|e| panic!("{name} frame {n}: {e}"));
            let theirs = oracle_frame(&ff, &path, n, pix_fmt);
            assert!(bytes_of(&f.data) == theirs, "{name}: frame {n} differs from the oracle");
        }
    }
}

#[test]
fn a_vvc_file_nothing_else_decodes_opens_through_the_fallback() {
    let ctx = "vvc_fallback::a_vvc_file_nothing_else_decodes_opens_through_the_fallback";
    let Some((path, _ff)) = setup(ctx, "testsrc-330x202-24f-ip8.266") else { return };
    cfa4_ffmpeg::register().unwrap_or_else(|e| panic!("{e}"));
    // the built-in answer when the VVdeC decoder is not installed
    let native = Err(MediaError::Unsupported("clip.266: H.266/VVC video (Annex B) is recognised, but its decoder is not installed".into()));
    let opened = cfa4_media::open_with_fallback(&path, native).unwrap_or_else(|e| panic!("{e}"));
    assert!(opened.info().has_video());
    assert!(cfa4_media::opened_by_fallback(&path));
    opened.video_frame(FrameRequest::full(frame_time(2))).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn the_raw_vvc_extensions_are_importable() {
    for ext in ["266", "vvc", "h266"] {
        assert!(cfa4_media::VIDEO_EXTENSIONS.contains(&ext), "{ext}");
    }
}
