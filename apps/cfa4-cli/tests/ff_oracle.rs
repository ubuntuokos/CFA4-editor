//! `cfa4-cli ff` against ffmpeg (FF-3, docs/cli-ff.md, CFA4-FF-CLI-001): the same command line runs with
//! ffmpeg and with `cfa4-cli ff`, and the outputs agree where the plan says they must: codec, frame size,
//! frame count and duration by ffprobe, and the picture by the mean SSIM of `cfa4-metrics` (the threshold
//! is fixed here, per codec). The input is generated into `target/fixtures/cli/ff-oracle` (never
//! committed); without ffmpeg the tests skip (`CFA4_REQUIRE_ORACLES=1` makes that a failure).
//! ffmpeg and ffprobe are test oracles only; the CLI never calls them.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const W: usize = 160;
const H: usize = 120;
/// Lowest mean SSIM (luma) accepted between the ffmpeg output and the CFA4 output, both lossy H.264
/// from the same source at the same size: two encoders differ, the picture must not.
const SSIM_H264_MIN: f64 = 0.90;

fn input(ffmpeg: &Path) -> Option<PathBuf> {
    let out = cfa4_testkit::fixtures_dir("cli/ff-oracle").join("in_h264.mp4");
    cfa4_testkit::fixtures::generate(&out, |tmp| {
        Command::new(ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=160x120:rate=25:duration=2"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-f", "mp4"])
            .arg(tmp)
            .status()
            .is_ok_and(|s| s.success())
    })
}

