//! AMF encoding in Export (FFmpeg upgrade plan, part F2e-2) through the real export pipeline. Its
//! own test binary: the encoder registry and the hardware counters are process-wide.
//!
//! - Without an AMD GPU and AMD's AMF runtime (the CI, the reference machine), an export with
//!   Hardware encoding Auto that tries AMF anyway is declined and the software encoder writes the
//!   same bytes as with Hardware encoding Off.
//! - The FFmpeg export path itself runs with every other FFmpeg encoder of the three codecs that
//!   starts here (software ones in a build that has them, NVENC on the reference machine): the file
//!   must decode with CFA4's own decoders to the software export's pictures.
//! - With AMF ready (an AMD machine), the AMF export is checked the same way.
#![cfg(feature = "ffmpeg")]

use std::sync::Arc;

use cfa4_export::{BitrateMode, ExportSettings, Format, HardwareEncoding, Progress, export, hw_encode_stats};
use cfa4_ffmpeg::encode;
use cfa4_media::generators::GeneratorSource;
use cfa4_media::{DemoScene, FrameRequest, Generator, MediaSource};
use cfa4_project::{ItemKind, Label, MediaClip, MediaRef, Project, SequenceSettings, TrackKind};
use cfa4_render::SourceMap;
use cfa4_time::{FrameRate, Tick, TimeRange};

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn project(w: u32, h: u32, frames: i64) -> (Arc<Project>, cfa4_project::ItemId, SourceMap) {
    let rate = FrameRate::FPS_24;
    let mut p = Project::new("x");
    let g = GeneratorSource::new(Generator::Demo(DemoScene::OceanSunset), w, h, rate, rate.tick_of(frames));
    let info = g.info().clone();
    let clip = p.add_item(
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
            identity: None,
        }),
        None,
    );
    let seq = p.new_sequence("s", SequenceSettings { width: w, height: h, frame_rate: rate, ..Default::default() }, 1, 1, None);
    let v = p.make_track_item(clip, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, rate.tick_of(frames)), rate).unwrap();
    p.sequence_mut(seq).unwrap().video_tracks[0].items.push(v);
    let mut m = SourceMap::default();
    m.0.insert(clip, Arc::new(g));
    (Arc::new(p), seq, m)
}

