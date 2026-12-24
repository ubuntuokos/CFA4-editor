//! VVC-TEST-018 (CFA4-VVC-001): H.266 exports through the export queue (the engine's
//! `export.queue.*` commands, which the GUI, the CLI and MCP share): two jobs run one after the
//! other, both finish, and the FFmpeg oracle decodes the files. Without a `libvvenc` FFmpeg the
//! test reports SKIPPED (`CFA4_REQUIRE_VVC_ORACLE=1` turns that into a failure).

#![cfg(feature = "ffmpeg")]

use std::path::PathBuf;
use std::process::Command;

use cfa4_engine::Session;
use serde_json::{Value, json};

fn skip(reason: &str) {
    if std::env::var("CFA4_REQUIRE_VVC_ORACLE").is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
        panic!("{reason}, and CFA4_REQUIRE_VVC_ORACLE=1 forbids skipping");
    }
    eprintln!("SKIPPED: {reason}");
}

/// A missing ffmpeg CLI: both switches forbid skipping.
fn skip_cli(reason: &str) {
    for var in ["CFA4_REQUIRE_VVC_ORACLE", "CFA4_REQUIRE_ORACLES"] {
        if std::env::var(var).is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
            panic!("{reason}, and {var}=1 forbids skipping");
        }
    }
    eprintln!("SKIPPED: {reason}");
}

fn scratch(name: &str) -> PathBuf {
    let d = cfa4_testkit::workspace_root().join("target").join("export-tests").join(format!("vvc-queue-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap_or_else(|e| panic!("{e}"));
    d
}

fn items(s: &mut Session) -> Vec<Value> {
    s.execute("export.queue.list", json!({})).unwrap_or_else(|e| panic!("{e}"))["items"].as_array().cloned().unwrap_or_default()
}

#[test]
fn two_h266_exports_run_through_the_queue_and_decode() {
    // no usable FFmpeg: the availability check below skips the test
    let _ = cfa4_ffmpeg::register();
    if !cfa4_ffmpeg::vvc_export::available() {
        skip("no libvvenc in the linked FFmpeg");
        return;
    }
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap_or_else(|e| panic!("{e}"));
    let dir = scratch("two");
    let mut ids = Vec::new();
    for (name, speed) in [("a.mp4", "faster"), ("b.mp4", "fast")] {
        let path = dir.join(name);
        let added = s
            .execute(
                "export.queue.add",
                json!({"format": "vvc", "path": path.to_string_lossy(), "range": "custom", "startSeconds": 0, "endSeconds": 0.5, "settings": {"vvcSpeed": speed}}),
            )
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        ids.push(added["added"][0].as_u64().unwrap_or_default());
    }
    s.execute("export.queue.start", json!({"wait": true})).unwrap_or_else(|e| panic!("{e}"));
    for it in items(&mut s) {
        assert_eq!(it["status"], "done", "{it}");
    }
    assert_eq!(items(&mut s).len(), ids.len());

    let ffmpeg = std::env::var("CFA4_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let mut frame_counts = Vec::new();
    for name in ["a.mp4", "b.mp4"] {
        let path = dir.join(name);
        assert!(std::fs::metadata(&path).is_ok_and(|m| m.len() > 0), "{name} was written");
        let Ok(o) = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path).args(["-f", "null", "-"]).output() else {
            skip_cli("no ffmpeg CLI");
            return;
        };
        assert!(o.status.success() && o.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        // the file is H.266 and holds more than one picture
        let Ok(o) = Command::new(&ffmpeg).args(["-v", "info", "-progress", "pipe:1", "-i"]).arg(&path).args(["-f", "null", "-"]).output() else {
            skip_cli("no ffmpeg CLI");
            return;
        };
        assert!(String::from_utf8_lossy(&o.stderr).contains("Video: vvc"), "{name} is not H.266");
        let frames =
            String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.strip_prefix("frame=").and_then(|v| v.trim().parse::<u64>().ok())).max().unwrap_or(0);
        assert!(frames > 1, "{name} holds {frames} pictures");
        frame_counts.push(frames);
    }
    assert_eq!(frame_counts.first(), frame_counts.get(1), "both speeds export the same range");
    let _ = std::fs::remove_dir_all(&dir);
}
