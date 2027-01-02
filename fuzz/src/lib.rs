//! CFA4 fuzz harnesses (CFA4-SECURITY-001 B2).
//!
//! One function per parser that reads untrusted bytes: every L0 container and codec crate, and the
//! project, interchange, caption, credits and graphics-template readers above them. Each takes the
//! fuzzer's bytes and drives the parser as the engine would; it must return (with `Ok` or `Err`)
//! and never panic, overflow, hang or allocate without bound (docs/rules/never-crash.md §0).
//!
//! The functions are plain Rust so they run in two ways:
//! - `cargo +nightly fuzz run <target>`: libFuzzer, coverage-guided (`fuzz_targets/<target>.rs`);
//! - `cargo test --lib` in this directory (stable): every target over its seed corpus and a few
//!   thousand deterministic mutations of it, under `catch_unwind` (`src/smoke.rs`).
//!
//! [`TARGETS`] is the list both use; `cargo xtask fuzz-targets` checks that every L0 parser crate has
//! one.

#![forbid(unsafe_code)]

use std::sync::Arc;

/// Largest picture side a harness asks a decoder to set up (keeps one input from allocating gigabytes).
const MAX_SIDE: u32 = 512;

/// The fuzzer's bytes, consumed from the front for parameters.
struct Input<'a> {
    data: &'a [u8],
}

impl<'a> Input<'a> {
    fn new(data: &'a [u8]) -> Self {
        Input { data }
    }
    fn byte(&mut self) -> u8 {
        let (b, rest) = self.data.split_first().map(|(b, r)| (*b, r)).unwrap_or((0, &[]));
        self.data = rest;
        b
    }
    fn u16(&mut self) -> u16 {
        u16::from(self.byte()) << 8 | u16::from(self.byte())
    }
    /// A picture side in 1..=MAX_SIDE.
    fn side(&mut self) -> u32 {
        1 + u32::from(self.u16()) % MAX_SIDE
    }
    fn fourcc(&mut self, choices: &[[u8; 4]]) -> [u8; 4] {
        let i = usize::from(self.byte()) % choices.len().max(1);
        choices.get(i).copied().unwrap_or(*b"    ")
    }
    fn rest(&self) -> &'a [u8] {
        self.data
    }
}

/// Split the input into packets, each with a 2-byte big-endian length before it (at most 64).
fn packets(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = data;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let n = match rest {
            [a, b, tail @ ..] => {
                let n = (usize::from(*a) << 8 | usize::from(*b)).min(tail.len());
                rest = tail;
                n
            }
            // one byte left (`rest` is not empty here): it is the last packet
            _ => return Some(std::mem::take(&mut rest)),
        };
        let (p, tail) = rest.split_at(n);
        rest = tail;
        Some(p)
    })
    .take(64)
}

fn utf8(data: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(data)
}

// ---------------------------------------------------------------- containers

pub fn isobmff(data: &[u8]) {
    if let Ok(f) = cfa4_isobmff::open(data) {
        std::hint::black_box(f);
    }
}

/// U1-A2: the 3D asset readers (glTF, GLB, OBJ, STL) take hostile bytes without panicking.
pub fn model3d(data: &[u8]) {
    let limits = cfa4_model3d::Limits { max_bytes: 1 << 24, max_items: 10_000 };
    for f in [cfa4_model3d::Format::Gltf, cfa4_model3d::Format::Glb, cfa4_model3d::Format::Obj, cfa4_model3d::Format::Stl] {
        if let Ok(s) = cfa4_model3d::parse(data, f, &limits) {
            std::hint::black_box(s);
        }
    }
    rig(data, &limits);
}

/// The skeleton, pose and humanoid readers (CFA4-ANATOMICAL-INTELLIGENCE-001 E-4) read a file, so the
/// input goes through one per thread.
fn rig(data: &[u8], limits: &cfa4_model3d::Limits) {
    use cfa4_model3d::{HUMANOID_BONES, Humanoid, PoseAsset, validate_file, validate_humanoid};
    let name = format!("cfa4-fuzz-rig-{}-{:?}", std::process::id(), std::thread::current().id());
    let ext = if data.starts_with(b"glTF") { "glb" } else { "gltf" };
    let path = std::env::temp_dir().join(name).with_extension(ext);
    if std::fs::write(&path, data).is_err() {
        return;
    }
    std::hint::black_box(validate_file(&path, limits).is_ok());
    let roles = HUMANOID_BONES.iter().enumerate().map(|(i, n)| ((*n).to_string(), i)).collect();
    std::hint::black_box(validate_humanoid(&path, limits, &Humanoid { roles, ..Humanoid::default() }).is_ok());
    if let Ok(a) = PoseAsset::load(&path, limits) {
        for i in 0..a.animation_count().min(3) {
            std::hint::black_box(a.evaluate(Some(i), cfa4_time::Tick(cfa4_time::TICKS_PER_SECOND / 2)).is_ok());
        }
    }
    let _ = std::fs::remove_file(&path);
}

pub fn matroska(data: &[u8]) {
    if let Ok(f) = cfa4_matroska::open(data) {
        std::hint::black_box(f);
    }
}

pub fn mxf(data: &[u8]) {
    if let Ok(f) = cfa4_mxf::open(data) {
        std::hint::black_box(f);
    }
}

pub fn avi(data: &[u8]) {
    if let Ok(f) = cfa4_avi::open(data) {
        std::hint::black_box(f);
    }
}

pub fn mpegts(data: &[u8]) {
    if let Ok(f) = cfa4_mpegts::open(data) {
        std::hint::black_box(f);
    }
}

/// ST 2110: an RTP datagram, SDP text (with its `fmtp` video description) and ST 2110-20
/// reassembly of the input split into datagrams, into a small fixed 4:2:2 10-bit format.
pub fn st2110(data: &[u8]) {
    use cfa4_st2110::video::{Colorimetry, Depth, FrameRate, Sampling};
    let _ = std::hint::black_box(cfa4_st2110::rtp::RtpPacket::parse(data));
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(session) = cfa4_st2110::sdp::Session::parse(text) {
            for m in &session.media {
                let _ = std::hint::black_box((m.ts_refclk(), m.mediaclk()));
                for pt in m.formats.iter().filter_map(|f| f.parse::<u8>().ok()) {
                    let _ = std::hint::black_box(m.rtpmap(pt));
                    if let Some(f) = m.fmtp(pt) {
                        let _ = std::hint::black_box(cfa4_st2110::VideoFormat::from_fmtp(&f).map(|v| v.validate()));
                    }
                }
            }
        }
        let _ = std::hint::black_box(cfa4_st2110::VideoFormat::from_fmtp(&cfa4_st2110::sdp::FmtpParams::parse(text)));
    }
    let Ok(rate) = FrameRate::new(50, 1) else { return };
    let format = cfa4_st2110::VideoFormat::progressive(Sampling::YCbCr422, Depth::D10, 64, 48, rate, Colorimetry::Bt709);
    if let Ok(mut d) = cfa4_st2110::Depacketizer::new(format) {
        for datagram in data.chunks(1400) {
            let _ = d.push(datagram);
        }
        d.flush();
        while let Some(image) = d.pop() {
            std::hint::black_box(image);
        }
    }
}

pub fn tta(data: &[u8]) {
    if let Ok(f) = cfa4_tta::decode_file(data, None) {
        std::hint::black_box(f);
    }
}

pub fn ape(data: &[u8]) {
    if let Ok(d) = cfa4_ape::decode_file(data) {
        std::hint::black_box(d);
    }
}

pub fn wavpack(data: &[u8]) {
    if let Ok(d) = cfa4_wavpack::decode_file(data) {
        std::hint::black_box(d);
    }
}

pub fn anc(data: &[u8]) {
    if let Ok(p) = cfa4_anc::decode_block(data) {
        std::hint::black_box(p);
    }
    // ST 291 words (F3.1): the input as 16-bit words; every scan terminates without a panic
    let words: Vec<u16> = data.chunks(2).map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)])).collect();
    let scan = cfa4_anc::scan_words(&words, 9, cfa4_anc::AncStream::Luma);
    for p in &scan.packets {
        // what was found re-packs to a valid packet that scans back to the same content
        let again = cfa4_anc::scan_words(&cfa4_anc::packet_words(p), 9, cfa4_anc::AncStream::Luma);
        assert_eq!(again.packets.first().map(|q| (q.did, q.sdid, q.payload().to_vec())), Some((p.did, p.sdid, p.payload().to_vec())));
    }
    // v210 lines (the first byte picks the width) and the AFD / caption readers on the packets
    if let Some((&w, line)) = data.split_first() {
        if let Ok(s) = cfa4_anc::v210::scan_line(line, usize::from(w) * 8 + 1, 9) {
            for p in &s.packets {
                let _ = cfa4_afd::anc::from_packet(p);
                let _ = cfa4_captions::anc::cdp(p);
            }
        }
    }
    let _ = cfa4_afd::AfdTrack::from_json(data);
}

