//! Oracle test against FFmpeg's HDR Vivid reader (`ffprobe -show_frames`): an HEVC stream from `ffmpeg` (libx265) gets
//! our SEI NAL unit before its first picture, and FFmpeg must read back the same values. The test skips (and says
//! so) when `ffmpeg` / `ffprobe` or libx265 are missing: `CFA4_FFMPEG` / `CFA4_FFPROBE` name other binaries.

use cfa4_bitstream::annexb_nals;
use cfa4_hdrvivid::embed::{SeiCodec, dynamic_sei_nal};
use cfa4_hdrvivid::*;
use std::process::Command;

fn tool(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.to_string())
}

fn base_stream(dir: &std::path::Path) -> Option<Vec<u8>> {
    let out = dir.join("base.hevc");
    let st = Command::new(tool("CFA4_FFMPEG", "ffmpeg"))
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=128x72:rate=5",
            "-frames:v",
            "1",
            "-c:v",
            "libx265",
            "-x265-params",
            "log-level=none",
            "-f",
            "hevc",
        ])
        .arg(&out)
        .status()
        .ok()?;
    if !st.success() {
        return None;
    }
    std::fs::read(out).ok()
}

fn with_sei(stream: &[u8], sei: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut done = false;
    for n in annexb_nals(stream) {
        let t = n.first().map_or(0, |b| (b >> 1) & 0x3F);
        if t < 32 && !done {
            out.extend([0, 0, 0, 1]);
            out.extend(sei);
            done = true;
        }
        out.extend([0, 0, 1]);
        out.extend(n);
    }
    out
}

fn frac(v: &serde_json::Value) -> Option<(u32, u32)> {
    let (a, b) = v.as_str()?.split_once('/')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn metadata() -> Dynamic {
    Dynamic {
        system_start_code: 1,
        body: Some(Body {
            minimum_maxrgb_pq: 12,
            average_maxrgb_pq: 1234,
            variance_maxrgb_pq: 456,
            maximum_maxrgb_pq: 4000,
            tone_mapping: Some(vec![
                ToneParams {
                    targeted_system_display_maximum_luminance_pq: 2080,
                    base: Some(BaseParams { m_p: 9000, m_m: 24, m_a: 700, m_b: 100, m_n: 10, k1: 1, k2: 1, k3: 1, delta_mode: 2, delta: 64 }),
                    splines: Some(vec![Spline { th_mode: 0, th_mb: Some(0b1010_0110), th: 1500, th_delta1: 200, th_delta2: 300, strength: 128 }]),
                },
                ToneParams { targeted_system_display_maximum_luminance_pq: 3079, base: None, splines: None },
            ]),
            color_saturation_gains: Some(vec![128, 100, 7]),
        }),
    }
}

#[test]
fn ffprobe_reads_what_we_write() {
    let dir = std::env::temp_dir().join(format!("cfa4-hdrvivid-oracle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let Some(base) = base_stream(&dir) else {
        eprintln!("SKIPPED: ffmpeg with libx265 not available (deferred physical test, R1.15)");
        return;
    };
    let md = metadata();
    let sei = dynamic_sei_nal(SeiCodec::Hevc, &T35Payload { terminal_provide_code: 4, terminal_provide_oriented_code: 5, metadata: md.clone() }).unwrap();
    let file = dir.join("vivid.hevc");
    std::fs::write(&file, with_sei(&base, &sei)).unwrap();
    let out = Command::new(tool("CFA4_FFPROBE", "ffprobe")).args(["-v", "error", "-show_frames", "-of", "json"]).arg(&file).output().unwrap();
    assert!(out.status.success(), "ffprobe failed");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let side = json["frames"][0]["side_data_list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["side_data_type"].as_str().is_some_and(|t| t.contains("Vivid")))
        .expect("FFmpeg found no HDR Vivid side data");
    let b = md.body.as_ref().unwrap();
    assert_eq!(side["system_start_code"], 1);
    assert_eq!(frac(&side["minimum_maxrgb"]), Some((u32::from(b.minimum_maxrgb_pq), 4095)));
    assert_eq!(frac(&side["average_maxrgb"]), Some((u32::from(b.average_maxrgb_pq), 4095)));
    assert_eq!(frac(&side["variance_maxrgb"]), Some((u32::from(b.variance_maxrgb_pq), 4095)));
    assert_eq!(frac(&side["maximum_maxrgb"]), Some((u32::from(b.maximum_maxrgb_pq), 4095)));
    assert_eq!(side["tone_mapping_mode_flag"], 1);
    assert_eq!(side["color_saturation_mapping_flag"], 1);
    assert_eq!(side["tone_mapping_param_num"], 2);
    assert_eq!(side["color_saturation_num"], 3);
    // ffprobe prints one value per array field (the last set / gain).
    assert_eq!(frac(&side["targeted_system_display_maximum_luminance"]), Some((3079, 4095)));
    assert_eq!(frac(&side["color_saturation_gain"]), Some((7, 128)));
    let _ = std::fs::remove_dir_all(&dir);
}
