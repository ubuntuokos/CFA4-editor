//! K12: a frame-accurate Smart Cut of AV1 copies the whole GOPs and re-encodes only the boundary
//! pictures with the CFA4 AV1 encoder; the output is one valid AV1 stream (our own decoder, bit
//! exact with libdav1d, reads it back and compares every re-encoded picture with its source).

use std::io::Cursor;

use cfa4_av1::encode::{Encoder, EncoderConfig, RateControl, YuvFrame};
use cfa4_isobmff::{Av1Config, Brand, Mp4Writer, SampleEntry, TrackConfig, WriteSample, WriterOptions};
use cfa4_smart_edit::copy_planner::CutMode;
use cfa4_smart_edit::media_index::RandomAccessKind;
use cfa4_smart_edit::plan::{ExportExecutionPlan, SegmentMode, SegmentReason};

use crate::boundary_reencode::{BoundaryEncoding, BoundaryReport, check_mp4_boundary_reencode, execute_mp4_boundary_reencode, verify_mp4_boundary_reencode};
use crate::smart_cut::SmartCutError;
use crate::smart_cut_av1_tests::Source;

const W: usize = 64;
const H: usize = 48;

fn encoding() -> BoundaryEncoding {
    BoundaryEncoding { threads: 1, ..BoundaryEncoding::default() }
}

/// Picture `i` of a moving diagonal gradient, planar 4:2:0 at `bits`.
fn picture(i: usize, bits: u8) -> (Vec<u16>, Vec<u16>, Vec<u16>) {
    let scale = if bits == 10 { 4 } else { 1 };
    let y = (0..W * H).map(|p| ((((p % W) * 3 + (p / W) * 2 + i * 4) % 200) as u16 + 16) * scale).collect();
    let c = |k: usize| (0..W * H / 4).map(|p| ((((p % (W / 2)) * 2 + (p / (W / 2)) + i * k) % 100) as u16 + 80) * scale).collect();
    (y, c(1), c(2))
}

/// 40 pictures at 25 fps coded by the CFA4 AV1 encoder, a key frame every 10, as an MP4 (the
/// samples carry no temporal delimiter). `inner` rewrites each sample (index, bytes).
fn av1_mp4(bits: u8, content_light: Option<(u16, u16)>, inner: impl Fn(usize, Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let mut cfg = EncoderConfig::new(W as u32, H as u32, 25, 1);
    cfg.bit_depth = bits;
    cfg.rate = RateControl::Crf(20.0);
    cfg.keyint = 10;
    cfg.tiles = 1;
    cfg.threads = 1;
    cfg.content_light = content_light;
    let mut enc = Encoder::new(cfg).unwrap();
    let av1c = Av1Config::parse(&enc.av1c()).unwrap();
    let mut mux = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = mux.add_track(TrackConfig::new(SampleEntry::av1(av1c, W as u16, H as u16), 25)).unwrap();
    for i in 0..40 {
        let (y, u, v) = picture(i, bits);
        let frame = YuvFrame::U16 { y: &y, u: &u, v: &v, y_stride: W, uv_stride: W / 2 };
        for p in enc.encode(&frame, i as i64).unwrap() {
            let body = p.data.strip_prefix(&[0x12, 0x00]).unwrap().to_vec();
            let data = inner(i, body);
            mux.write_sample(t, WriteSample { data: &data, duration: 1, composition_offset: 0, is_sync: p.keyframe }).unwrap();
        }
    }
    mux.finish().unwrap().into_inner()
}

fn frame_accurate(bytes: Vec<u8>) -> Source {
    let mut s = Source::new(bytes);
    s.mode = CutMode::FrameAccurate;
    s
}

/// Run and verify `plan`.
fn run(src: &Source, plan: &ExportExecutionPlan) -> (Vec<u8>, BoundaryReport) {
    let (out, report) = execute_mp4_boundary_reencode(plan, &src.index, &src.source(), &encoding(), Cursor::new(Vec::new())).unwrap();
    let out = out.into_inner();
    let verified = verify_mp4_boundary_reencode(plan, &src.index, &src.source(), &encoding(), out.as_slice()).unwrap();
    assert_eq!((verified.samples, verified.copied, verified.reencoded), (report.samples, report.copied, report.reencoded));
    (out, verified)
}

/// The OBU types of a temporal unit.
fn kinds(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        out.push((data[at] >> 3) & 15);
        let (mut size, mut shift, mut i) = (0usize, 0, at + 1);
        loop {
            let b = data[i];
            size |= usize::from(b & 0x7f) << shift;
            shift += 7;
            i += 1;
            if b & 0x80 == 0 {
                break;
            }
        }
        at = i + size;
    }
    out
}