/// The Blu-ray authoring scan of an untrusted M2TS clip (the clip is cut to whole aligned units,
/// as `author` requires; the spec is fixed).
pub fn bluray(data: &[u8]) {
    use cfa4_bluray::{Aspect, AudioLayout, AudioSpec, BdSpec, FrameRate, SampleRate, VideoCoding, VideoFormat, VideoSpec};
    let spec = BdSpec {
        video: VideoSpec { coding: VideoCoding::H264, format: VideoFormat::P1080, rate: FrameRate::F24, aspect: Aspect::W16x9 },
        audio: vec![AudioSpec { layout: AudioLayout::Stereo, rate: SampleRate::Hz48, language: *b"eng" }],
        subtitles: Vec::new(),
        chapters: vec![0, 90_000],
    };
    let whole = data.len() - data.len() % cfa4_bluray::ALIGNED_UNIT;
    if let Ok(a) = cfa4_bluray::author(&data[..whole], &spec) {
        std::hint::black_box(a);
    }
}

/// The encrypted-file header and the first chunks: the key derivation is capped at 4 MiB and one pass
/// (the reader accepts far more, which is the slow part, not the parser), the password is fixed.
pub fn crypt(data: &[u8]) {
    let le = |at: usize| data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if data.len() >= 24 && (le(12) > 4096 || le(16) > 1 || le(20) > 2) {
        return;
    }
    let _ = cfa4_crypt::is_encrypted(data);
    let mut out = Vec::new();
    let _ = cfa4_crypt::decrypt(data, &mut out, b"fuzz");
}

/// The HDR Vivid metadata parsers: static metadata, both framings of the dynamic metadata, the
/// T.35 payload and the AVS extension; what parses is written back.
pub fn hdrvivid(data: &[u8]) {
    if let Ok(m) = cfa4_hdrvivid::StaticMetadata::parse_avs(data) {
        let _ = m.validate();
        std::hint::black_box(m.write_avs());
    }
    for framing in [cfa4_hdrvivid::Framing::T35, cfa4_hdrvivid::Framing::Avs] {
        if let Ok(d) = cfa4_hdrvivid::Dynamic::parse(data, framing) {
            let _ = d.validate();
            let _ = d.write(framing);
        }
    }
    let _ = cfa4_hdrvivid::has_long_zero_run(data);
    if let Ok(p) = cfa4_hdrvivid::T35Payload::parse(data) {
        let _ = p.version();
        let _ = p.write();
    }
    if let Ok(e) = cfa4_hdrvivid::AvsDynamicExtension::parse(data) {
        let _ = e.version();
    }
}

pub fn qcelp(data: &[u8]) {
    if let Ok(f) = cfa4_qcelp::decode_file(data) {
        std::hint::black_box(f);
    }
}

/// DSF and DSDIFF: the reader with a PCM cap of 1 Mi samples (the decimation is the slow part), then
/// the decimation of what it accepted.
pub fn dsd(data: &[u8]) {
    if let Ok(d) = cfa4_dsd::read_within(data, 1 << 20) {
        let _ = std::hint::black_box(cfa4_dsd::decimate::to_pcm(&d));
    }
}

pub fn amr(data: &[u8]) {
    if let Ok(f) = cfa4_amr::decode_file(data) {
        std::hint::black_box(f);
    }
}

pub fn av2(data: &[u8]) {
    if let Ok(f) = cfa4_av2::probe_annexb(data) {
        std::hint::black_box(f);
    }
}

/// H.266/VVC: NAL units, access units, picture orders, SPS and the `vvcC` record (VVC-TEST-017).
pub fn vvc(data: &[u8]) {
    let _ = cfa4_vvc::detect_annexb(data);
    let aus = cfa4_vvc::annexb_access_units(data);
    std::hint::black_box(cfa4_vvc::poc::presentation_order(&aus));
    for au in aus.iter().take(64) {
        std::hint::black_box((au.is_random_access(), au.is_disposable()));
        for n in &au.nals {
            std::hint::black_box(cfa4_vvc::Sps::parse(n).ok());
        }
    }
    std::hint::black_box(cfa4_vvc::VvcConfig::parse(data).ok());
    std::hint::black_box(cfa4_vvc::length_prefixed_to_annexb(data, 4, &[], false).ok());
}

/// Canopus HQ/HQA and HQX: the first byte picks the codec, the rest is one frame.
pub fn canopus(data: &[u8]) {
    let Some((&pick, frame)) = data.split_first() else { return };
    let codec = if pick & 1 == 0 { cfa4_canopus::Codec::Hq } else { cfa4_canopus::Codec::Hqx };
    if let Ok(p) = cfa4_canopus::Decoder::new(codec).decode(frame) {
        std::hint::black_box(p);
    }
}

/// Theora: an even first byte takes synthetic valid headers and decodes the rest as packets (a
/// length byte, then that many bytes of packet); an odd one reads the rest as three header packets.
pub fn theora(data: &[u8]) {
    let Some((&pick, rest)) = data.split_first() else { return };
    if pick & 1 == 1 {
        let (a, b) = (rest.len() / 3, 2 * rest.len() / 3);
        if let (Some(i), Some(c), Some(s)) = (rest.get(..a), rest.get(a..b), rest.get(b..)) {
            if let Ok(mut d) = cfa4_theora::Decoder::new(i, c, s) {
                std::hint::black_box(d.decode(&[]).ok());
            }
        }
        return;
    }
    let seed = rest.iter().take(8).fold(0u64, |a, &b| a << 8 | u64::from(b));
    let mut rng = cfa4_theora::synth::Rng::new(seed);
    let (i, c, s) = (
        cfa4_theora::synth::ident(48, 32, u64::from(pick >> 1) % 4 / 2 * 2 + u64::from(pick >> 3 & 1)),
        cfa4_theora::synth::comment(),
        cfa4_theora::synth::setup(&mut rng),
    );
    let Ok(mut d) = cfa4_theora::Decoder::new(&i, &c, &s) else { return };
    let mut at = rest.get(8..).unwrap_or(&[]);
    while let Some((&n, tail)) = at.split_first() {
        let (packet, next) = tail.split_at(usize::from(n).min(tail.len()));
        std::hint::black_box(d.decode(packet).ok());
        at = next;
    }
}

/// Dirac / VC-2: the sequence header probe and the decoder over the whole input.
pub fn dirac(data: &[u8]) {
    std::hint::black_box((cfa4_dirac::sequence_header(data), cfa4_dirac::is_vc2(data)));
    if let Ok(p) = cfa4_dirac::Decoder::new().decode(data) {
        std::hint::black_box(p);
    }
}

/// Speex: an 80-byte stream header, then the rest in 64-byte packets.
pub fn speex(data: &[u8]) {
    let (head, packets) = data.split_at(data.len().min(80));
    let Ok(header) = cfa4_speex::Header::parse(head) else { return };
    let mut d = cfa4_speex::Decoder::new(&header);
    for p in packets.chunks(64).take(64) {
        std::hint::black_box(d.decode_packet(p));
    }
}

pub fn ogg(data: &[u8]) {
    if let Ok(f) = cfa4_ogg::open(data) {
        std::hint::black_box(f);
    }
}

pub fn brush(data: &[u8]) {
    let Ok(preset) = cfa4_brush::Brush::from_myb(data) else { return };
    let Ok(mut stroke) = cfa4_brush::Stroke::new(preset, 256, 256) else { return };
    for i in 0..6u8 {
        let at = f32::from(i) * 45.0;
        if stroke.push(cfa4_brush::Point { x: at, y: 250.0 - at, pressure: f32::from(i) / 5.0, tilt: [0.0, 0.0], dt: 0.01 }).is_err() {
            return;
        }
    }
    std::hint::black_box(stroke.finish().ok());
}

pub fn cfb(data: &[u8]) {
    if let Ok(f) = cfa4_cfb::CompoundFile::open(data) {
        std::hint::black_box(f);
    }
}

pub fn psd(data: &[u8]) {
    if data.starts_with(b"8BPS") {
        layered(data);
    }
}

pub fn ora(data: &[u8]) {
    if data.starts_with(b"PK") {
        layered(data);
    }
}

/// CFA4-IMAGE-INTELLIGENCE-001 K1: the layer tree, the first layers and the merged picture.
fn layered(data: &[u8]) {
    if let Ok(mut doc) = cfa4_media::layered::Document::open(data) {
        for i in 0..4 {
            let _ = doc.layer(i);
        }
        let _ = doc.merged();
    }
}

pub fn heif(data: &[u8]) {
    let _ = cfa4_heif::parse(data);
}

pub fn dcp(data: &[u8]) {
    let _ = cfa4_dcp::parse_bytes(data, cfa4_dcp::Limits::default());
}

