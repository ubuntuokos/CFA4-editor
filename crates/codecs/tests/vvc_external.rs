//! The external VVC decoder (ADR 0013, VVC-02): the `cfa4-vvc-decode` helper (VVdeC) through the
//! Rust adapter must reproduce the picture data of FFmpeg's native `vvc` decoder bit for bit, in
//! presentation order, for raw Annex B files (with seeks) and for MP4 (`vvc1`/`vvcC`); a
//! misbehaving helper (crash, garbage, hang) and hostile input must be errors, never crashes.
//!
//! Needs `scripts/dev/vvc-decoder.py build` and `fixtures` and an FFmpeg with the `vvc` decoder
//! (`scripts/dev/fetch-ffmpeg.sh`); otherwise the tests report SKIPPED (a failure under
//! `CFA4_REQUIRE_VVC_ORACLE=1`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use cfa4_codecs::video::VideoDecoder;
use cfa4_codecs::vvc_external::{self, ExternalVvcDecoder, VvcAnnexBSource};
use cfa4_frame::{PixelData, VideoFrame};
use cfa4_media::MediaSource;

const REQUIRE_ENV: &str = "CFA4_REQUIRE_VVC_ORACLE";

fn skip(ctx: &str, reason: &str) {
    if std::env::var(REQUIRE_ENV).is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
        panic!("{ctx}: {reason}, and {REQUIRE_ENV}=1 forbids skipping VVC oracle tests");
    }
    eprintln!("SKIPPED ({ctx}): {reason}");
}

fn root() -> PathBuf {
    cfa4_testkit::workspace_root()
}

/// The helper: `CFA4_VVC_DECODER`, or the default build.
fn helper() -> Option<PathBuf> {
    if let Some(p) = vvc_external::configured_helper() {
        return Some(p);
    }
    let exe = root().join("target/vvc-decoder/bin/cfa4-vvc-decode");
    exe.is_file().then_some(exe)
}

/// An FFmpeg that decodes VVC: `CFA4_FFMPEG`, the installed CFA4 FFmpeg, or the system one.
fn ffmpeg() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = std::env::var_os("CFA4_FFMPEG").map(PathBuf::from).into_iter().collect();
    if let Ok(dir) = std::fs::read_dir("/opt/cfa4") {
        let mut v: Vec<PathBuf> = dir.flatten().map(|e| e.path().join("bin/ffmpeg")).collect();
        v.sort();
        cands.extend(v.into_iter().rev());
    }
    cands.push(PathBuf::from("ffmpeg"));
    cands.into_iter().find(|p| {
        Command::new(p).args(["-hide_banner", "-decoders"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.contains(" vvc ")))
    })
}

fn fixture(name: &str) -> Option<PathBuf> {
    let p = root().join("target/fixtures/vvc").join(name);
    p.is_file().then_some(p)
}

/// The oracle: FFmpeg's native decoder, frames in output order as packed planes.
fn oracle_frames(ff: &Path, input: &Path, pix_fmt: &str, w: usize, h: usize, bytes_per_sample: usize) -> Vec<Vec<u8>> {
    let out = Command::new(ff).args(["-v", "error", "-i"]).arg(input).args(["-f", "rawvideo", "-pix_fmt", pix_fmt, "-"]).output().unwrap();
    assert!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    let size = (w * h + 2 * w.div_ceil(2) * h.div_ceil(2)) * bytes_per_sample;
    assert!(size > 0 && out.stdout.len().is_multiple_of(size), "{} bytes of oracle output", out.stdout.len());
    out.stdout.chunks(size).map(<[u8]>::to_vec).collect()
}

/// A frame's planes packed like the oracle's raw video.
fn packed(f: &VideoFrame) -> Vec<u8> {
    match &f.data {
        PixelData::Yuv8 { planes, .. } => planes.iter().flat_map(|p| p.iter().copied()).collect(),
        PixelData::Yuv16 { planes, .. } => planes.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect(),
        _ => panic!("unexpected pixel data"),
    }
}