#[test]
fn a_frame_accurate_av1_cut_re_encodes_only_the_head() {
    let src = frame_accurate(av1_mp4(8, None, |_, d| d));
    assert_eq!(src.index.clean_access_points().len(), 4);
    let plan = src.plan(5, 33);
    let shape: Vec<(SegmentMode, SegmentReason)> = plan.segments.iter().map(|s| (s.mode, s.reason)).collect();
    assert_eq!(shape, [(SegmentMode::BoundaryReencode, SegmentReason::HeadBoundary), (SegmentMode::StrictCopy, SegmentReason::WholeGops)]);
    let (out, report) = run(&src, &plan);
    assert_eq!((report.samples, report.copied, report.reencoded), (28, 23, 5));
    assert!(report.min_psnr.unwrap() >= 30.0, "{report:?}");
    let back = cfa4_isobmff::open(out.as_slice()).unwrap();
    let track = &back.tracks[0];
    // the sample entry is the source's; a key frame with its own sequence header at every splice
    assert_eq!(track.codec(), src.file.tracks[0].codec());
    let sync: Vec<usize> = track.samples.iter().enumerate().filter(|(_, s)| s.is_sync).map(|(i, _)| i).collect();
    assert_eq!(sync, [0, 5, 15, 25]);
    assert!(kinds(&back.read_sample(out.as_slice(), 0, 0).unwrap()).contains(&1), "the re-encoded key frame carries a sequence header");
    // the copied units are the source units
    for k in 5..28 {
        assert_eq!(back.read_sample(out.as_slice(), 0, k).unwrap(), src.file.read_sample(src.bytes.as_slice(), 0, k + 5).unwrap());
    }
    // a pure GOP-boundary plan still runs as a copy
    let mut gop = Source::new(src.bytes.clone());
    gop.mode = CutMode::GopBoundary;
    let (_, report) = run(&gop, &gop.plan(10, 30));
    assert_eq!((report.copied, report.reencoded, report.min_psnr), (20, 0, None));
}

#[test]
fn a_ten_bit_av1_cut_is_re_encoded_at_ten_bits() {
    let src = frame_accurate(av1_mp4(10, None, |_, d| d));
    let (_, report) = run(&src, &src.plan(3, 22));
    assert_eq!((report.copied, report.reencoded), (12, 7));
    assert!(report.min_psnr.unwrap() >= 30.0, "{report:?}");
}

#[test]
fn hdr_metadata_of_the_key_frame_is_written_into_the_re_encoded_key_frame() {
    let src = frame_accurate(av1_mp4(8, Some((1000, 400)), |_, d| d));
    let source_key = src.file.read_sample(src.bytes.as_slice(), 0, 0).unwrap();
    assert!(kinds(&source_key).contains(&5));
    let (out, _) = run(&src, &src.plan(5, 33));
    let back = cfa4_isobmff::open(out.as_slice()).unwrap();
    let key = back.read_sample(out.as_slice(), 0, 0).unwrap();
    assert_eq!(&kinds(&key)[..2], [1, 5], "sequence header, then the HDR metadata");
}