fn tmp(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("cfa4-amf-encode-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name).to_string_lossy().to_string()
}

fn decode(path: &str) -> Vec<Arc<cfa4_frame::VideoFrame>> {
    let bytes: Arc<[u8]> = std::fs::read(path).unwrap().into();
    let src = cfa4_codecs::open_bytes(path, bytes).unwrap();
    let rate = src.info().frame_rate();
    let n = rate.frame_at(src.info().duration);
    (0..n).map(|i| src.video_frame(FrameRequest::full(rate.tick_of(i))).unwrap()).collect()
}

fn luma_psnr(a: &cfa4_frame::VideoFrame, b: &cfa4_frame::VideoFrame) -> f64 {
    let (x, y) = (a.luma8(), b.luma8());
    let mse = x.iter().zip(&y).map(|(p, q)| (f64::from(*p) - f64::from(*q)).powi(2)).sum::<f64>() / x.len() as f64;
    if mse == 0.0 { 99.0 } else { 10.0 * (255.0f64 * 255.0 / mse).log10() }
}

fn settings(format: Format, path: String, hw: HardwareEncoding) -> ExportSettings {
    ExportSettings { format, path, include_audio: false, bitrate_kbps: 4000, bitrate_mode: BitrateMode::Vbr1Pass, hardware_encoding: hw, ..Default::default() }
}

fn registered() -> bool {
    match cfa4_ffmpeg::register() {
        Ok(_) => true,
        Err(e) => {
            eprintln!("skipped: the FFmpeg backend is not available ({e})");
            false
        }
    }
}

#[test]
fn amf_without_its_runtime_falls_back_to_the_same_software_bytes() {
    let _one = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !registered() {
        return;
    }
    let status = encode::status();
    eprintln!("{}", status.summary());
    let (p, seq, m) = project(320, 180, 12);
    for format in [Format::H264, Format::Hevc, Format::Av1] {
        let name = format.id();
        let soft = tmp(&format!("{name}-off.mp4"));
        let before = hw_encode_stats();
        export(&p, seq, &settings(format, soft.clone(), HardwareEncoding::Off), &m, &Progress::default()).unwrap();
        assert_eq!(hw_encode_stats(), before, "{name}: Off never tries a hardware encoder");

        let auto = tmp(&format!("{name}-auto.mp4"));
        encode::force_attempt(!status.ready());
        let before = hw_encode_stats();
        let r = export(&p, seq, &settings(format, auto.clone(), HardwareEncoding::Auto), &m, &Progress::default());
        encode::force_attempt(false);
        r.unwrap();
        let after = hw_encode_stats();
        // with AMF ready (an AMD machine with the runtime) the AMF encoder must take the export: a
        // declined attempt there is a failure, not a fallback
        assert!(!status.ready() || after.sessions > before.sessions, "{name}: AMF is ready but its encoder did not take the export");
        if std::env::var_os("CFA4_EXPECT_AMF").is_some() {
            assert!(status.ready(), "CFA4_EXPECT_AMF is set but AMF is not ready: {}", status.summary());
        }
        if after.sessions > before.sessions {
            // an AMD machine with the runtime: the AMF export decodes to the software export's pictures
            assert!(status.ready(), "{name}: a session without AMF ready");
            assert_eq!(after.frames - before.frames, 12, "{name}: every picture went through AMF");
            let (a, b) = (decode(&soft), decode(&auto));
            assert_eq!((a.len(), b.len()), (12, 12), "{name}: frame counts");
            let worst = a.iter().zip(&b).map(|(x, y)| luma_psnr(x, y)).fold(99.0, f64::min);
            assert!(worst > 30.0, "{name}: the AMF export differs from the software one: {worst:.1} dB");
            continue;
        }
        assert_eq!(after.declined - before.declined, 1, "{name}: the AMF attempt is counted as declined");
        assert_eq!(after.frames, before.frames);
        assert_eq!(std::fs::read(&soft).unwrap(), std::fs::read(&auto).unwrap(), "{name}: the fallback is the software export, byte for byte");
    }
}

#[test]
fn the_ffmpeg_export_path_writes_files_cfa4_decodes() {
    let _one = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !registered() {
        return;
    }
    const CANDIDATES: &[(&str, Format)] = &[
        ("libx264", Format::H264),
        ("h264_nvenc", Format::H264),
        ("libx265", Format::Hevc),
        ("hevc_nvenc", Format::Hevc),
        ("libsvtav1", Format::Av1),
        ("libaom-av1", Format::Av1),
        ("av1_nvenc", Format::Av1),
    ];
    let (p, seq, m) = project(640, 360, 24);
    let mut ran = Vec::new();
    for &(encoder, format) in CANDIDATES {
        if let Err(why) = encode::encoder_starts(encoder) {
            eprintln!("{encoder}: not tried ({why})");
            continue;
        }
        let soft = tmp(&format!("{encoder}-soft.mp4"));
        export(&p, seq, &settings(format, soft.clone(), HardwareEncoding::Off), &m, &Progress::default()).unwrap();
        let out = tmp(&format!("{encoder}.mp4"));
        encode::force_encoder(Some(encoder));
        let before = hw_encode_stats();
        let r = export(&p, seq, &settings(format, out.clone(), HardwareEncoding::Auto), &m, &Progress::default());
        encode::force_encoder(None);
        r.unwrap_or_else(|e| panic!("{encoder}: {e}"));
        assert_eq!(hw_encode_stats().sessions - before.sessions, 1, "{encoder}: the FFmpeg encoder took the export");
        let (a, b) = (decode(&soft), decode(&out));
        assert_eq!((a.len(), b.len()), (24, 24), "{encoder}: frame counts");
        let worst = a.iter().zip(&b).map(|(x, y)| luma_psnr(x, y)).fold(99.0, f64::min);
        assert!(worst > 30.0, "{encoder}: the export differs from the software one: {worst:.1} dB");
        eprintln!("{encoder}: {} bytes, worst luma PSNR against the software export {worst:.1} dB", std::fs::metadata(&out).unwrap().len());
        ran.push(encoder);
    }
    if ran.is_empty() {
        eprintln!("skipped: no FFmpeg H.264 / H.265 / AV1 encoder starts here (the base FFmpeg build has software encoders for none of them)");
    }
}
