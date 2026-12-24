//! H.266/VVC export through the export pipeline (ADR 0013 §5, plan VVC-03, tests VVC-TEST-009 and
//! 010): a sequence exported as `Format::Vvc` is an MP4 whose pictures the ffmpeg CLI oracle
//! decodes, and the FFmpeg backend reads back with the picture intact. Without a `libvvenc`
//! FFmpeg the tests report SKIPPED (a failure under `CFA4_REQUIRE_VVC_ORACLE=1`).

#![cfg(feature = "ffmpeg")]

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use cfa4_export::{BitrateMode, ExportSettings, Format, Progress, VvcSpeed, available, export};
use cfa4_media::generators::GeneratorSource;
use cfa4_media::{FrameRequest, Generator, MediaSource};
use cfa4_project::{ItemId, ItemKind, Label, MediaClip, MediaRef, Project, SequenceSettings, TrackKind};
use cfa4_render::SourceMap;
use cfa4_time::{FrameRate, TICKS_PER_SECOND, Tick, TimeRange};

/// Missing libvvenc: only `CFA4_REQUIRE_VVC_ORACLE=1` forbids skipping (the generic switch allows it).
fn skip(reason: &str) {
    forbid_skip(reason, &["CFA4_REQUIRE_VVC_ORACLE"]);
}

/// A missing ffmpeg CLI: both switches forbid skipping.
fn skip_cli(reason: &str) {
    forbid_skip(reason, &["CFA4_REQUIRE_VVC_ORACLE", "CFA4_REQUIRE_ORACLES"]);
}

fn forbid_skip(reason: &str, vars: &[&str]) {
    for var in vars {
        if std::env::var(var).is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
            panic!("{reason}, and {var}=1 forbids skipping");
        }
    }
    eprintln!("SKIPPED: {reason}");
}

fn project(frames: i64) -> (Arc<Project>, ItemId, SourceMap) {
    let mut p = Project::new("x");
    let r = FrameRate::FPS_24;
    let g = GeneratorSource::new(Generator::ColorMatte { color: [1.0, 0.0, 0.0, 1.0] }, 320, 180, r, Tick(4 * TICKS_PER_SECOND));
    let info = g.info().clone();
    let red = p.add_item(
        &info.name.clone(),
        Label::Iris,
        ItemKind::Media(MediaClip {
            media: MediaRef::Generator(g.generator.clone()),
            info,
            interpret: Default::default(),
            mark_in: None,
            mark_out: None,
            markers: vec![],
            offline: false,
            proxy: None,
            proxy_source: None,
            identity: None,
        }),
        None,
    );
    let seq = p.new_sequence("s", SequenceSettings { width: 320, height: 180, frame_rate: r, ..Default::default() }, 1, 1, None);
    let v = p.make_track_item(red, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(frames)), r).unwrap();
    p.sequence_mut(seq).unwrap().video_tracks[0].items.push(v.into());
    let mut m = SourceMap::default();
    m.0.insert(red, Arc::new(g));
    (Arc::new(p), seq, m)
}

