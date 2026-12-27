//! Strict Stream Copy of MP4 sources into Matroska / WebM (SCE-001 P6.1), against files made by ffmpeg.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cfa4_matroska::{Demuxer, ReadSeekSource};

use super::*;
use crate::Progress;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-copy-mp4mkv-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 2 s MP4 with the given encoder arguments; `false` when this ffmpeg lacks an encoder (skipped).
fn make(ffmpeg: &Path, out: &Path, video: &[&str], audio: &[&str]) -> bool {
    let all: Vec<&str> = video.iter().chain(audio).copied().collect();
    if !cfa4_testkit::fixture_encoders_or_skip("MP4 to Matroska Stream Copy", ffmpeg, &all) {
        return false;
    }
    let mut c = Command::new(ffmpeg);
    c.args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=128x96:rate=25", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "2"]);
    if video.is_empty() {
        c.arg("-vn");
    } else {
        c.args(["-map", "0:v"]).args(video).args(["-pix_fmt", "yuv420p"]);
    }
    if audio.is_empty() {
        c.arg("-an");
    } else {
        c.args(["-map", "1:a"]).args(audio);
    }
    let st = c.arg(out).stdin(Stdio::null()).status().unwrap();
    assert!(st.success(), "ffmpeg failed for {}", out.display());
    true
}

fn decodes(ffmpeg: &Path, p: &Path) {
    let o = Command::new(ffmpeg).args(["-v", "error", "-xerror", "-i"]).arg(p).args(["-f", "null", "-"]).output().unwrap();
    assert!(o.status.success() && o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn copy(src: &Path, out: &Path, c: CopyContainer) -> Result<CopyReport, CopyError> {
    stream_copy_strict(&StrictCopyRequest::new(src, out, c), &Progress::default())
}

/// The codec ids of a Matroska file, in track order.
fn codec_ids(p: &Path) -> Vec<String> {
    let f = std::fs::File::open(p).unwrap();
    let d = Demuxer::new(ReadSeekSource::new(&f).unwrap()).unwrap();
    d.file().tracks.iter().map(|t| t.codec_id.clone()).collect()
}

fn check(ffmpeg: &Path, src: &Path, out: &Path, container: CopyContainer, tracks: usize) -> CopyReport {
    let r = copy(src, out, container).unwrap();
    assert_eq!(r.validation.result, "PAYLOAD_BIT_EXACT: PASS");
    assert_eq!(r.tracks.len(), tracks);
    decodes(ffmpeg, out);
    // `export.validate` re-checks the written file against the source
    let v = validate_copy(&StrictCopyRequest::new(src, out, container), &Progress::default()).unwrap();
    assert_eq!(v.result, "PAYLOAD_BIT_EXACT: PASS");
    r
}

const H264: &[&str] = &["-c:v", "libx264", "-preset", "ultrafast", "-g", "25"];
const HEVC: &[&str] = &["-c:v", "libx265", "-preset", "ultrafast", "-g", "25", "-x265-params", "log-level=error"];
const AAC: &[&str] = &["-c:a", "aac", "-b:a", "64k"];
const OPUS: &[&str] = &["-c:a", "libopus", "-b:a", "48k"];
const FLAC: &[&str] = &["-c:a", "flac"];

fn av1(ffmpeg: &Path) -> Option<Vec<&'static str>> {
    let enc = ["libsvtav1", "libaom-av1"].into_iter().find(|e| cfa4_testkit::ffmpeg_has_encoder(ffmpeg, e))?;
    Some(if enc == "libsvtav1" { vec!["-c:v", "libsvtav1", "-preset", "12", "-g", "25"] } else { vec!["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "25"] })
}

#[test]
fn h264_aac_mp4_copies_into_matroska_bit_exact() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("MP4 to Matroska Stream Copy") else { return };
    let d = dir("h264-aac");
    let (src, out) = (d.join("src.mp4"), d.join("out.mkv"));
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    check(&ffmpeg, &src, &out, CopyContainer::Matroska, 2);
    assert_eq!(codec_ids(&out), ["V_MPEG4/ISO/AVC", "A_AAC"]);
}

#[test]
fn hevc_flac_mp4_copies_into_matroska_bit_exact() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("MP4 to Matroska Stream Copy") else { return };
    let d = dir("hevc-flac");
    let (src, out) = (d.join("src.mp4"), d.join("out.mkv"));
    if !make(&ffmpeg, &src, HEVC, FLAC) {
        return;
    }
    check(&ffmpeg, &src, &out, CopyContainer::Matroska, 2);
    assert_eq!(codec_ids(&out), ["V_MPEGH/ISO/HEVC", "A_FLAC"]);
}

#[test]
fn av1_opus_mp4_copies_into_webm_and_matroska() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("MP4 to Matroska Stream Copy") else { return };
    let Some(video) = av1(&ffmpeg) else {
        eprintln!("SKIPPED: this ffmpeg has no AV1 encoder");
        return;
    };
    let d = dir("av1-opus");
    let src = d.join("src.mp4");
    if !make(&ffmpeg, &src, &video, OPUS) {
        return;
    }
    let webm = d.join("out.webm");
    check(&ffmpeg, &src, &webm, CopyContainer::WebM, 2);
    assert_eq!(codec_ids(&webm), ["V_AV1", "A_OPUS"]);
    check(&ffmpeg, &src, &d.join("out.mkv"), CopyContainer::Matroska, 2);
}

#[test]
fn webm_refuses_what_its_subset_does_not_hold() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("MP4 to Matroska Stream Copy") else { return };
    let d = dir("webm-refuse");
    let (src, out) = (d.join("src.mp4"), d.join("out.webm"));
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    let e = copy(&src, &out, CopyContainer::WebM).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::ContainerUnsupported, "{e}");
    assert!(!out.exists(), "nothing is published for a refused copy");
}

