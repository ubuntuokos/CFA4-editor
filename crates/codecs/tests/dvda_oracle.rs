//! DVD-Audio LPCM (`.aob`) against ffmpeg's `pcm_dvda` decoder. ffmpeg cannot write DVD-Audio, so
//! a small writer here builds the program streams (private stream 1, sub-stream 0xA0, the AOB
//! header, two channel groups); ffmpeg decodes them as the oracle and our decode must match it
//! sample for sample, channel order included. Each file is also checked against the samples it
//! was written from, which needs no ffmpeg. Nothing is committed: the files go to the fixtures
//! directory under `target/`.

mod common;

use common::*;
use std::path::PathBuf;

use cfa4_mpegts::AobFormat;

/// One test file: sample size and channel count per group (group 2 unused when 0 channels), the
/// sample rate code, the channel assignment, the AOB header size and the audio bytes per packet.
struct Spec {
    name: &'static str,
    bits: [u32; 2],
    channels: [usize; 2],
    rate_code: u8,
    assignment: u8,
    header_size: u16,
    per_packet: Option<usize>,
}

fn rate(code: u8) -> u32 {
    (if code & 8 != 0 { 44_100 } else { 48_000 }) << (code & 7)
}

fn bits_code(bits: u32) -> u8 {
    match bits {
        16 => 0,
        20 => 1,
        24 => 2,
        _ => 0xF,
    }
}

fn pack_header(scr: u64) -> Vec<u8> {
    let mut b = vec![0, 0, 1, 0xBA];
    let v: u64 = (1 << 46) | ((scr >> 30) & 7) << 43 | 1 << 42 | ((scr >> 15) & 0x7fff) << 27 | 1 << 26 | (scr & 0x7fff) << 11 | 1 << 10 | 1;
    b.extend_from_slice(&v.to_be_bytes()[2..]);
    b.extend_from_slice(&((10_080u32 << 2) | 3).to_be_bytes()[1..]);
    b.push(0xF8);
    b
}

fn pes(payload: &[u8], pts: u64) -> Vec<u8> {
    let mut body = vec![0x81, 0x80, 5];
    body.extend_from_slice(&[
        0x21 | ((pts >> 29) & 0xE) as u8,
        (pts >> 22) as u8,
        ((pts >> 14) & 0xFE) as u8 | 1,
        (pts >> 7) as u8,
        ((pts << 1) & 0xFE) as u8 | 1,
    ]);
    body.extend_from_slice(payload);
    let mut p = vec![0, 0, 1, 0xBD];
    p.extend_from_slice(&(body.len() as u16).to_be_bytes());
    p.extend_from_slice(&body);
    p
}

/// Two frames of `samples` (frame, then channel) of one group in the DVD LPCM group layout.
fn group(pair: &[Vec<i32>], cs: std::ops::Range<usize>, bits: u32, out: &mut Vec<u8>) {
    for s in pair {
        for c in cs.clone() {
            out.extend_from_slice(&((s[c] >> (bits - 16)) as i16).to_be_bytes());
        }
    }
    if bits == 24 {
        for s in pair {
            for c in cs.clone() {
                out.push(s[c] as u8);
            }
        }
    }
}

