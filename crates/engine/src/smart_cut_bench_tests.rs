//! SCE-001 P7c.2b: the Smart Cut measurement on a real file. `#[ignore]`d, so no gate runs it;
//! `cargo xtask sce-bench` starts it next to the Stream Copy benchmark and merges the result into
//! the same JSON (`smartCut`). A regression baseline, not a gate: it asserts no speed, only that
//! every cut it times is verified by the engine (`verified: true`).
//!
//! Fixture: 60 s, 1280x720, 25 fps, H.264 (GOP 50) + AAC, made by ffmpeg. Three frame-accurate
//! cuts: on GOP boundaries (nothing is re-encoded), in the middle of a GOP at both ends (boundary
//! re-encode), and shorter than one GOP (only re-encoded pictures). Per cut: the copied and
//! re-encoded frame counts from `export.plan`, the median wall time of `export.start`, the
//! engine's own audio sync error from its read-back (`audio.verified[].syncErrorNs`) and the
//! difference between the video samples written and the frames asked for. The time saving is an
//! estimate and says so: the time to re-encode every frame of the cut at the re-encode rate
//! measured on the third cut, against the measured time.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use serde_json::{Value, json};

use crate::smart_cut_tests::frame;

const RUNS: usize = 3;

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-sce-bench-cut-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn make(ffmpeg: &Path, out: &Path) -> bool {
    if !cfa4_testkit::fixture_encoders_or_skip("Smart Cut benchmark", ffmpeg, &["-c:v", "libx264", "-c:a", "aac"]) {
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
            "60",
        ])
        .args([
            "-map",
            "0:v",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "20",
            "-x264-params",
            "keyint=50:min-keyint=50:scenecut=0",
            "-pix_fmt",
            "yuv420p",
        ])
        .args(["-map", "1:a", "-c:a", "aac", "-b:a", "128k"])
        .arg(out)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success(), "ffmpeg failed");
    true
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// One cut: the plan's counts, the median time of `RUNS` verified runs and the read-back numbers.
fn cut(name: &str, dir: &Path, path: &Path, from: i64, to: i64) -> Value {
    let (mut s, items, _) = crate::media_test_util::session_with(&[path]);
    let item = items[0].0;
    let range = json!({"item": item, "in": frame(from), "out": frame(to), "mode": "frame-accurate"});
    let plan = s.execute("export.plan", range.clone()).unwrap();
    let copied = plan["summary"]["copiedFrames"].as_u64().unwrap();
    let reencoded = plan["summary"]["reencodedFrames"].as_u64().unwrap();
    let mut secs = Vec::new();
    let mut last = Value::Null;
    for i in 0..RUNS {
        let out = dir.join(format!("{name}-{i}.mp4"));
        let mut p = range.clone();
        p["output"] = json!(out.to_string_lossy());
        p["confirm"] = json!(true);
        let t = Instant::now();
        let r = s.execute("export.start", p).unwrap_or_else(|e| panic!("{name}: {e}"));
        secs.push(t.elapsed().as_secs_f64());
        assert_eq!(r["verified"], true, "{name}: {r}");
        last = r;
    }
    let drift_ns = last["audio"]["verified"].as_array().map(|a| a.iter().filter_map(|t| t["syncErrorNs"].as_i64()).map(i64::abs).max().unwrap_or(0));
    let written = last["report"]["samples"].as_u64().unwrap_or(0);
    json!({
        "cut": name,
        "framesAsked": to - from,
        "copiedFrames": copied,
        "reencodedFrames": reencoded,
        "copiedPercent": 100.0 * copied as f64 / ((copied + reencoded).max(1)) as f64,
        "runs": RUNS,
        "medianSeconds": median(secs),
        "audioSyncErrorNs": drift_ns,
        "videoSamplesWritten": written,
        "videoFrameDifference": written as i64 - (to - from),
        "verified": true,
    })
}

#[test]
#[ignore = "benchmark: run with `cargo xtask sce-bench`"]
fn smart_cut_measurement() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Smart Cut benchmark") else { return };
    let d = dir();
    let src = d.join("src.mp4");
    if !make(&ffmpeg, &src) {
        return;
    }
    let mut cuts =
        vec![cut("on_gop_boundaries", &d, &src, 50, 250), cut("mid_gop_both_ends", &d, &src, 75, 275), cut("shorter_than_one_gop", &d, &src, 60, 90)];
    // re-encode rate from the cut that only re-encodes: frames per second
    let rate = {
        let c = &cuts[2];
        c["reencodedFrames"].as_u64().unwrap_or(0) as f64 / c["medianSeconds"].as_f64().unwrap_or(f64::INFINITY).max(1e-9)
    };
    for c in &mut cuts {
        let asked = c["framesAsked"].as_i64().unwrap_or(0) as f64;
        let full = asked / rate.max(1e-9);
        let t = c["medianSeconds"].as_f64().unwrap_or(0.0);
        c["estimatedFullReencodeSeconds"] = json!(full);
        c["estimatedTimeSaving"] = json!(1.0 - t / full.max(1e-9));
        c["estimated"] = json!(true);
    }
    let report = json!({
        "fixture": "60 s 1280x720 25 fps H.264 (GOP 50) + AAC, ffmpeg",
        "mode": "frame-accurate",
        "reencodeFramesPerSecond": rate,
        "estimateNote": "estimatedFullReencodeSeconds and estimatedTimeSaving are computed from the re-encode rate measured on shorter_than_one_gop; they are estimates, not measurements",
        "cuts": cuts,
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    println!("{text}");
    if let Ok(path) = std::env::var("CFA4_SCE_BENCH_SMARTCUT_OUT") {
        std::fs::write(path, text).unwrap();
    }
    let _ = std::fs::remove_dir_all(&d);
}
