//! Rare formats CFA4 leaves to the FFmpeg backend (FFmpeg upgrade plan, part F2i; codec backlog:
//! "FFmpeg only"). FFmpeg encodes none of them, so the ADPCM samples are synthetic: a WAV file
//! with the codec's format tag and random ADPCM bytes (an ADPCM decoder takes every bit pattern).
//! Through the FFmpeg backend the sound equals the ffmpeg CLI oracle's decoding sample for sample;
//! the built-in openers refuse each file with a message that names the format and the backend.
//! ADPCM IMA Citrix (WAV tag 0x0400) is refused by FFmpeg's own decoder in a WAV file ("requires
//! channel layout to be set", ffmpeg CLI included), so for it the backend must fail cleanly. No
//! public description of Infinity IMM6 / MVR exists to make a sample from (codecs are written from
//! public specifications, AGENTS.md R4.6; FFmpeg's source was not read for this test), so for MVR
//! only the refusal is checked.

use std::path::PathBuf;

/// A WAV file with format tag `tag` and `data` as its sound.
fn wav(tag: u16, channels: u16, rate: u32, block_align: u16, bits: u16, data: &[u8]) -> Vec<u8> {
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&tag.to_le_bytes());
    fmt.extend_from_slice(&channels.to_le_bytes());
    fmt.extend_from_slice(&rate.to_le_bytes());
    fmt.extend_from_slice(&(rate * u32::from(bits) * u32::from(channels) / 8).to_le_bytes());
    fmt.extend_from_slice(&block_align.to_le_bytes());
    fmt.extend_from_slice(&bits.to_le_bytes());
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&((4 + 8 + fmt.len() + 8 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    out.extend_from_slice(&fmt);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// Deterministic pseudo-random bytes (xorshift).
fn noise(n: usize, mut x: u32) -> Vec<u8> {
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

struct Sample {
    name: &'static str,
    format: &'static str,
    tag: u16,
    channels: u16,
    rate: u32,
    block_align: u16,
}

const SAMPLES: &[Sample] = &[
    Sample { name: "rhetorex_mono.wav", format: "Rhetorex ADPCM", tag: 0x0100, channels: 1, rate: 8_000, block_align: 256 },
    // the decoder takes mono only ("Invalid number of channels" for two)
    Sample { name: "rhetorex_11k.wav", format: "Rhetorex ADPCM", tag: 0x0100, channels: 1, rate: 11_025, block_align: 512 },
];

const CITRIX: Sample = Sample { name: "citrix_mono.wav", format: "ADPCM IMA Citrix", tag: 0x0400, channels: 1, rate: 8_000, block_align: 256 };

fn write(s: &Sample) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cfa4-ffmpeg-rare");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(s.name);
    // tests (threads, and test processes) write the same bytes to the same files: write aside
    // under a name unique to this process and thread, then rename into place (atomic)
    let tmp = dir.join(format!("{}.{}.{:?}.part", s.name, std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
    std::fs::write(&tmp, wav(s.tag, s.channels, s.rate, s.block_align, 4, &noise(8 * 1024, 0x9E37_79B9 ^ u32::from(s.tag)))).unwrap();
    std::fs::rename(&tmp, &path).unwrap();
    path
}

#[test]
fn built_in_openers_name_the_format_and_the_backend() {
    for s in SAMPLES.iter().chain([&CITRIX]) {
        let path = write(s);
        let bytes = std::fs::read(&path).unwrap();
        let err = cfa4_media::open_bytes(s.name, bytes.into(), &[]).err().unwrap_or_else(|| panic!("{}: opened natively", s.name)).to_string();
        assert!(err.contains(s.format) && err.contains("FFmpeg") && err.contains(cfa4_media::backend_only::WHERE), "{}: {err}", s.name);
    }
    let err = cfa4_media::open_bytes("cam1.mvr", noise(4096, 7).into(), &[]).err().unwrap().to_string();
    assert!(err.contains("MVR") && err.contains("FFmpeg"), "{err}");
}

#[cfg(feature = "ffmpeg")]
/// Interleaved f32 samples the oracle decodes from `path`; empty when the oracle has no decoder
/// for it (an older ffmpeg than the pinned one).
fn oracle_f32(ff: &std::path::Path, path: &std::path::Path) -> Vec<f32> {
    let out = std::process::Command::new(ff).args(["-v", "error", "-i"]).arg(path).args(["-f", "f32le", "-"]).output().expect("run ffmpeg");
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("no decoder found"), "{}: {err}", path.display());
        return Vec::new();
    }
    out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

#[cfg(feature = "ffmpeg")]
#[test]
fn ffmpeg_backend_decodes_them_like_the_oracle() {
    match cfa4_ffmpeg::probe() {
        Ok(s) if s.refusal().is_none() => {}
        Ok(s) => return cfa4_testkit::oracle::skip("cfa4-ffmpeg", &s.refusal().unwrap_or_default()),
        Err(e) => return cfa4_testkit::oracle::skip("cfa4-ffmpeg", &e.to_string()),
    }
    let Some(ff) = cfa4_testkit::oracle::ffmpeg_or_skip("rare formats oracle") else { return };
    for s in SAMPLES {
        let path = write(s);
        let want = oracle_f32(&ff, &path);
        if want.is_empty() {
            cfa4_testkit::oracle::skip("rare formats oracle", &format!("this ffmpeg does not decode {}", s.format));
            continue;
        }
        let src = cfa4_ffmpeg::open(&path).unwrap_or_else(|e| panic!("{}: {e}", s.name));
        let a = src.info().audio().cloned().unwrap_or_else(|| panic!("{}: no audio", s.name));
        assert_eq!((a.sample_rate, a.channels), (s.rate, u32::from(s.channels)), "{}", s.name);
        let c = s.channels as usize;
        let frames = want.len() / c;
        let buf = src.audio(0, frames, s.rate).unwrap_or_else(|e| panic!("{}: {e}", s.name));
        for (i, w) in want.iter().enumerate() {
            let ours = buf.channels[i % c][i / c];
            assert_eq!(ours, *w, "{}: frame {} channel {}", s.name, i / c, i % c);
        }
    }
}

#[cfg(feature = "ffmpeg")]
#[test]
fn citrix_in_wav_fails_cleanly_through_the_backend() {
    match cfa4_ffmpeg::probe() {
        Ok(s) if s.refusal().is_none() => {}
        _ => return cfa4_testkit::oracle::skip("cfa4-ffmpeg", "the FFmpeg backend is not usable"),
    }
    let path = write(&CITRIX);
    // FFmpeg recognises the stream but its decoder refuses it: an error, never a crash or a hang
    match cfa4_ffmpeg::open(&path) {
        Err(e) => assert!(!e.to_string().is_empty()),
        Ok(src) => {
            let rate = src.info().audio().map_or(8_000, |a| a.sample_rate);
            let _ = src.audio(0, 1_000, rate);
        }
    }
}