pub fn iab(data: &[u8]) {
    let _ = cfa4_iab::frame_size(data);
    for f in cfa4_iab::split(data).into_iter().take(16) {
        let _ = cfa4_iab::parse(f);
    }
}

pub fn dv(data: &[u8]) {
    let _ = cfa4_dv::probe(data);
    let _ = cfa4_dv::decode_audio(data);
    if let Ok(frames) = cfa4_dv::frames(data) {
        let mut dec = cfa4_dv::Decoder::new();
        for r in frames.into_iter().take(4) {
            if let Some(f) = data.get(r) {
                let _ = dec.decode(f);
            }
        }
    }
}

pub fn lcevc(data: &[u8]) {
    use cfa4_lcevc::{BaseCodec, Framing};
    let mut i = Input::new(data);
    let codec = if i.byte() & 1 == 0 { BaseCodec::H264 } else { BaseCodec::Hevc };
    let framing = match i.byte() % 5 {
        0 => Framing::AnnexB,
        n => Framing::LengthPrefixed(n),
    };
    let _ = cfa4_lcevc::sample_has_lcevc(i.rest(), codec, framing);
}

// ---------------------------------------------------------------- video

// One decoding thread: a finding then reproduces the same way every time; `flush` also drains the
// pictures still held for reordering, so their output path is exercised too.
pub fn h264(data: &[u8]) {
    let mut dec = cfa4_h264::Decoder::with_threads(1);
    let _ = dec.decode(data, 0);
    let _ = dec.flush();
}

pub fn hevc(data: &[u8]) {
    let mut dec = cfa4_hevc::Decoder::with_threads(1);
    let _ = dec.decode(data, 0);
    let _ = dec.flush();
}

pub fn mpeg2v(data: &[u8]) {
    let _ = cfa4_mpeg2v::probe(data);
    let mut dec = cfa4_mpeg2v::Decoder::new();
    let _ = dec.decode(data, 0);
}

/// Only key frames set the VP8 picture size, so one larger than `MAX_SIDE` is skipped: a 1 KiB
/// packet may ask for a 16383 × 16383 picture, valid but slow to decode (a 10 s timeout, not a bug).
pub fn vp8(data: &[u8]) {
    let _ = cfa4_vp8::keyframe_info(data);
    let mut dec = cfa4_vp8::Decoder::new();
    for p in packets(data) {
        if cfa4_vp8::keyframe_info(p).is_some_and(|k| k.width > MAX_SIDE || k.height > MAX_SIDE) {
            continue;
        }
        let _ = dec.decode(p, 0);
    }
}

/// A key frame larger than `MAX_SIDE` is skipped, as for VP8: an 824-byte packet may ask for a
/// 3841 × 12336 picture, valid but slow to decode (a 10 s timeout under the sanitizer, not a bug).
pub fn vp9(data: &[u8]) {
    let _ = cfa4_vp9::keyframe_info(data);
    let mut dec = cfa4_vp9::Decoder::new();
    for p in packets(data) {
        if cfa4_vp9::keyframe_info(p).is_some_and(|k| k.width > MAX_SIDE || k.height > MAX_SIDE) {
            continue;
        }
        let _ = dec.decode(p, 0);
    }
}

pub fn av1(data: &[u8]) {
    let _ = cfa4_av1::is_key_frame_unit(data);
    let mut dec = cfa4_av1::Decoder::new();
    let _ = dec.decode(data);
}

pub fn prores(data: &[u8]) {
    let _ = cfa4_prores::decode_frame(data);
}

pub fn dnx(data: &[u8]) {
    let _ = cfa4_dnx::decode_frame(data);
}

pub fn cineform(data: &[u8]) {
    let _ = cfa4_cineform::decode_frame(data);
}

pub fn apv(data: &[u8]) {
    let _ = cfa4_apv::decode_frame(data);
}

pub fn j2k(data: &[u8]) {
    let _ = cfa4_j2k::decode(data);
}

pub fn jxl(data: &[u8]) {
    let _ = cfa4_jxl::cfa4::decode(data);
}

pub fn dng(data: &[u8]) {
    let _ = cfa4_dng::probe(data);
    let _ = cfa4_dng::decode(data);
}

pub fn hap(data: &[u8]) {
    let mut i = Input::new(data);
    let fourcc = i.fourcc(&[*b"Hap1", *b"Hap5", *b"HapY", *b"HapM", *b"HapA", *b"Hap7", *b"HapH"]);
    let (w, h) = (i.side(), i.side());
    if let Ok(mut dec) = cfa4_hap::Decoder::new(fourcc, w, h) {
        let _ = dec.decode(i.rest());
    }
}

/// Intel TSNC `.tsnc` bundles (plan CFA4-TECH-INTEL-TSNC-001, P5): whatever parses must be consistent.
pub fn tsnc(data: &[u8]) {
    if let Ok(b) = cfa4_tsnc::Bundle::parse(data) {
        for l in &b.network.layers {
            assert_eq!(l.weights.len(), l.weight_count as usize);
            assert_eq!(l.bias.len(), l.bias_count as usize);
            let _ = l.weight(l.width.saturating_sub(1), l.height.saturating_sub(1));
        }
        for l in &b.latents {
            assert_eq!(l.mip_range(l.mip_count.saturating_sub(1)).map(|r| r.end), Some(l.data.len()));
        }
        // P6-1: the CPU decoder accepts or refuses, and never panics on what parses.
        if let Ok(d) = b.decoder() {
            let _ = d.decode(&[[0.5; 3]; 4]);
        }
    }
}

pub fn utvideo(data: &[u8]) {
    let mut i = Input::new(data);
    let fourcc = i.fourcc(&[*b"ULRG", *b"ULRA", *b"ULY0", *b"ULY2", *b"ULY4", *b"ULH0", *b"ULH2", *b"ULH4", *b"UQY2", *b"UQRG", *b"UQRA"]);
    let (w, h) = (i.side(), i.side());
    let extra: Vec<u8> = (0..16).map(|_| i.byte()).collect();
    if let Ok(mut dec) = cfa4_utvideo::Decoder::new(fourcc, w, h, &extra) {
        let _ = dec.decode(i.rest());
    }
}

pub fn huffyuv(data: &[u8]) {
    let mut i = Input::new(data);
    let (w, h) = (i.side(), i.side());
    let bit_count = [16u16, 24, 32][usize::from(i.byte()) % 3];
    let extra_len = usize::from(i.byte()) % 64;
    let extra: Vec<u8> = (0..extra_len).map(|_| i.byte()).collect();
    if let Ok(mut dec) = cfa4_huffyuv::Decoder::new(w, h, bit_count, &extra) {
        let _ = dec.decode(i.rest());
    }
}

pub fn ffv1(data: &[u8]) {
    let _ = cfa4_ffv1::is_keyframe(data);
    let mut i = Input::new(data);
    let (w, h) = (i.side(), i.side());
    let config_len = usize::from(i.byte()) % 128;
    let config: Vec<u8> = (0..config_len).map(|_| i.byte()).collect();
    if let Ok(mut dec) = cfa4_ffv1::Decoder::new(w, h, &config) {
        // a packet sequence: a key frame's state carries into the frames after it
        for p in packets(i.rest()) {
            let _ = dec.decode(p);
        }
    }
}

// ---------------------------------------------------------------- audio

pub fn aac(data: &[u8]) {
    let _ = cfa4_aac::AdtsHeader::parse(data);
    let _ = cfa4_aac::split_adts(data);
    let mut i = Input::new(data);
    let asc_len = usize::from(i.byte() % 8);
    let asc: Vec<u8> = (0..asc_len).map(|_| i.byte()).collect();
    if let Ok(mut dec) = cfa4_aac::Decoder::new(&asc) {
        for p in packets(i.rest()) {
            let _ = dec.decode(p);
        }
    }
}

pub fn ac3(data: &[u8]) {
    let _ = cfa4_ac3::parse_header(data);
    let _ = cfa4_ac3::program_locations(data);
    let mut dec = cfa4_ac3::Decoder::new();
    let _ = dec.decode(data);
    let _ = dec.decode_program(data);
}

pub fn mpa(data: &[u8]) {
    let _ = cfa4_mpa::parse_header(data);
    let mut dec = cfa4_mpa::Decoder::new();
    for p in packets(data) {
        let _ = dec.decode(p);
    }
}

pub fn dts(data: &[u8]) {
    let _ = cfa4_dts::exss_kind(data);
    let mut dec = cfa4_dts::cfa4::Decoder::new();
    for p in packets(data) {
        let _ = dec.decode_packet(p);
    }
}

pub fn truehd(data: &[u8]) {
    let mut dec = cfa4_truehd::cfa4::Decoder::new();
    for p in packets(data) {
        let _ = dec.decode(p);
    }
}

