//! CFA4-SCE-001 P6.3b: the conformance gate of the boundary re-encode of HEVC, MPEG-2 and AV1.
//!
//! The audit of P6.3a found nine cells of the gate matrix (open GOP, B-picture reorder, interlace,
//! variable frame rate, 10 bit / 4:2:2 / HDR) without a test. This file closes them without touching
//! the code under test (`boundary_reencode_{hevc,av1,mpeg}.rs` belong to Smart Cut R1 and
//! LOSSLESS-MEDIA-TOOLS): a gate is either proven to work on a real fixture, or proven to be refused
//! before anything is written (`SmartCutError::Incompatible`). The fixtures are made with FFmpeg
//! (libx265, libaom) or the CFA4 MPEG-2 encoder into the temp folder, never committed (R6.4); a
//! missing oracle skips the test (`NOT_RUN` in `cargo xtask sce-release-gate`).

use std::io::Cursor;
use std::path::Path;
use std::process::{Command, Stdio};

use cfa4_smart_edit::copy_planner::CutMode;

use crate::boundary_reencode::{BoundaryEncoding, BoundaryReport, check_mp4_boundary_reencode, execute_mp4_boundary_reencode, verify_mp4_boundary_reencode};
use crate::smart_cut::SmartCutError;

fn encoding() -> BoundaryEncoding {
    BoundaryEncoding { threads: 1, ..BoundaryEncoding::default() }
}

/// A 4 s, 128×96, 25 fps test clip: `vf` (a video filter, or none), then the codec arguments.
fn clip(ffmpeg: &Path, dir: &Path, name: &str, vf: Option<&str>, codec: &[&str]) -> Vec<u8> {
    let path = dir.join(name);
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=128x96:rate=25", "-t", "4"]);
    if let Some(vf) = vf {
        cmd.args(["-vf", vf, "-fps_mode", "vfr"]);
    }
    let st = cmd.args(codec).args(["-an"]).arg(&path).stdin(Stdio::null()).status().unwrap();
    assert!(st.success(), "{name}: ffmpeg failed");
    std::fs::read(&path).unwrap()
}

/// The picture at index 7 is dropped: the picture before it is shown for two frames, so the frame
/// rate of any cut that holds both is variable.
const DROP_7: &str = "select='not(eq(n\\,7))'";

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cfa4-sce-conf-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn refused(e: SmartCutError, what: &str) {
    assert!(matches!(&e, SmartCutError::Incompatible { detail } if detail.contains(what)), "expected an incompatible source ({what}), got: {e}");
}