#[test]
fn a_track_selection_copies_only_the_chosen_tracks() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("MP4 to Matroska Stream Copy") else { return };
    let d = dir("select");
    let (src, out) = (d.join("src.mp4"), d.join("out.mkv"));
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    let mut req = StrictCopyRequest::new(&src, &out, CopyContainer::Matroska);
    req.tracks = Some(vec![1]);
    let r = stream_copy_strict(&req, &Progress::default()).unwrap();
    assert_eq!(r.tracks.len(), 1);
    assert_eq!(codec_ids(&out), ["A_AAC"]);
}

#[test]
fn opus_head_is_the_identification_header_of_a_dops() {
    let c = cfa4_isobmff::OpusConfig {
        output_channels: 2,
        pre_skip: 312,
        input_sample_rate: 48_000,
        output_gain: 0,
        channel_mapping_family: 0,
        channel_mapping: vec![],
    };
    let h = super::mp4_matroska::opus_head_for_test(&c);
    assert_eq!(&h[..8], b"OpusHead");
    assert_eq!(h[8], 1, "version");
    assert_eq!(h[9], 2, "channels");
    assert_eq!(u16::from_le_bytes([h[10], h[11]]), 312, "pre-skip");
    assert_eq!(u32::from_le_bytes([h[12], h[13], h[14], h[15]]), 48_000, "input rate");
    assert_eq!(h.len(), 19);
}

/// SCE-001 P6.2: `STREAM_COPY_VP9_E2E` for an MP4 source: `vpcC` becomes the VP9 feature metadata and the copy is bit exact.
#[test]
fn vp9_opus_mp4_copies_into_webm() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("MP4 to Matroska Stream Copy") else { return };
    let d = dir("vp9-opus");
    let (src, out) = (d.join("src.mp4"), d.join("out.webm"));
    if !make(&ffmpeg, &src, &["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "25"], OPUS) {
        return;
    }
    check(&ffmpeg, &src, &out, CopyContainer::WebM, 2);
    assert_eq!(codec_ids(&out), ["V_VP9", "A_OPUS"]);
}

#[test]
fn vp9_feature_metadata_lists_profile_level_depth_and_chroma() {
    let c = cfa4_isobmff::VpcConfig { profile: 2, level: 41, bit_depth: 10, chroma_subsampling: 1, ..Default::default() };
    assert_eq!(super::mp4_matroska::vp9_feature_metadata_for_test(&c), [1, 1, 2, 2, 1, 41, 3, 1, 10, 4, 1, 1]);
}