#[test]
fn av1_boundaries_are_checked_before_writing() {
    let src = frame_accurate(av1_mp4(8, None, |_, d| d));
    let plan = src.plan(5, 33);
    // a stale index: the copied key frame at 10 is not a key frame any more
    let mut stale = frame_accurate(src.bytes.clone());
    stale.index.frames[10].random_access = RandomAccessKind::None;
    let mut out = Cursor::new(Vec::new());
    let e = execute_mp4_boundary_reencode(&plan, &stale.index, &stale.source(), &encoding(), &mut out).unwrap_err();
    assert!(matches!(e, SmartCutError::StaleIndex { .. } | SmartCutError::Incompatible { .. }), "{e}");
    assert!(out.get_ref().is_empty());
    // a poor re-encode fails verification
    let (out, _) = execute_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding(), Cursor::new(Vec::new())).unwrap();
    let strict = BoundaryEncoding { min_psnr: 99.5, ..encoding() };
    let e = verify_mp4_boundary_reencode(&plan, &src.index, &src.source(), &strict, out.into_inner().as_slice()).unwrap_err();
    assert!(matches!(&e, SmartCutError::Verification { detail } if detail.contains("dB")), "{e}");
    // an AV1 plan over an H.264 index is not run
    let mut h264 = plan.clone();
    h264.codec = cfa4_smart_edit::capabilities::Codec::H264;
    assert!(matches!(check_mp4_boundary_reencode(&h264, &src.index, &src.source(), &encoding()), Err(SmartCutError::Unsupported { .. })));
    // a bad rate factor is an encode error, not a panic
    let bad = BoundaryEncoding { crf: f32::NAN, ..encoding() };
    assert!(matches!(check_mp4_boundary_reencode(&plan, &src.index, &src.source(), &bad), Err(SmartCutError::Encode { .. })));
}

#[test]
fn a_copy_after_a_boundary_needs_its_own_sequence_header() {
    // the key frames after the first carry no sequence header in band (it is in av1C only)
    let bytes = av1_mp4(8, None, |i, d| {
        if i == 0 || i % 10 != 0 {
            return d;
        }
        // drop the sequence header OBU (type 1): [header, size, payload…] at the start
        let (h, size) = (d[0], d[1] as usize);
        assert_eq!((h >> 3) & 15, 1);
        d[2 + size..].to_vec()
    });
    let src = frame_accurate(bytes);
    let plan = src.plan(5, 33);
    let e = check_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding()).unwrap_err();
    assert!(matches!(&e, SmartCutError::Incompatible { detail } if detail.contains("sequence header")), "{e}");
    // a plan that ends inside the first GOP has no copy after the boundary
    check_mp4_boundary_reencode(&src.plan(2, 8), &src.index, &src.source(), &encoding()).unwrap();
}

#[test]
fn metadata_on_a_re_encoded_inter_picture_refuses_the_plan() {
    // an unknown metadata OBU (type 5, a T.35 type-4 payload) on picture 7
    let bytes = av1_mp4(8, None, |i, d| {
        if i != 7 {
            return d;
        }
        let mut out = vec![(5 << 3) | 2, 3, 4, 0xb5, 0x80];
        out.extend(d);
        out
    });
    let src = frame_accurate(bytes);
    let plan = src.plan(2, 8);
    let e = check_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding()).unwrap_err();
    assert!(matches!(&e, SmartCutError::Incompatible { detail } if detail.contains("metadata")), "{e}");
}

#[test]
fn the_av1_boundary_row_is_supported() {
    use cfa4_smart_edit::capabilities::{Backend, Codec, Container, Key, Operation, Registry, SupportLevel};
    let r = Registry::native();
    let row = r.get(Key::in_container(Operation::BoundaryReencode, Codec::Av1, Container::Mp4), Backend::Native).unwrap();
    assert_eq!(row.level, SupportLevel::Supported);
}