pub fn opus(data: &[u8]) {
    let _ = cfa4_opus::OpusHead::parse(data);
    let _ = cfa4_opus::packet::packet_samples_48k(data);
    let mut i = Input::new(data);
    let channels = 1 + usize::from(i.byte() % 2);
    if let Ok(mut dec) = cfa4_opus::StreamDecoder::new(48_000, channels) {
        let mut out = Vec::new();
        for p in packets(i.rest()) {
            let _ = dec.decode_interleaved(Some(p), &mut out);
        }
    }
}

pub fn adpcm(data: &[u8]) {
    use cfa4_adpcm::Codec;
    let mut i = Input::new(data);
    let channels = 1 + usize::from(i.byte() % 2);
    let block_align = 1 + usize::from(i.u16() % 4096);
    let codec = match i.byte() % 6 {
        0 => Codec::MuLaw,
        1 => Codec::ALaw,
        2 => Codec::G722,
        3 => Codec::ImaWav { block_align },
        4 => Codec::ImaQt,
        _ => Codec::Ms { block_align, coeffs: vec![(256, 0), (512, -256), (0, 0), (192, 64), (240, 0), (460, -208), (392, -232)] },
    };
    if let Ok(mut dec) = cfa4_adpcm::Decoder::new(codec, channels) {
        let _ = dec.decode(i.rest());
    }
}

pub fn auro(data: &[u8]) {
    // a 24-bit PCM carrier (two or more channels) that may hide an Auro-3D stream
    let mut i = Input::new(data);
    let channels = 2 + usize::from(i.byte() % 7);
    let samples: Vec<i32> = i.rest().chunks_exact(3).map(|c| i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8).collect();
    let per = samples.len() / channels;
    let planes: Vec<Vec<i32>> = (0..channels).map(|c| samples.iter().skip(c).step_by(channels).take(per).copied().collect()).collect();
    let refs: Vec<&[i32]> = planes.iter().map(Vec::as_slice).collect();
    let _ = cfa4_auro::cfa4::unfold(&refs);
}

// ---------------------------------------------------------------- CineCert package tools (CC-8f)

pub fn cinema_digest(data: &[u8]) {
    // the whole input, and the same bytes in small reads (the digest must not depend on the read size)
    let whole = cfa4_cinema_pkg::mxf_digest(data);
    let chunked = cfa4_cinema_pkg::mxf_digest(std::io::BufReader::with_capacity(7, data));
    if let (Ok(a), Ok(b)) = (whole, chunked) {
        assert_eq!(a, b, "the digest depends on how the input is read");
    }
}

pub fn cinema_vtfp(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    if let Ok(tracks) = cfa4_cinema_pkg::virtual_tracks(&text) {
        for t in tracks.iter().take(8) {
            let _ = cfa4_cinema_pkg::fingerprint(&text, &t.track_id);
        }
    }
    let _ = cfa4_cinema_pkg::fingerprint(&text, "11111111-2222-3333-4444-555555555555");
}

pub fn cinema_dcnc(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let _ = cfa4_cinema_pkg::isdcf::dcnc::Name::parse(&text);
    if let Ok(reg) = cfa4_cinema_pkg::isdcf::Registry::builtin() {
        let _ = cfa4_cinema_pkg::isdcf::dcnc::check(&text, reg);
    }
}

pub fn cinema_drive(data: &[u8]) {
    let _ = cfa4_cinema_pkg::drive::inspect(std::io::Cursor::new(data));
}

// ---------------------------------------------------------------- RealMedia, MPEG-4 SStP, EVC, AVS and lossless

/// RealMedia: the header and every data packet (at most 256), with each audio stream's
/// `.ra\xfd` header parsed and its packets deinterleaved, as the engine reads a `.rm` file.
pub fn realmedia(data: &[u8]) {
    let _ = cfa4_realmedia::probe(data);
    let Ok(mut demux) = cfa4_realmedia::Demuxer::new(std::io::Cursor::new(data)) else { return };
    let mut audio: Vec<Option<cfa4_realmedia::audio::Deinterleaver>> = demux
        .header()
        .streams
        .iter()
        .map(|s| match &s.kind {
            cfa4_realmedia::StreamKind::Audio { codec_data } => {
                cfa4_realmedia::audio::parse_audio_info(codec_data).ok().map(|i| cfa4_realmedia::audio::Deinterleaver::new(&i))
            }
            _ => None,
        })
        .collect();
    for _ in 0..256 {
        let Ok(Some(p)) = demux.next_packet() else { break };
        if let Some(Some(d)) = audio.get_mut(p.stream) {
            std::hint::black_box(d.push(&p));
        }
    }
    let _ = demux.seek(0);
}

/// RealAudio: the first byte picks the codec (Cook, ATRAC3, ATRAC3plus, ATRAC9, 14.4, 28.8, RALF, SIPR),
/// the next bytes the stream parameters, the rest is fed as frames of the block size.
pub fn realaudio(data: &[u8]) {
    use cfa4_realaudio::{atrac3, atrac3p, atrac9, cook, ra144, ra288, ralf, sipr};
    let mut i = Input::new(data);
    let pick = i.byte() % 8;
    let channels = 1 + u16::from(i.byte() % 8);
    let block_align = 1 + usize::from(i.u16() % 4096);
    let extra_len = usize::from(i.byte() % 32);
    let extradata: Vec<u8> = (0..extra_len).map(|_| i.byte()).collect();
    let frames = || i.rest().chunks(block_align).take(64);
    match pick {
        0 => {
            let p = cook::Params { channels, sample_rate: 44_100, block_align, extradata: extradata.clone() };
            if let Ok(mut d) = cook::Decoder::new(&p) {
                for f in frames() {
                    let _ = d.decode(f);
                }
            }
        }
        1 => {
            let p = atrac3::Params { channels, block_align, extradata: extradata.clone() };
            if let Ok(mut d) = atrac3::Decoder::new(&p) {
                for f in frames() {
                    let _ = d.decode(f);
                }
            }
        }
        2 => {
            if let Ok(mut d) = atrac3p::Decoder::new(channels, block_align) {
                for f in frames() {
                    let _ = d.decode(f);
                }
            }
        }
        3 => {
            if let Ok(mut d) = atrac9::Decoder::new(&extradata, block_align) {
                for f in frames() {
                    let _ = d.decode(f);
                }
            }
        }
        4 => {
            let mut d = ra144::Decoder::new();
            for f in frames() {
                let _ = d.decode(f);
            }
        }
        5 => {
            let mut d = ra288::Decoder::new();
            for f in frames() {
                let _ = d.decode(f);
            }
        }
        6 => {
            // RealAudio Lossless: a valid `LSD:` header, the packets are frames of up to 16 KiB
            let mut e = [0u8; 24];
            e[..4].copy_from_slice(b"LSD:");
            e[4] = 1;
            e[5] = 3;
            e[9] = 1 + u8::from(channels % 2 == 0);
            e[12..16].copy_from_slice(&44_100u32.to_be_bytes());
            e[16..20].copy_from_slice(&44_100u32.to_be_bytes());
            if let Ok(mut d) = ralf::Decoder::new(&e) {
                for f in i.rest().chunks(block_align.saturating_mul(4)).take(64) {
                    let _ = d.decode(f);
                }
            }
        }
        _ => {
            if let Ok(mut d) = sipr::Decoder::new(block_align) {
                for f in frames() {
                    let _ = d.decode(f);
                }
            }
        }
    }
}

/// RealVideo 1.0/2.0 and 3.0/4.0: the first byte picks the codec, then the coded size and
/// 8–23 bytes of codec data, then length-prefixed packets; `flush` drains the held picture.
pub fn realvideo(data: &[u8]) {
    use cfa4_realvideo::{Codec, rv34};
    let mut i = Input::new(data);
    let pick = i.byte() % 4;
    let (w, h) = (i.side(), i.side());
    let extra_len = 8 + usize::from(i.byte() % 16);
    let extradata: Vec<u8> = (0..extra_len).map(|_| i.byte()).collect();
    if pick < 2 {
        let codec = if pick == 0 { Codec::Rv10 } else { Codec::Rv20 };
        if let Ok(mut d) = cfa4_realvideo::Decoder::new(codec, w, h, &extradata) {
            for p in packets(i.rest()) {
                let _ = cfa4_realvideo::picture_type(codec, p);
                let _ = d.decode(p);
            }
            let _ = d.flush();
        }
    } else {
        let codec = if pick == 2 { rv34::Codec::Rv30 } else { rv34::Codec::Rv40 };
        if let Ok(mut d) = rv34::Decoder::new(codec, w, h, &extradata) {
            for p in packets(i.rest()) {
                let _ = rv34::picture_type(codec, p);
                let _ = d.decode(p);
            }
            let _ = d.flush();
        }
    }
}

