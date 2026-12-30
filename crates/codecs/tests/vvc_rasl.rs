//! Leading pictures and output flags of H.266/VVC streams (ADR 0013, VVC-02, VVC-TEST-001/005):
//! a stream that starts at a CRA picture has RASL pictures that cannot be decoded and are not
//! shown; the frames that are shown must be the ones FFmpeg's native decoder shows, in the same
//! order, in a raw file and through the seek cache.
//!
//! Needs `scripts/dev/vvc-decoder.py build` and `fixtures` and an FFmpeg with the `vvc` decoder;
//! otherwise the tests report SKIPPED (a failure under `CFA4_REQUIRE_VVC_ORACLE=1`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use cfa4_codecs::vvc_external::{self, VvcAnnexBSource};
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

fn helper() -> Option<PathBuf> {
    if let Some(p) = vvc_external::configured_helper() {
        return Some(p);
    }
    let exe = root().join("target/vvc-decoder/bin/cfa4-vvc-decode");
    exe.is_file().then_some(exe)
}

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

fn fixture(name: &str) -> Option<Vec<u8>> {
    std::fs::read(root().join("target/fixtures/vvc").join(name)).ok()
}

fn packed(f: &VideoFrame) -> Vec<u8> {
    match &f.data {
        PixelData::Yuv16 { planes, .. } => planes.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect(),
        PixelData::Yuv8 { planes, .. } => planes.iter().flat_map(|p| p.iter().copied()).collect(),
        _ => panic!("unexpected pixel data"),
    }
}

/// FFmpeg's output frames of `data` (a raw Annex B stream), 4:2:0 of `w` x `h` with `bits` (8 or 10) bits.
fn oracle(ff: &Path, data: &[u8], w: usize, h: usize, bits: usize) -> Vec<Vec<u8>> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("cfa4-vvc-rasl-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("in.266");
    std::fs::write(&path, data).unwrap();
    let out = Command::new(ff)
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-f", "rawvideo", "-pix_fmt", if bits == 8 { "yuv420p" } else { "yuv420p10le" }, "-"])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    let size = (w * h + 2 * w.div_ceil(2) * h.div_ceil(2)) * if bits == 8 { 1 } else { 2 };
    assert!(out.stdout.len().is_multiple_of(size), "{} bytes of oracle output", out.stdout.len());
    out.stdout.chunks(size).map(<[u8]>::to_vec).collect()
}

/// The access units `from..` of an Annex B stream, as a stream.
fn tail_from(data: &[u8], from: usize) -> Vec<u8> {
    let aus = cfa4_vvc::annexb_access_units(data);
    aus.iter().skip(from).flat_map(|au| au.nals.iter().flat_map(|n| [0, 0, 0, 1].into_iter().chain(n.iter().copied()))).collect()
}

fn open(data: Vec<u8>, helper: &Path) -> VvcAnnexBSource {
    let reader: cfa4_media::SharedReader = Arc::new(cfa4_media::reader::MemReader(data.into()));
    VvcAnnexBSource::open("rasl.266", reader, helper.to_path_buf()).unwrap()
}

/// Every frame of the source, in order, compared with the oracle; then seeks around.
fn check(ctx: &str, src: &VvcAnnexBSource, want: &[Vec<u8>]) {
    let info = src.info().video.clone().unwrap();
    let rate = info.frame_rate;
    let shown = rate.frame_at(src.info().duration) as usize;
    assert_eq!(shown, want.len(), "{ctx}: the source announces {shown} pictures, FFmpeg shows {}", want.len());
    let n = want.len();
    assert!(n >= 1, "{ctx}: FFmpeg shows no frame");
    let order: Vec<usize> = (0..n).chain([n - 1, 1.min(n - 1), n / 2, 0, n.saturating_sub(2), 3.min(n - 1)]).collect();
    for i in order {
        let f = src.video_frame(cfa4_media::FrameRequest::full(rate.tick_of(i as i64))).unwrap();
        assert!(packed(&f) == want[i], "{ctx}: frame {i} differs from FFmpeg");
    }
}

#[test]
fn a_stream_that_starts_at_a_cra_does_not_show_its_rasl_pictures() {
    let ctx = "vvc_rasl::a_stream_that_starts_at_a_cra";
    let (Some(helper), Some(ff)) = (helper(), ffmpeg()) else { return skip(ctx, "helper or FFmpeg with vvc missing") };
    let Some(full) = fixture("testsrc-330x202-24f-ip8.266") else { return skip(ctx, "fixtures missing") };
    let aus = cfa4_vvc::annexb_access_units(&full);
    // IDR + 7 RADL, then CRA + 7 RASL twice (intra period 8, open GOP)
    let cra = aus
        .iter()
        .position(|au| au.nals.iter().any(|n| cfa4_vvc::NalHeader::parse(n).is_ok_and(|h| h.nal_type == cfa4_vvc::NalType::Cra)))
        .expect("a CRA picture");
    assert!(cra > 0);
    let data = tail_from(&full, cra);
    let want = oracle(&ff, &data, 330, 202, 10);
    assert!(want.len() < 16, "FFmpeg shows the RASL pictures of the leading CRA ({} frames)", want.len());
    let src = open(data, &helper);
    check(ctx, &src, &want);
}

#[test]
fn rasl_pictures_in_the_middle_of_a_stream_are_shown() {
    let ctx = "vvc_rasl::rasl_pictures_in_the_middle";
    let (Some(helper), Some(ff)) = (helper(), ffmpeg()) else { return skip(ctx, "helper or FFmpeg with vvc missing") };
    let Some(full) = fixture("testsrc-330x202-24f-ip8.266") else { return skip(ctx, "fixtures missing") };
    let want = oracle(&ff, &full, 330, 202, 10);
    assert_eq!(want.len(), 24);
    check(ctx, &open(full, &helper), &want);
}

/// The `.bit` file of one stream of the unpacked JVET set (`CFA4_VVC_CONFORMANCE_DIR`, see
/// `vvc_conformance.rs`).
fn conformance_stream(name: &str) -> Option<Vec<u8>> {
    let dir = PathBuf::from(std::env::var_os("CFA4_VVC_CONFORMANCE_DIR")?).join(name);
    let bit = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "bit"))?;
    std::fs::read(bit).ok()
}

/// JVET streams on the output rules: `POUT_A_2` (`pps_output_flag_present_flag` = 1, no output for
/// odd picture order counts), `RAP_A_1` and `RAP_B_1` (CRA at the start and after an end of
/// sequence, with RASL pictures).
#[test]
fn jvet_streams_on_output_and_random_access_rules() {
    let ctx = "vvc_rasl::jvet_streams_on_output_and_random_access_rules";
    let (Some(helper), Some(ff)) = (helper(), ffmpeg()) else { return skip(ctx, "helper or FFmpeg with vvc missing") };
    if std::env::var_os("CFA4_VVC_CONFORMANCE_DIR").is_none() {
        return skip(ctx, "CFA4_VVC_CONFORMANCE_DIR not set (the unpacked JVET FDIS_r1 set)");
    }
    for name in ["POUT_A_2", "RAP_A_1", "RAP_B_1"] {
        let Some(data) = conformance_stream(name) else { return skip(ctx, &format!("{name} not found in CFA4_VVC_CONFORMANCE_DIR")) };
        let src = open(data.clone(), &helper);
        let v = src.info().video.clone().unwrap();
        let bits = if v.pixel_format.contains("8-bit") { 8 } else { 10 };
        let want = oracle(&ff, &data, v.width as usize, v.height as usize, bits);
        check(&format!("{ctx} {name}"), &src, &want);
    }
}