fn work_dir(name: &str) -> PathBuf {
    let d = cfa4_testkit::fixtures_dir("cli/ff-oracle").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Facts {
    codec: String,
    size: (u64, u64),
    frames: u64,
    duration: f64,
}

fn probe(ffprobe: &Path, f: &Path) -> Facts {
    let o = Command::new(ffprobe)
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=codec_name,width,height,nb_read_frames:format=duration", "-of", "json"])
        .arg(f)
        .output()
        .unwrap();
    let j: Value = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
    let s = &j["streams"][0];
    Facts {
        codec: s["codec_name"].as_str().unwrap_or("").to_string(),
        size: (s["width"].as_u64().unwrap_or(0), s["height"].as_u64().unwrap_or(0)),
        frames: s["nb_read_frames"].as_str().and_then(|n| n.parse().ok()).unwrap_or(0),
        duration: j["format"]["duration"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0),
    }
}

/// All frames of `f` as 8-bit luma, decoded by ffmpeg (the oracle decodes both files, so only the encoders differ).
fn luma_frames(ffmpeg: &Path, f: &Path) -> Vec<Vec<u8>> {
    let o = Command::new(ffmpeg).args(["-v", "error", "-i"]).arg(f).args(["-f", "rawvideo", "-pix_fmt", "gray", "-"]).output().unwrap();
    o.stdout.chunks_exact(W * H).map(<[u8]>::to_vec).collect()
}

fn ffmpeg_ref(ffmpeg: &Path, inp: &Path, out: &Path, extra: &[&str]) -> bool {
    Command::new(ffmpeg).args(["-v", "error", "-y", "-i"]).arg(inp).args(extra).arg(out).status().is_ok_and(|s| s.success())
}

fn cfa4_ff(inp: &Path, out: &Path, extra: &[&str]) -> std::process::Output {
    let data = std::env::temp_dir().join(format!("cfa4-ff-oracle-{}", std::process::id()));
    Command::new(env!("CARGO_BIN_EXE_cfa4-cli"))
        .arg("--data-dir")
        .arg(&data)
        .arg("ff")
        .arg("-i")
        .arg(inp)
        .args(extra)
        .arg("-y")
        .arg(out)
        .output()
        .expect("spawn cfa4-cli ff")
}

fn mean_ssim(a: &[Vec<u8>], b: &[Vec<u8>]) -> f64 {
    let n = a.len().min(b.len());
    let total: f64 = a.iter().zip(b).take(n).map(|(x, y)| cfa4_metrics::ssim_u8(x, y, W, H).unwrap_or(0.0)).sum();
    if n == 0 { 0.0 } else { total / n as f64 }
}

#[test]
fn h264_transcode_matches_ffmpeg() {
    let (ffmpeg, ffprobe) = cfa4_testkit::require_oracles!();
    let Some(inp) = input(&ffmpeg) else { return };
    let dir = work_dir("h264");
    let (reference, ours) = (dir.join("ffmpeg.mp4"), dir.join("cfa4.mp4"));
    assert!(ffmpeg_ref(&ffmpeg, &inp, &reference, &["-c:v", "libx264", "-crf", "20", "-an"]), "ffmpeg reference failed");
    let o = cfa4_ff(&inp, &ours, &["-c:v", "libx264", "-crf", "20", "-an"]);
    assert_eq!(o.status.code(), Some(0), "cfa4-cli ff: {}", String::from_utf8_lossy(&o.stderr));

    let (a, b) = (probe(&ffprobe, &reference), probe(&ffprobe, &ours));
    assert_eq!((a.codec.as_str(), b.codec.as_str()), ("h264", "h264"));
    assert_eq!(a.size, b.size, "frame size");
    assert_eq!(a.frames, b.frames, "frame count");
    assert!((a.duration - b.duration).abs() < 0.05, "duration {} vs {}", a.duration, b.duration);

    let (fa, fb) = (luma_frames(&ffmpeg, &reference), luma_frames(&ffmpeg, &ours));
    assert_eq!(fa.len(), fb.len(), "decoded frame count");
    let ssim = mean_ssim(&fa, &fb);
    assert!(ssim >= SSIM_H264_MIN, "mean SSIM {ssim:.4} < {SSIM_H264_MIN}");
}

#[test]
fn scale_matches_ffmpeg() {
    let (ffmpeg, ffprobe) = cfa4_testkit::require_oracles!();
    let Some(inp) = input(&ffmpeg) else { return };
    let dir = work_dir("scale");
    let (reference, ours) = (dir.join("ffmpeg.mp4"), dir.join("cfa4.mp4"));
    assert!(ffmpeg_ref(&ffmpeg, &inp, &reference, &["-c:v", "libx264", "-s", "320x240", "-an"]), "ffmpeg reference failed");
    let o = cfa4_ff(&inp, &ours, &["-c:v", "libx264", "-s", "320x240", "-an"]);
    assert_eq!(o.status.code(), Some(0), "cfa4-cli ff: {}", String::from_utf8_lossy(&o.stderr));
    let (a, b) = (probe(&ffprobe, &reference), probe(&ffprobe, &ours));
    assert_eq!((a.size, b.size), ((320, 240), (320, 240)));
    assert_eq!(a.frames, b.frames, "frame count");
}

#[test]
fn trim_matches_ffmpeg_within_a_frame() {
    let (ffmpeg, ffprobe) = cfa4_testkit::require_oracles!();
    let Some(inp) = input(&ffmpeg) else { return };
    let dir = work_dir("trim");
    let (reference, ours) = (dir.join("ffmpeg.mp4"), dir.join("cfa4.mp4"));
    let trim = ["-c:v", "libx264", "-ss", "0.4", "-t", "1", "-an"];
    assert!(ffmpeg_ref(&ffmpeg, &inp, &reference, &trim), "ffmpeg reference failed");
    let o = cfa4_ff(&inp, &ours, &trim);
    assert_eq!(o.status.code(), Some(0), "cfa4-cli ff: {}", String::from_utf8_lossy(&o.stderr));
    let (a, b) = (probe(&ffprobe, &reference), probe(&ffprobe, &ours));
    // the plan allows a documented difference in how -ss rounds to a frame (docs/cli-ff.md): one frame
    assert!(a.frames.abs_diff(b.frames) <= 1, "frames {} vs {}", a.frames, b.frames);
    assert!((a.duration - b.duration).abs() <= 0.05, "duration {} vs {}", a.duration, b.duration);
}
