//! R2-08a of `CFA4-SMART-CUT-RENDER-R2`: a frame-accurate Smart Cut of a Matroska source copies
//! the whole GOPs and re-encodes only the boundary pictures, with the audio copied.
//!
//! FFmpeg (the oracle) makes the sources and decodes the cuts: the copied pictures decode as the
//! source's (framemd5), the re-encoded ones are within the PSNR the verification enforces.

use cfa4_smart_edit::capabilities::{Container, Registry, StreamFormat};
use cfa4_smart_edit::copy_planner::{CutMode, SmartCutPlan, SmartCutRequest, plan_smart_cut};
use cfa4_smart_edit::media_index::{MediaIndex, SourceFingerprint};
use cfa4_smart_edit::plan::{CopyGuarantee, SegmentMode};
use cfa4_smart_edit::timestamp::MediaTime;
use cfa4_testkit::oracle::ffmpeg_or_skip;

use crate::boundary_reencode::BoundaryEncoding;
use crate::boundary_reencode_mkv::{check_mkv_boundary_reencode, execute_mkv_boundary_reencode, plan_mkv_reencode_audio};
use crate::mkv_source::{MkvVideo, index_mkv_video};
use crate::smart_cut_mkv::MkvCopySource;
use crate::smart_cut_mkv_copy_tests::{Audio, H264, framemd5, source, source_at};

fn encoding() -> BoundaryEncoding {
    BoundaryEncoding { threads: 1, ..BoundaryEncoding::default() }
}

/// A frame-accurate plan of the pictures at presentation positions `from..to`.
fn plan(video: &MkvVideo, from: u64, to: u64) -> SmartCutPlan {
    let stream = &video.index;
    let pts = |p: u64| {
        let f = stream.frames.iter().find(|f| f.presentation_index == Some(p)).unwrap();
        MediaTime::new(f.pts.unwrap(), stream.timebase).to_tick().unwrap()
    };
    let media = MediaIndex::new("source", SourceFingerprint { size: 1, modified_ns: None, content_id: None }, vec![stream.clone()]);
    let req = SmartCutRequest {
        stream_id: stream.stream_id,
        in_point: pts(from),
        out_point: pts(to),
        mode: CutMode::FrameAccurate,
        guarantee: CopyGuarantee::BitExact,
        source_container: Container::Matroska,
        output_container: Container::Matroska,
        format: Some(StreamFormat { profile: "main".into(), chroma: "4:2:0".into(), bit_depth: 8 }),
    };
    plan_smart_cut(&Registry::native(), &media, &req, cfa4_smart_edit::capabilities::Policy { allow_experimental: false }).unwrap()
}

#[test]
fn a_frame_accurate_cut_of_h264_in_matroska_re_encodes_only_the_boundaries() {
    let audio = [Audio { encoder: "ac3", layout: "5.1(side)" }];
    let Some(path) = source("frame-accurate-h264-ac3", &H264, &audio, "mkv") else { return };
    frame_accurate_cut(&path, 5, 40);
}

#[test]
fn a_frame_accurate_cut_of_hevc_in_matroska_re_encodes_only_the_boundaries() {
    let video = ["libx265", "-pix_fmt", "yuv420p", "-x265-params", "keyint=12:min-keyint=12:scenecut=0:open-gop=0:bframes=3:log-level=error"];
    let audio = [Audio { encoder: "ac3", layout: "5.1(side)" }];
    let Some(path) = source("frame-accurate-hevc-ac3", &video, &audio, "mkv") else { return };
    frame_accurate_cut(&path, 7, 41);
}

/// Cut presentation positions `from..to` of the Matroska source at `path` frame-accurately and
/// check the output.
fn frame_accurate_cut(path: &std::path::Path, from: u64, to: u64) {
    frame_accurate_cut_with(path, from, to);
}

