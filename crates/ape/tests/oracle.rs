//! Bit-exactness against ffmpeg's Monkey's Audio decoder on real `.ape` files. ffmpeg has no
//! APE encoder, so the fixtures are samples from FFmpeg's sample archive
//! (<https://samples.ffmpeg.org/>, FATE: `A-codecs/lossless/luckynight.ape`,
//! `monkeyaudio/sh3.ape`, `ffmpeg-bugs/trac/ticket1662/test.ape`), looked up under
//! `target/fixtures/fate/ape/` (or `$APE_SAMPLES`); the samples are never committed. Without
//! them (or without ffmpeg) the test skips unless `CFA4_REQUIRE_ORACLES=1`. Damaged files never
//! panic.

use std::path::PathBuf;
use std::process::Command;

use cfa4_testkit::{fixtures, oracle};

fn dir() -> PathBuf {
    std::env::var_os("APE_SAMPLES").map(PathBuf::from).unwrap_or_else(|| fixtures::fixtures_root().join("fate").join("ape"))
}

fn samples() -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir()) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ape")).collect();
    v.sort();
    v
}

#[test]
fn samples_match_ffmpeg() {
    let Some(ffmpeg) = oracle::ffmpeg() else {
        oracle::skip("ape oracle", "ffmpeg not found");
        return;
    };
    let files = samples();
    if files.is_empty() {
        oracle::skip("ape oracle", "no samples in target/fixtures/fate/ape");
        return;
    }
    let mut compared = 0;
    for file in files {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let data = std::fs::read(&file).expect("read sample");
        let Ok(dec) = cfa4_ape::decode_file(&data) else {
            // a sample ffmpeg cannot play either (a damaged file) must fail here too
            let st = Command::new(&ffmpeg).args(["-v", "quiet", "-i"]).arg(&file).args(["-f", "null", "-"]).status();
            assert!(!st.is_ok_and(|s| s.success()), "{name}: ffmpeg decodes it, we do not");
            continue;
        };
        let (p, planes) = (dec.params, dec.planes);
        assert_eq!(dec.crc_failures, 0, "{name}: frame CRC mismatches");
        let out = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&file).args(["-f", "s32le", "-c:a", "pcm_s32le", "-"]).output().expect("run ffmpeg");
        assert!(out.status.success(), "{name}: ffmpeg failed");
        let want: Vec<i32> = out.stdout.chunks_exact(4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let ch = usize::from(p.channels);
        let n = planes[0].len();
        // ffmpeg's s32 output is left-justified
        let shift = 32 - u32::from(p.bits);
        assert_eq!(want.len(), n * ch, "{name}: length");
        for i in 0..n {
            for (c, plane) in planes.iter().enumerate() {
                let got = plane[i] << shift;
                assert!(got == want[i * ch + c], "{name}: sample {i} channel {c}: ours {got}, ffmpeg {}", want[i * ch + c]);
            }
        }
        compared += 1;
        eprintln!("{name}: {n} blocks, version {}, level {}, {} bits: bit-exact", p.version, p.compression_level, p.bits);
    }
    assert!(compared > 0, "no sample was compared");
}

#[test]
fn damaged_files_never_panic() {
    let files = samples();
    let Some(file) = files.first() else { return };
    let mut src = std::fs::read(file).expect("read sample");
    src.truncate(400_000);
    let mut seed = 0x7A7A_0001u32;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for round in 0..200 {
        let mut d = src.clone();
        match round % 3 {
            0 => {
                let at = rnd() as usize % d.len();
                d[at] ^= 1 << (rnd() % 8);
            }
            1 => d.truncate(rnd() as usize % d.len()),
            _ => {
                let start = rnd() as usize % d.len();
                for b in d.iter_mut().skip(start).take(1 + rnd() as usize % 200) {
                    *b = rnd() as u8;
                }
            }
        }
        let _ = cfa4_ape::decode_file(&d);
    }
}