/// MPEG-4 Studio Profile: the access-unit scanner and probe over the whole input, then the
/// first packet as configuration headers and the others as access units.
pub fn sstp(data: &[u8]) {
    let _ = cfa4_sstp::probe(data);
    let mut starts = Vec::new();
    cfa4_sstp::AccessUnits::new().feed(0, data, &mut starts);
    std::hint::black_box(starts);
    let mut d = cfa4_sstp::Decoder::new();
    let mut ps = packets(data);
    if let Some(head) = ps.next() {
        let _ = d.parse_headers(head);
    }
    for p in ps {
        let _ = d.decode(p);
    }
}

/// Audio Vivid: the AASF header and the AATF frame header.
pub fn audiovivid(data: &[u8]) {
    let _ = cfa4_audiovivid::parse_aasf_header(data);
    let _ = cfa4_audiovivid::parse_aatf_header(data);
}

/// AC-4: the table of contents, the sync-frame splitter and the decoder over a few frames of the input.
pub fn ac4(data: &[u8]) {
    let _ = cfa4_ac4::parse_toc(data);
    let mut dec = cfa4_ac4::Decoder::new();
    let mut rest = data;
    for _ in 0..4 {
        match dec.decode_syncframe(rest) {
            Ok((frame, used)) if used > 0 && used <= rest.len() => {
                drop(frame.samples.len());
                rest = &rest[used..];
            }
            _ => break,
        }
    }
    let _ = dec.decode_frame(data);
}

/// EVC: the probe, the picture scanner and the decoder over the input's NAL units (at most 64).
pub fn evc(data: &[u8]) {
    let _ = cfa4_evc::probe(data);
    let mut scanner = cfa4_evc::Scanner::new();
    let mut d = cfa4_evc::Decoder::new();
    for nal in cfa4_evc::split_nal_units(data).take(64) {
        let _ = cfa4_evc::nal_type(nal);
        let _ = scanner.push(nal);
        let _ = d.decode_nal(nal);
    }
    std::hint::black_box(d.flush());
}

/// AVS (Chinese AVS1-P2 / CAVS): the probe and stream info, then the decoder over the packets.
pub fn cavs(data: &[u8]) {
    let _ = (cfa4_cavs::probe(data), cfa4_cavs::stream_info(data));
    let mut d = cfa4_cavs::Decoder::new();
    for p in cfa4_cavs::split_packets(data).into_iter().take(64) {
        let _ = cfa4_cavs::picture_type(p);
        let _ = d.decode(p);
    }
    let _ = d.flush();
}

pub fn bink(data: &[u8]) {
    let _ = cfa4_bink::container::probe(data);
    let Ok(b) = cfa4_bink::container::Bink::parse(data) else { return };
    let Ok(mut v) = cfa4_bink::video::Decoder::new(b.width.min(256), b.height.min(256), b.tag, b.flags) else { return };
    let mut a: Vec<_> = b.tracks.iter().filter_map(|t| cfa4_bink::audio::Decoder::new(t.sample_rate, t.channels, t.dct, b.tag[3]).ok()).collect();
    for i in 0..b.frame_count().min(16) {
        let Ok(f) = b.frame(i) else { continue };
        let _ = v.decode(f.video);
        for (t, pkt) in f.audio {
            if let Some(d) = a.get_mut(t) {
                let _ = d.decode(pkt);
            }
        }
    }
}

pub fn lagarith(data: &[u8]) {
    let mut i = Input::new(data);
    let (w, h) = (i.side(), i.side());
    let bits = [24u16, 32][usize::from(i.byte() & 1)];
    if let Ok(mut d) = cfa4_lagarith::Decoder::new(w, h, bits) {
        let _ = d.decode(i.rest());
    }
}

pub fn svq3(data: &[u8]) {
    let mut i = Input::new(data);
    let n = usize::from(i.byte() % 64);
    let extra: Vec<u8> = (0..n).map(|_| i.byte()).collect();
    if let Ok(mut d) = cfa4_svq3::Decoder::new(0, 0, &extra) {
        let _ = d.decode(i.rest(), 0);
        let _ = d.decode(i.rest(), 1);
        let _ = d.flush();
    }
}
pub fn pgs(data: &[u8]) {
    let _ = cfa4_pgs::parse_sup(data);
    let _ = cfa4_pgs::Decoder::new().feed_block(0, data);
}
pub fn svq1(data: &[u8]) {
    let mut d = cfa4_svq1::Decoder::new(16, 16, false);
    let _ = d.decode(data);
    let _ = d.decode(data);
}
pub fn msmpeg4(data: &[u8]) {
    for version in [cfa4_msmpeg4::Version::V1, cfa4_msmpeg4::Version::V2, cfa4_msmpeg4::Version::V3] {
        if let Ok(mut d) = cfa4_msmpeg4::Decoder::with_version(version, 32, 32) {
            let _ = d.decode(data);
            let _ = d.decode(data);
        }
    }
}
pub fn dvbsub(data: &[u8]) {
    let mut d = cfa4_dvbsub::Decoder::accept_all();
    let _ = d.decode(data);
    let _ = d.decode(data);
}
pub fn vobsub(data: &[u8]) {
    let _ = cfa4_vobsub::decode_spu(data);
    let _ = cfa4_vobsub::split_sub(data, None);
    let _ = cfa4_vobsub::Idx::parse(data);
    let _ = cfa4_vobsub::inflate_block(data);
}
pub fn indeo45(data: &[u8]) {
    for codec in [cfa4_indeo45::Codec::Indeo4, cfa4_indeo45::Codec::Indeo5] {
        let mut d = cfa4_indeo45::Decoder::new(codec);
        let _ = d.decode(data);
        let _ = d.decode(data);
    }
}
pub fn msvideo(data: &[u8]) {
    // the first bytes pick the codec and the layout, the rest is a run of packets
    let (head, body) = data.split_at(data.len().min(4));
    let &[sel, w, h, pal] = head else { return };
    let (w, h) = (4 + u32::from(w) % 60, 4 + u32::from(h) % 60);
    let palette: Vec<u8> = (0..1024).map(|i| (i as u8).wrapping_mul(pal | 1)).collect();
    let (bits1, bits2) = ([8u16, 16][usize::from(sel & 1)], [1u16, 4, 8, 24][usize::from(sel >> 1 & 3)]);
    let mut v1 = cfa4_msvideo::video1::Decoder::new(w, h, bits1, &palette);
    let mut rle = cfa4_msvideo::rle::Decoder::new(w, h, bits2, &palette);
    for pkt in body.chunks(1 + usize::from(sel >> 3) * 8 + 24) {
        if let Ok(d) = &mut v1 {
            let _ = d.decode(pkt);
        }
        if let Ok(d) = &mut rle {
            let _ = d.decode(pkt);
        }
    }
}
pub fn indeo3(data: &[u8]) {
    let mut d = cfa4_indeo3::Decoder::new();
    let _ = d.decode(data);
    let _ = d.decode(data);
}

pub fn magicyuv(data: &[u8]) {
    let _ = cfa4_magicyuv::Decoder::new().decode(data);
}

pub fn g729(data: &[u8]) {
    let _ = cfa4_g729::decode_file(data);
}

pub fn ilbc(data: &[u8]) {
    let _ = cfa4_ilbc::parse_header(data);
    let _ = cfa4_ilbc::decode_file(data);
}

pub fn musepack(data: &[u8]) {
    let _ = cfa4_musepack::probe(data);
    let _ = cfa4_musepack::decode_file(data);
}

pub fn acm(data: &[u8]) {
    let _ = cfa4_acm::probe(data);
    let _ = cfa4_acm::decode_file(data);
}

pub fn roq(data: &[u8]) {
    let _ = cfa4_roq::probe(data);
    let Ok(s) = cfa4_roq::parse(data) else { return };
    if let Some(ch) = s.audio_channels {
        for a in s.audio.iter().take(64) {
            let _ = cfa4_roq::decode_audio(a.of(data), ch);
        }
    }
    if s.width.saturating_mul(s.height) <= 1 << 20 {
        if let Ok(mut d) = cfa4_roq::Decoder::new(s.width, s.height) {
            for v in s.video.iter().take(16) {
                let _ = d.decode(v.of(data));
            }
        }
    }
}

pub fn mve(data: &[u8]) {
    let _ = cfa4_mve::probe(data);
    let Ok(m) = cfa4_mve::parse(data) else { return };
    if let Some(a) = &m.audio {
        for p in m.audio_packets.iter().take(64) {
            let _ = cfa4_mve::decode_audio(a, p.of(data));
        }
    }
    if m.width.saturating_mul(m.height) <= 1 << 20 {
        if let Ok(mut d) = cfa4_mve::Decoder::new(m.width, m.height, m.bpp16) {
            for v in m.video.iter().take(16) {
                let input = cfa4_mve::Input {
                    format: v.format,
                    send_buffer: v.send_buffer,
                    video: v.video.of(data),
                    decode_map: v.decode_map.of(data),
                    skip_map: v.skip_map.of(data),
                    palette: v.palette.as_deref(),
                };
                let _ = d.decode(&input);
            }
        }
    }
}