fn source(name: &str, helper: &Path) -> Option<(VvcAnnexBSource, PathBuf)> {
    let path = fixture(name)?;
    let reader: cfa4_media::SharedReader = Arc::new(cfa4_media::reader::MemReader(std::fs::read(&path).unwrap().into()));
    Some((VvcAnnexBSource::open(name, reader, helper.to_path_buf()).unwrap(), path))
}

#[test]
fn annex_b_source_matches_ffmpeg() {
    let ctx = "vvc_external::annex_b_source_matches_ffmpeg";
    let (Some(helper), Some(ff)) = (helper(), ffmpeg()) else {
        return skip(ctx, "helper (scripts/dev/vvc-decoder.py build) or FFmpeg with vvc missing");
    };
    for (name, pix_fmt, bytes) in [("testsrc-330x202-24f-ip8.266", "yuv420p10le", 2), ("testsrc-330x202-24f-8bit.266", "yuv420p", 1)] {
        let Some((src, path)) = source(name, &helper) else {
            return skip(ctx, "fixtures missing (scripts/dev/vvc-decoder.py fixtures)");
        };
        let info = src.info().video.clone().unwrap();
        assert_eq!((info.width, info.height), (330, 202), "{name}");
        let want = oracle_frames(&ff, &path, pix_fmt, 330, 202, bytes);
        assert_eq!(want.len(), 24);
        let rate = info.frame_rate;
        // in order, then jumping around (seeks back and forward, into leading pictures)
        let order: Vec<usize> = (0..24).chain([20, 3, 12, 0, 7, 8, 9, 15, 1, 23, 16]).collect();
        for i in order {
            let f = src.video_frame(cfa4_media::FrameRequest::full(rate.tick_of(i as i64))).unwrap();
            assert!(packed(&f) == want[i], "{name}: frame {i} differs from FFmpeg");
        }
    }
}

#[test]
fn monochrome_is_decoded() {
    let ctx = "vvc_external::monochrome_is_decoded";
    let Some(helper) = helper() else { return skip(ctx, "helper not built") };
    let Some((src, _)) = source("testsrc-330x202-24f-mono.266", &helper) else { return skip(ctx, "fixture missing") };
    let info = src.info().video.clone().unwrap();
    assert!(info.pixel_format.contains("4:0:0"), "{}", info.pixel_format);
    let f = src.video_frame(cfa4_media::FrameRequest::full(cfa4_time::Tick::ZERO)).unwrap();
    assert_eq!((f.width, f.height), (330, 202));
}