fn pix_fmt(ffmpeg: &Path, path: &Path) -> String {
    let o = Command::new(ffmpeg.with_file_name("ffprobe"))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=pix_fmt", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

// ---------------------------------------------------------------------------------------------
// HEVC
// ---------------------------------------------------------------------------------------------
mod hevc {
    use super::*;
    use crate::smart_cut_hevc_tests::Source;

    const X265: &str = "keyint=25:min-keyint=25:scenecut=0:bframes=0:log-level=error";

    fn codec(pix: &str, params: &str) -> Vec<String> {
        ["-c:v", "libx265", "-pix_fmt", pix, "-tag:v", "hvc1", "-x265-params", params].iter().map(ToString::to_string).collect()
    }

    fn frame_accurate(bytes: Vec<u8>) -> Source {
        let mut s = Source::new(bytes);
        s.mode = CutMode::FrameAccurate;
        s
    }

    fn setup(tag: &str) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        let ffmpeg = cfa4_testkit::ffmpeg_or_skip(&format!("SCE conformance HEVC {tag}"))?;
        if !cfa4_testkit::encoders_or_skip("sce_conformance_tests", &ffmpeg, &["libx265"]) {
            return None;
        }
        Some((ffmpeg, temp(&format!("hevc-{tag}"))))
    }

    /// The interlace gate: a field-coded source is refused before anything is written.
    #[test]
    fn smart_interlace_conformance_hevc() {
        let Some((ffmpeg, dir)) = setup("interlace") else { return };
        let args = codec("yuv420p", &format!("interlace=tff:{X265}"));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let src = frame_accurate(clip(&ffmpeg, &dir, "interlaced.mp4", None, &args));
        let plan = src.plan(5, 33);
        refused(check_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding()).unwrap_err(), "interlaced");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The VFR gate: re-encoded pictures with different durations are refused.
    #[test]
    fn smart_vfr_conformance_hevc() {
        let Some((ffmpeg, dir)) = setup("vfr") else { return };
        let args = codec("yuv420p", X265);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let src = frame_accurate(clip(&ffmpeg, &dir, "vfr.mp4", Some(DROP_7), &args));
        let plan = src.plan(5, 33);
        refused(check_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding()).unwrap_err(), "variable frame rate");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The format gate, 4:2:2: the planner already marks the cut as not executable and names a
    /// blocker (the encoder writes 4:2:0 only), so no command can start it.
    #[test]
    fn smart_format_422_conformance_hevc() {
        let Some((ffmpeg, dir)) = setup("422") else { return };
        let args = codec("yuv422p10le", X265);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let src = frame_accurate(clip(&ffmpeg, &dir, "422.mp4", None, &args));
        let p = src.try_plan(5, 33).unwrap();
        assert!(!p.executable && !p.blockers.is_empty(), "4:2:2 must not be executable: {:?}", p.plan.segments);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The format gate, 10 bit: a 10-bit source is re-encoded at 10 bits, the copied part is the
    /// source, and every output picture decodes.
    #[test]
    fn smart_format_10bit_conformance_hevc() {
        let Some((ffmpeg, dir)) = setup("10bit") else { return };
        let args = codec("yuv420p10le", X265);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let src = frame_accurate(clip(&ffmpeg, &dir, "ten.mp4", None, &args));
        let plan = src.plan(5, 33);
        let (out, report) = execute_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding(), Cursor::new(Vec::new())).unwrap();
        let out = out.into_inner();
        let verified: BoundaryReport = verify_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding(), out.as_slice()).unwrap();
        assert!(report.reencoded > 0 && verified.min_psnr.unwrap() >= 30.0, "{verified:?}");
        let cut = dir.join("ten_cut.mp4");
        std::fs::write(&cut, &out).unwrap();
        assert_eq!(pix_fmt(&ffmpeg, &cut), "yuv420p10le");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------------------------------------
// AV1
// ---------------------------------------------------------------------------------------------
mod av1 {
    use super::*;
    use crate::smart_cut_av1_tests::Source;

    const AOM: &[&str] = &["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "25", "-keyint_min", "25"];

    fn frame_accurate(bytes: Vec<u8>) -> Source {
        let mut s = Source::new(bytes);
        s.mode = CutMode::FrameAccurate;
        s
    }

    /// The plan of `[from, to)` pictures, executable or not (`Source::plan` asserts it is).
    fn try_plan(src: &Source, from: i64, to: i64) -> cfa4_smart_edit::copy_planner::SmartCutPlan {
        use cfa4_isobmff::CodecConfig;
        use cfa4_smart_edit::capabilities::{Container, Policy, Registry};
        use cfa4_smart_edit::copy_planner::{SmartCutRequest, plan_smart_cut};
        use cfa4_smart_edit::media_index::{MediaIndex, SourceFingerprint};
        use cfa4_smart_edit::plan::CopyGuarantee;
        use cfa4_smart_edit::timestamp::{MediaTime, Rational};
        let t = &src.file.tracks[0];
        let pts0 = t.samples.iter().map(|s| s.pts).min().unwrap();
        let step = i64::from(t.samples[0].duration);
        let tb = Rational::new(1, i64::from(t.timescale));
        let tick = |f: i64| MediaTime::new(pts0 + f * step, tb).to_tick().unwrap();
        let req = SmartCutRequest {
            stream_id: src.index.stream_id,
            in_point: tick(from),
            out_point: tick(to),
            mode: src.mode,
            guarantee: CopyGuarantee::BitExact,
            source_container: Container::Mp4,
            output_container: src.output,
            format: match t.codec() {
                Some(CodecConfig::Av1(av1c)) => Some(crate::smart_cut::av1_stream_format(av1c)),
                _ => None,
            },
        };
        let media =
            MediaIndex::new("src.mp4", SourceFingerprint { size: src.bytes.len() as u64, modified_ns: None, content_id: None }, vec![src.index.clone()]);
        plan_smart_cut(&Registry::native(), &media, &req, Policy { allow_experimental: false }).unwrap()
    }

    fn setup(tag: &str) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        let ffmpeg = cfa4_testkit::ffmpeg_or_skip(&format!("SCE conformance AV1 {tag}"))?;
        if !cfa4_testkit::encoders_or_skip("sce_conformance_tests", &ffmpeg, &["libaom-av1"]) {
            return None;
        }
        Some((ffmpeg, temp(&format!("av1-{tag}"))))
    }

    /// The VFR gate.
    #[test]
    fn smart_vfr_conformance_av1() {
        let Some((ffmpeg, dir)) = setup("vfr") else { return };
        let src = frame_accurate(clip(&ffmpeg, &dir, "vfr.mp4", Some(DROP_7), AOM));
        let plan = src.plan(5, 33);
        refused(check_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding()).unwrap_err(), "variable frame rate");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The format gate, 4:2:2 (AV1 profile 2): the planner marks the cut as not executable and
    /// names a blocker.
    #[test]
    fn smart_format_422_conformance_av1() {
        let Some((ffmpeg, dir)) = setup("422") else { return };
        let mut args = AOM.to_vec();
        args.extend(["-pix_fmt", "yuv422p"]);
        let src = frame_accurate(clip(&ffmpeg, &dir, "422.mp4", None, &args));
        let p = try_plan(&src, 5, 33);
        assert!(!p.executable && !p.blockers.is_empty(), "4:2:2 must not be executable: {:?}", p.plan.segments);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The B-picture reorder gate: libaom with alt-ref frames (hidden pictures, show-existing
    /// units) is cut frame-accurately; the plan passes the check, the output verifies against the
    /// source and decodes to exactly the shown pictures of the cut.
    #[test]
    fn smart_reorder_conformance_av1() {
        let Some((ffmpeg, dir)) = setup("reorder") else { return };
        let mut args = AOM.to_vec();
        args.extend(["-lag-in-frames", "16"]);
        let src = frame_accurate(clip(&ffmpeg, &dir, "reorder.mp4", None, &args));
        let plan = src.plan(10, 60);
        let (out, report) = execute_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding(), Cursor::new(Vec::new())).unwrap();
        let out = out.into_inner();
        assert!(report.reencoded > 0, "{report:?}");
        let verified = verify_mp4_boundary_reencode(&plan, &src.index, &src.source(), &encoding(), out.as_slice()).unwrap();
        assert_eq!((verified.samples, verified.reencoded), (report.samples, report.reencoded));
        let cut = dir.join("reorder_cut.mp4");
        std::fs::write(&cut, &out).unwrap();
        assert_eq!(crate::smart_cut_hevc_tests::framemd5(&ffmpeg, &cut).len(), 50, "every shown picture of the cut decodes");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------------------------------------
// MPEG-2
// ---------------------------------------------------------------------------------------------
mod mpeg2 {
    use cfa4_mpeg2v::encode::{Config, Encoder, Input};
    use cfa4_mpeg2v::{ChromaFormat, FieldOrder};
    use cfa4_mpegts::{File, Kind, MuxCodec, MuxFormat, Muxer};
    use cfa4_smart_edit::capabilities::{Policy, Registry};
    use cfa4_smart_edit::copy_planner::{SmartCutPlan, SmartCutRequest, plan_smart_cut};
    use cfa4_smart_edit::media_index::{MediaIndex, SourceFingerprint, StreamIndex};
    use cfa4_smart_edit::plan::CopyGuarantee;
    use cfa4_smart_edit::timestamp::{MediaTime, Rational};

    use super::*;
    use crate::boundary_reencode_mpeg::{check_mpeg_boundary_reencode, execute_mpeg_boundary_reencode, mpeg2_source_format, verify_mpeg_boundary_reencode};
    use crate::smart_cut_mpeg::{MpegCopySource, container_of, index_mpeg_video};

    const FRAME: i64 = 3600;
    const W: usize = 64;
    const H: usize = 48;

    /// 40 pictures (two B pictures between anchors, closed GOPs of 10) in a transport stream, coded
    /// by the CFA4 MPEG-2 encoder with `tune` applied to its configuration.
    fn stream(chroma: ChromaFormat, interlaced: Option<FieldOrder>) -> Vec<u8> {
        let mut cfg = Config::new(W as u32, H as u32, 25, 1);
        cfg.chroma = chroma;
        cfg.interlaced = interlaced;
        cfg.gop = 10;
        cfg.b_frames = 2;
        cfg.closed_gop = true;
        cfg.threads = false;
        let mut enc = Encoder::new(cfg).unwrap();
        let ch = if chroma == ChromaFormat::Yuv420 { H / 2 } else { H };
        let mut packets = Vec::new();
        for i in 0..40 {
            let y: Vec<u8> = (0..W * H).map(|k| (40 + ((k % W) * 2 + (k / W) + i * 3) % 170) as u8).collect();
            let c: Vec<u8> = (0..W / 2 * ch).map(|k| (100 + (k % 32 + i) % 50) as u8).collect();
            packets.extend(enc.encode(&Input { y: &y, cb: &c, cr: &c, y_stride: W, c_stride: W / 2 }).unwrap());
        }
        packets.extend(enc.flush().unwrap());
        let mut m = Muxer::new(Vec::new(), MuxFormat::Ts, &[MuxCodec::Mpeg2Video, MuxCodec::MpegAudio], 20_000_000).unwrap();
        for p in &packets {
            let (shown, dts) = (p.index as i64 * FRAME, p.dts * FRAME);
            let dts = dts.min(shown);
            m.write(0, &p.data, shown, (dts != shown).then_some(dts), p.keyframe).unwrap();
        }
        for k in 0..67i64 {
            let mut f = vec![0xFF, 0xFD, 0xA4, 0x00];
            f.extend((0..572).map(|i| (i as i64 + k * 3) as u8));
            m.write(1, &f, k * 2160, None, true).unwrap();
        }
        m.finish().unwrap()
    }

    struct Fixture {
        bytes: Vec<u8>,
        file: File,
        video: usize,
        index: StreamIndex,
    }

    impl Fixture {
        fn new(bytes: Vec<u8>) -> Fixture {
            let file = cfa4_mpegts::open(&bytes).unwrap();
            let video = file.find(Kind::Video, |_| true).unwrap();
            let index = index_mpeg_video(&file, &bytes, video).unwrap();
            Fixture { bytes, file, video, index }
        }
        fn source(&self) -> MpegCopySource<'_, Vec<u8>> {
            MpegCopySource { file: &self.file, bytes: &self.bytes, video: self.video, audio: true }
        }
        fn plan(&self, from: i64, to: i64) -> SmartCutPlan {
            let pts0 = self.index.frames.iter().filter_map(|f| f.pts).min().unwrap();
            let tick = |f: i64| MediaTime::new(pts0 + f * FRAME, Rational::new(1, 90_000)).to_tick().unwrap();
            let container = container_of(&self.file);
            let req = SmartCutRequest {
                stream_id: self.index.stream_id,
                in_point: tick(from),
                out_point: tick(to),
                mode: CutMode::FrameAccurate,
                guarantee: CopyGuarantee::BitExact,
                source_container: container,
                output_container: container,
                format: Some(mpeg2_source_format(&self.file, &self.bytes, self.video).unwrap()),
            };
            let media =
                MediaIndex::new("src.mpg", SourceFingerprint { size: self.bytes.len() as u64, modified_ns: None, content_id: None }, vec![self.index.clone()]);
            plan_smart_cut(&Registry::native(), &media, &req, Policy { allow_experimental: false }).unwrap()
        }
    }

    /// The interlace gate: an interlaced sequence is refused before anything is written.
    #[test]
    fn smart_interlace_conformance_mpeg2() {
        let f = Fixture::new(stream(ChromaFormat::Yuv420, Some(FieldOrder::TopFirst)));
        let p = f.plan(5, 33);
        let e = check_mpeg_boundary_reencode(&p.plan, &f.index, &f.source(), MuxFormat::Ts, &encoding()).unwrap_err();
        refused(e, "interlaced");
    }

    /// The format gate, 4:2:2: the encoder writes the 4:2:2 profile, so the cut is re-encoded at
    /// 4:2:2 and the verification (picture by picture against the source) passes.
    #[test]
    fn smart_format_422_conformance_mpeg2() {
        let f = Fixture::new(stream(ChromaFormat::Yuv422, None));
        let p = f.plan(5, 33);
        assert!(p.executable, "{:?}", p.blockers);
        check_mpeg_boundary_reencode(&p.plan, &f.index, &f.source(), MuxFormat::Ts, &encoding()).unwrap();
        let (out, report) = execute_mpeg_boundary_reencode(&p.plan, &f.index, &f.source(), MuxFormat::Ts, &encoding(), Vec::new()).unwrap();
        assert!(report.reencoded > 0);
        let verified = verify_mpeg_boundary_reencode(&p.plan, &f.index, &f.source(), MuxFormat::Ts, &encoding(), &out).unwrap();
        assert!(verified.min_psnr.unwrap() >= 30.0, "{verified:?}");
        let back = cfa4_mpegts::open(&out).unwrap();
        let v = back.find(Kind::Video, |_| true).unwrap();
        assert!(back.streams[v].units[0].key);
    }
}