pub fn thp(data: &[u8]) {
    let _ = cfa4_thp::probe(data);
    let Ok(m) = cfa4_thp::parse(data) else { return };
    for v in m.video.iter().take(4) {
        let _ = cfa4_thp::jpeg::decode(v.of(data));
    }
    if let Some(a) = m.audio {
        let mut d = cfa4_thp::AudioDecoder::new();
        for p in m.audio_packets.iter().take(64) {
            let _ = d.decode(p.of(data), a.channels);
        }
    }
}

pub fn hvqm4(data: &[u8]) {
    let Ok(index) = cfa4_hvqm4::video_packets(data) else { return };
    let Ok(header) = cfa4_hvqm4::Header::parse(data) else { return };
    let info = header.video();
    if u32::from(info.width()) * u32::from(info.height()) > 1 << 20 {
        return;
    }
    if let Ok(mut d) = cfa4_hvqm4::VideoPacketDecoder::new(info) {
        for p in index.iter().take(8) {
            if d.decode(p.kind, p.display_index, p.of(data)).is_err() {
                break;
            }
        }
    }
    if let Ok(mut a) = cfa4_hvqm4::SliceAudioDecoder::with_buffer(data, 1, vec![0i16; 1 << 16]) {
        for _ in 0..64 {
            if !matches!(a.next_block(), Ok(Some(_))) {
                break;
            }
        }
    }
}

pub fn mobiclip(data: &[u8]) {
    let _ = cfa4_mobiclip::probe(data);
    let Ok(m) = cfa4_mobiclip::parse(data) else { return };
    if m.width.saturating_mul(m.height) <= 1 << 20 {
        if let Ok(mut d) = cfa4_mobiclip::Decoder::new(m.width, m.height) {
            for p in m.video.iter().take(8) {
                let _ = d.decode(&p.data);
            }
        }
    }
    if let Some(a) = &m.audio {
        let ch = a.channels as usize;
        let mut fast = cfa4_mobiclip::FastAudio::new(ch.min(8));
        for p in a.packets.iter().take(64) {
            match a.codec {
                cfa4_mobiclip::AudioCodec::FastAudio => drop(fast.decode(p)),
                cfa4_mobiclip::AudioCodec::ImaMoflex => drop(cfa4_mobiclip::decode_ima(p, ch)),
                cfa4_mobiclip::AudioCodec::PcmS16le => drop(cfa4_mobiclip::decode_pcm(p, ch)),
            }
        }
    }
}
pub fn qdmc(data: &[u8]) {
    // a configuration, and blocks decoded with a valid one built from the first bytes
    let _ = cfa4_qdmc::Decoder::new(data);
    let [ch, fft, rest @ ..] = data else { return };
    let mut e = Vec::new();
    e.extend_from_slice(&12u32.to_be_bytes());
    e.extend_from_slice(b"frmaQDMC");
    e.extend_from_slice(&36u32.to_be_bytes());
    e.extend_from_slice(b"QDCA");
    let fft = 64u32 << (fft % 3);
    for v in [1, u32::from(ch % 2) + 1, 11025u32 << (fft.trailing_zeros() - 6), 48000, fft * 16, fft, 700] {
        e.extend_from_slice(&v.to_be_bytes());
    }
    e.extend_from_slice(&[0; 8]);
    if let Ok(mut d) = cfa4_qdmc::Decoder::new(&e) {
        for packet in rest.chunks(700).take(4) {
            let _ = d.decode(packet);
        }
    }
}
pub fn qdm2(data: &[u8]) {
    // a configuration, and blocks decoded with a valid one built from the first bytes
    let _ = cfa4_qdm2::Decoder::new(data);
    let [ch, fft, block, rest @ ..] = data else { return };
    let mut e = Vec::new();
    e.extend_from_slice(&12u32.to_be_bytes());
    e.extend_from_slice(b"frmaQDM2");
    e.extend_from_slice(&44u32.to_be_bytes());
    e.extend_from_slice(b"QDCA");
    let fft = 128u32 << (fft % 3);
    for v in [1, u32::from(ch % 2) + 1, 44100, 48000, fft * 16, fft, 256 + u32::from(*block) * 8] {
        e.extend_from_slice(&v.to_be_bytes());
    }
    if let Ok(mut d) = cfa4_qdm2::Decoder::new(&e) {
        for packet in rest.chunks(2048).take(4) {
            let _ = d.decode(packet);
        }
    }
}
pub fn amv(data: &[u8]) {
    // a file: its chunks decode, whatever they hold
    if let Ok(a) = cfa4_amv::Amv::parse(data) {
        if let Ok(d) = cfa4_amv::Decoder::new(a.width.min(64), a.height.min(64)) {
            for c in a.video.iter().take(4) {
                let _ = d.decode(data.get(c.offset..c.offset + c.len).unwrap_or(&[]));
            }
        }
        for c in a.audio.iter().take(4) {
            let _ = cfa4_amv::decode_audio(data.get(c.offset..c.offset + c.len).unwrap_or(&[]));
        }
    }
    // a bare chunk
    if let Ok(d) = cfa4_amv::Decoder::new(32, 24) {
        let _ = d.decode(data);
    }
    let _ = cfa4_amv::decode_audio(data);
}

pub fn adx(data: &[u8]) {
    let _ = cfa4_adx::decode_file(data);
}

/// CFX expressions: the bytes as source text, compiled for a volume and a point schema, and the
/// programs that compile are run on a few elements with a small fuel budget.
pub fn cfx(data: &[u8]) {
    use cfa4_cfx::{Context, Env, Schema, Ty, Value};
    let src = String::from_utf8_lossy(data);
    for context in [Context::Volume, Context::Points] {
        let schema = Schema {
            context,
            attrs: vec![
                ("density".into(), Ty::Float),
                ("temperature".into(), Ty::Float),
                ("color".into(), Ty::Vec3),
                ("mask".into(), Ty::Float),
                ("n".into(), Ty::Int),
                ("flag".into(), Ty::Bool),
            ],
        };
        let Ok(program) = cfa4_cfx::compile(&src, &schema) else { continue };
        let mut vm = program.new_vm();
        let inputs: Vec<Value> = schema.attrs.iter().map(|(_, t)| Value::zero(*t)).collect();
        for k in 0..3 {
            let env = Env { p: [k as f32 * 3.7, -1.5, 1e30], ijk: [k, -k, i32::MAX], voxel_size: 0.1, id: k };
            let mut outputs = inputs.clone();
            let _ = program.run(&mut vm, 2_000, &env, &[], &inputs, &mut outputs);
        }
    }
}

/// Property expressions (CFA4-VFX-001 VFX-4): the bytes as expression text, syntax-checked and, when it
/// passes, evaluated at two times with a host that has no properties. The work budgets of `cfa4-expr`
/// must end every input with a value or an error, never a panic or a hang.
pub fn expr(data: &[u8]) {
    use cfa4_expr::{Evaluation, NoHost, Value, check_syntax, evaluate};
    let text = String::from_utf8_lossy(data);
    if check_syntax(&text).is_err() {
        return;
    }
    for t in [0.0, 1.25] {
        let e = Evaluation {
            text: &text,
            time: cfa4_time::Tick::from_seconds_f64(t),
            value: Value::Vec(vec![1.0, 2.0]),
            property: "layer/position",
            property_uid: 1,
            layer_index: 1,
            frame_duration: 0.04,
            host: &NoHost,
        };
        let _ = evaluate(&e);
    }
}

pub fn hca(data: &[u8]) {
    let _ = cfa4_hca::decode_file(data, None);
    let _ = cfa4_hca::decode_file(data, Some(cfa4_hca::Key { key: 0xCF22_2F1F_E074_8978, subkey: 0x3B8E }));
}

pub fn twinvq(data: &[u8]) {
    if let Ok(s) = cfa4_twinvq::parse(data) {
        let _ = cfa4_twinvq::decode(data, &s);
    }
    // MetaSound: the first 16 bytes stand for the format extradata, the next two for the block size
    if let (Some(extra), Some(a)) = (data.get(..16), data.get(16..18)) {
        let align = usize::from(u16::from_le_bytes([a[0], a[1]]));
        if let Ok(s) = cfa4_twinvq::parse_metasound(extra, align) {
            let _ = cfa4_twinvq::decode(data.get(18..).unwrap_or(&[]), &s);
        }
    }
}

pub fn yamaha_oki(data: &[u8]) {
    use cfa4_yamaha_oki::{Kind, State};
    for kind in [Kind::Yamaha, Kind::Oki] {
        for channels in 1..=2 {
            if let Some(mut s) = State::new(kind, channels) {
                let mut out = vec![Vec::new(); channels];
                s.decode(data, &mut out);
            }
        }
    }
}
pub fn nstream(data: &[u8]) {
    if let Ok(s) = cfa4_nstream::parse(data) {
        let _ = cfa4_nstream::decode(data, &s);
    }
}

