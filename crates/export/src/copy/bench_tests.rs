//! SCE-001 P7c.2: the Stream Copy throughput benchmark. `#[ignore]`d, so no gate runs it; start it
//! with `cargo xtask sce-bench`. It is a regression baseline, not a gate: it never asserts a speed,
//! only that every copy it times is bit-exact (or, for MPEG-TS, passes its own validation).
//!
//! Each case copies a 60 s 1280x720 file made by ffmpeg (H.264 + AAC, or AV1 + Opus) five times and
//! reports the median wall time and the throughput in MB/s of the source. The A/V drift is not
//! measured here: a Strict copy is validated by the copy code itself (every sample's bytes, key
//! flag and time to 1 ms), and the drift of a cut that re-encodes is part of the open Smart Cut part.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use crate::Progress;

const RUNS: usize = 5;
const SECONDS: &str = "60";

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-sce-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn make(ffmpeg: &Path, out: &Path, video: &[&str], audio: &[&str]) -> bool {
    let all: Vec<&str> = video.iter().chain(audio).copied().collect();
    if !cfa4_testkit::fixture_encoders_or_skip("Stream Copy benchmark", ffmpeg, &all) {
        return false;
    }
    let st = Command::new(ffmpeg)
        .args([
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-t",
            SECONDS,
        ])
        .args(["-map", "0:v"])
        .args(video)
        .args(["-pix_fmt", "yuv420p", "-map", "1:a"])
        .args(audio)
        .arg(out)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success(), "ffmpeg failed for {}", out.display());
    true
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Times `runs` copies; returns the case as JSON.
fn case(name: &str, src: &Path, out: &Path, container: CopyContainer, compatible: bool) -> Value {
    let size = std::fs::metadata(src).unwrap().len();
    let mut secs = Vec::new();
    let mut result = String::new();
    for _ in 0..RUNS {
        let _ = std::fs::remove_file(out);
        let mut req = StrictCopyRequest::new(src, out, container);
        req.overwrite = Overwrite::Replace;
        let t = Instant::now();
        let r = if compatible { stream_copy_compatible(&req, &Progress::default()) } else { stream_copy_strict(&req, &Progress::default()) };
        secs.push(t.elapsed().as_secs_f64());
        let r = r.unwrap_or_else(|e| panic!("{name}: {e}"));
        result = r.validation.result.clone();
        assert!(compatible || result == "PAYLOAD_BIT_EXACT: PASS", "{name}: {result}");
    }
    let m = median(secs.clone());
    json!({
        "case": name,
        "mode": if compatible { "compatible" } else { "strict" },
        "sourceBytes": size,
        "runs": RUNS,
        "medianSeconds": m,
        "minSeconds": secs.iter().copied().fold(f64::INFINITY, f64::min),
        "megabytesPerSecond": (size as f64 / 1e6) / m.max(1e-9),
        "validation": result,
    })
}

fn lscpu() -> String {
    Command::new("lscpu")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| l.starts_with("Model name") || l.starts_with("CPU(s):") || l.starts_with("Thread(s)"))
                .collect::<Vec<_>>()
                .join("; ")
        })
        .unwrap_or_default()
}

#[test]
#[ignore = "benchmark: run with `cargo xtask sce-bench`"]
fn stream_copy_throughput() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Stream Copy benchmark") else { return };
    let d = dir();
    let mut cases = Vec::new();
    let mut not_run = Vec::new();
    let (mp4, mkv) = (d.join("src.mp4"), d.join("src.mkv"));
    let h264: &[&str] = &["-c:v", "libx264", "-preset", "ultrafast", "-crf", "20", "-g", "50"];
    let aac: &[&str] = &["-c:a", "aac", "-b:a", "128k"];
    if make(&ffmpeg, &mp4, h264, aac) && make(&ffmpeg, &mkv, h264, aac) {
        cases.push(case("h264_aac_mp4_to_mp4", &mp4, &d.join("o.mp4"), CopyContainer::Mp4, false));
        cases.push(case("h264_aac_mp4_to_mkv", &mp4, &d.join("o.mkv"), CopyContainer::Matroska, false));
        cases.push(case("h264_aac_mkv_to_mkv", &mkv, &d.join("o2.mkv"), CopyContainer::Matroska, false));
        cases.push(case("h264_aac_mp4_to_ts_compatible", &mp4, &d.join("o.ts"), CopyContainer::MpegTs, true));
    } else {
        not_run.push(json!({"case": "h264_aac", "reason": "no libx264 or aac encoder in the fixture ffmpeg"}));
    }
    let av1 = ["libsvtav1", "libaom-av1"].into_iter().find(|e| cfa4_testkit::ffmpeg_has_encoder(&ffmpeg, e));
    let webm = d.join("src.webm");
    let av1_args: Vec<&str> = match av1 {
        Some("libsvtav1") => vec!["-c:v", "libsvtav1", "-preset", "12", "-g", "50"],
        Some(_) => vec!["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "50"],
        None => vec![],
    };
    if av1.is_some() && make(&ffmpeg, &webm, &av1_args, &["-c:a", "libopus", "-b:a", "96k"]) {
        cases.push(case("av1_opus_webm_to_webm", &webm, &d.join("o.webm"), CopyContainer::WebM, false));
    } else {
        not_run.push(json!({"case": "av1_opus_webm_to_webm", "reason": "no AV1 or Opus encoder in the fixture ffmpeg"}));
    }
    not_run.push(json!({
        "case": "smart_cut_and_smart_render",
        "reason": "SMART_CUT_REENCODE_NOT_MEASURED: the copied/re-encoded ratio, the time saving and the drift of a cut that re-encodes need the engine's boundary re-encode on a real file; the plan (P7c.2) lists them, a decision on how to measure them is open",
    }));
    let report = json!({
        "plan": "CFA4-SCE-001 P7c.2",
        "environment": {
            "referenceMachine": false,
            "note": "measured wherever the command ran; the owner's reference machine (docs/development/reference-machine.md) is a separate run",
            "cpu": lscpu(),
            "ffmpegFixtureSeconds": SECONDS,
        },
        "cases": cases,
        "notRun": not_run,
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    println!("{text}");
    if let Ok(path) = std::env::var("CFA4_SCE_BENCH_OUT") {
        std::fs::write(path, text).unwrap();
    }
    let _ = std::fs::remove_dir_all(&d);
}
