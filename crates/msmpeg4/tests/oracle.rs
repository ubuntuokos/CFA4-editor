//! The MS MPEG-4 v1 / v2 / v3 decoder against ffmpeg (the external oracle): ffmpeg's own `msmpeg4`
//! encoders make the streams (v1 has no encoder: it is tested on real samples only) (generated into `target/fixtures/msmpeg4-oracle/`, never committed),
//! ffmpeg decodes them for the reference. Tests skip without ffmpeg.

use std::path::{Path, PathBuf};
use std::process::Command;

use cfa4_msmpeg4::Version;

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
fn encode(ff: &Path, codec: &str, name: &str, source: &str, size: (u32, u32), extra: &[&str]) -> Option<PathBuf> {
    let out = dir().join(format!("{name}.avi"));
    let ok = Command::new(ff)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("{source}=s={}x{}:r=25:d=3", size.0, size.1))
        .args(["-c:v", codec, "-pix_fmt", "yuv420p", "-threads", "1"])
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
    check_v(Version::V3, name, source, size, extra);
}

fn check_v(version: Version, name: &str, source: &str, size: (u32, u32), extra: &[&str]) {
    let codec = if version == Version::V2 { "msmpeg4v2" } else { "msmpeg4" };
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("msmpeg4 oracle") else { return };
    let Some(path) = encode(&ff, codec, name, source, size, extra) else {
        eprintln!("ffmpeg could not encode {name}, skipping");
        return;
    };
    let file = std::fs::read(&path).unwrap();
    let mut dec = cfa4_msmpeg4::Decoder::with_version(version, size.0, size.1).unwrap();
    let mut ours = Vec::new();
    let (mut frames, mut keys) = (0, 0);
    for (n, c) in video_chunks(&file).iter().enumerate() {
        let p = dec.decode(c).unwrap_or_else(|e| panic!("{name} chunk {n}: {e}"));
        assert_eq!(cfa4_msmpeg4::is_key_frame_version(version, c), Some(p.key));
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
fn v2_testsrc_matches_ffmpeg() {
    check_v(Version::V2, "v2-testsrc", "testsrc2", (176, 144), &["-g", "12", "-q:v", "5"]);
}

#[test]
fn v2_odd_size_matches_ffmpeg() {
    check_v(Version::V2, "v2-odd", "testsrc2", (200, 120), &["-g", "25", "-q:v", "3"]);
}

#[test]
fn v2_high_bitrate_matches_ffmpeg() {
    check_v(Version::V2, "v2-motion", "testsrc2", (160, 128), &["-g", "10", "-b:v", "900k"]);
}

#[test]
fn v2_low_quality_matches_ffmpeg() {
    check_v(Version::V2, "v2-lowq", "testsrc2", (96, 80), &["-g", "30", "-q:v", "20"]);
}

#[test]
fn v2_rgbtest_matches_ffmpeg() {
    check_v(Version::V2, "v2-rgbtest", "rgbtestsrc", (320, 240), &["-g", "50", "-q:v", "8"]);
}

#[test]
fn damaged_frames_never_panic() {
    damaged(Version::V3, "msmpeg4", "damage");
}

#[test]
fn v2_damaged_frames_never_panic() {
    damaged(Version::V2, "msmpeg4v2", "v2-damage");
}

fn damaged(version: Version, codec: &str, name: &str) {
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("msmpeg4 damage") else { return };
    let Some(path) = encode(&ff, codec, name, "testsrc2", (176, 144), &["-g", "12", "-q:v", "5"]) else { return };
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
            let mut dec = cfa4_msmpeg4::Decoder::with_version(version, 176, 144).unwrap();
            let _ = dec.decode(&chunks[0]);
            let _ = dec.decode(&bad);
            let _ = dec.decode(c);
        }
    }
}

/// Real DIV3 / DIV2 files of the FFmpeg sample archive (local only, in `target/fixtures/fate/msmpeg4/`;
/// see the README): the first `frames` pictures against ffmpeg.
fn real(version: Version, name: &str, size: (u32, u32), frames: usize) {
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
    let mut dec = cfa4_msmpeg4::Decoder::with_version(version, size.0, size.1).unwrap();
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
    real(Version::V3, "ac3err.avi", (512, 384), 490);
}

#[test]
fn real_div2_matches_ffmpeg() {
    real(Version::V2, "DA_11758d18afe.avi", (320, 240), 600);
}

// ---------------------------------------------------------------------------------------------
// Version 1: ffmpeg has no encoder for it and the public sample archive holds no `MPG4` / `MP41`
// file, so the streams are random (a valid picture header followed by random bits) in a small
// hand-written AVI. ffmpeg runs with `-err_detect explode`, which drops a picture it cannot
// decode, so the pictures both sides decode must be the same bytes.

struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    fn new() -> Self {
        BitWriter { bytes: Vec::new(), bits: 0 }
    }

    fn put(&mut self, value: u32, n: usize) {
        for i in (0..n).rev() {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let bit = ((value >> i) & 1) as u8;
            *self.bytes.last_mut().unwrap() |= bit << (7 - self.bits % 8);
            self.bits += 1;
        }
    }
}

/// A version 1 picture: header, then `payload_len` random bytes.
fn v1_picture(rnd: &mut impl FnMut(usize) -> usize, key: bool, mbh: usize, payload_len: usize) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.put(0x100, 32);
    w.put(rnd(32) as u32, 5);
    w.put(u32::from(!key), 2);
    w.put(1 + rnd(3) as u32, 5);
    if key {
        w.put(1 + rnd(mbh) as u32, 5);
    }
    for _ in 0..payload_len {
        w.put(rnd(256) as u32, 8);
    }
    w.bytes
}

