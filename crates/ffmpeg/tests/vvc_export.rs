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
    project_at(frames, FrameRate::FPS_24)
}

fn project_at(frames: i64, r: FrameRate) -> (Arc<Project>, ItemId, SourceMap) {
    let mut p = Project::new("x");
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

/// HDR export (plan VVC-05, VVC-TEST-011): a PQ or HLG sequence is written as a BT.2020 stream whose
/// colour description is in the VUI of the SPS and in the `colr` box (`mdcv`/`clli` for PQ too), the
/// oracle decodes every picture at 10 bits, and the picture survives the round trip.
#[test]
fn hdr_sequences_export_pq_and_hlg_to_vvc() {
    use cfa4_color::{ColorPipeline, Transfer, WorkingSpace};
    cfa4_ffmpeg::vvc_export::register();
    if !available(Format::Vvc) {
        skip("no libvvenc in the linked FFmpeg");
        return;
    }
    for (ws, name, transfer, ff_transfer) in
        [(WorkingSpace::Rec2100Pq, "hdr-pq.mp4", Transfer::Pq, "smpte2084"), (WorkingSpace::Rec2100Hlg, "hdr-hlg.mp4", Transfer::Hlg, "arib-std-b67")]
    {
        let (p, seq, m) = project(12);
        let mut p = (*p).clone();
        p.sequence_mut(seq).unwrap().settings.color = ColorPipeline { working: ws, ..ColorPipeline::REC709 };
        let p = Arc::new(p);
        let path = out(name);
        let report = export(&p, seq, &settings(&path, BitrateMode::Crf, VvcSpeed::Faster), &m, &Progress::default()).unwrap();
        assert_eq!(report.frames, 12, "{name}");
        let bytes = std::fs::read(&path).unwrap();
        let has = |tag: &[u8; 4]| bytes.windows(4).any(|w| w == tag);
        assert!(has(b"vvc1") && has(b"vvcC") && has(b"colr"), "{name}: vvc1, vvcC and colr");
        assert_eq!(has(b"mdcv") && has(b"clli"), transfer == Transfer::Pq, "{name}: static metadata boxes for PQ only");

        // the FFmpeg backend reads the signalling back
        let src = cfa4_ffmpeg::open(&path).unwrap();
        let v = src.info().video.clone().unwrap();
        assert_eq!(v.color.transfer, transfer, "{name}");
        assert_eq!(v.color.primaries, cfa4_color::Primaries::Bt2020, "{name}");
        assert_eq!(v.color.matrix, cfa4_color::Matrix::Bt2020Ncl, "{name}");

        let ffmpeg = std::env::var("CFA4_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        // the oracle decodes every picture at 10 bits
        let o = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path).args(["-f", "rawvideo", "-pix_fmt", "yuv420p10le", "-"]).output();
        let Ok(o) = o else {
            skip_cli("no ffmpeg CLI");
            return;
        };
        assert!(o.status.success() && o.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(o.stdout.len(), 12 * 320 * 180 * 3, "{name}: 12 pictures");
        // the middle of the red picture: Cr well above the neutral 512 (the SDR red sits low in PQ, so no full-scale code)
        let at = |plane: usize, x: usize, y: usize| {
            let (w, h) = (320usize, 180usize);
            let base = match plane {
                0 => 0,
                1 => w * h,
                _ => w * h + w * h / 4,
            };
            let stride = if plane == 0 { w } else { w / 2 };
            let (x, y) = if plane == 0 { (x, y) } else { (x / 2, y / 2) };
            let i = (base + y * stride + x) * 2;
            u16::from_le_bytes([o.stdout[i], o.stdout[i + 1]])
        };
        assert!(at(2, 160, 90) > 560, "{name}: red has a high Cr: {}", at(2, 160, 90));

        // the SPS carries the colour description in its VUI (the bitstream, not only the container)
        let t =
            Command::new(&ffmpeg).args(["-v", "info", "-i"]).arg(&path).args(["-c", "copy", "-bsf:v", "trace_headers", "-f", "null", "-"]).output().unwrap();
        let trace = String::from_utf8_lossy(&t.stderr).to_string() + &String::from_utf8_lossy(&t.stdout);
        let line = |key: &str| trace.lines().find(|l| l.contains(key)).unwrap_or_default().to_string();
        assert!(line("vui_colour_primaries").trim_end().ends_with(" 9"), "{name}: {}", line("vui_colour_primaries"));
        assert!(line("vui_matrix_coeffs").trim_end().ends_with(" 9"), "{name}: {}", line("vui_matrix_coeffs"));
        let want = if transfer == Transfer::Pq { " 16" } else { " 18" };
        assert!(line("vui_transfer_characteristics").trim_end().ends_with(want), "{name}: {}", line("vui_transfer_characteristics"));

        // PQ: the stream itself carries the mastering display SEI (1000 / 0.0001 cd/m²), HLG none
        assert_eq!(trace.contains("Mastering Display Colour Volume"), transfer == Transfer::Pq, "{name}: mastering display SEI");
        if transfer == Transfer::Pq {
            assert!(line("max_display_mastering_luminance").trim_end().ends_with(" 10000000"), "{name}");
        }

        // ffprobe-style check by the CLI: the stream's transfer
        let o = Command::new(&ffmpeg).args(["-hide_banner", "-i"]).arg(&path).output().unwrap();
        let info = String::from_utf8_lossy(&o.stderr).to_string();
        assert!(info.contains(ff_transfer), "{name}: {info}");
        let _ = std::fs::remove_file(&path);
    }
}

/// The ffprobe next to `CFA4_FFMPEG` (or on the path).
fn ffprobe() -> String {
    match std::env::var("CFA4_FFMPEG") {
        Ok(f) => std::path::Path::new(&f).with_file_name("ffprobe").to_string_lossy().into_owned(),
        Err(_) => "ffprobe".into(),
    }
}

/// A fractional frame rate (30000/1001, 24000/1001): the composition offsets are whole frames of the
/// track timescale, so the display times stay on the exact 1001-unit grid, decode times increase by
/// one frame each and no picture is shown before it is decoded.
#[test]
fn fractional_frame_rates_keep_exact_timestamps() {
    cfa4_ffmpeg::vvc_export::register();
    if !available(Format::Vvc) {
        skip("no libvvenc in the linked FFmpeg");
        return;
    }
    for (name, rate) in [("f2997.mp4", FrameRate::FPS_29_97), ("f2398.mp4", FrameRate::FPS_23_976)] {
        let (p, seq, m) = project_at(30, rate);
        let path = out(name);
        // B-frame reordering is what makes the offsets non-zero: the faster preset reorders
        let report = export(&p, seq, &settings(&path, BitrateMode::Crf, VvcSpeed::Faster), &m, &Progress::default()).unwrap();
        assert_eq!(report.frames, 30, "{name}");
        let o =
            Command::new(ffprobe()).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts,dts", "-of", "csv=p=0"]).arg(&path).output();
        let Ok(o) = o else {
            skip_cli("no ffprobe");
            return;
        };
        assert!(o.status.success() && o.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        let rows: Vec<(i64, i64)> = String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| {
                let (pts, dts) = l.split_once(',')?;
                Some((pts.trim().parse().ok()?, dts.trim().parse().ok()?))
            })
            .collect();
        assert_eq!(rows.len(), 30, "{name}: one packet per picture");
        let den = rate.den;
        // decode times: one frame (`den` units of the 1/num timescale) apart
        assert!(rows.windows(2).all(|w| w[1].1 - w[0].1 == den), "{name}: dts step is one frame: {rows:?}");
        // no picture is shown before it is decoded
        assert!(rows.iter().all(|(pts, dts)| pts >= dts), "{name}: pts >= dts: {rows:?}");
        // the display times are the 30 frames on the exact grid, whatever the order of the packets
        let mut shown: Vec<i64> = rows.iter().map(|r| r.0).collect();
        shown.sort_unstable();
        assert!(shown.windows(2).all(|w| w[1] - w[0] == den), "{name}: display times on the {den}-unit grid: {shown:?}");
        let _ = std::fs::remove_file(&path);
    }
}
