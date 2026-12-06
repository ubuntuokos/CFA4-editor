//! The MS MPEG-4 v3 decoder against ffmpeg (the external oracle): ffmpeg's own `msmpeg4`
//! encoder makes the streams (generated into `target/fixtures/msmpeg4-oracle/`, never committed),
//! ffmpeg decodes them for the reference. Tests skip without ffmpeg.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The `NNdc` / `NNdb` video chunks of an AVI, in order (empty ones are dropped).
fn video_chunks(file: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 12;
    while i + 8 <= file.len() {
        let size = u32::from_le_bytes(file[i + 4..i + 8].try_into().unwrap()) as usize;
        if &file[i..i + 4] == b"LIST" {
            i += 12;
            continue;
        }
        if file[i..i + 2].iter().all(u8::is_ascii_digit) && matches!(&file[i + 2..i + 4], b"dc" | b"db") && size > 0 && i + 8 + size <= file.len() {
            out.push(file[i + 8..i + 8 + size].to_vec());
        }
        i += 8 + size + (size & 1);
    }
    out
}

fn dir() -> PathBuf {
    let d = cfa4_testkit::fixtures::fixtures_root().join("msmpeg4-oracle");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Encode `source` (a lavfi graph) at `size` with ffmpeg's msmpeg4v3 encoder.
fn encode(ff: &Path, name: &str, source: &str, size: (u32, u32), extra: &[&str]) -> Option<PathBuf> {
    let out = dir().join(format!("{name}.avi"));
    let ok = Command::new(ff)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("{source}=s={}x{}:r=25:d=3", size.0, size.1))
        .args(["-c:v", "msmpeg4", "-pix_fmt", "yuv420p", "-threads", "1"])
        .args(extra)
        .arg(&out)
        .status()
        .ok()?
        .success();
    ok.then_some(out)
}

fn ffmpeg_raw(ff: &Path, file: &Path, extra: &[&str]) -> Vec<u8> {
    Command::new(ff)
        .args(["-v", "error", "-threads", "1"])
        .args(extra)
        .arg("-i")
        .arg(file)
        .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
        .output()
        .expect("run ffmpeg")
        .stdout
}

fn check(name: &str, source: &str, size: (u32, u32), extra: &[&str]) {
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("msmpeg4 oracle") else { return };
    let Some(path) = encode(&ff, name, source, size, extra) else {
        eprintln!("ffmpeg could not encode {name}, skipping");
        return;
    };
    let file = std::fs::read(&path).unwrap();
    let mut dec = cfa4_msmpeg4::Decoder::new(size.0, size.1).unwrap();
    let mut ours = Vec::new();
    let (mut frames, mut keys) = (0, 0);
    for (n, c) in video_chunks(&file).iter().enumerate() {
        let p = dec.decode(c).unwrap_or_else(|e| panic!("{name} chunk {n}: {e}"));
        assert_eq!(cfa4_msmpeg4::is_key_frame(c), Some(p.key));
        keys += usize::from(p.key);
        frames += 1;
        ours.extend(p.planes.iter().flatten().copied());
    }
    // `-flags +bitexact` selects the exact C no-rounding half-pel functions (the x86 ones are off
    // by one when the left pixel is 0)
    let theirs = ffmpeg_raw(&ff, &path, &["-flags", "+bitexact"]);
    eprintln!("{name}: {frames} frames ({keys} key), {} bytes (ffmpeg {})", ours.len(), theirs.len());
    assert!(frames >= 50, "only {frames} frames");
    assert_eq!(theirs.len(), ours.len(), "length");
    if theirs != ours {
        let fsize = (size.0 * size.1 + 2 * size.0.div_ceil(2) * size.1.div_ceil(2)) as usize;
        let bad = theirs.iter().zip(&ours).position(|(a, b)| a != b).unwrap();
        panic!("{name}: differs from ffmpeg, first at frame {} offset {}", bad / fsize, bad % fsize);
    }
}

#[test]
fn testsrc_matches_ffmpeg() {
    check("testsrc", "testsrc2", (176, 144), &["-g", "12", "-q:v", "5"]);
}

