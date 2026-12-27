//! The archive and mezzanine profiles (plan §9.4) on synthetic files: a file that meets a profile
//! passes its format checks, a file that does not fails (or warns inside the `accept` band).
//! The ProRes QuickTime file is written in memory with CFA4's own ProRes encoder; the FFV1
//! Matroska file is written by the FFmpeg test oracle into the target directory (skipped when
//! FFmpeg or its FFV1 encoder is missing). No media is committed.

mod common;

use std::io::Cursor;
use std::sync::atomic::AtomicBool;

use cfa4_isobmff::{Brand, FourCc, Mp4Writer, PcmConfig, SampleEntry, TrackConfig, WriteSample, WriterOptions};
use cfa4_qc::expect::Rate;
use cfa4_qc::{Expectation, Options, QcProfile, QcReport, Status};

const FRAMES: u32 = 24;
const RATE: u32 = 48_000;

fn plan(frames: u64, fps: i64) -> Expectation {
    Expectation { frames: Some(frames), frame_rate: Some(Rate { num: fps, den: 1 }), ..Expectation::default() }
}

fn run(profile: &str, name: &str, bytes: Vec<u8>, expect: &Expectation) -> QcReport {
    let p = QcProfile::builtin(profile).unwrap();
    cfa4_qc::check(name, common::reader(bytes), &p, expect, Options::default(), &AtomicBool::new(false)).unwrap()
}

fn status(r: &QcReport, id: &str) -> Status {
    r.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no result for {id}")).status
}

/// A ProRes 422 HQ QuickTime file with 10-bit pictures and PCM audio of `bits` bits.
fn prores_mov(bits: u16) -> Vec<u8> {
    use cfa4_prores::{ChromaFormat, Encoder, Frame, Profile};
    let (w, h) = (64u32, 64u32);
    let mut enc = Encoder::new(Profile::Hq, w, h);
    let mut mux = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mov)).unwrap();
    let vt = mux.add_track(TrackConfig::new(SampleEntry::prores(FourCc(*b"apch"), w as u16, h as u16), 24)).unwrap();
    let pcm = PcmConfig { bits, float: false, big_endian: false, signed: true, channels: 2, sample_rate: f64::from(RATE) };
    let at = mux.add_track(TrackConfig::new(SampleEntry::pcm(pcm), RATE)).unwrap();
    let per_frame = (RATE / 24) as usize;
    let bytes_per_sample = usize::from(bits).div_ceil(8);
    for i in 0..FRAMES {
        let mut f = Frame::new(w, h, ChromaFormat::Yuv422, 10, false);
        let level = 200 + (i as u16 * 13) % 500;
        f.y.iter_mut().for_each(|v| *v = level);
        let data = enc.encode(&f).unwrap();
        mux.write_sample(vt, WriteSample { data: &data, duration: 1, composition_offset: 0, is_sync: true }).unwrap();
        let mut audio = Vec::with_capacity(per_frame * 2 * bytes_per_sample);
        for k in 0..per_frame {
            let t = (i as usize * per_frame + k) as f32;
            let full_scale = ((1i64 << (bits - 1)) - 1) as f32;
            let v = ((t * 1000.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.2 * full_scale) as i32;
            for _ in 0..2 {
                audio.extend_from_slice(&v.to_le_bytes()[..bytes_per_sample]);
            }
        }
        mux.write_sample(at, WriteSample { data: &audio, duration: per_frame as u32, composition_offset: 0, is_sync: true }).unwrap();
    }
    mux.finish().unwrap().into_inner()
}

#[test]
fn every_builtin_profile_loads() {
    for id in ["archive-ffv1-mkv", "archive-prores-mov", "mezzanine", "custom-blank"] {
        let p = QcProfile::builtin(id).unwrap();
        assert_eq!(p.schema, "cfa4-qc-profile/2", "{id}");
        assert!(p.checks.contains_key("probe.open") && p.checks.contains_key("integrity.decode"), "{id}");
    }
    // the archives require a human review, the mezzanine and the blank template do not
    assert_eq!(QcProfile::builtin("archive-ffv1-mkv").unwrap().human_review, cfa4_qc::profile::Requirement::Mandatory);
    assert_eq!(QcProfile::builtin("mezzanine").unwrap().human_review, cfa4_qc::profile::Requirement::Optional);
}

#[test]
fn a_prores_quicktime_file_meets_the_prores_archive_profile() {
    let r = run("archive-prores-mov", "/archive/master.mov", prores_mov(24), &plan(u64::from(FRAMES), 24));
    for id in ["probe.container", "probe.videoFormat", "probe.audioFormat"] {
        assert_eq!(status(&r, id), Status::Pass, "{id}: {:?}", r.checks.iter().find(|c| c.id == id));
    }
    assert_eq!(status(&r, "integrity.decode"), Status::Pass);
    assert_eq!(status(&r, "integrity.frameCount"), Status::Pass);
}