/// The `.aob` bytes and the samples written (per frame, file channel order: group 1, group 2).
fn write(s: &Spec, frames: usize) -> (Vec<u8>, Vec<Vec<i32>>) {
    let [c1, c2] = s.channels;
    let ch = c1 + c2;
    let bits_of = |c: usize| if c < c1 { s.bits[0] } else { s.bits[1] };
    let r = rate(s.rate_code) as f64;
    let samples: Vec<Vec<i32>> = (0..frames)
        .map(|n| {
            (0..ch)
                .map(|c| {
                    let peak = ((1i64 << (bits_of(c) - 1)) - 1) as f64;
                    (peak * 0.4 * (2.0 * std::f64::consts::PI * 300.0 * (c + 1) as f64 * n as f64 / r).sin()) as i32
                })
                .collect()
        })
        .collect();
    let mut data = Vec::new();
    for pair in samples.chunks_exact(2) {
        if c2 > 0 {
            group(pair, c1..ch, s.bits[1], &mut data);
        }
        group(pair, 0..c1, s.bits[0], &mut data);
    }
    let unit = 2 * (c1 * s.bits[0] as usize + c2 * s.bits[1] as usize) / 8;
    let per = s.per_packet.unwrap_or((2000 / unit) * unit);
    let (b2, r2) = if c2 > 0 { (bits_code(s.bits[1]), s.rate_code) } else { (0xF, 0xF) };
    let mut out = Vec::new();
    for (k, chunk) in data.chunks(per).enumerate() {
        let pos = k * per;
        let mut payload = vec![0xA0, (k & 0x1F) as u8];
        payload.extend_from_slice(&s.header_size.to_be_bytes());
        payload.extend_from_slice(&[0, 0, 0x10, bits_code(s.bits[0]) << 4 | b2, s.rate_code << 4 | r2, 0, s.assignment, 0]);
        payload.resize(4 + s.header_size as usize, 0);
        payload.extend_from_slice(chunk);
        let pts = 3600 + 90_000 * (pos / unit * 2) as u64 / rate(s.rate_code) as u64;
        out.extend_from_slice(&pack_header(pos as u64));
        out.extend_from_slice(&pes(&payload, pts));
    }
    out.extend_from_slice(&[0, 0, 1, 0xB9]);
    (out, samples)
}

fn format(s: &Spec) -> AobFormat {
    let used = s.channels[1] > 0;
    AobFormat {
        bits: [s.bits[0], if used { s.bits[1] } else { 0 }],
        sample_rate: [rate(s.rate_code), if used { rate(s.rate_code) } else { 0 }],
        assignment: s.assignment,
    }
}

/// Our decode, interleaved, read in pieces of 1000 frames.
fn ours(name: &str, data: &[u8]) -> (Vec<f32>, usize, u32) {
    let src = cfa4_codecs::open_bytes(name, data.to_vec().into()).unwrap_or_else(|e| panic!("{name}: {e}"));
    let info = src.info().audio().cloned().unwrap_or_else(|| panic!("{name}: no audio"));
    let c = info.channels as usize;
    let frames = src.info().duration.to_units_floor(info.sample_rate as i64) as usize;
    let mut out = Vec::with_capacity(frames * c);
    let mut at = 0;
    while at < frames {
        let k = 1000.min(frames - at);
        let b = src.audio(at as i64, k, info.sample_rate).unwrap_or_else(|e| panic!("{name}: {e}"));
        for i in 0..k {
            out.extend(b.channels.iter().map(|p| p[i]));
        }
        at += k;
    }
    (out, c, info.sample_rate)
}

fn specs() -> Vec<Spec> {
    let s = |name, bits, channels, rate_code, assignment| Spec { name, bits, channels, rate_code, assignment, header_size: 8, per_packet: None };
    vec![
        s("mono16_48k.aob", [16, 0], [1, 0], 0, 0),
        s("stereo16_44k1.aob", [16, 0], [2, 0], 8, 1),
        s("stereo24_96k.aob", [24, 0], [2, 0], 1, 1),
        s("stereo24_88k2.aob", [24, 0], [2, 0], 9, 1),
        // 5.1: group 1 L R Ls Rs, group 2 C LFE (output order L R C LFE Ls Rs)
        s("surround51_24.aob", [24, 24], [4, 2], 0, 20),
        // group 1 L R at 24 bit, group 2 C LFE Ls Rs at 16 bit
        s("surround51_mixed_bits.aob", [24, 16], [2, 4], 0, 12),
        s("lcr_ls_rs_16.aob", [16, 16], [3, 2], 0, 14),
        s("quad_lfe_16.aob", [16, 16], [4, 1], 0, 18),
        s("stereo_rear_center.aob", [16, 24], [2, 1], 0, 2),
    ]
}

