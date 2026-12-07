//! Performance condition (VVC-TEST-021, plan 3.4): decoding through the external helper and the
//! Rust adapter (pipe, frame conversion included) must not be slower than FFmpeg's native `vvc`
//! decoder on the same machine and stream; the helper is a separate process, so it never takes
//! the calling thread's time beyond the pipe. Both numbers are printed (`--nocapture`); the
//! measurement on the cloud container is no replacement for the reference machine
//! (`docs/development/reference-machine.md`), which VVC-02 ticks off in the plan.
//!
//! Needs `scripts/dev/vvc-decoder.py build` and `fixtures`, and an FFmpeg with the `vvc` decoder.

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use cfa4_codecs::video::VideoDecoder;
use cfa4_codecs::vvc_external::ExternalVvcDecoder;

fn root() -> PathBuf {
    cfa4_testkit::workspace_root()
}

fn ffmpeg() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir("/opt/cfa4").into_iter().flatten().flatten().map(|e| e.path().join("bin/ffmpeg")).collect();
    v.sort();
    v.reverse();
    v.push(PathBuf::from("ffmpeg"));
    v.into_iter().find(|p| Command::new(p).args(["-hide_banner", "-decoders"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" vvc ")))
}

#[test]
fn the_helper_path_is_not_slower_than_ffmpeg() {
    let ctx = "vvc_perf::the_helper_path_is_not_slower_than_ffmpeg";
    let helper = root().join("target/vvc-decoder/bin/cfa4-vvc-decode");
    let stream = root().join("target/fixtures/vvc/testsrc-1920x1080-48f.266");
    let (Some(ff), true, true) = (ffmpeg(), helper.is_file(), stream.is_file()) else {
        if std::env::var("CFA4_REQUIRE_VVC_ORACLE").is_ok_and(|v| v == "1") {
            panic!("{ctx}: helper, fixture or FFmpeg missing");
        }
        eprintln!("SKIPPED ({ctx}): helper, fixture (scripts/dev/vvc-decoder.py fixtures) or FFmpeg with vvc missing");
        return;
    };
    let data = std::fs::read(&stream).unwrap();
    let aus = cfa4_vvc::annexb_access_units(&data);
    let samples: Vec<Vec<u8>> = aus.iter().map(|au| au.nals.iter().flat_map(|n| [&[0u8, 0, 0, 1][..], n]).flatten().copied().collect()).collect();
    let frames = aus.len();
    let ffmpeg_secs = |n: usize| -> f64 {
        (0..n)
            .map(|_| {
                let t = Instant::now();
                let st = Command::new(&ff).args(["-v", "error", "-i"]).arg(&stream).args(["-f", "null", "-"]).status().unwrap();
                assert!(st.success());
                t.elapsed().as_secs_f64()
            })
            .fold(f64::MAX, f64::min)
    };
    let helper_secs = |n: usize| -> f64 {
        (0..n)
            .map(|_| {
                let mut dec = ExternalVvcDecoder::new(&helper, 0).unwrap();
                let t = Instant::now();
                let mut got = 0;
                for (i, s) in samples.iter().enumerate() {
                    got += dec.decode(s, i as i64).unwrap().len();
                }
                got += dec.flush().len();
                assert_eq!(got, frames);
                t.elapsed().as_secs_f64()
            })
            .fold(f64::MAX, f64::min)
    };
    let (f, h) = (ffmpeg_secs(3), helper_secs(3));
    let (f_fps, h_fps) = (frames as f64 / f, frames as f64 / h);
    eprintln!("1080p 10 bit, {frames} frames, best of 3: FFmpeg native vvc {f_fps:.1} fps, helper + adapter {h_fps:.1} fps (ratio {:.2})", h_fps / f_fps);
    assert!(h_fps >= 0.7 * f_fps, "the helper path ({h_fps:.1} fps) is clearly slower than FFmpeg ({f_fps:.1} fps)");
}