fn frame_accurate_cut_with(path: &std::path::Path, from: u64, to: u64) {
    let Some(ff) = ffmpeg_or_skip("frame-accurate Matroska cut") else { return };
    let bytes = std::fs::read(path).unwrap();
    let file = cfa4_matroska::open(bytes.as_slice()).unwrap();
    let video = index_mkv_video(&file, bytes.as_slice()).unwrap();
    let p = plan(&video, from, to);
    assert!(p.executable, "{:?}", p.blockers);
    let modes: Vec<SegmentMode> = p.plan.segments.iter().map(|s| s.mode).collect();
    assert!(modes.contains(&SegmentMode::BoundaryReencode) && modes.contains(&SegmentMode::StrictCopy), "{modes:?}");
    let src = MkvCopySource { file: &file, bytes: bytes.as_slice(), video: &video };
    check_mkv_boundary_reencode(&p.plan, &video.index, &src, &encoding()).unwrap();
    let audio = plan_mkv_reencode_audio(&p.plan, &src).unwrap();
    assert_eq!(audio.tracks.len(), 1, "{:?}", audio.dropped);
    let (out, report) = execute_mkv_boundary_reencode(&p.plan, &video.index, &src, &audio, &encoding()).unwrap();
    assert_eq!(report.video.samples, to - from);
    assert_eq!(report.video.copied, p.plan.copied_frames());
    assert_eq!(report.video.reencoded, p.plan.reencoded_frames());
    assert!(report.video.reencoded > 0 && report.video.copied > 0, "{report:?}");
    assert!(report.video.min_psnr.unwrap() >= 30.0, "{report:?}");
    assert!(report.audio_frames[0] > 0);
    // FFmpeg decodes the cut: the planned number of pictures, the copied ones as the source's
    let dir = path.parent().unwrap();
    let cut = dir.join("cut.mkv");
    std::fs::write(&cut, &out).unwrap();
    let (want, got) = (framemd5(&ff, path), framemd5(&ff, &cut));
    assert_eq!(got.len() as u64, to - from);
    let copy = p.plan.segments.iter().find(|s| s.mode == SegmentMode::StrictCopy).unwrap();
    let (first, count) = (copy.presentation.first as usize, copy.presentation.count() as usize);
    let at = first - from as usize;
    assert_eq!(got[at..at + count], want[first..first + count], "the copied pictures decode as the source's");
}

#[test]
fn av1_and_mpeg2_sources_are_refused_before_writing() {
    let video = ["mpeg2video", "-bf", "2", "-g", "12", "-q:v", "4", "-flags", "+cgop", "-sc_threshold", "1000000000"];
    let Some(path) = source("frame-accurate-mpeg2", &video, &[], "mkv") else { return };
    let bytes = std::fs::read(&path).unwrap();
    let file = cfa4_matroska::open(bytes.as_slice()).unwrap();
    let video = index_mkv_video(&file, bytes.as_slice()).unwrap();
    let mut p = plan(&video, 0, 20);
    p.plan.codec = cfa4_smart_edit::capabilities::Codec::Mpeg2Video;
    let src = MkvCopySource { file: &file, bytes: bytes.as_slice(), video: &video };
    assert!(matches!(check_mkv_boundary_reencode(&p.plan, &video.index, &src, &encoding()), Err(crate::smart_cut::SmartCutError::Unsupported { .. })));
}

/// A length-prefixed sample (`length_size` bytes) of `nals`.
fn prefixed(nals: &[&[u8]], length_size: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for n in nals {
        out.extend_from_slice(&(n.len() as u32).to_be_bytes()[4 - usize::from(length_size)..]);
        out.extend_from_slice(n);
    }
    out
}

/// R2-08d: a remux repeats the parameter sets of `CodecPrivate` in its key pictures. They are
/// taken out of the bridge's packets when identical, and refused when they differ.
fn in_band_sets(video_args: &[&str], name: &str) {
    use cfa4_isobmff::CodecConfig;
    let audio = [Audio { encoder: "ac3", layout: "5.1(side)" }];
    let Some(path) = source(name, video_args, &audio, "mkv") else { return };
    let bytes = std::fs::read(&path).unwrap();
    let file = cfa4_matroska::open(bytes.as_slice()).unwrap();
    let video = index_mkv_video(&file, bytes.as_slice()).unwrap();
    let (length_size, sets): (u8, Vec<Vec<u8>>) = match &video.config {
        CodecConfig::Avc(a) => (a.length_size, a.sps.iter().chain(&a.pps).cloned().collect()),
        // the VPS, SPS and PPS arrays only (x265 also puts an SEI into `hvcC`)
        CodecConfig::Hevc(h) => {
            (h.length_size, h.arrays.iter().flat_map(|x| x.nalus.iter().cloned()).filter(|n| matches!((n[0] >> 1) & 0x3f, 32..=34)).collect())
        }
        _ => panic!("not H.264 or HEVC"),
    };
    assert!(!sets.is_empty());
    let sample = file.read_sample(bytes.as_slice(), video.track, 0).unwrap();
    let refs: Vec<&[u8]> = sets.iter().map(Vec::as_slice).collect();
    // identical sets in front of the picture: taken out, the picture itself untouched
    let mut with = refs.clone();
    let pic = crate::boundary_reencode::nals(&sample, length_size).unwrap();
    with.extend(pic.iter().copied());
    let stripped = crate::boundary_reencode_mkv::strip_redundant_sets(&prefixed(&with, length_size), &video.config).unwrap();
    assert_eq!(stripped, prefixed(&pic, length_size));
    // a sample without sets is returned as it is
    assert_eq!(crate::boundary_reencode_mkv::strip_redundant_sets(&sample, &video.config).unwrap(), sample);
    // a set that differs from the configuration: refused
    let mut other = sets[0].clone();
    *other.last_mut().unwrap() ^= 0x55;
    let bad = prefixed(&[other.as_slice()], length_size);
    assert!(matches!(crate::boundary_reencode_mkv::strip_redundant_sets(&bad, &video.config), Err(crate::smart_cut::SmartCutError::Incompatible { .. })));
    // a truncated NAL unit: an error, not a panic
    let mut cut = prefixed(&refs, length_size);
    cut.truncate(cut.len() - 1);
    assert!(crate::boundary_reencode_mkv::strip_redundant_sets(&cut, &video.config).is_err());
}