pub fn shorten(data: &[u8]) {
    let _ = cfa4_shorten::probe(data);
    let _ = cfa4_shorten::decode_file(data);
}

/// TAK: the whole-file decoder, and a STREAMINFO block followed by frames for the packet decoder.
pub fn tak(data: &[u8]) {
    let _ = cfa4_tak::probe(data);
    let _ = cfa4_tak::decode_file(data);
    let mut ps = packets(data);
    let info = ps.next().and_then(|b| cfa4_tak::parse_streaminfo_block(b).ok());
    let mut d = cfa4_tak::Decoder::new(info);
    for p in ps {
        let _ = d.decode(p);
    }
}

/// Smacker: the whole file through the frame table, each frame's parts, the video decoder and
/// every audio track.
pub fn smacker(data: &[u8]) {
    let _ = cfa4_smacker::probe(data);
    let Ok(smk) = cfa4_smacker::Smk::parse(data) else { return };
    let mut dec = cfa4_smacker::Decoder::new(&smk).ok();
    for i in 0..smk.frames.min(64) {
        let parts = smk.split(data, i);
        for (slot, track) in smk.tracks.iter().enumerate() {
            if let (Some(t), Some(chunk)) = (track, parts.audio.get(slot).copied().flatten()) {
                let _ = cfa4_smacker::decode_audio(t, chunk);
            }
        }
        match (dec.as_mut(), parts.video, parts.palette) {
            (Some(d), Some(v), _) => {
                let _ = d.decode(parts.palette, v);
                std::hint::black_box(d.rgba());
            }
            // a frame whose video is lost keeps its palette update
            (Some(d), None, Some(p)) => {
                let _ = d.update_palette(p);
            }
            _ => {}
        }
    }
}

pub fn avs2(data: &[u8]) {
    let _ = (cfa4_avs2::probe(data), cfa4_avs2::stream_info(data));
    let _ = cfa4_avs2::SequenceHeader::parse(data);
    let mut d = cfa4_avs2::Decoder::new();
    for (tag, p) in cfa4_avs2::split_packets(data).into_iter().take(16).enumerate() {
        let _ = d.decode(p, tag as i64);
    }
    let _ = d.flush();
}

pub fn avs3(data: &[u8]) {
    let _ = (cfa4_avs3::probe(data), cfa4_avs3::stream_info(data));
    let _ = cfa4_avs3::SequenceHeader::parse(data);
    let mut d = cfa4_avs3::Decoder::new();
    for (tag, p) in cfa4_avs3::split_packets(data).into_iter().take(16).enumerate() {
        let _ = d.decode(p, tag as i64);
    }
    let _ = d.flush();
}

pub fn cinepak(data: &[u8]) {
    let mut i = Input::new(data);
    let (w, h) = (i.side(), i.side());
    let bits = [8u16, 24][usize::from(i.byte() & 1)];
    if let Ok(mut d) = cfa4_cinepak::Decoder::new(w, h, bits) {
        d.set_palette_bgr0(&data[..data.len().min(1024)]);
        for pkt in packets(i.rest()) {
            if let Ok(p) = d.decode(pkt) {
                std::hint::black_box(p.to_rgba());
            }
        }
    }
}

/// `cfa4_dvd::author` reads a VOB (2048-byte packs) written by our muxer and rewrites its navigation
/// packs in place; the first bytes of the input pick the title set so every audio kind, both video
/// systems and chapter lists are reached.
pub fn dvd(data: &[u8]) {
    use cfa4_dvd::{Audio, AudioKind, Timing, TitleSetSpec};
    let mut i = Input::new(data);
    let (a, b) = (i.byte(), i.byte());
    let audio = (0..usize::from(a & 3))
        .map(|n| Audio {
            kind: [AudioKind::Ac3, AudioKind::Lpcm, AudioKind::Mpeg][(usize::from(b) + n) % 3],
            channels: 1 + (b >> 4) % 8,
            language: if b & 1 == 0 { Some(*b"en") } else { None },
            lpcm_bits: [16, 20, 24][usize::from(b >> 2) % 3],
            lpcm_rate: [48_000, 96_000][usize::from(b >> 3) & 1],
        })
        .collect();
    let spec = TitleSetSpec {
        timing: if a & 4 == 0 { Timing::Pal } else { Timing::Ntsc },
        widescreen: a & 8 != 0,
        width: [720, 704, 352][usize::from(a >> 4) % 3],
        audio,
        subtitles: vec![*b"en"; usize::from(b >> 6)],
        region_mask: 0,
        chapters: vec![0, u64::from(b) * 90_000, u64::from(a) * 900_000],
    };
    let mut vob = std::io::Cursor::new(i.rest().to_vec());
    let _ = cfa4_dvd::author(&mut vob, &spec);
}

/// A header asking for more than `MAX_FLIC_PIXELS` is skipped, as for VP8: a 128-byte file may ask
/// for a picture of up to 64 Mpixel (the decoder's cap), and `rgba()` per packet then allocates
/// ~256 MiB each time, a `slow-unit` of several seconds (valid, not a crash).
const MAX_FLIC_PIXELS: u64 = 1 << 20;

pub fn flic(data: &[u8]) {
    let _ = cfa4_flic::probe(data);
    let Ok(h) = cfa4_flic::Header::parse(data) else { return };
    if u64::from(h.width) * u64::from(h.height) > MAX_FLIC_PIXELS {
        return;
    }
    let Ok(mut d) = cfa4_flic::Decoder::new(&h) else { return };
    for pkt in packets(data.get(128..).unwrap_or_default()) {
        let _ = d.decode(pkt);
        std::hint::black_box(d.rgba());
    }
}

pub fn indeo(data: &[u8]) {
    let mut i = Input::new(data);
    let (w, h) = (i.side(), i.side());
    if let Ok(mut d) = cfa4_indeo::ir2::Decoder::new(w, h) {
        for pkt in packets(i.rest()) {
            let _ = d.decode(pkt);
        }
    }
}

// ---------------------------------------------------------------- projects and interchange (B5)

pub fn project(data: &[u8]) {
    if let Ok(p) = cfa4_project::Project::from_json(&utf8(data)) {
        std::hint::black_box(Arc::new(p));
    }
}

pub fn interchange(data: &[u8]) {
    let mut i = Input::new(data);
    let pick = usize::from(i.byte());
    let formats = cfa4_interchange::Format::ALL;
    let Some(&format) = formats.get(pick % formats.len()) else { return };
    let _ = cfa4_interchange::detect(i.rest(), None);
    let _ = cfa4_interchange::import(i.rest(), format, None);
}

pub fn captions(data: &[u8]) {
    let mut i = Input::new(data);
    let pick = usize::from(i.byte());
    let formats = cfa4_captions::Format::ALL;
    let Some(&format) = formats.get(pick % formats.len()) else { return };
    let _ = cfa4_captions::parse(i.rest(), format);
}

/// Plan Review (PLR-F2): two plan texts (split at the first NUL; invalid UTF-8 becomes U+FFFD, as it does
/// in the JSON that reaches the store), an anchor on every section of the first plan with hostile
/// offsets, re-anchoring in the second, and the diff of the two. None of it may panic.
pub fn plan_review(data: &[u8]) {
    let mut i = Input::new(data);
    let (start, end) = (usize::from(i.u16()), usize::from(i.u16()));
    let rest = i.rest();
    let split = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
    let (a, b) = rest.split_at(split);
    let sub = |bytes: &[u8]| cfa4_plan_review::PlanSubmission { content: String::from_utf8_lossy(bytes).into_owned(), fields: Default::default() };
    let b = b.get(1..).unwrap_or(&[]);
    let (Ok(old), Ok(new)) = (cfa4_plan_review::validate_submission(&sub(a)), cfa4_plan_review::validate_submission(&sub(b))) else { return };
    for section in &old.model.sections {
        for (s, e) in [(start, end), (start % 7, start % 7 + end), (usize::MAX, usize::MAX), (0, usize::MAX)] {
            if let Ok(anchor) = cfa4_plan_review::make_anchor(section, s, e) {
                let _ = cfa4_plan_review::reanchor(&anchor, &new.model);
            }
        }
    }
    let _ = cfa4_plan_review::diff_plans(&old, &new);
}

/// USF subtitles (CB-M.10): a whole file, a Matroska header and a Matroska block.
pub fn usf(data: &[u8]) {
    let mut i = Input::new(data);
    let pick = i.byte();
    let rest = i.rest();
    match pick % 3 {
        0 => {
            let _ = cfa4_captions::usf::parse_bytes(rest);
        }
        1 => {
            let _ = cfa4_captions::usf::Header::parse(rest);
        }
        _ => {
            let h = cfa4_captions::usf::Header::default();
            if let (Some(start), Some(len)) = (cfa4_captions::parse_clock("0:01"), cfa4_captions::parse_clock("0:02")) {
                let _ = h.decode_block(rest, start, Some(len));
            }
        }
    }
}

