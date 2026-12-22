//! `cfa4-cli ff` (FF-2, docs/cli-ff.md): an ffmpeg-style command line runs on the engine, and its refusals
//! have the documented exit codes (0 ok, 1 run error, 2 usage error). The input is generated with ffmpeg
//! into `target/fixtures/cli/ff` (never committed); without ffmpeg the tests skip
//! (`CFA4_REQUIRE_ORACLES=1` makes that a failure). ffmpeg and ffprobe are test oracles only.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// 2 s of 160x120 `testsrc2` at 25 fps with a 440 Hz tone, H.264 + AAC in MP4.
fn input(ffmpeg: &Path) -> Option<PathBuf> {
    let out = cfa4_testkit::fixtures_dir("cli/ff").join("in_h264_aac.mp4");
    cfa4_testkit::fixtures::generate(&out, |tmp| {
        Command::new(ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=160x120:rate=25:duration=2"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=2"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", "-f", "mp4"])
            .arg(tmp)
            .status()
            .is_ok_and(|s| s.success())
    })
}

fn ff(args: &[&str]) -> Output {
    let data = std::env::temp_dir().join(format!("cfa4-ff-test-{}", std::process::id()));
    Command::new(env!("CARGO_BIN_EXE_cfa4-cli")).arg("--data-dir").arg(&data).arg("ff").args(args).output().expect("spawn cfa4-cli ff")
}

fn probe(ffprobe: &Path, f: &Path) -> Value {
    let o = Command::new(ffprobe).args(["-v", "error", "-show_streams", "-show_format", "-of", "json"]).arg(f).output().unwrap();
    serde_json::from_slice(&o.stdout).unwrap_or(Value::Null)
}

fn out_dir(name: &str) -> PathBuf {
    let d = cfa4_testkit::fixtures_dir("cli/ff").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn transcodes_to_h264_mp4_at_the_asked_size() {
    let (ffmpeg, ffprobe) = cfa4_testkit::require_oracles!();
    let Some(inp) = input(&ffmpeg) else { return };
    let dir = out_dir("run1");
    let out = dir.join("out.mp4");
    let o = ff(&["-i", inp.to_str().unwrap(), "-c:v", "libx264", "-s", "320x240", "-an", "-y", out.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&o.stderr));
    let j = probe(&ffprobe, &out);
    let streams = j["streams"].as_array().cloned().unwrap_or_default();
    let v: Vec<&Value> = streams.iter().filter(|s| s["codec_type"] == "video").collect();
    assert_eq!(v.len(), 1, "{j}");
    assert_eq!((v[0]["codec_name"].as_str(), v[0]["width"].as_u64(), v[0]["height"].as_u64()), (Some("h264"), Some(320), Some(240)), "{j}");
    assert!(streams.iter().all(|s| s["codec_type"] != "audio"), "-an left an audio stream: {j}");
}

#[test]
fn an_existing_output_needs_y_and_a_missing_input_is_a_run_error() {
    let (ffmpeg, _) = cfa4_testkit::require_oracles!();
    let Some(inp) = input(&ffmpeg) else { return };
    let dir = out_dir("run2");
    let out = dir.join("out.mp4");
    std::fs::write(&out, b"keep me").unwrap();
    let o = ff(&["-i", inp.to_str().unwrap(), out.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read(&out).unwrap(), b"keep me", "an existing output was overwritten without -y");
    let o = ff(&["-i", dir.join("missing.mp4").to_str().unwrap(), dir.join("x.mp4").to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn usage_errors_exit_2_and_never_touch_the_output() {
    let dir = out_dir("run3");
    let out = dir.join("out.mp4");
    for args in [
        vec!["-i", "in.mp4", "-filter_complex", "x", out.to_str().unwrap()],
        vec!["-i", "in.mp4", "-c", "copy", out.to_str().unwrap()],
        vec!["-i", "in.mp4", "-ss", "-1", out.to_str().unwrap()],
        vec!["out.mp4"],
    ] {
        let o = ff(&args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    assert!(!out.exists());
}