#[test]
fn the_same_file_fails_the_ffv1_matroska_profile() {
    let r = run("archive-ffv1-mkv", "/archive/master.mov", prores_mov(24), &plan(u64::from(FRAMES), 24));
    assert_eq!(status(&r, "probe.container"), Status::Fail);
    assert_eq!(status(&r, "probe.videoFormat"), Status::Fail);
}

#[test]
fn sixteen_bit_audio_is_a_warning_inside_the_accept_band() {
    let r = run("archive-prores-mov", "/archive/master.mov", prores_mov(16), &plan(u64::from(FRAMES), 24));
    assert_eq!(status(&r, "probe.audioFormat"), Status::Warn);
    assert_eq!(status(&r, "probe.videoFormat"), Status::Pass);
}

#[test]
fn the_mezzanine_profile_takes_prores_and_refuses_h264() {
    let r = run("mezzanine", "/mezz/clip.mov", prores_mov(16), &plan(u64::from(FRAMES), 24));
    // the list names `Apple ProRes 422`, and the label `Apple ProRes 422 HQ` starts with it
    assert_eq!(status(&r, "probe.container"), Status::Pass);
    assert_eq!(status(&r, "probe.videoFormat"), Status::Pass);
    assert_eq!(status(&r, "probe.audioFormat"), Status::Pass);
    let h264 = run("mezzanine", "/mezz/clip.mp4", common::mp4(&common::Spec::default()), &Expectation::default());
    assert_eq!(status(&h264, "probe.container"), Status::Fail);
    assert_eq!(status(&h264, "probe.videoFormat"), Status::Fail);
    assert_eq!(status(&h264, "probe.audioFormat"), Status::Fail);
}

#[test]
fn an_h264_mp4_fails_every_archive_format_check() {
    for profile in ["archive-ffv1-mkv", "archive-prores-mov"] {
        let r = run(profile, "/archive/clip.mp4", common::mp4(&common::Spec::default()), &Expectation::default());
        for id in ["probe.container", "probe.videoFormat", "probe.audioFormat"] {
            assert_eq!(status(&r, id), Status::Fail, "{profile} {id}");
        }
        // a failed mandatory check never gives an overall PASS
        assert_ne!(r.summary.verdict, cfa4_qc::Verdict::Pass, "{profile}");
    }
}

#[test]
fn the_blank_profile_only_opens_decodes_and_counts() {
    let r = run("custom-blank", "/x/clip.mp4", common::mp4(&common::Spec::default()), &plan(24, 24));
    assert_eq!(status(&r, "probe.open"), Status::Pass);
    assert_eq!(status(&r, "integrity.decode"), Status::Pass);
    assert!(r.checks.iter().all(|c| !c.id.starts_with("probe.container") && !c.id.starts_with("probe.videoFormat")));
}

/// FFV1 in Matroska with 10-bit 4:2:2 pictures and 24-bit PCM, written by the FFmpeg oracle.
#[test]
fn an_ffv1_matroska_file_meets_the_ffv1_archive_profile() {
    let ff = cfa4_testkit::require_ffmpeg!();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("qc-archive");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("master-ffv1.mkv");
    let args = [
        "-y",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=176x144:rate=24:duration=1",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=1000:sample_rate=48000:duration=1",
        "-pix_fmt",
        "yuv422p10le",
        "-c:v",
        "ffv1",
        "-level",
        "3",
        "-c:a",
        "pcm_s24le",
        "-ac",
        "2",
    ];
    if !cfa4_testkit::fixture_encoders_or_skip("FFV1 archive", &ff, &args) {
        return;
    }
    let ok = std::process::Command::new(&ff).args(args).arg(&out).output().map(|o| o.status.success()).unwrap_or(false);
    if !ok {
        eprintln!("SKIPPED: this ffmpeg can't write FFV1 in Matroska with PCM");
        return;
    }
    let bytes = std::fs::read(&out).unwrap();
    let r = run("archive-ffv1-mkv", "/archive/master.mkv", bytes.clone(), &plan(24, 24));
    for id in ["probe.container", "probe.videoFormat", "probe.audioFormat"] {
        assert_eq!(status(&r, id), Status::Pass, "{id}: {:?}", r.checks.iter().find(|c| c.id == id));
    }
    // the same file against the ProRes profile fails its container and codec
    let r = run("archive-prores-mov", "/archive/master.mkv", bytes, &plan(24, 24));
    assert_eq!(status(&r, "probe.container"), Status::Fail);
    assert_eq!(status(&r, "probe.videoFormat"), Status::Fail);
}