/// Recipe parser and registry (F1, layer A): every input goes through the full import path, and a
/// rejected one must leave the registry as it was.
pub fn recipe(data: &[u8]) {
    let mut reg = cfa4_recipe::Registry::new();
    let before = reg.len();
    if reg.import_bytes(data).is_err() {
        assert_eq!(reg.len(), before);
    }
}

pub fn credits(data: &[u8]) {
    let _ = cfa4_credits::read(data, &cfa4_credits::Styling::default());
}

pub fn graphics_template(data: &[u8]) {
    let _ = cfa4_project::gtemplate::GraphicsTemplate::from_bytes(data);
}

/// A harness: takes the fuzzer's bytes, returns when the parser is done.
pub type Target = fn(&[u8]);

/// Every harness, by target name (`fuzz_targets/<name>.rs`) and the crate it covers.
pub const TARGETS: &[(&str, &str, Target)] = &[
    ("isobmff", "cfa4-isobmff", isobmff),
    ("matroska", "cfa4-matroska", matroska),
    ("mxf", "cfa4-mxf", mxf),
    ("model3d", "cfa4-model3d", model3d),
    ("avi", "cfa4-avi", avi),
    ("mpegts", "cfa4-mpegts", mpegts),
    ("ogg", "cfa4-ogg", ogg),
    ("st2110", "cfa4-st2110", st2110),
    ("tta", "cfa4-tta", tta),
    ("qcelp", "cfa4-qcelp", qcelp),
    ("crypt", "cfa4-crypt", crypt),
    ("hdrvivid", "cfa4-hdrvivid", hdrvivid),
    ("ape", "cfa4-ape", ape),
    ("wavpack", "cfa4-wavpack", wavpack),
    ("anc", "cfa4-anc", anc),
    ("bluray", "cfa4-bluray", bluray),
    ("dsd", "cfa4-dsd", dsd),
    ("twinvq", "cfa4-twinvq", twinvq),
    ("amr", "cfa4-amr", amr),
    ("av2", "cfa4-av2", av2),
    ("vvc", "cfa4-vvc", vvc),
    ("canopus", "cfa4-canopus", canopus),
    ("theora", "cfa4-theora", theora),
    ("dirac", "cfa4-dirac", dirac),
    ("speex", "cfa4-speex", speex),
    ("cfb", "cfa4-cfb", cfb),
    ("brush", "cfa4-brush", brush),
    ("heif", "cfa4-heif", heif),
    ("psd", "cfa4-media", psd),
    ("ora", "cfa4-media", ora),
    ("dcp", "cfa4-dcp", dcp),
    ("iab", "cfa4-iab", iab),
    ("dv", "cfa4-dv", dv),
    ("lcevc", "cfa4-lcevc", lcevc),
    ("h264", "cfa4-h264", h264),
    ("hevc", "cfa4-hevc", hevc),
    ("mpeg2v", "cfa4-mpeg2v", mpeg2v),
    ("vp8", "cfa4-vp8", vp8),
    ("vp9", "cfa4-vp9", vp9),
    ("yamaha_oki", "cfa4-yamaha-oki", yamaha_oki),
    ("av1", "cfa4-av1", av1),
    ("prores", "cfa4-prores", prores),
    ("dnx", "cfa4-dnx", dnx),
    ("cineform", "cfa4-cineform", cineform),
    ("apv", "cfa4-apv", apv),
    ("j2k", "cfa4-j2k", j2k),
    ("jxl", "cfa4-jxl", jxl),
    ("dng", "cfa4-dng", dng),
    ("hap", "cfa4-hap", hap),
    ("tsnc", "cfa4-tsnc", tsnc),
    ("utvideo", "cfa4-utvideo", utvideo),
    ("huffyuv", "cfa4-huffyuv", huffyuv),
    ("ffv1", "cfa4-ffv1", ffv1),
    ("aac", "cfa4-aac", aac),
    ("ac3", "cfa4-ac3", ac3),
    ("mpa", "cfa4-mpa", mpa),
    ("dts", "cfa4-dts", dts),
    ("truehd", "cfa4-truehd", truehd),
    ("opus", "cfa4-opus", opus),
    ("adpcm", "cfa4-adpcm", adpcm),
    ("auro", "cfa4-auro", auro),
    ("cinema_digest", "cfa4-cinema-pkg", cinema_digest),
    ("cinema_vtfp", "cfa4-cinema-pkg", cinema_vtfp),
    ("cinema_dcnc", "cfa4-cinema-pkg", cinema_dcnc),
    ("cinema_drive", "cfa4-cinema-pkg", cinema_drive),
    ("realmedia", "cfa4-realmedia", realmedia),
    ("realaudio", "cfa4-realaudio", realaudio),
    ("realvideo", "cfa4-realvideo", realvideo),
    ("sstp", "cfa4-sstp", sstp),
    ("evc", "cfa4-evc", evc),
    ("ac4", "cfa4-ac4", ac4),
    ("audiovivid", "cfa4-audiovivid", audiovivid),
    ("cavs", "cfa4-cavs", cavs),
    ("lagarith", "cfa4-lagarith", lagarith),
    ("svq3", "cfa4-svq3", svq3),
    ("svq1", "cfa4-svq1", svq1),
    ("pgs", "cfa4-pgs", pgs),
    ("msmpeg4", "cfa4-msmpeg4", msmpeg4),
    ("dvbsub", "cfa4-dvbsub", dvbsub),
    ("vobsub", "cfa4-vobsub", vobsub),
    ("indeo45", "cfa4-indeo45", indeo45),
    ("indeo3", "cfa4-indeo3", indeo3),
    ("bink", "cfa4-bink", bink),
    ("magicyuv", "cfa4-magicyuv", magicyuv),
    ("msvideo", "cfa4-msvideo", msvideo),
    ("g729", "cfa4-g729", g729),
    ("mace", "cfa4-mace", mace),
    ("truespeech", "cfa4-truespeech", truespeech),
    ("ilbc", "cfa4-ilbc", ilbc),
    ("musepack", "cfa4-musepack", musepack),
    ("shorten", "cfa4-shorten", shorten),
    ("adx", "cfa4-adx", adx),
    ("cfx", "cfa4-cfx", cfx),
    ("expr", "cfa4-expr", expr),
    ("acm", "cfa4-acm", acm),
    ("roq", "cfa4-roq", roq),
    ("mve", "cfa4-mve", mve),
    ("thp", "cfa4-thp", thp),
    ("hvqm4", "cfa4-hvqm4", hvqm4),
    ("mobiclip", "cfa4-mobiclip", mobiclip),
    ("nstream", "cfa4-nstream", nstream),
    ("amv", "cfa4-amv", amv),
    ("qdm2", "cfa4-qdm2", qdm2),
    ("qdmc", "cfa4-qdmc", qdmc),
    ("hca", "cfa4-hca", hca),
    ("tak", "cfa4-tak", tak),
    ("smacker", "cfa4-smacker", smacker),
    ("avs2", "cfa4-avs2", avs2),
    ("avs3", "cfa4-avs3", avs3),
    ("cinepak", "cfa4-cinepak", cinepak),
    ("dvd", "cfa4-dvd", dvd),
    ("flic", "cfa4-flic", flic),
    ("indeo", "cfa4-indeo", indeo),
    ("project", "cfa4-project", project),
    ("interchange", "cfa4-interchange", interchange),
    ("captions", "cfa4-captions", captions),
    ("usf", "cfa4-captions", usf),
    ("credits", "cfa4-credits", credits),
    ("recipe", "cfa4-recipe", recipe),
    ("plan_review", "cfa4-plan-review", plan_review),
    ("graphics_template", "cfa4-project", graphics_template),
];

#[cfg(test)]
mod smoke;

/// MACE: random packets of random sizes through one decoder of each version and channel count.
pub fn mace(data: &[u8]) {
    let (head, body) = data.split_at(data.len().min(1));
    let sel = head.first().copied().unwrap_or(0);
    let version = if sel & 1 == 0 { cfa4_mace::Version::Mace3 } else { cfa4_mace::Version::Mace6 };
    let Ok(mut d) = cfa4_mace::Decoder::new(version, 1 + usize::from(sel >> 1 & 1)) else { return };
    for pkt in body.chunks(1 + usize::from(sel >> 2) % 64) {
        let _ = d.decode(pkt);
    }
}
/// TrueSpeech: random packets of random sizes through one decoder.
pub fn truespeech(data: &[u8]) {
    let mut d = cfa4_truespeech::Decoder::new();
    let (head, body) = data.split_at(data.len().min(1));
    let step = 1 + head.first().map_or(0, |&b| usize::from(b)) % 96;
    for pkt in body.chunks(step) {
        let _ = d.decode(pkt);
    }
}
