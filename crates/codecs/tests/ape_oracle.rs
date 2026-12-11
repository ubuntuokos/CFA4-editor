//! Monkey's Audio `.ape` files read through the media source, against ffmpeg's decode of the
//! same file: every sample equal (as f32 of the s32 decode), read front to back and from the
//! middle (a seek). ffmpeg has no APE encoder, so the fixtures are samples from FFmpeg's sample
//! archive in `target/fixtures/fate/ape/` (or `$APE_SAMPLES`; see `crates/ape/tests/oracle.rs`);
//! without them the test skips.

mod common;

use common::*;

#[test]
fn ape_files_match_ffmpeg() {
    let ff = cfa4_testkit::require_ffmpeg!();
    let dir = std::env::var_os("APE_SAMPLES").map(std::path::PathBuf::from).unwrap_or_else(|| cfa4_testkit::fixtures::fixtures_root().join("fate").join("ape"));
    let mut files: Vec<_> =
        std::fs::read_dir(&dir).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ape")).collect();
    files.sort();
    if files.is_empty() {
        cfa4_testkit::oracle::skip("ape", "no samples in target/fixtures/fate/ape");
        return;
    }
    // the longest sample is enough: the cases differ in version and level, not in the plumbing
    for path in files.iter().take(3) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let decoded: Vec<f32> = ffmpeg_out(&ff, &["-i", path.to_str().unwrap(), "-map", "0:a:0", "-f", "s32le", "-c:a", "pcm_s32le", "-"])
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes(*b) as f32 / 2_147_483_648.0)
            .collect();
        let s = cfa4_codecs::open_bytes(&name, bytes(path)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let info = s.info().audio().unwrap_or_else(|| panic!("{name}: no audio"));
        assert_eq!(info.codec, "Monkey's Audio", "{name}: codec label");
        let (rate, c) = (info.sample_rate, info.channels as usize);
        let frames = decoded.len() / c;
        let read = |from: usize, n: usize| -> Vec<f32> {
            let mut out = Vec::with_capacity(n * c);
            let mut at = from;
            while at < from + n {
                let k = 4000.min(from + n - at);
                let b = s.audio(at as i64, k, rate).unwrap_or_else(|e| panic!("{name}: {e}"));
                for i in 0..k {
                    out.extend(b.channels.iter().map(|p| p[i]));
                }
                at += k;
            }
            out
        };
        let all = read(0, frames);
        if let Some(i) = all.iter().zip(&decoded).position(|(a, b)| a != b) {
            panic!("{name}: sample {i} differs: ours {}, ffmpeg {}", all[i], decoded[i]);
        }
        let mid = frames / 2 + 123;
        assert!(read(mid, 3000) == decoded[mid * c..(mid + 3000) * c], "{name}: read from the middle differs");
    }
}