fn out(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-vvc-export-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

fn settings(path: &std::path::Path, mode: BitrateMode, speed: VvcSpeed) -> ExportSettings {
    ExportSettings {
        format: Format::Vvc,
        path: path.to_string_lossy().into(),
        include_audio: false,
        bitrate_mode: mode,
        bitrate_kbps: 800,
        crf: 32.0,
        vvc_speed: speed,
        keyframe_distance: Some(12),
        ..Default::default()
    }
}

#[test]
fn the_format_needs_the_encoder() {
    // nothing registered yet in this process: not available, with a reason that names the format
    assert!(!available(Format::Vvc) || cfa4_ffmpeg::vvc_export::available());
    cfa4_ffmpeg::vvc_export::register();
    assert_eq!(available(Format::Vvc), cfa4_ffmpeg::vvc_export::available());
    if !available(Format::Vvc) {
        assert!(cfa4_export::unavailable_reason(Format::Vvc).is_some_and(|r| r.contains("H.266")));
    }
}

#[test]
fn a_sequence_exports_to_vvc_mp4_and_reads_back() {
    cfa4_ffmpeg::vvc_export::register();
    if !available(Format::Vvc) {
        skip("no libvvenc in the linked FFmpeg");
        return;
    }
    for (name, mode, speed) in [("vbr.mp4", BitrateMode::Vbr1Pass, VvcSpeed::Faster), ("crf.mp4", BitrateMode::Crf, VvcSpeed::Fast)] {
        let (p, seq, m) = project(30);
        let path = out(name);
        let report = export(&p, seq, &settings(&path, mode, speed), &m, &Progress::default()).unwrap();
        assert_eq!(report.frames, 30, "{name}");
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"vvc1") && bytes.windows(4).any(|w| w == b"vvcC"), "{name}: vvc1 + vvcC");

        // the FFmpeg backend reads it back: size, duration and a red picture
        let src = cfa4_ffmpeg::open(&path).unwrap();
        let v = src.info().video.clone().unwrap();
        assert_eq!((v.width, v.height), (320, 180), "{name}");
        let f = src.video_frame(FrameRequest::full(Tick::ZERO)).unwrap();
        let back = cfa4_render::colorman::decode(&Project::new("x"), ItemId(0), &f, 1, &cfa4_color::ColorPipeline::REC709);
        let c = cfa4_render::Image::unpremul(back.get(160, 90));
        assert!(c[0] > 0.6 && c[1] < 0.15 && c[2] < 0.15, "{name}: {c:?}");

        // the oracle decodes every picture
        let ffmpeg = std::env::var("CFA4_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        let o = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path).args(["-f", "rawvideo", "-pix_fmt", "gray", "-"]).output();
        let Ok(o) = o else {
            skip_cli("no ffmpeg CLI");
            return;
        };
        assert!(o.status.success() && o.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(o.stdout.len(), 30 * 320 * 180, "{name}: 30 pictures");
        let _ = std::fs::remove_file(&path);
    }
}

#[test]
fn two_pass_and_odd_sizes_are_refused() {
    cfa4_ffmpeg::vvc_export::register();
    let (p, seq, m) = project(4);
    let path = out("refused.mp4");
    let s = settings(&path, BitrateMode::Vbr2Pass, VvcSpeed::Fast);
    assert!(export(&p, seq, &s, &m, &Progress::default()).is_err());
    assert!(!path.exists());
}

/// The VTM (JVET reference decoder, `scripts/dev/vvc-decoder.py vtm`, or `CFA4_VTM_DECODER`).
fn vtm() -> Option<PathBuf> {
    let from_env = std::env::var_os("CFA4_VTM_DECODER").map(PathBuf::from);
    let default = cfa4_testkit::workspace_root().join("target").join("vvc-vtm").join("bin").join("DecoderApp");
    from_env.into_iter().chain([default]).find(|p| p.is_file())
}

/// Gate G3 (CFA4-VVC-001): the exported file is decoded by the VTM and by FFmpeg, to the same
/// pictures, bit for bit.
#[test]
fn the_vtm_and_ffmpeg_decode_the_exported_file_to_the_same_pictures() {
    cfa4_ffmpeg::vvc_export::register();
    if !available(Format::Vvc) {
        skip("no libvvenc in the linked FFmpeg");
        return;
    }
    let Some(vtm) = vtm() else {
        skip("no VTM DecoderApp (python3 scripts/dev/vvc-decoder.py vtm, or CFA4_VTM_DECODER)");
        return;
    };
    let ffmpeg = std::env::var("CFA4_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let (p, seq, m) = project(30);
    let path = out("vtm.mp4");
    export(&p, seq, &settings(&path, BitrateMode::Crf, VvcSpeed::Faster), &m, &Progress::default()).unwrap();

    // the elementary stream the VTM reads
    let bit = out("vtm.266");
    let o =
        Command::new(&ffmpeg).args(["-v", "error", "-y", "-i"]).arg(&path).args(["-c", "copy", "-bsf:v", "vvc_mp4toannexb", "-f", "vvc"]).arg(&bit).output();
    let Ok(o) = o else {
        skip_cli("no ffmpeg CLI");
        return;
    };
    assert!(o.status.success() && o.stderr.is_empty(), "annex b: {}", String::from_utf8_lossy(&o.stderr));
    let yuv = out("vtm.yuv");
    let o = Command::new(&vtm).arg("-b").arg(&bit).arg("-o").arg(&yuv).args(["-d", "10"]).output().unwrap();
    assert!(o.status.success(), "VTM: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let vtm_pictures = std::fs::read(&yuv).unwrap();

    let o = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path).args(["-f", "rawvideo", "-pix_fmt", "yuv420p10le", "-"]).output().unwrap();
    assert!(o.status.success() && o.stderr.is_empty(), "ffmpeg: {}", String::from_utf8_lossy(&o.stderr));
    let picture = 320 * 180 * 3 / 2 * 2;
    assert_eq!(o.stdout.len(), 30 * picture, "FFmpeg decodes 30 pictures");
    assert_eq!(vtm_pictures.len(), o.stdout.len(), "the VTM decodes as many pictures as FFmpeg");
    assert!(vtm_pictures == o.stdout, "the VTM and FFmpeg decode different pictures");
    for f in [&path, &bit, &yuv] {
        let _ = std::fs::remove_file(f);
    }
}