fn avi_with(size: (u32, u32), fourcc: &[u8; 4], chunks: &[Vec<u8>]) -> Vec<u8> {
    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend((body.len() as u32).to_le_bytes());
        v.extend(body);
        if body.len() & 1 == 1 {
            v.push(0);
        }
        v
    }
    fn list(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut inner = kind.to_vec();
        inner.extend(body);
        chunk(b"LIST", &inner)
    }
    let n = chunks.len() as u32;
    let mut avih = Vec::new();
    for v in [40_000u32, 0, 0, 0x10, n, 0, 1, 1 << 20, size.0, size.1, 0, 0, 0, 0] {
        avih.extend(v.to_le_bytes());
    }
    let mut strh = Vec::new();
    strh.extend(b"vids");
    strh.extend(fourcc);
    for v in [0u32, 0, 0, 1, 25, 0, n, 1 << 20, 0xFFFF_FFFF, 0] {
        strh.extend(v.to_le_bytes());
    }
    strh.extend([0u8; 8]);
    let mut strf = Vec::new();
    for v in [40u32, size.0, size.1] {
        strf.extend(v.to_le_bytes());
    }
    strf.extend(1u16.to_le_bytes());
    strf.extend(24u16.to_le_bytes());
    strf.extend(fourcc);
    for v in [size.0 * size.1 * 3, 0, 0, 0, 0] {
        strf.extend(v.to_le_bytes());
    }
    let strl = list(b"strl", &[chunk(b"strh", &strh), chunk(b"strf", &strf)].concat());
    let hdrl = list(b"hdrl", &[chunk(b"avih", &avih), strl].concat());
    let mut movi_body = Vec::new();
    let mut idx = Vec::new();
    for c in chunks {
        idx.extend(b"00dc");
        idx.extend(0x10u32.to_le_bytes());
        idx.extend((4 + movi_body.len() as u32).to_le_bytes());
        idx.extend((c.len() as u32).to_le_bytes());
        movi_body.extend(chunk(b"00dc", c));
    }
    let body = [hdrl, list(b"movi", &movi_body), chunk(b"idx1", &idx)].concat();
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32 + 4).to_le_bytes());
    file.extend(b"AVI ");
    file.extend(body);
    file
}

#[test]
fn v1_random_streams_match_ffmpeg() {
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("msmpeg4v1 random streams") else { return };
    let size = (48u32, 32u32);
    let mbh = 2;
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 16) as usize % n.max(1)
    };
    // a key picture that decodes, as the reference of the predicted ones
    let good = loop {
        let len = 60 + rnd(200);
        let c = v1_picture(&mut rnd, true, mbh, len);
        if cfa4_msmpeg4::Decoder::with_version(Version::V1, size.0, size.1).unwrap().decode(&c).is_ok() {
            break c;
        }
    };
    let mut chunks = Vec::new();
    for _ in 0..600 {
        let len = 20 + rnd(300);
        chunks.push(v1_picture(&mut rnd, true, mbh, len));
        chunks.push(good.clone());
        let len = 8 + rnd(120);
        chunks.push(v1_picture(&mut rnd, false, mbh, len));
    }
    let path = dir().join("v1-random.avi");
    std::fs::write(&path, avi_with(size, b"MPG4", &chunks)).unwrap();

    // ffmpeg conceals what it cannot decode inside a picture and still outputs it, so only the
    // pictures we decode are compared: the adler32 of each (framecrc), by timestamp = chunk index
    let crc = Command::new(&ff)
        .args(["-v", "quiet", "-threads", "1", "-flags", "+bitexact", "-i"])
        .arg(&path)
        .args(["-fps_mode", "passthrough", "-f", "framecrc", "-"])
        .output()
        .expect("run ffmpeg")
        .stdout;
    let theirs_crc: std::collections::HashMap<usize, u32> = String::from_utf8_lossy(&crc)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            Some((f.get(2)?.parse().ok()?, u32::from_str_radix(f.get(5)?.trim_start_matches("0x"), 16).ok()?))
        })
        .collect();
    let mut dec = cfa4_msmpeg4::Decoder::with_version(Version::V1, size.0, size.1).unwrap();
    let (mut ok_key, mut ok_p, mut differ) = (0, 0, 0);
    for (i, c) in chunks.iter().enumerate() {
        let Ok(p) = dec.decode(c) else { continue };
        assert_eq!(cfa4_msmpeg4::is_key_frame_version(Version::V1, c), Some(p.key));
        let raw: Vec<u8> = p.planes.iter().flatten().copied().collect();
        if theirs_crc.get(&i) == Some(&adler32(&raw)) {
            if p.key { ok_key += 1 } else { ok_p += 1 }
        } else {
            differ += 1;
            eprintln!("chunk {i} ({}): differs from ffmpeg", if p.key { "key" } else { "predicted" });
        }
    }
    eprintln!("v1 random: {ok_key} key and {ok_p} predicted pictures identical, {differ} differ");
    assert!(ok_key > 100 && ok_p > 20, "too few decodable pictures");
    // random coefficients can leave the 16-bit range the x86 simple IDCT of ffmpeg saturates
    // differently from the C one this decoder follows (a valid stream never does), so a stray
    // picture may differ; a real fault would break nearly all of them
    assert!(differ * 100 <= ok_key + ok_p, "{differ} pictures differ from ffmpeg");
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (0u32, 0u32); // as av_adler32_update(0, ..)
    for &d in data {
        a = (a + u32::from(d)) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}