#[test]
fn written_samples_come_back() {
    let mut all = specs();
    // a longer header (padding) and units split across packets
    all.push(Spec { name: "padded_split.aob", bits: [24, 16], channels: [2, 4], rate_code: 0, assignment: 12, header_size: 12, per_packet: Some(1999) });
    for s in &all {
        let frames = 4800;
        let (aob, samples) = write(s, frames);
        let (got, c, rate_hz) = ours(s.name, &aob);
        let f = format(s);
        assert_eq!(rate_hz, f.sample_rate[0], "{}", s.name);
        let order = cfa4_codecs::dvda::speakers(&f);
        assert_eq!(c, order.len(), "{}", s.name);
        let (g1, g2) = cfa4_codecs::dvda::groups(&f);
        let file_order: Vec<_> = g1.iter().chain(g2).collect();
        assert_eq!(got.len(), frames * c, "{}", s.name);
        for (n, frame) in samples.iter().enumerate() {
            for (k, sp) in order.iter().enumerate() {
                let fc = file_order.iter().position(|x| *x == sp).unwrap();
                let bits = if fc < s.channels[0] { s.bits[0] } else { s.bits[1] };
                let want = frame[fc] as f32 / (1i64 << (bits - 1)) as f32;
                assert_eq!(got[n * c + k], want, "{} frame {n} channel {k}", s.name);
            }
        }
    }
}

#[test]
fn matches_ffmpeg_pcm_dvda() {
    let ff = cfa4_testkit::require_ffmpeg!();
    // pcm_dvda is new in the FFmpeg release of packaging/ffmpeg-version.env; an older ffmpeg reads sub-stream 0xA0 of an .aob as MLP
    let decoders = std::process::Command::new(&ff).args(["-hide_banner", "-decoders"]).output().map(|o| o.stdout).unwrap_or_default();
    if !String::from_utf8_lossy(&decoders).split_whitespace().any(|w| w == "pcm_dvda") {
        cfa4_testkit::skip(concat!(module_path!(), ":", line!()), "this ffmpeg has no pcm_dvda decoder (see packaging/ffmpeg-version.env); set CFA4_FFMPEG");
        return;
    }
    let dir: PathBuf = dir().join("dvda");
    std::fs::create_dir_all(&dir).unwrap();
    for s in specs() {
        let (aob, _) = write(&s, 9600);
        let path = dir.join(s.name);
        // written under a private name and renamed into place: a parallel run never lets ffmpeg
        // read a half-written file
        let tmp = cfa4_testkit::temp_path(&path);
        std::fs::write(&tmp, &aob).unwrap();
        std::fs::rename(&tmp, &path).unwrap();
    }
    for s in specs() {
        let (aob, _) = write(&s, 9600);
        let path = dir.join(s.name);
        let want = ffmpeg_audio_f32(&ff, &path, &[]);
        let (got, c, _) = ours(s.name, &aob);
        assert_eq!(got.len(), want.len(), "{}: {c} channels", s.name);
        if let Some(i) = got.iter().zip(&want).position(|(a, b)| a != b) {
            panic!("{}: frame {} channel {} differs: ours {}, ffmpeg {}", s.name, i / c, i % c, got[i], want[i]);
        }
    }
}

#[test]
fn twenty_bit_and_mixed_rates_are_refused_clearly() {
    let s = Spec { name: "stereo20.aob", bits: [20, 0], channels: [2, 0], rate_code: 0, assignment: 1, header_size: 8, per_packet: None };
    let (mut aob, _) = write(&Spec { bits: [24, 0], ..s }, 480);
    // patch the size code of every packet's header to 20 bit
    let mut i = 0;
    while let Some(p) = aob[i..].windows(4).position(|w| w == [0, 0, 1, 0xBD]) {
        let at = i + p;
        let hl = aob[at + 8] as usize;
        let sub = at + 9 + hl;
        aob[sub + 7] = 0x1F;
        i = sub;
    }
    // the file opens, its audio stream is listed as unsupported, and reading it says why
    let src = cfa4_codecs::open_bytes("stereo20.aob", aob.into()).unwrap();
    let a = src.info().audio().cloned().unwrap();
    assert!(a.codec.contains("unsupported"), "{}", a.codec);
    let err = src.audio(0, 100, a.sample_rate).map(|_| ()).unwrap_err().to_string();
    assert!(err.contains("20-bit"), "{err}");
}