#[test]
fn mandelbrot_odd_size_matches_ffmpeg() {
    check("mandel", "mandelbrot", (200, 120), &["-g", "25", "-q:v", "3"]);
}

#[test]
fn life_high_motion_matches_ffmpeg() {
    check("life", "life", (160, 128), &["-g", "10", "-b:v", "900k"]);
}

#[test]
fn low_quality_matches_ffmpeg() {
    check("lowq", "testsrc2", (96, 80), &["-g", "30", "-q:v", "20"]);
}

#[test]
fn rgbtest_matches_ffmpeg() {
    check("rgbtest", "rgbtestsrc", (320, 240), &["-g", "50", "-q:v", "8"]);
}

#[test]
fn damaged_frames_never_panic() {
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("msmpeg4 damage") else { return };
    let Some(path) = encode(&ff, "damage", "testsrc2", (176, 144), &["-g", "12", "-q:v", "5"]) else { return };
    let chunks = video_chunks(&std::fs::read(path).unwrap());
    let mut x = 0x1234_5678u64;
    let mut rnd = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 16) as usize % n.max(1)
    };
    for c in chunks.iter().filter(|c| c.len() > 40).take(8) {
        for _ in 0..100 {
            let mut bad = c.clone();
            if rnd(2) == 0 {
                bad.truncate(rnd(bad.len()));
            } else {
                for _ in 0..4 {
                    let i = rnd(bad.len());
                    bad[i] = rnd(256) as u8;
                }
            }
            let mut dec = cfa4_msmpeg4::Decoder::new(176, 144).unwrap();
            let _ = dec.decode(&chunks[0]);
            let _ = dec.decode(&bad);
            let _ = dec.decode(c);
        }
    }
}

/// Real DIV3 files of the FFmpeg sample archive (local only, in `target/fixtures/fate/msmpeg4/`;
/// see the README): the first `frames` pictures against ffmpeg.
fn real(name: &str, size: (u32, u32), frames: usize) {
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("msmpeg4 real samples") else { return };
    let path = cfa4_testkit::fixtures::fixtures_root().join("fate").join("msmpeg4").join(name);
    if !path.exists() {
        eprintln!("no sample {name}, skipping");
        return;
    }
    // remux the first pictures (video only) so both sides read the same chunks in the same order
    let path = {
        let out = dir().join(format!("real-{name}"));
        let ok = Command::new(&ff)
            .args(["-v", "error", "-y", "-i"])
            .arg(&path)
            .args(["-an", "-c:v", "copy", "-frames:v", &frames.to_string()])
            .arg(&out)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            eprintln!("could not remux {name}, skipping");
            return;
        }
        out
    };
    let file = std::fs::read(&path).unwrap();
    let mut dec = cfa4_msmpeg4::Decoder::new(size.0, size.1).unwrap();
    let mut ours = Vec::new();
    let (mut n, mut errors) = (0, 0);
    for c in video_chunks(&file) {
        if n == frames {
            break;
        }
        match dec.decode(&c) {
            Ok(p) => ours.extend(p.planes.iter().flatten().copied()),
            Err(e) => {
                eprintln!("{name} picture {n}: {e}");
                errors += 1;
            }
        }
        n += 1;
    }
    let out = Command::new(&ff)
        .args(["-v", "error", "-threads", "1", "-flags", "+bitexact", "-i"])
        .arg(&path)
        .args(["-fps_mode", "passthrough", "-frames:v", &frames.to_string(), "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
        .output()
        .expect("run ffmpeg")
        .stdout;
    eprintln!("{name}: {n} pictures, {errors} errors, {} bytes (ffmpeg {})", ours.len(), out.len());
    assert!(ours.len() > 100 * (size.0 * size.1) as usize);
    assert_eq!(ours.len(), out.len(), "length");
    assert!(ours == out, "{name}: differs from ffmpeg");
}

#[test]
fn real_ac3_error_matches_ffmpeg() {
    real("ac3err.avi", (512, 384), 490);
}
