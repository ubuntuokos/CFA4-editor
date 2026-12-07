//! RealAudio Lossless in RealMedia and Matroska (`A_REAL/RALF`), read through the media sources,
//! against ffmpeg's decode of ffmpeg's FATE sample `lossless-audio/luckynight-partial.rmvb` (in
//! `target/fixtures/fate/lossless-audio`; ffmpeg has no RALF encoder, and its Matroska muxer does
//! not know the codec id, so the Matroska file is written here from the sample's packets). The
//! samples are 16-bit integers, so they must match exactly: read front to back and from jumps.
//! Skips without the sample or ffmpeg.

mod common;

use std::path::{Path, PathBuf};

use cfa4_realmedia::{Demuxer, StreamKind};
use common::*;

fn sample() -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures/fate/lossless-audio/luckynight-partial.rmvb");
    p.exists().then_some(p)
}

fn id(v: u32) -> Vec<u8> {
    let b = v.to_be_bytes();
    let skip = b.iter().take_while(|&&x| x == 0).count();
    b[skip..].to_vec()
}

fn el(i: u32, body: &[u8]) -> Vec<u8> {
    let mut o = id(i);
    o.push(0x01);
    o.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
    o.extend_from_slice(body);
    o
}

fn uint(i: u32, v: u64) -> Vec<u8> {
    el(i, &v.to_be_bytes())
}

/// A Matroska file with the sample's `LSD:` data as `CodecPrivate` and its packets, one cluster each.
fn mkv(data: &[u8]) -> Vec<u8> {
    let mut dm = Demuxer::new(std::io::Cursor::new(data)).unwrap();
    let (si, extra) = dm
        .header()
        .streams
        .iter()
        .enumerate()
        .find_map(|(i, s)| match &s.kind {
            StreamKind::Audio { codec_data } => Some((i, codec_data.clone())),
            _ => None,
        })
        .unwrap();
    let ebml = el(
        0x1A45_DFA3,
        &[uint(0x4286, 1), uint(0x42F7, 1), uint(0x42F2, 4), uint(0x42F3, 8), el(0x4282, b"matroska"), uint(0x4287, 4), uint(0x4285, 2)].concat(),
    );
    let info = el(0x1549_A966, &uint(0x2A_D7B1, 1_000_000));
    let audio = el(0xE1, &[el(0xB5, &44_100f64.to_be_bytes()), uint(0x9F, 2)].concat());
    let track = el(0xAE, &[uint(0xD7, 1), uint(0x73C5, 1), uint(0x83, 2), el(0x86, b"A_REAL/RALF"), el(0x63A2, &extra), audio].concat());
    let tracks = el(0x1654_AE6B, &track);
    let mut clusters = Vec::new();
    while let Ok(Some(p)) = dm.next_packet() {
        if p.stream != si {
            continue;
        }
        let mut b = vec![0x81, 0, 0, 0x80];
        b.extend_from_slice(&p.data);
        clusters.extend(el(0x1F43_B675, &[uint(0xE7, u64::from(p.timestamp_ms)), el(0xA3, &b)].concat()));
    }
    [ebml, el(0x1853_8067, &[info, tracks, clusters].concat())].concat()
}

fn check(as_mkv: bool) {
    let ff = cfa4_testkit::require_ffmpeg!();
    let Some(file) = sample() else {
        eprintln!("skipped: luckynight-partial.rmvb is not in target/fixtures/fate/lossless-audio");
        return;
    };
    let raw = std::fs::read(&file).unwrap();
    let theirs = ffmpeg_audio_f32(&ff, &file, &[]);
    let (name, data) = if as_mkv { ("ralf.mka", mkv(&raw)) } else { ("ralf.rmvb", raw) };
    let s = cfa4_codecs::open_bytes(name, data.into()).unwrap_or_else(|e| panic!("{name}: {e}"));
    let info = s.info().audio().unwrap_or_else(|| panic!("{name}: no audio"));
    assert_eq!((info.sample_rate, info.channels), (44_100, 2), "{name}");
    assert_eq!(info.codec, "RealAudio Lossless", "{name}: codec label");
    let read = |from: usize, n: usize| -> Vec<f32> {
        let mut out = Vec::with_capacity(n * 2);
        let mut at = from;
        while at < from + n {
            let k = 4096.min(from + n - at);
            let b = s.audio(at as i64, k, 44_100).unwrap_or_else(|e| panic!("{name}: {e}"));
            for i in 0..k {
                out.extend(b.channels.iter().map(|p| p[i]));
            }
            at += k;
        }
        out
    };
    let total = theirs.len() / 2;
    assert!(total > 100_000, "{name}: ffmpeg length {total}");
    let whole = read(0, total);
    let first = whole.iter().zip(&theirs).position(|(a, b)| a != b);
    assert!(whole == theirs, "{name}: whole file (first difference at {first:?} of {})", theirs.len());
    // jumps: into the middle and back
    let mid = total / 2 + 123;
    assert!(read(mid, 20_000) == theirs[mid * 2..(mid + 20_000) * 2], "{name}: from the middle");
    assert!(read(700, 9000) == theirs[1400..(700 + 9000) * 2], "{name}: backwards");
}

#[test]
fn ralf_in_realmedia_matches_ffmpeg() {
    check(false);
}

#[test]
fn ralf_in_matroska_matches_ffmpeg() {
    check(true);
}