/// The offsets of every PES packet and its 0xA0 sub-stream payload (the byte after the PES
/// header: the sub-stream id, then the AOB header whose format bytes are at +7, +8 and +10).
fn payloads(aob: &[u8]) -> Vec<(usize, usize)> {
    let mut at = Vec::new();
    let mut i = 0;
    while let Some(p) = aob[i..].windows(4).position(|w| w == [0, 0, 1, 0xBD]) {
        let pes = i + p;
        let sub = pes + 9 + aob[pes + 8] as usize;
        at.push((pes, sub));
        i = sub;
    }
    at
}

#[test]
fn the_listing_and_the_media_info_match_the_decoder() {
    let s = &specs()[4]; // 5.1, two groups
    let (aob, _) = write(s, 4800);
    let f = format(s);
    let names: Vec<String> = cfa4_codecs::dvda::speakers(&f).iter().map(|s| s.name().to_string()).collect();
    assert_eq!(names, ["L", "R", "C", "LFE", "Ls", "Rs"]);
    let src = cfa4_codecs::open_bytes(s.name, aob.clone().into()).unwrap();
    let a = src.info().audio().cloned().unwrap();
    assert_eq!(a.speakers, names);
    let list = cfa4_codecs::streams::stream_list_named(&cfa4_media::reader::MemReader(aob.into()), s.name).unwrap().unwrap();
    let e = list.streams.iter().find(|e| e.codec.as_deref() == Some("pcm_dvda")).unwrap();
    assert_eq!((e.channels, e.sample_rate), (Some(a.channels), Some(a.sample_rate)));
}

#[test]
fn a_last_group_split_over_several_packets_is_whole() {
    // packets of 7 bytes: a 36-byte 5.1 group of 24 bits runs over six packets
    let s = Spec { per_packet: Some(7), ..specs().swap_remove(4) };
    let frames = 96;
    let (aob, samples) = write(&s, frames);
    let (got, c, _) = ours(s.name, &aob);
    assert_eq!(got.len(), frames * c);
    let f = format(&s);
    let order = cfa4_codecs::dvda::speakers(&f);
    let (g1, g2) = cfa4_codecs::dvda::groups(&f);
    let file_order: Vec<_> = g1.iter().chain(g2).collect();
    for (n, frame) in samples.iter().enumerate() {
        for (k, sp) in order.iter().enumerate() {
            let fc = file_order.iter().position(|x| *x == sp).unwrap();
            assert_eq!(got[n * c + k], frame[fc] as f32 / (1 << 23) as f32, "frame {n} channel {k}");
        }
    }
}

#[test]
fn a_format_change_inside_the_stream_is_refused_clearly() {
    let s = &specs()[2]; // stereo 24-bit 96 kHz
    let (mut aob, _) = write(s, 4800);
    let at = payloads(&aob);
    // from the third packet on: 16 bit
    for &(_, p) in &at[2..] {
        aob[p + 7] = 0x0F;
    }
    let err = cfa4_codecs::open_bytes(s.name, aob.into()).map(|_| ()).unwrap_err().to_string();
    assert!(err.contains("changes"), "{err}");
}

#[test]
fn a_damaged_later_format_header_is_refused_clearly() {
    let s = &specs()[2]; // stereo 24-bit 96 kHz
    let (mut aob, _) = write(s, 4800);
    let at = payloads(&aob);
    // the third packet's sample size nibble of group 1 is not a valid code
    let p = at[2].1;
    aob[p + 7] = 0x3F;
    let err = cfa4_codecs::open_bytes(s.name, aob.into()).map(|_| ()).unwrap_err().to_string();
    assert!(err.contains("damaged"), "{err}");
}

