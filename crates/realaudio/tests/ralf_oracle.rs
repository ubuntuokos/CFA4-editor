//! RALF: ffmpeg's FATE sample `lossless-audio/luckynight-partial.rmvb` (from
//! <https://fate-suite.ffmpeg.org/lossless-audio/>, in `target/fixtures/fate/lossless-audio` when
//! present locally; ffmpeg has no RALF encoder) demuxed by `cfa4-realmedia` and decoded by us,
//! against ffmpeg's `ralf` decoder: the samples must be identical. Skips without the sample or
//! ffmpeg.

use std::path::{Path, PathBuf};
use std::process::Command;

use cfa4_realaudio::ralf::Decoder;
use cfa4_realmedia::{Demuxer, StreamKind};

fn sample() -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures/fate/lossless-audio/luckynight-partial.rmvb");
    p.exists().then_some(p)
}

fn ours(data: &[u8]) -> Vec<i16> {
    let mut dm = Demuxer::new(std::io::Cursor::new(data)).unwrap();
    let (si, extra) = dm
        .header()
        .streams
        .iter()
        .enumerate()
        .find_map(|(i, s)| match &s.kind {
            StreamKind::Audio { codec_data } if codec_data.starts_with(b"LSD:") => Some((i, codec_data.clone())),
            _ => None,
        })
        .expect("no RALF stream");
    let mut dec = Decoder::new(&extra).unwrap();
    let mut out = Vec::new();
    while let Ok(Some(p)) = dm.next_packet() {
        if p.stream != si {
            continue;
        }
        if let Ok(Some(fr)) = dec.decode(&p.data) {
            for i in 0..fr[0].len() {
                for c in &fr {
                    out.push(c[i]);
                }
            }
        }
    }
    out
}

#[test]
fn matches_ffmpeg() {
    let Some(file) = sample() else {
        eprintln!("skipped: luckynight-partial.rmvb is not in target/fixtures/fate/lossless-audio");
        return;
    };
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("RALF") else { return };
    let Ok(out) = Command::new(ff).args(["-v", "error", "-i"]).arg(&file).args(["-vn", "-map", "0:a:0", "-f", "s16le", "-c:a", "pcm_s16le", "-"]).output()
    else {
        eprintln!("skipped: no ffmpeg");
        return;
    };
    if !out.status.success() || out.stdout.is_empty() {
        eprintln!("skipped: ffmpeg cannot decode the sample");
        return;
    }
    let theirs: Vec<i16> = out.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    let ours = ours(&std::fs::read(&file).unwrap());
    assert!(!ours.is_empty());
    assert_eq!(ours.len(), theirs.len(), "sample count");
    assert!(ours == theirs, "samples differ (first at {:?})", ours.iter().zip(&theirs).position(|(a, b)| a != b));
}