/// An MP4 made from an Annex B stream: samples in decoding order, composition offsets from the
/// picture order counts (negative for the leading pictures), `vvcC` with the parameter sets.
fn mux_mp4(annexb: &[u8]) -> Vec<u8> {
    use cfa4_isobmff::{Brand, Mp4Writer, SampleEntry, TrackConfig, WriteSample, WriterOptions};
    let aus = cfa4_vvc::annexb_access_units(annexb);
    let order = cfa4_vvc::poc::presentation_order(&aus).unwrap();
    let mut rank = vec![0usize; aus.len()];
    for (r, &i) in order.iter().enumerate() {
        rank[i] = r;
    }
    let is_param = |n: &[u8]| cfa4_vvc::NalHeader::parse(n).is_ok_and(|h| matches!(h.nal_type, cfa4_vvc::NalType::Sps | cfa4_vvc::NalType::Pps));
    let params: Vec<Vec<u8>> = aus[0].nals.iter().filter(|n| is_param(n)).map(|n| n.to_vec()).collect();
    let sps = aus[0].nals.iter().find_map(|n| cfa4_vvc::Sps::parse(n).ok()).unwrap();
    let (w, h) = sps.cropped_size().unwrap();
    let mut vvcc = vec![0u8; 4]; // full box: version and flags
    vvcc.extend(cfa4_vvc::VvcConfig::build(4, &params).unwrap());
    let mut mux = Mp4Writer::new(std::io::Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = mux.add_track(TrackConfig::new(SampleEntry::vvc(vvcc, w as u16, h as u16), 24_000)).unwrap();
    for (i, au) in aus.iter().enumerate() {
        let data: Vec<u8> = au.nals.iter().filter(|n| !is_param(n)).flat_map(|n| (n.len() as u32).to_be_bytes().into_iter().chain(n.iter().copied())).collect();
        let s = WriteSample { data: &data, duration: 1000, composition_offset: (rank[i] as i32 - i as i32) * 1000, is_sync: au.is_random_access() };
        mux.write_sample(t, s).unwrap();
    }
    mux.finish().unwrap().into_inner()
}

#[test]
fn mp4_matches_ffmpeg() {
    let ctx = "vvc_external::mp4_matches_ffmpeg";
    let (Some(helper), Some(ff)) = (helper(), ffmpeg()) else { return skip(ctx, "helper or FFmpeg with vvc missing") };
    let Some(raw) = fixture("testsrc-330x202-24f-ip8.266") else { return skip(ctx, "fixtures missing") };
    let bytes: Arc<[u8]> = mux_mp4(&std::fs::read(&raw).unwrap()).into();
    let want = oracle_frames(&ff, &raw, "yuv420p10le", 330, 202, 2);
    vvc_external::set_helper(Some(helper));
    let src = cfa4_codecs::open_bytes("testsrc.mp4", bytes).unwrap();
    let rate = src.info().video.clone().unwrap().frame_rate;
    for i in (0..24).chain([17, 2, 9, 9, 23, 0]) {
        let f = src.video_frame(cfa4_media::FrameRequest::full(rate.tick_of(i as i64))).unwrap();
        assert!(packed(&f) == want[i], "frame {i} differs from FFmpeg");
    }
}

#[test]
fn hostile_input_through_the_real_helper_does_not_crash() {
    let ctx = "vvc_external::hostile_input_through_the_real_helper_does_not_crash";
    let Some(helper) = helper() else { return skip(ctx, "helper not built") };
    let Some(path) = fixture("testsrc-330x202-24f-ip8.266") else { return skip(ctx, "fixture missing") };
    let data = std::fs::read(&path).unwrap();
    let aus = cfa4_vvc::annexb_access_units(&data);
    let mut dec = ExternalVvcDecoder::new(&helper, 0).unwrap();
    let au_bytes = |i: usize| -> Vec<u8> { aus[i].nals.iter().flat_map(|n| [&[0u8, 0, 0, 1][..], n]).flatten().copied().collect() };
    // garbage, truncation and bit flips, interleaved with good access units
    let good = au_bytes(0);
    let mut cases: Vec<Vec<u8>> = vec![vec![0xff; 100], good[..good.len() / 2].to_vec(), vec![0, 0, 0, 1], vec![0, 0, 0, 1, 0x00, 0x39], Vec::new()];
    for k in 0..16usize {
        let mut m = good.clone();
        let n = m.len();
        m[(k * 977 + 13) % n] ^= 0x5a;
        cases.push(m);
    }
    for (k, c) in cases.iter().enumerate() {
        let _ = dec.decode(c, k as i64); // an error or nothing; never a crash of this process
        // after a reset (what a seek does) a good stream decodes in full
        dec.reset();
        let mut ok = 0;
        for i in 0..aus.len() {
            if let Ok(f) = dec.decode(&au_bytes(i), i as i64) {
                ok += f.len();
            }
        }
        ok += dec.flush().len();
        assert!(ok >= 20, "case {k}: only {ok} frames after hostile input");
        dec.reset();
    }
}

#[test]
fn a_hanging_helper_times_out() {
    // a "helper" that says hello, then never answers
    let ctx = "vvc_external::a_hanging_helper_times_out";
    let script = root().join("target/fixtures/vvc/hang-helper.sh");
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, "#!/bin/sh\nprintf 'CFA4VVCD\\001\\000\\000\\000\\000\\000\\000\\000'\nsleep 30\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let Ok(mut dec) = ExternalVvcDecoder::new(&script, 0) else { return skip(ctx, "no /bin/sh helper") };
    dec.set_request_timeout(std::time::Duration::from_millis(300));
    let t = std::time::Instant::now();
    assert!(dec.decode(&[0, 0, 0, 1, 0, 0x39, 1], 0).is_err());
    assert!(t.elapsed() < std::time::Duration::from_secs(10));
}
