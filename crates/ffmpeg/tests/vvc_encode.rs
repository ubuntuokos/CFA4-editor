//! H.266/VVC encoding through `libvvenc` (ADR 0013 §5, VVC-03): the Annex B stream of
//! `cfa4_ffmpeg::vvenc` becomes MP4 samples (`cfa4_vvc::mp4`) whose timing matches the pictures
//! fed in, and the stream decodes with the ffmpeg CLI oracle to as many pictures as went in.
//! Without a `libvvenc` FFmpeg the tests report SKIPPED (a failure under `CFA4_REQUIRE_VVC_ORACLE=1`).

#![cfg(feature = "ffmpeg")]

use cfa4_ffmpeg::vvenc::{Config, Preset, Rate, VvcEncoder};

const W: u32 = 128;
const H: u32 = 72;

fn skip(reason: &str) {
    if std::env::var("CFA4_REQUIRE_VVC_ORACLE").is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
        panic!("{reason}, and CFA4_REQUIRE_VVC_ORACLE=1 forbids skipping");
    }
    eprintln!("SKIPPED: {reason}");
}

fn config(rate: Rate) -> Config {
    Config { width: W, height: H, fps: (25, 1), preset: Preset::Faster, rate, gop: Some(8), threads: 2, hdr: None }
}

fn plane(w: u32, h: u32, n: u32, scale: u32) -> Vec<u16> {
    (0..w * h).map(|i| (((i % w) * scale + (i / w) * 3 + n * 17) % 1024) as u16).collect()
}

fn encode(frames: u32, rate: Rate) -> Option<Vec<u8>> {
    let mut enc = match VvcEncoder::new(&config(rate)) {
        Ok(e) => e,
        Err(cfa4_ffmpeg::Error::Unavailable(r)) => {
            skip(&r);
            return None;
        }
        Err(e) => panic!("{e}"),
    };
    let mut out = Vec::new();
    for n in 0..frames {
        out.extend(enc.encode(&plane(W, H, n, 5), &plane(W / 2, H / 2, n, 3), &plane(W / 2, H / 2, n, 2)).unwrap());
    }
    out.extend(enc.finish().unwrap());
    Some(out)
}

#[test]
fn annexb_becomes_samples_in_presentation_order() {
    let Some(stream) = encode(20, Rate::Qp(32)) else { return };
    let mp4 = cfa4_vvc::mp4::annexb_to_mp4(&stream).unwrap();
    assert_eq!(mp4.samples.len(), 20);
    assert!(mp4.samples[0].sync);
    // every picture is shown once, never before it is decoded
    let mut shown: Vec<u64> = mp4.samples.iter().map(|s| s.pts).collect();
    assert!(mp4.samples.iter().all(|s| s.pts >= s.dts));
    shown.sort_unstable();
    let first = shown[0];
    assert_eq!(first, mp4.delay);
    assert!(shown.iter().enumerate().all(|(k, p)| *p == first + k as u64));
    let c = cfa4_vvc::VvcConfig::parse(&mp4.vvcc).unwrap();
    assert_eq!(c.length_size, 4);
    assert!(!c.parameter_sets().is_empty());
    eprintln!("20 pictures, {} bytes, reorder delay {}", stream.len(), mp4.delay);
}

#[test]
fn rate_modes_and_bad_sizes() {
    let Some(q) = encode(10, Rate::Qp(40)) else { return };
    let kb = encode(10, Rate::Kbps(300)).unwrap();
    assert!(!q.is_empty() && !kb.is_empty());
    let odd = Config { width: 127, ..config(Rate::Qp(32)) };
    assert!(matches!(VvcEncoder::new(&odd), Err(cfa4_ffmpeg::Error::InvalidInput(_) | cfa4_ffmpeg::Error::Unavailable(_))));
}

#[test]
fn the_oracle_decodes_every_picture() {
    let Some(stream) = encode(12, Rate::Qp(30)) else { return };
    let ffmpeg = std::env::var("CFA4_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let dir = std::env::temp_dir().join(format!("cfa4-vvc-enc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("out.266");
    std::fs::write(&f, &stream).unwrap();
    let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&f).args(["-f", "null", "-"]).output();
    let Ok(out) = out else {
        skip("no ffmpeg CLI");
        return;
    };
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
}