#[test]
fn identical_in_band_parameter_sets_of_h264_are_taken_out_and_different_ones_refused() {
    in_band_sets(&H264, "in-band-h264");
}

#[test]
fn identical_in_band_parameter_sets_of_hevc_are_taken_out_and_different_ones_refused() {
    let video = ["libx265", "-pix_fmt", "yuv420p", "-x265-params", "keyint=12:min-keyint=12:scenecut=0:open-gop=0:bframes=3:log-level=error"];
    in_band_sets(&video, "in-band-hevc");
}

/// R2-08e: 24000/1001 fps in Matroska has millisecond timestamps that alternate 41 and 42 ms; the
/// cut still runs, on the nominal rate's grid.
#[test]
fn a_frame_accurate_cut_of_23_976_fps_h264_in_matroska_runs() {
    let audio = [Audio { encoder: "ac3", layout: "5.1(side)" }];
    let Some(path) = source_at("24000/1001", "ntsc-h264-ac3", &H264, &audio, "mkv") else { return };
    let bytes = std::fs::read(&path).unwrap();
    let file = cfa4_matroska::open(bytes.as_slice()).unwrap();
    let video = index_mkv_video(&file, bytes.as_slice()).unwrap();
    let mut pts: Vec<i64> = video.index.frames.iter().filter_map(|f| f.pts).collect();
    pts.sort_unstable();
    let gaps: std::collections::BTreeSet<i64> = pts.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.len() > 1, "the fixture must have uneven millisecond gaps: {gaps:?}");
    frame_accurate_cut(&path, 5, 40);
}

#[test]
fn a_frame_accurate_cut_of_23_976_fps_hevc_in_matroska_runs() {
    let video = ["libx265", "-pix_fmt", "yuv420p", "-x265-params", "keyint=12:min-keyint=12:scenecut=0:open-gop=0:bframes=3:log-level=error"];
    let audio = [Audio { encoder: "ac3", layout: "5.1(side)" }];
    let Some(path) = source_at("24000/1001", "ntsc-hevc-ac3", &video, &audio, "mkv") else { return };
    frame_accurate_cut(&path, 7, 41);
}

#[test]
fn the_nominal_grid_takes_millisecond_jitter_and_refuses_a_real_variable_rate() {
    use crate::boundary_reencode_mkv::nominal_grid;
    // 24000/1001 fps at 1 ms: 41.708 ms per picture
    let ntsc: Vec<i64> = (0..60).map(|r| (f64::from(r) * 41.708_333).round() as i64).collect();
    assert_eq!(nominal_grid(&ntsc, 1000, None), Some((24000, 1001)));
    assert_eq!(nominal_grid(&ntsc, 1000, Some(41_708_333)), Some((24000, 1001)));
    // already even: nothing to do
    let pal: Vec<i64> = (0..60).map(|r| r * 40).collect();
    assert_eq!(nominal_grid(&pal, 1000, None), None);
    // one picture 3 ms off the grid: a real variable frame rate
    let mut bad = ntsc.clone();
    bad[30] += 3;
    assert_eq!(nominal_grid(&bad, 1000, None), None);
    // hostile input: too few pictures
    assert_eq!(nominal_grid(&[0, 42], 1000, None), None);
}