#[test]
fn a_damaged_first_format_header_is_refused_clearly() {
    let s = &specs()[2]; // stereo 24-bit 96 kHz
    let (mut aob, _) = write(s, 4800);
    let p = payloads(&aob)[0].1;
    aob[p + 7] = 0x3F;
    let err = cfa4_codecs::open_bytes(s.name, aob.clone().into()).map(|_| ()).unwrap_err().to_string();
    assert!(err.contains("damaged"), "{err}");
    let list = cfa4_codecs::streams::stream_list_named(&cfa4_media::reader::MemReader(aob.into()), s.name);
    assert!(matches!(list, Some(Err(_))), "a damaged first header must be an error in the listing too");
}

#[test]
fn a_header_size_past_the_packet_is_refused_clearly() {
    let s = &specs()[2]; // stereo 24-bit 96 kHz
    let (mut aob, _) = write(s, 4800);
    let (pes, p) = payloads(&aob)[1];
    // the PES length says where the packet ends; the AOB header size points past it
    let pes_len = u16::from_be_bytes([aob[pes + 4], aob[pes + 5]]) as usize;
    let room = pes + 6 + pes_len - (p + 4);
    let size = u16::try_from(room + 1).unwrap().to_be_bytes();
    aob[p + 2] = size[0];
    aob[p + 3] = size[1];
    let err = cfa4_codecs::open_bytes(s.name, aob.into()).map(|_| ()).unwrap_err().to_string();
    assert!(err.contains("damaged"), "{err}");
}

/// Truncations, bit flips and hostile size fields (PES length, AOB header size, the format
/// bytes): opening, listing and decoding never panic.
#[test]
fn damaged_files_never_panic() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let try_all = |case: &str, b: Vec<u8>| {
        let r = catch_unwind(AssertUnwindSafe(|| {
            let _ = cfa4_codecs::streams::stream_list_named(&cfa4_media::reader::MemReader(b.clone().into()), "x.aob");
            if let Ok(src) = cfa4_codecs::open_bytes("x.aob", b.into())
                && let Some(a) = src.info().audio().cloned()
            {
                let frames = src.info().duration.to_units_floor(a.sample_rate.max(1) as i64).clamp(0, 20_000) as usize;
                let _ = src.audio(0, frames, a.sample_rate);
                let _ = src.audio(frames as i64 / 2, 500, a.sample_rate);
            }
        }));
        assert!(r.is_ok(), "panicked on {case}");
    };
    for s in [&specs()[4], &specs()[5]] {
        let (aob, _) = write(s, 2400);
        for cut in (0..aob.len()).step_by(61) {
            try_all(&format!("{}: cut at {cut}", s.name), aob[..cut].to_vec());
        }
        let mut x = 0x2545_F491u32;
        for round in 0..64 {
            let mut bad = aob.clone();
            for _ in 0..8 {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let i = x as usize % bad.len();
                bad[i] ^= 1 << (x >> 29);
            }
            try_all(&format!("{}: flips {round}", s.name), bad);
        }
        let at = payloads(&aob);
        for &(pes, p) in at.iter().take(3) {
            // PES length, AOB header size (after the sub-stream id and counter), format bytes
            for (field, width) in [(pes + 4, 2usize), (p + 2, 2), (p + 7, 1), (p + 8, 1), (p + 10, 1)] {
                for v in [0u16, 1, 0x7F, 0xFF, 0x7FFF, 0xFFFF] {
                    let mut bad = aob.clone();
                    let bytes = v.to_be_bytes();
                    bad[field..field + width].copy_from_slice(&bytes[2 - width..]);
                    try_all(&format!("{}: field {field} = {v:#x}", s.name), bad);
                }
            }
        }
    }
}
