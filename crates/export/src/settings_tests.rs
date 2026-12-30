//! M6.5 export settings: image sequences, audio-only formats, frame size / rate / scaling,
//! loudness normalization, two-pass and CBR H.264, the video limiter, overlays, metadata and the
//! QuickTime multiplexer. ffprobe / ffmpeg are used only as external test oracles.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cfa4_media::generators::GeneratorSource;
use cfa4_media::{FrameRequest, Generator, MediaSource};
use cfa4_project::{ItemKind, Label, MediaClip, MediaRef, SequenceSettings, TrackKind};
use cfa4_render::SourceMap;
use cfa4_time::TICKS_PER_SECOND;

use super::*;

/// A scratch directory under the workspace `target/`, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let d = cfa4_testkit::fixtures::workspace_root().join("target").join("export-tests").join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Scratch(d)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().to_string()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A `w`×`h` 24 fps sequence: a colour matte (1 s) and optionally a 440 Hz tone at `tone_db`.
fn matte(color: [f32; 4], w: u32, h: u32, tone_db: Option<f32>) -> (Arc<Project>, ItemId, SourceMap) {
    matte_secs(color, w, h, tone_db, 1)
}

/// [`matte`] lasting `secs` seconds.
fn matte_secs(color: [f32; 4], w: u32, h: u32, tone_db: Option<f32>, secs: i64) -> (Arc<Project>, ItemId, SourceMap) {
    let mut p = Project::new("m");
    let r = FrameRate::FPS_24;
    let dur = Tick((secs + 1) * TICKS_PER_SECOND);
    let mut m = SourceMap::default();
    let mut add = |p: &mut Project, g: GeneratorSource| {
        let info = g.info().clone();
        let id = p.add_item(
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
        m.0.insert(id, Arc::new(g) as Arc<dyn MediaSource>);
        id
    };
    let v = add(&mut p, GeneratorSource::new(Generator::ColorMatte { color }, w, h, r, dur));
    let a = tone_db.map(|db| add(&mut p, GeneratorSource::new(Generator::Tone { hz: 440.0, db }, w, h, r, dur)));
    let seq = p.new_sequence("s", SequenceSettings { width: w, height: h, frame_rate: r, ..Default::default() }, 1, 1, None);
    let vi = p.make_track_item(v, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(24 * secs)), r).unwrap();
    p.sequence_mut(seq).unwrap().video_tracks[0].items.push(vi.into());
    if let Some(a) = a {
        let ai = p.make_track_item(a, TrackKind::Audio, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(24 * secs)), r).unwrap();
        p.sequence_mut(seq).unwrap().audio_tracks[0].items.push(ai.into());
    }
    (Arc::new(p), seq, m)
}

fn ffprobe_json(args: &[&str], path: &str) -> Option<serde_json::Value> {
    let ffprobe = cfa4_testkit::ffprobe_or_skip("export settings")?;
    let mut a = vec!["-v", "error", "-of", "json"];
    a.extend_from_slice(args);
    a.push(path);
    let out = std::process::Command::new(ffprobe).args(&a).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

/// Whether `ffprobe -demuxers` lists `name` (the name column only).
fn ffprobe_has_demuxer(ffprobe: &Path, name: &str) -> bool {
    let Ok(out) = std::process::Command::new(ffprobe).args(["-hide_banner", "-demuxers"]).output() else { return false };
    String::from_utf8_lossy(&out.stdout).lines().any(|l| l.split_whitespace().nth(1).is_some_and(|n| n.split(',').any(|n| n == name)))
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

#[test]
fn hls_writes_segments_and_playlists() {
    let (p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 13);
    let dir = Scratch::new("hls");
    let path = dir.path("Demo.m3u8");
    // a key frame every two seconds: segments are cut at 6 and 12 s
    let s = ExportSettings { format: Format::Hls, path: path.clone(), bitrate_kbps: 300, keyframe_distance: Some(48), ..Default::default() };
    assert_eq!((s.video_format(), s.audio_codec(), s.extension()), (Format::H264, AudioCodec::Aac, "m3u8"));
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.frames, 13 * 24);
    let files = hls_files(&path, 36);
    let segs: Vec<String> = (0..3).map(|n| files.segment(n)).collect();
    let asegs: Vec<String> = (0..3).map(|n| files.audio_segment(n)).collect();
    let mut want = vec![files.media.clone(), files.init.clone()];
    want.extend(segs.clone());
    want.extend([files.audio_media.clone(), files.audio_init.clone()]);
    want.extend(asegs.clone());
    assert_eq!(r.extra_files, want);
    assert!(!Path::new(&files.segment(3)).exists() && !Path::new(&files.audio_segment(3)).exists());

    // the sound is an audio group the variant refers to (RFC 8216 §4.3.4.1, §4.3.4.2)
    let master = std::fs::read_to_string(&path).unwrap();
    assert!(master.starts_with("#EXTM3U\n#EXT-X-VERSION:7\n"), "{master}");
    assert!(
        master.contains(
            "\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME=\"Audio\",DEFAULT=YES,AUTOSELECT=YES,CHANNELS=\"2\",URI=\"Demo_audio.m3u8\"\n#EXT-X-STREAM-INF:"
        ),
        "{master}"
    );
    assert!(
        master.contains("CODECS=\"avc1.") && master.contains(",mp4a.40.2\",RESOLUTION=64x36,FRAME-RATE=24.000,AUDIO=\"audio\"\nDemo_36p.m3u8\n"),
        "{master}"
    );
    let audio_media = std::fs::read_to_string(&files.audio_media).unwrap();
    assert!(audio_media.contains("#EXT-X-MAP:URI=\"Demo_audio_init.mp4\"\n") && !audio_media.contains("EXT-X-MEDIA:"), "{audio_media}");
    let adurations: Vec<f64> = audio_media.lines().filter_map(|l| l.strip_prefix("#EXTINF:")).map(|l| l.trim_end_matches(',').parse().unwrap()).collect();
    assert_eq!(adurations.len(), 3, "{audio_media}");
    assert!((adurations.iter().sum::<f64>() - 13.0).abs() < 0.1, "{audio_media}");
    assert!(audio_media.contains("\nDemo_audio_00000.m4s\n") && audio_media.contains("\nDemo_audio_00002.m4s\n"));
    let media = std::fs::read_to_string(&files.media).unwrap();
    assert!(media.contains("#EXT-X-TARGETDURATION:6\n") && media.contains("#EXT-X-MAP:URI=\"Demo_36p_init.mp4\"\n"), "{media}");
    assert!(media.ends_with("#EXT-X-ENDLIST\n"), "{media}");
    let durations: Vec<f64> = media.lines().filter_map(|l| l.strip_prefix("#EXTINF:")).map(|l| l.trim_end_matches(',').parse().unwrap()).collect();
    assert_eq!(durations, [6.0, 6.0, 1.0], "{media}");
    assert!(media.contains("\nDemo_36p_00000.m4s\n") && media.contains("\nDemo_36p_00002.m4s\n"));

    // the init segment and the segments together are one fragmented MP4
    let init = std::fs::read(&files.init).unwrap();
    let mut whole = init.clone();
    let mut firsts = Vec::new();
    for seg in &segs {
        let b = std::fs::read(seg).unwrap();
        assert_eq!(&b[4..8], b"moof", "{seg}");
        let one: Vec<u8> = init.iter().chain(&b).copied().collect();
        let f = cfa4_isobmff::open(one.as_slice()).unwrap();
        firsts.push(f.tracks[0].samples[0].is_sync);
        whole.extend(b);
    }
    assert_eq!(firsts, [true, true, true], "every segment starts at a key frame");
    let f = cfa4_isobmff::open(whole.as_slice()).unwrap();
    assert!(f.fragmented);
    assert_eq!(f.tracks.len(), 1, "one track per file (CMAF)");
    assert_eq!(f.tracks[0].samples.len(), 13 * 24);
    assert_eq!(f.tracks[0].samples[0].pts, 0, "the first picture at 0");
    // the sound's init and segments are their own fragmented MP4
    let mut whole = std::fs::read(&files.audio_init).unwrap();
    for seg in &asegs {
        let b = std::fs::read(seg).unwrap();
        assert_eq!(&b[4..8], b"moof", "{seg}");
        whole.extend(b);
    }
    let f = cfa4_isobmff::open(whole.as_slice()).unwrap();
    assert_eq!(f.tracks.len(), 1);
    assert_eq!(f.tracks[0].kind, cfa4_isobmff::TrackKind::Audio);
    // the sound covers the picture: 13 s plus the AAC priming, in 1024-sample units
    let audio_end: i64 = f.tracks[0].samples.iter().map(|s| i64::from(s.duration)).sum();
    assert!((13 * 48_000 + 1024..13 * 48_000 + 3 * 1024).contains(&audio_end), "{audio_end}");

    if let Some(j) = ffprobe_json(&["-show_streams", "-show_format"], &path) {
        assert_eq!(j["format"]["format_name"], "hls");
        let dur: f64 = j["format"]["duration"].as_str().unwrap().parse().unwrap();
        assert!((dur - 13.0).abs() < 0.1, "duration {dur}");
        let codecs: Vec<&str> = j["streams"].as_array().unwrap().iter().filter_map(|s| s["codec_name"].as_str()).collect();
        assert!(codecs.contains(&"h264") && codecs.contains(&"aac"), "{codecs:?}");
    }
    if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("HLS decode") {
        let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-xerror", "-i", &path, "-f", "null", "-"]).output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
        let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-i", &path, "-map", "0:v", "-f", "framecrc", "-"]).output().unwrap();
        let frames = String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(frames, 13 * 24, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn hls_settings_round_trip_and_summary() {
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "hls", "bitrateKbps": 5000})).unwrap();
    assert_eq!((s.format, s.video_format(), s.audio_codec(), s.extension()), (Format::Hls, Format::H264, AudioCodec::Aac, "m3u8"));
    assert_eq!((Format::from_name("m3u8"), Format::from_name("HLS"), Format::Hls.id()), (Some(Format::Hls), Some(Format::Hls), "hls"));
    let sum = s.summary(1920, 1080, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND));
    assert_eq!(sum.format, "HLS (HTTP Live Streaming) (fragmented MP4 segments)");
    assert!(sum.video.contains("Target 5.00 Mbps"), "{}", sum.video);
    assert!(sum.audio.starts_with("AAC, "), "{}", sum.audio);
}

/// Walk top-level boxes, including the extended-size `mdat`; never match codec payload bytes.
fn top_level_boxes(bytes: &[u8]) -> Vec<([u8; 4], usize, usize)> {
    let mut boxes = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let header = &bytes[offset..offset + 8];
        let size = u32::from_be_bytes(header[..4].try_into().unwrap());
        let (size, header_len) = match size {
            0 => (bytes.len() - offset, 8),
            1 => (usize::try_from(u64::from_be_bytes(bytes[offset + 8..offset + 16].try_into().unwrap())).unwrap(), 16),
            n => (n as usize, 8),
        };
        assert!(size >= header_len && size <= bytes.len() - offset);
        boxes.push((header[4..8].try_into().unwrap(), offset, offset + size));
        offset += size;
    }
    boxes
}

/// #3459: MP4 uploads need `moov` before `mdat`, on disk and in browser downloads alike.
#[test]
fn mp4_faststart_preserves_video_and_audio_for_every_output() {
    let (p, seq, m) = matte([1.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("mp4-faststart");
    for multiplexer in [Multiplexer::Mp4, Multiplexer::Mov] {
        for mode in ["disk", "reserved", "memory"] {
            let ext = if multiplexer == Multiplexer::Mp4 { "mp4" } else { "mov" };
            let path = dir.path(&format!("{mode}.{ext}"));
            let captured = Arc::new(Mutex::new(Vec::new()));
            let mut settings = ExportSettings {
                format: Format::H264,
                multiplexer,
                path: path.clone(),
                range: Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(6))),
                hardware_encoding: HardwareEncoding::Off,
                gpu_rendering: GpuRendering::Off,
                audio: AudioSettings { codec: AudioCodec::Aac, ..Default::default() },
                ..Default::default()
            };
            if mode == "reserved" {
                settings.output_file = Some(Arc::new(std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path).unwrap()));
            } else if mode == "memory" {
                let captured = captured.clone();
                settings.sink = Some(OutputSink(Arc::new(move |_, bytes| {
                    *captured.lock().unwrap() = bytes;
                    Ok(())
                })));
            }
            let report = export(&p, seq, &settings, &m, &Progress::default()).unwrap();
            let bytes = if mode == "memory" {
                assert!(!Path::new(&path).exists(), "a download must not create a disk file");
                std::mem::take(&mut *captured.lock().unwrap())
            } else {
                std::fs::read(&path).unwrap()
            };
            assert_eq!(report.frames, 6);
            assert_eq!(report.bytes, bytes.len() as u64);
            let boxes = top_level_boxes(&bytes);
            assert_eq!(boxes[0].0, *b"ftyp");
            let moov = boxes.iter().find(|b| b.0 == *b"moov").unwrap();
            let mdat = boxes.iter().find(|b| b.0 == *b"mdat").unwrap();
            assert_eq!(moov.1 < mdat.1, multiplexer == Multiplexer::Mp4, "{mode}.{ext}");
            let file = cfa4_isobmff::open(bytes.as_slice()).unwrap();
            assert_eq!(file.tracks.len(), 2);
            let video = file.track_of_kind(cfa4_isobmff::TrackKind::Video).unwrap();
            assert_eq!(file.tracks[video].samples.len(), 6);
            for (track, t) in file.tracks.iter().enumerate() {
                for (index, sample) in t.samples.iter().enumerate() {
                    assert!(sample.offset >= mdat.1 as u64 + 8);
                    assert!(sample.offset + u64::from(sample.size) <= mdat.2 as u64);
                    assert_eq!(file.read_sample(bytes.as_slice(), track, index).unwrap().len(), sample.size as usize);
                }
            }
            let src = cfa4_codecs::open_bytes(&path, bytes.into()).unwrap();
            for frame in [0, 3, 5] {
                let rgba = src.video_frame(FrameRequest::full(FrameRate::FPS_24.tick_of(frame))).unwrap().to_rgba8();
                assert!(rgba[0] > 230 && rgba[1] < 30 && rgba[2] < 30, "{mode}.{ext}: frame {frame}");
            }
            let audio = src.audio(0, 12_000, 48_000).unwrap();
            assert_eq!(audio.channels.len(), 2);
            assert!(audio.channels.iter().all(|c| c.len() == 12_000 && c.iter().any(|v| v.abs() > 0.1)), "{mode}.{ext}: audible tone");
            // A -6 dB sine has RMS near 0.35; allow for AAC loss and boundary transients.
            let level = rms(&audio.channels);
            assert!((0.2..0.5).contains(&level), "{mode}.{ext}: decoded tone RMS {level}");
        }
    }
}

#[test]
fn mp4_faststart_reports_unreadable_reserved_output() {
    let (p, seq, m) = matte([1.0, 0.0, 0.0, 1.0], 64, 36, None);
    let dir = Scratch::new("mp4-faststart-write-only");
    let path = dir.path("write-only.mp4");
    let settings = ExportSettings {
        format: Format::H264,
        path: path.clone(),
        include_audio: false,
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(1))),
        output_file: Some(Arc::new(std::fs::OpenOptions::new().write(true).create_new(true).open(&path).unwrap())),
        ..Default::default()
    };
    let progress = Progress::default();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| export(&p, seq, &settings, &m, &progress)));
    assert!(matches!(result.unwrap(), Err(ExportError::Io(_))));
    assert!(!progress.finished.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn image_sequences_are_numbered_like_premiere() {
    let (p, seq, m) = matte([1.0, 0.0, 0.0, 1.0], 320, 180, None);
    for (fmt, ext) in [(Format::PngSequence, "png"), (Format::TiffSequence, "tif"), (Format::BmpSequence, "bmp")] {
        let dir = Scratch::new(&format!("seq-{ext}"));
        let mut s = ExportSettings { format: fmt, path: dir.path(&format!("Shot 01.{ext}")), scale: 0.5, ..Default::default() };
        s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(12)));
        let prog = Progress::default();
        let r = export(&p, seq, &s, &m, &prog).unwrap();
        assert_eq!(r.frames, 12);
        assert_eq!(prog.done.load(Ordering::Relaxed), 12);
        let want: Vec<String> = (0..12).map(|i| format!("Shot 01{i:03}.{ext}")).collect();
        assert_eq!(files_in(&dir.0), want, "{fmt:?}");
        let img = image::open(dir.0.join(&want[5])).unwrap().to_rgb8();
        assert_eq!((img.width(), img.height()), (160, 90));
        let px = img.get_pixel(80, 45).0;
        assert!(px[0] > 240 && px[1] < 15, "{fmt:?} {px:?}");
    }
}

/// DPX at 12 and 16 bits (CFA4-PROCODEC-002 WP3): `dpx_bit_depth` sets the component size, alpha is
/// kept from 12 bits on (straight, descriptor 51), other depths are refused; ffmpeg (external
/// oracle) decodes every still.
#[test]
fn dpx_sequence_bit_depths_and_alpha() {
    let (p, seq, m) = matte([0.0, 0.0, 1.0, 0.5], 64, 36, None);
    for (depth, alpha) in [(12u8, false), (16, false), (12, true), (16, true)] {
        let dir = Scratch::new(&format!("dpxdeep-{depth}-{alpha}"));
        let mut s = ExportSettings { format: Format::DpxSequence, path: dir.path("D.dpx"), alpha, dpx_bit_depth: depth, ..Default::default() };
        s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(2)));
        assert!(s.supports_alpha(), "{depth}-bit");
        assert_eq!(s.keeps_alpha(), alpha);
        let video = s.summary(160, 90, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND)).video;
        assert!(video.contains(&format!("{depth}-bit RGB{}", if alpha { "A" } else { "" })), "{video}");
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        let first = dir.0.join("D000.dpx");
        let bytes = std::fs::read(&first).unwrap();
        let comps = if alpha { 4 } else { 3 };
        assert_eq!(bytes.len(), 2048 + 64 * 36 * comps * 2, "{depth}-bit alpha {alpha}");
        assert_eq!((bytes[800], bytes[803]), (if alpha { 51 } else { 50 }, depth));
        let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("DPX bit depths") else { continue };
        let first = first.to_string_lossy().to_string();
        let out = std::process::Command::new(ffmpeg).args(["-v", "error", "-i", &first, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).output().unwrap();
        assert!(out.status.success(), "{first}: {}", String::from_utf8_lossy(&out.stderr));
        let at = (18 * 64 + 32) * 4;
        let px = &out.stdout[at..at + 4];
        if alpha {
            assert!((100..=160).contains(&px[3]) && px[2] > 200 && px[0] < 15, "{first} straight alpha: {px:?}");
        } else {
            assert!(px[3] == 255 && px[2] > 100 && px[0] < 20, "{first}: {px:?}");
        }
    }
    // 10 bits carries no alpha; other depths are refused
    let ten = ExportSettings { format: Format::DpxSequence, alpha: true, ..Default::default() };
    assert!(!ten.supports_alpha() && !ten.keeps_alpha());
    let bad = ExportSettings { format: Format::DpxSequence, dpx_bit_depth: 14, ..Default::default() };
    assert!(bad.validate().is_err());
}

/// JPEG, Targa and DPX sequences (#779): numbered like the others, JPEG at the export quality,
/// Targa with alpha when asked; every still decoded by ffmpeg (external test oracle).
#[test]
fn jpeg_targa_and_dpx_sequences() {
    let (p, seq, m) = matte([0.0, 0.0, 1.0, 0.5], 64, 36, None);
    let mut jpeg_sizes = Vec::new();
    for (fmt, ext, alpha, quality) in [
        (Format::JpegSequence, "jpg", false, 95),
        (Format::JpegSequence, "jpg", false, 20),
        (Format::TgaSequence, "tga", false, 90),
        (Format::TgaSequence, "tga", true, 90),
        (Format::DpxSequence, "dpx", false, 90),
    ] {
        let dir = Scratch::new(&format!("seq3-{ext}-{alpha}-{quality}"));
        let mut s = ExportSettings { format: fmt, path: dir.path(&format!("Shot.{ext}")), alpha, quality, ..Default::default() };
        s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(3)));
        assert_eq!(Format::from_name(fmt.id()), Some(fmt));
        assert!(fmt.is_image_sequence() && s.is_image_sequence() && !s.has_audio());
        let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
        assert_eq!(r.frames, 3);
        let want: Vec<String> = (0..3).map(|i| format!("Shot{i:03}.{ext}")).collect();
        assert_eq!(files_in(&dir.0), want, "{fmt:?}");
        let first = dir.0.join(&want[0]);
        let bytes = std::fs::read(&first).unwrap();
        match fmt {
            Format::JpegSequence => {
                let px = image::load_from_memory(&bytes).unwrap().to_rgb8().get_pixel(32, 18).0;
                assert!(px[2] > 100 && px[0] < 20, "{px:?}");
                jpeg_sizes.push(bytes.len());
            }
            Format::DpxSequence => assert_eq!(bytes.len(), 2048 + 64 * 36 * 4),
            _ => assert_eq!(bytes.len(), 18 + 64 * 36 * if alpha { 4 } else { 3 } + 26),
        }
        let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("jpeg / targa / dpx sequences") else { continue };
        let first = first.to_string_lossy().to_string();
        let out = std::process::Command::new(ffmpeg).args(["-v", "error", "-i", &first, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).output().unwrap();
        assert!(out.status.success(), "{first}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.stdout.len(), 64 * 36 * 4, "{first}");
        let at = (18 * 64 + 32) * 4;
        let px = &out.stdout[at..at + 4];
        if alpha {
            assert!((100..=160).contains(&px[3]) && px[2] > 200 && px[0] < 15, "{first} straight alpha: {px:?}");
        } else {
            assert!(px[3] == 255 && px[2] > 100 && px[2] < 240 && px[0] < 20, "{first} flattened over black: {px:?}");
        }
        // the top-left pixel is the top row (Targa is stored bottom-up), and all of it is blue
        assert!(out.stdout.as_chunks::<4>().0.iter().all(|p| p[2] > 100 && p[0] < 20), "{first}");
    }
    assert!(jpeg_sizes[0] > jpeg_sizes[1], "quality 95 must be larger than quality 20: {jpeg_sizes:?}");
}

/// OpenEXR sequences (#806): numbered like the others, half-float linear light, RGBA with
/// premultiplied alpha when asked; ffprobe / ffmpeg (external test oracles) read every still.
#[test]
fn openexr_sequences() {
    let (p, seq, m) = matte([0.0, 0.0, 1.0, 0.5], 64, 36, None);
    for alpha in [false, true] {
        let dir = Scratch::new(&format!("seq-exr-{alpha}"));
        let mut s = ExportSettings { format: Format::ExrSequence, path: dir.path("Shot.exr"), alpha, ..Default::default() };
        s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(3)));
        assert_eq!(Format::from_name("OpenEXR"), Some(Format::ExrSequence));
        assert!(s.is_image_sequence() && s.supports_alpha() && s.keeps_alpha() == alpha && !s.has_audio());
        let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
        assert_eq!(r.frames, 3);
        let want: Vec<String> = (0..3).map(|i| format!("Shot{i:03}.exr")).collect();
        assert_eq!(files_in(&dir.0), want);
        let first = dir.0.join(&want[0]);
        let bytes = std::fs::read(&first).unwrap();
        assert_eq!(&bytes[..4], &[0x76, 0x2F, 0x31, 0x01]);
        // every frame carries its time code (consecutive) and the frame rate
        let timing: Vec<(Option<i64>, FrameRate)> = want
            .iter()
            .map(|f| {
                let src = cfa4_media::open_bytes("f.exr", std::fs::read(dir.0.join(f)).unwrap().into(), &[]).unwrap();
                (src.info().start_timecode, src.info().video.as_ref().unwrap().frame_rate)
            })
            .collect();
        let t0 = timing[0].0.expect("time code");
        assert_eq!(timing.iter().map(|t| t.0).collect::<Vec<_>>(), vec![Some(t0), Some(t0 + 1), Some(t0 + 2)]);
        assert!(timing.iter().all(|t| t.1 == timing[0].1));
        let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("OpenEXR sequences") else { continue };
        let out = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&first)
            .args(["-f", "rawvideo", "-pix_fmt", "gbrapf32le", "-"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let n = 64 * 36;
        assert_eq!(out.stdout.len(), n * 16);
        let plane = |p: usize| -> Vec<f32> { out.stdout[p * n * 4..(p + 1) * n * 4].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect() };
        let (g, b, r, a) = (plane(0), plane(1), plane(2), plane(3));
        for i in 0..n {
            assert!(g[i].abs() < 1e-3 && r[i].abs() < 1e-3, "pixel {i}: no red or green");
            if alpha {
                // pure blue (linear 1.0) at 50 % opacity, premultiplied
                assert!((a[i] - 0.5).abs() < 0.01 && (b[i] - a[i]).abs() < 2e-3, "pixel {i}: {} / {}", b[i], a[i]);
            } else {
                // flattened over black, then linearised: well below the encoded half level
                assert!(a[i] == 1.0 && b[i] > 0.1 && b[i] < 0.5, "pixel {i}: {} / {}", b[i], a[i]);
            }
        }
    }
}

/// Compressed OpenEXR sequences (#874): the export setting reaches every still, which shrinks
/// and (ffmpeg as the external oracle) decodes to the same pixels as the uncompressed file.
#[test]
fn openexr_sequences_compress() {
    let (p, seq, m) = matte([0.2, 0.6, 1.0, 0.5], 64, 36, None);
    let mut files = Vec::new();
    for c in ExrCompression::ALL {
        let dir = Scratch::new(&format!("seq-exr-{c:?}"));
        let mut s = ExportSettings { format: Format::ExrSequence, path: dir.path("c.exr"), alpha: true, exr_compression: c, ..Default::default() };
        s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(1)));
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        let path = dir.0.join("c000.exr");
        let bytes = std::fs::read(&path).unwrap();
        let at = bytes.windows(24).position(|w| w == b"compression\0compression\0").unwrap() + 28;
        assert_eq!(bytes[at], [0, 1, 2, 3, 4][files.len()], "{c:?}");
        files.push((c, path, bytes.len(), dir));
    }
    let plain = files[0].2;
    for (c, _, len, _) in &files[1..] {
        assert!(*len < plain / 2, "{c:?}: {len} bytes vs {plain} uncompressed");
    }
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("compressed OpenEXR sequences") else { return };
    let decode = |path: &Path| {
        let out =
            std::process::Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(path).args(["-f", "rawvideo", "-pix_fmt", "gbrapf32le", "-"]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    };
    let want = decode(&files[0].1);
    assert_eq!(want.len(), 64 * 36 * 16);
    for (c, path, _, _) in &files[1..] {
        assert!(decode(path) == want, "{c:?} decodes differently");
    }
}

/// `alpha` keeps straight alpha in PNG and TIFF sequences; off (the default) flattens over black (#160)
/// and writes RGB files without an alpha channel (#1863).
#[test]
fn image_sequences_keep_alpha_when_asked() {
    let (p, seq, m) = matte([0.0, 0.0, 1.0, 0.5], 64, 36, None);
    for (fmt, ext) in [(Format::PngSequence, "png"), (Format::TiffSequence, "tif")] {
        for alpha in [false, true] {
            let dir = Scratch::new(&format!("alpha-{ext}-{alpha}"));
            let mut s = ExportSettings { format: fmt, path: dir.path(&format!("a.{ext}")), alpha, ..Default::default() };
            s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(2)));
            export(&p, seq, &s, &m, &Progress::default()).unwrap();
            let file = dir.0.join(format!("a000.{ext}"));
            if fmt == Format::PngSequence {
                let colour_type = std::fs::read(&file).unwrap()[25];
                assert_eq!(colour_type, if alpha { 6 } else { 2 }, "PNG colour type, alpha={alpha}");
            }
            let img = image::open(&file).unwrap();
            let px = img.to_rgba8().get_pixel(32, 18).0;
            assert_eq!(img.color().has_alpha(), alpha, "{fmt:?} alpha channel written, alpha={alpha}");
            if alpha {
                assert!((100..=160).contains(&px[3]) && px[2] > 200 && px[0] < 15, "{fmt:?} straight alpha: {px:?}");
            } else {
                assert!(px[3] == 255 && px[2] > 100 && px[2] < 240 && px[0] < 15, "{fmt:?} flattened over black: {px:?}");
            }
        }
    }
    // the PNG size estimate counts the channels actually written, as TIFF's does
    let rate = FrameRate::FPS_24;
    let png = |alpha| ExportSettings { format: Format::PngSequence, alpha, ..Default::default() }.estimate_bytes(320, 180, rate, 48_000, rate.tick_of(1));
    assert_eq!(png(false) * 4, png(true) * 3, "PNG estimate: {} RGB vs {} RGBA", png(false), png(true));
}

/// Thumbnails (`encode_png`) and an 8-bit PNG Export Frame keep the alpha they are given: only the
/// sequence's `alpha` switch drops it (#1863).
#[test]
fn png_stills_keep_their_alpha_channel() {
    let half = cfa4_render::Image::filled(4, 2, [0.0, 0.0, 0.5, 0.5]);
    let thumb = encode_png(half.to_rgba8(), 4, 2).unwrap();
    assert_eq!(thumb[25], 6, "encode_png colour type");
    let frame = still::encode(&half, still::StillFormat::Png, 8).unwrap();
    assert_eq!(frame[25], 6, "Export Frame PNG colour type");
}

#[test]
fn wav_and_aiff_audio_only() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("audio");
    // WAV, 24-bit mono at 44.1 kHz
    let wav = dir.path("a.wav");
    let mut s = ExportSettings { format: Format::Wav, path: wav.clone(), ..Default::default() };
    s.audio = AudioSettings { sample_rate: Some(44_100), channels: 1, bits: 24, ..Default::default() };
    s.range = Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND / 2)));
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let b = std::fs::read(&wav).unwrap();
    assert_eq!(u16::from_le_bytes([b[22], b[23]]), 1, "mono");
    assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 44_100);
    assert_eq!(u16::from_le_bytes([b[34], b[35]]), 24);
    assert_eq!(u32::from_le_bytes(b[40..44].try_into().unwrap()), 22_050 * 3, "0.5 s of 24-bit mono");
    // AIFF, 16-bit stereo at the sequence rate
    let aif = dir.path("a.aif");
    let mut s = ExportSettings { format: Format::Aiff, path: aif.clone(), ..Default::default() };
    s.range = Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND / 2)));
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let b = std::fs::read(&aif).unwrap();
    assert_eq!(&b[..4], b"FORM");
    assert_eq!(&b[8..12], b"AIFF");
    assert_eq!(u16::from_be_bytes([b[20], b[21]]), 2);
    assert_eq!(u32::from_be_bytes(b[22..26].try_into().unwrap()), 24_000);
    if let Some(j) = ffprobe_json(&["-show_streams"], &aif) {
        let st = &j["streams"][0];
        assert_eq!(st["codec_name"], "pcm_s16be");
        assert_eq!(st["sample_rate"], "48000");
        assert_eq!(st["channels"], 2);
    }
    if let Some(j) = ffprobe_json(&["-show_streams"], &wav) {
        assert_eq!(j["streams"][0]["codec_name"], "pcm_s24le");
    }
}

/// Root-mean-square level of decoded planar audio.
fn rms(planes: &[Vec<f32>]) -> f32 {
    let n = planes.iter().map(Vec::len).sum::<usize>().max(1);
    (planes.iter().flatten().map(|s| s * s).sum::<f32>() / n as f32).sqrt()
}

#[test]
fn aac_audio_writes_m4a_and_adts() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("aac-audio");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND)));
    // .m4a: one AAC track, no video, the encoder delay in an edit list
    let m4a = dir.path("a.m4a");
    let s = ExportSettings { format: Format::Aac, path: m4a.clone(), range, ..Default::default() };
    assert!(!s.has_video());
    assert_eq!(s.audio_codec(), AudioCodec::Aac);
    assert_eq!(s.extension(), "m4a");
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.frames, 48_000, "one second of samples");
    let bytes = std::fs::read(&m4a).unwrap();
    let file = cfa4_isobmff::open(bytes.clone()).unwrap();
    assert_eq!(file.tracks.len(), 1, "audio only");
    let t = &file.tracks[0];
    let cfa4_isobmff::CodecConfig::Aac(cfg) = &t.entries[0].codec else { panic!("not AAC: {:?}", t.entries[0].codec) };
    assert_eq!((cfg.object_type, cfg.sample_rate, cfg.channel_config), (2, 48_000, 2));
    assert!(t.samples.len() >= 48_000 / 1024, "{} access units", t.samples.len());
    let mut dec = cfa4_aac::Decoder::new(&cfg.asc).unwrap();
    let mut pcm: Vec<Vec<f32>> = Vec::new();
    for i in 0..t.samples.len() {
        let out = dec.decode(&file.read_sample(&bytes, 0, i).unwrap()).unwrap();
        pcm.resize(out.len(), Vec::new());
        pcm.iter_mut().zip(out).for_each(|(a, b)| a.extend(b));
    }
    // the -6 dBFS tone (RMS about 0.35) survives the round trip
    assert!((0.2..0.5).contains(&rms(&pcm)), "rms {}", rms(&pcm));
    if let Some(j) = ffprobe_json(&["-show_streams", "-show_format"], &m4a) {
        assert_eq!(j["streams"].as_array().unwrap().len(), 1);
        let st = &j["streams"][0];
        assert_eq!(st["codec_name"], "aac");
        assert_eq!(st["sample_rate"], "48000");
        assert_eq!(st["channels"], 2);
        let d: f64 = j["format"]["duration"].as_str().unwrap().parse().unwrap();
        assert!((d - 1.0).abs() < 0.03, "duration {d}");
    }

    // .aac: raw ADTS, mono 44.1 kHz at 128 kbps
    let adts = dir.path("a.aac");
    let mut s = ExportSettings { format: Format::Aac, path: adts.clone(), range, ..Default::default() };
    s.audio = AudioSettings { sample_rate: Some(44_100), channels: 1, bitrate_kbps: 128, ..Default::default() };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let b = std::fs::read(&adts).unwrap();
    // AAC-LC 44.1 kHz (index 4) mono: 00010 0100 0001 000
    let mut dec = cfa4_aac::Decoder::new(&[0x12, 0x08]).unwrap();
    let (mut pos, mut units, mut pcm) = (0usize, 0usize, vec![Vec::new()]);
    while pos < b.len() {
        let h = &b[pos..pos + 7];
        assert_eq!((h[0], h[1] & 0xF6), (0xFF, 0xF0), "ADTS sync at {pos}");
        assert_eq!(h[1] & 0x01, 1, "no CRC");
        assert_eq!(((h[2] >> 2) & 0x0F, ((h[2] & 1) << 2) | (h[3] >> 6)), (4, 1), "44.1 kHz mono");
        let len = ((h[3] as usize & 0x03) << 11) | ((h[4] as usize) << 3) | (h[5] as usize >> 5);
        assert!(len > 7 && pos + len <= b.len(), "frame length {len} at {pos}");
        pcm[0].extend(dec.decode(&b[pos + 7..pos + len]).unwrap().swap_remove(0));
        pos += len;
        units += 1;
    }
    assert!(units >= 44_100 / 1024, "{units} frames");
    assert!((0.2..0.5).contains(&rms(&pcm)), "rms {}", rms(&pcm));
    if let Some(j) = ffprobe_json(&["-show_streams", "-show_format"], &adts) {
        assert_eq!(j["format"]["format_name"], "aac");
        let st = &j["streams"][0];
        assert_eq!(st["codec_name"], "aac");
        assert_eq!(st["sample_rate"], "44100");
        assert_eq!(st["channels"], 1);
    }
    if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("AAC Audio decode") {
        for f in [&m4a, &adts] {
            let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-xerror", "-i", f, "-f", "null", "-"]).output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty(), "{f}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

#[test]
fn aac_audio_settings_and_names() {
    assert_eq!(Format::from_name("m4a"), Some(Format::Aac));
    assert_eq!(Format::from_name("AAC Audio"), Some(Format::Aac));
    assert_eq!(Format::from_name(Format::Aac.id()), Some(Format::Aac));
    assert!(Format::ALL.contains(&Format::Aac) && Format::Aac.is_audio_only() && !Format::H264.is_audio_only());
    let s = ExportSettings { format: Format::Aac, include_audio: false, ..Default::default() };
    let sum = s.summary(1920, 1080, FrameRate::FPS_24, 48_000, Tick(10 * TICKS_PER_SECOND));
    assert_eq!(sum.video, "No video");
    assert_eq!(sum.audio, "AAC, 320 kbps, 48000 Hz, Stereo");
    assert_eq!(sum.estimated_bytes, 400_000, "320 kbps for 10 s, no picture");
    let preset = presets::find_builtin("AAC Audio 48 kHz 320 kbps").unwrap();
    assert_eq!(preset.settings.format, Format::Aac);
}

#[test]
fn wav_export_honours_explicit_sample_rates() {
    let (project, sequence, sources) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("wav-sample-rates");
    for rate in [1, 4000, 7350, 8000, 48_000, 192_000, 192_001, 200_000, 352_800, 384_000] {
        let settings = ExportSettings {
            format: Format::Wav,
            path: dir.path(&format!("{rate}.wav")),
            audio: AudioSettings { sample_rate: Some(rate), ..Default::default() },
            range: Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND / 4))),
            ..Default::default()
        };
        settings.validate().unwrap();
        let resolved = settings.resolve(64, 36, FrameRate::FPS_24, 48_000);
        assert_eq!(resolved.sample_rate, rate, "requested {rate} Hz");
        export(&project, sequence, &settings, &sources, &Progress::default()).unwrap();
        let bytes = std::fs::read(&settings.path).unwrap();
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), rate);
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), rate / 4 * 4, "quarter-second stereo 16-bit PCM");
        if let Some(probe) = ffprobe_json(&["-show_streams"], &settings.path) {
            assert_eq!(probe["streams"][0]["sample_rate"], rate.to_string());
        }
    }
    let settings = ExportSettings { format: Format::Wav, ..Default::default() };
    assert_eq!(settings.resolve(64, 36, FrameRate::FPS_24, 44_100).sample_rate, 44_100);
}

#[test]
fn aac_export_rejects_unsupported_explicit_sample_rates() {
    let (project, sequence, sources) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("aac-sample-rates");
    for rate in [4000, 192_001, 200_000, 384_000] {
        let settings = ExportSettings {
            path: dir.path(&format!("{rate}.mp4")),
            audio: AudioSettings { sample_rate: Some(rate), ..Default::default() },
            range: Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND / 4))),
            ..Default::default()
        };
        let error = export(&project, sequence, &settings, &sources, &Progress::default()).unwrap_err();
        assert!(error.to_string().contains("sample rate"), "{error}");
        assert!(!Path::new(&settings.path).exists(), "an unsupported rate must not produce a substitute file");
    }
}

#[test]
fn flac_is_lossless_against_wav() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("flac");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(3 * TICKS_PER_SECOND / 2)));
    let audio = AudioSettings { channels: 2, bits: 24, ..Default::default() };
    let (wav, flac) = (dir.path("a.wav"), dir.path("a.flac"));
    let w = ExportSettings { format: Format::Wav, path: wav.clone(), range, audio: audio.clone(), ..Default::default() };
    export(&p, seq, &w, &m, &Progress::default()).unwrap();
    let f = ExportSettings { format: Format::Flac, path: flac.clone(), range, audio, ..Default::default() };
    let prog = Progress::default();
    let r = export(&p, seq, &f, &m, &prog).unwrap();
    assert_eq!(r.frames, 72_000, "1.5 s at 48 kHz");
    // one progress step per second of audio
    assert_eq!((prog.total.load(Ordering::Relaxed), prog.done.load(Ordering::Relaxed)), (2, 2));
    let (wb, fb) = (std::fs::read(&wav).unwrap(), std::fs::read(&flac).unwrap());
    assert_eq!(&fb[..4], b"fLaC");
    assert!(fb.len() * 2 < wb.len(), "a tone compresses: FLAC {} bytes, WAV {}", fb.len(), wb.len());
    // STREAMINFO was filled in at the end: total samples
    let si = &fb[8..42];
    assert_eq!((u64::from(si[13] & 0x0F) << 32) | u64::from(u32::from_be_bytes(si[14..18].try_into().unwrap())), 72_000);

    // the same samples through CFA4's own readers
    let decode = |name: &str, bytes: Vec<u8>| cfa4_codecs::open_bytes(name, bytes.into()).unwrap().audio(0, 72_000, 48_000).unwrap();
    let (a, b) = (decode("a.wav", wb), decode("a.flac", fb));
    assert_eq!(a.channels.len(), 2);
    for (ca, cb) in a.channels.iter().zip(&b.channels) {
        assert_eq!(ca.len(), cb.len());
        let worst = ca.iter().zip(cb).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "differs by {worst}");
        assert!(ca.iter().any(|v| v.abs() > 0.1), "the tone is there");
    }
    // and bit for bit through ffmpeg
    if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("flac export") {
        let raw = |path: &str| {
            let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-i", path, "-f", "s32le", "-c:a", "pcm_s32le", "-"]).output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
            out.stdout
        };
        let (a, b) = (raw(&wav), raw(&flac));
        assert_eq!(a.len(), 72_000 * 2 * 4);
        assert!(a == b, "FLAC must decode to the WAV's samples exactly");
    }
    if let Some(j) = ffprobe_json(&["-show_streams"], &flac) {
        let st = &j["streams"][0];
        assert_eq!((st["codec_name"].as_str(), st["sample_rate"].as_str(), st["bits_per_raw_sample"].as_str()), (Some("flac"), Some("48000"), Some("24")));
    }
}

#[test]
fn flac_audio_in_mp4_and_mov() {
    let (p, seq, m) = matte([0.2, 0.4, 0.6, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("flac-in");
    // 1.5 s at 48 kHz: 17 full FLAC frames of 4096 samples and a last one of 2368
    let range = Some(TimeRange::new(Tick::ZERO, Tick(3 * TICKS_PER_SECOND / 2)));
    let audio = AudioSettings { codec: AudioCodec::Flac, bits: 24, ..Default::default() };
    let wav = dir.path("ref.wav");
    export(&p, seq, &ExportSettings { format: Format::Wav, path: wav.clone(), range, audio: audio.clone(), ..Default::default() }, &m, &Progress::default())
        .unwrap();
    for (format, mux, name) in
        [(Format::H264, Multiplexer::Mp4, "a.mp4"), (Format::H264, Multiplexer::Mov, "b.mov"), (Format::ProRes, Multiplexer::Mp4, "c.mov")]
    {
        let path = dir.path(name);
        let s = ExportSettings { format, multiplexer: mux, path: path.clone(), range, audio: audio.clone(), ..Default::default() };
        assert_eq!(s.audio_codec(), AudioCodec::Flac, "{name}");
        assert!(s.summary(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND)).audio.starts_with("FLAC (lossless) 24-bit"), "{name}");
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        // `dfLa` was rewritten at the end: STREAMINFO with frame sizes, total samples and the MD5
        let at = bytes.windows(4).position(|w| w == b"dfLa").unwrap() + 4 + 4 + 4;
        let si = &bytes[at..at + 34];
        assert_eq!(bytes[at - 4], 0x80, "{name}: STREAMINFO is the last metadata block");
        assert!(si[4..10].iter().any(|&b| b != 0), "{name}: frame sizes");
        assert_eq!(u32::from_be_bytes(si[14..18].try_into().unwrap()), 72_000, "{name}: total samples");
        assert!(si[18..34].iter().any(|&b| b != 0), "{name}: MD5");
        // CFA4's own importer reads the FLAC track back, sample-accurately long
        let src = cfa4_codecs::open_bytes(name, bytes.into()).unwrap();
        let a = src.audio(0, 72_000, 48_000).unwrap();
        assert!(a.channels.iter().all(|c| c.len() == 72_000) && a.channels[0].iter().any(|v| v.abs() > 0.1), "{name}");
        if let Some(j) = ffprobe_json(&["-show_streams", "-count_packets"], &path) {
            let st = j["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "audio").unwrap().clone();
            assert_eq!((st["codec_name"].as_str(), st["sample_rate"].as_str(), st["channels"].as_u64()), (Some("flac"), Some("48000"), Some(2)), "{name}");
            assert_eq!(st["nb_read_packets"].as_str(), Some("18"), "{name}: one FLAC frame per packet");
            assert_eq!(st["duration_ts"].as_u64(), Some(72_000), "{name}: the short last frame is timed exactly");
        }
        // the audio decodes to the WAV export's samples bit for bit
        if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("flac in containers") {
            let raw = |path: &str| {
                let out = std::process::Command::new(&ffmpeg)
                    .args(["-v", "error", "-i", path, "-map", "0:a", "-f", "s32le", "-c:a", "pcm_s32le", "-"])
                    .output()
                    .unwrap();
                assert!(out.status.success() && out.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
                out.stdout
            };
            assert!(raw(&path) == raw(&wav), "{name}: FLAC must decode to the WAV's samples exactly");
        }
    }
    // MXF stays PCM whatever is asked for
    let mxf = ExportSettings { format: Format::MxfOp1a, audio: audio.clone(), ..Default::default() };
    assert_eq!(mxf.audio_codec(), AudioCodec::Pcm);
}

#[test]
fn dsd_audio_writes_a_dsf_file() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("dsd-audio");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND)));
    for (dsd, rate) in [(64, cfa4_dsd::DSD64), (128, cfa4_dsd::DSD128)] {
        let path = dir.path(&format!("a{dsd}.dsf"));
        let mut s = ExportSettings { format: Format::Dsf, path: path.clone(), range, ..Default::default() };
        s.audio = AudioSettings { sample_rate: Some(48_000), channels: 2, dsd, ..Default::default() };
        let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
        assert_eq!(r.frames, 88_200, "one second at the modulator's 88.2 kHz");
        let file = cfa4_dsd::read(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((file.rate, file.samples, file.channels.len()), (rate, u64::from(rate), 2));
        let (_, pcm) = cfa4_dsd::decimate::to_pcm(&file).unwrap();
        // the same level as the PCM exports (SACD convention), the modulator never overloaded
        assert!((0.2..0.5).contains(&rms(&pcm)), "rms {}", rms(&pcm));
        if let Some(j) = ffprobe_json(&["-show_streams", "-show_format"], &path) {
            let st = &j["streams"][0];
            assert_eq!(st["codec_name"], "dsd_lsbf_planar");
            assert_eq!(st["sample_rate"], (rate / 8).to_string());
            assert_eq!(st["channels"], 2);
        }
    }
}

#[test]
fn opus_audio_writes_ogg_opus() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("opus-audio");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND)));
    let path = dir.path("a.opus");
    // asked for 44.1 kHz 5.1: Opus Audio codes 48 kHz stereo
    let mut s = ExportSettings { format: Format::Opus, path: path.clone(), range, ..Default::default() };
    s.audio = AudioSettings { sample_rate: Some(44_100), channels: 6, bitrate_kbps: 128, ..Default::default() };
    s.metadata.title = "Opus test".into();
    assert!(!s.has_video());
    assert_eq!((s.audio_codec(), s.extension()), (AudioCodec::Opus, "opus"));
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.frames, 48_000, "one second of samples");
    let bytes = std::fs::read(&path).unwrap();
    let ogg = cfa4_ogg::open(&bytes).unwrap();
    assert!(ogg.warnings.is_empty(), "{:?}", ogg.warnings);
    let st = &ogg.streams[ogg.stream_of(cfa4_ogg::Codec::Opus).unwrap()];
    assert!(String::from_utf8_lossy(&st.headers[1]).contains("TITLE=Opus test"));
    let head = cfa4_opus::OpusHead::parse(&st.headers[0]).unwrap();
    assert_eq!((head.channels, head.pre_skip), (2, cfa4_opus::Encoder::LOOKAHEAD as u16));
    // 128 kbit/s CBR in 20 ms packets
    assert!(st.packets.iter().all(|p| p.size == 320), "constant packet size");
    let granule = st.last_granule.unwrap();
    assert_eq!(granule, 48_000 + i64::from(head.pre_skip), "end trimming to the exact length");
    let mut dec = cfa4_opus::Decoder::from_head(head, 48_000).unwrap();
    dec.set_trim_pre_skip(true);
    let mut pcm = vec![Vec::new(); 2];
    for i in 0..st.packets.len() {
        let out = dec.decode(Some(&ogg.read_packet(&bytes, 0, i).unwrap())).unwrap();
        pcm.iter_mut().zip(out).for_each(|(a, b)| a.extend(b));
    }
    pcm.iter_mut().for_each(|c| c.truncate(48_000));
    assert!((0.2..0.5).contains(&rms(&pcm)), "rms {}", rms(&pcm));
    if let Some(j) = ffprobe_json(&["-show_streams", "-show_format"], &path) {
        let st = &j["streams"][0];
        assert_eq!(st["codec_name"], "opus");
        assert_eq!(st["sample_rate"], "48000");
        assert_eq!(st["channels"], 2);
        let d: f64 = j["format"]["duration"].as_str().unwrap().parse().unwrap();
        assert!((d - 1.0).abs() < 0.01, "duration {d}");
    }
    if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Opus Audio decode") {
        let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-xerror", "-i", &path, "-f", "null", "-"]).output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    // mono, and a range shorter than one frame
    let path = dir.path("b.opus");
    let mut s = ExportSettings {
        format: Format::Opus,
        path: path.clone(),
        range: Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND / 100))),
        ..Default::default()
    };
    s.audio.channels = 1;
    assert_eq!(export(&p, seq, &s, &m, &Progress::default()).unwrap().frames, 480);
    let bytes = std::fs::read(&path).unwrap();
    let ogg = cfa4_ogg::open(&bytes).unwrap();
    let st = &ogg.streams[0];
    assert_eq!(cfa4_opus::OpusHead::parse(&st.headers[0]).unwrap().channels, 1);
    assert_eq!(st.last_granule, Some(480 + cfa4_opus::Encoder::LOOKAHEAD as i64));
}

#[test]
fn webm_writes_vp9_and_opus() {
    let color = [0.8, 0.4, 0.1, 1.0];
    let (p, seq, m) = matte(color, 128, 72, Some(-6.0));
    let dir = Scratch::new("webm");
    let path = dir.path("v.webm");
    // asked for 44.1 kHz 5.1 and AAC: WebM carries Opus, 48 kHz stereo
    let mut s = ExportSettings { format: Format::WebM, path: path.clone(), bitrate_kbps: 500, ..Default::default() };
    s.audio = AudioSettings { codec: AudioCodec::Aac, sample_rate: Some(44_100), channels: 6, bitrate_kbps: 96, ..Default::default() };
    s.metadata.title = "WebM test".into();
    assert!(s.has_video() && s.has_audio());
    assert_eq!((s.audio_codec(), s.extension()), (AudioCodec::Opus, "webm"));
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.frames, 24);
    let bytes = std::fs::read(&path).unwrap();
    let mut d = cfa4_matroska::Demuxer::from_slice(&bytes).unwrap();
    let f = d.file();
    assert!(f.is_webm() && f.warnings.is_empty(), "{:?}", f.warnings);
    let ids: Vec<&str> = f.tracks.iter().map(|t| t.codec_id.as_str()).collect();
    assert_eq!(ids, ["V_VP9", "A_OPUS"]);
    let opus = &f.tracks[1];
    assert_eq!(opus.codec_delay_ns, 2_500_000);
    let head = cfa4_opus::OpusHead::parse(&opus.codec_private).unwrap();
    assert_eq!((head.channels, head.pre_skip), (2, cfa4_opus::Encoder::LOOKAHEAD as u16));
    let packets: Vec<_> = d.by_ref().map(|p| p.unwrap()).collect();
    // blocks interleave in time order
    assert!(packets.windows(2).all(|w| w[0].pts_ns <= w[1].pts_ns), "interleaved by time");

    // our own VP9 decoder: 24 frames of the matte colour, the first a key frame
    let video: Vec<_> = packets.iter().filter(|p| p.track == 0).collect();
    assert_eq!(video.len(), 24);
    assert!(video[0].keyframe);
    assert_eq!(video[23].pts_ns, 23 * 1_000_000_000 / 24 / 1_000_000 * 1_000_000, "frame times on the 1 ms grid");
    let mut dec = cfa4_vp9::Decoder::new();
    let mut pics = Vec::new();
    for v in &video {
        pics.extend(dec.decode(&v.data, v.pts).unwrap());
    }
    pics.extend(dec.flush());
    assert_eq!(pics.len(), 24);
    let rgb = color.map(|c| (c * 255.0).round());
    let want = 16.0 + 219.0 * (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]) / 255.0;
    for pic in &pics {
        assert_eq!((pic.width, pic.height), (128, 72));
        let y = f32::from(pic.y.get(36 * pic.y_stride + 64));
        assert!((y - want).abs() < 4.0, "luma {y}, want {want}");
    }

    // our own Opus decoder: one second of the tone, trimmed by CodecDelay and DiscardPadding
    let audio: Vec<_> = packets.iter().filter(|p| p.track == 1).collect();
    let last = audio.last().unwrap();
    let pad = last.discard_padding_ns.unwrap_or(0);
    let coded = audio.len() as i64 * 960;
    assert_eq!(coded - 120 - pad * 48 / 1_000_000, 48_000, "exact length: {} packets, padding {pad} ns", audio.len());
    assert!(audio[..audio.len() - 1].iter().all(|p| p.discard_padding_ns.is_none()));
    assert!(audio.iter().all(|p| p.data.len() == 240), "96 kbit/s CBR in 20 ms packets");
    let mut dec = cfa4_opus::Decoder::from_head(head, 48_000).unwrap();
    dec.set_trim_pre_skip(true);
    let mut pcm = vec![Vec::new(); 2];
    for a in &audio {
        let out = dec.decode(Some(&a.data)).unwrap();
        pcm.iter_mut().zip(out).for_each(|(a, b)| a.extend(b));
    }
    pcm.iter_mut().for_each(|c| c.truncate(48_000));
    assert!((0.2..0.5).contains(&rms(&pcm)), "rms {}", rms(&pcm));
    // A/V sync: picture and (once CodecDelay is trimmed) sound both start at 0
    assert_eq!(video[0].pts_ns, 0);
    assert_eq!(audio[0].pts_ns, -2_500_000, "the encoder delay before 0");

    if let Some(j) = ffprobe_json(&["-show_streams", "-show_format"], &path) {
        assert_eq!(j["format"]["format_name"], "matroska,webm");
        let v = &j["streams"][0];
        assert_eq!((v["codec_name"].as_str(), v["width"].as_u64(), v["height"].as_u64()), (Some("vp9"), Some(128), Some(72)));
        let a = &j["streams"][1];
        assert_eq!((a["codec_name"].as_str(), a["sample_rate"].as_str(), a["channels"].as_u64()), (Some("opus"), Some("48000"), Some(2)));
        let dur: f64 = j["format"]["duration"].as_str().unwrap().parse().unwrap();
        assert!((dur - 1.0).abs() < 0.03, "duration {dur}");
    }
    if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("WebM decode") {
        let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-xerror", "-i", &path, "-f", "null", "-"]).output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
        // ffmpeg's decoded audio has exactly one second of samples
        let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-i", &path, "-map", "0:a", "-f", "s16le", "-"]).output().unwrap();
        assert_eq!(out.stdout.len(), 48_000 * 2 * 2, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn webm_settings_round_trip_and_summary() {
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "webm", "bitrateKbps": 4000})).unwrap();
    assert_eq!((s.format, s.audio_codec(), s.has_video(), s.extension()), (Format::WebM, AudioCodec::Opus, true, "webm"));
    assert_eq!(
        (Format::from_name("vp9"), Format::from_name("WebM"), Format::WebM.id(), Format::WebM.label()),
        (Some(Format::WebM), Some(Format::WebM), "webm", "WebM")
    );
    let sum = s.summary(1920, 1080, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND));
    assert_eq!(sum.format, "WebM");
    assert!(sum.video.contains("VP9 Profile 0, Target 4.00 Mbps"), "{}", sum.video);
    assert!(sum.audio.starts_with("Opus, ") && sum.audio.contains("48000 Hz"), "{}", sum.audio);
    let crf = ExportSettings { bitrate_mode: BitrateMode::Crf, crf: 30.0, ..s.clone() };
    assert!(crf.summary(1920, 1080, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND)).video.contains("quantizer 150"));
    assert_eq!((vp9_quantizer(0.0), vp9_quantizer(51.0), vp9_quantizer(f32::NAN), vp9_quantizer(-4.0)), (1, 255, 115, 1));
    // mono stays mono, 5.1 and 44.1 kHz become 48 kHz stereo
    let r = ExportSettings { audio: AudioSettings { channels: 6, sample_rate: Some(44_100), ..Default::default() }, ..s }.resolve(
        1920,
        1080,
        FrameRate::FPS_24,
        44_100,
    );
    assert_eq!((r.channels, r.sample_rate), (2, 48_000));
}

#[test]
fn opus_settings_round_trip_and_summary() {
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "opus", "audio": {"bitrate_kbps": 96}})).unwrap();
    assert_eq!((s.format, s.audio_codec(), s.has_video()), (Format::Opus, AudioCodec::Opus, false));
    assert_eq!(
        (s.extension(), Format::from_name("Opus Audio"), Format::from_name("ogg"), Format::Opus.id()),
        ("opus", Some(Format::Opus), Some(Format::Opus), "opus")
    );
    assert!(Format::ALL.contains(&Format::Opus) && Format::Opus.is_audio_only() && Format::Opus.has_builtin_encoder());
    let sum = s.summary(64, 36, FrameRate::FPS_24, 44_100, Tick(TICKS_PER_SECOND));
    assert_eq!(sum.audio, "Opus, 96 kbps, 48000 Hz, Stereo");
    assert_eq!(s.estimate_bytes(64, 36, FrameRate::FPS_24, 44_100, Tick(TICKS_PER_SECOND)), 12_000);
    assert!(!s.supports_sample_format(SampleFormat::Int16));
    // Opus asked for a video format falls back to that format's default
    let mut mp4 = ExportSettings { format: Format::H264, ..Default::default() };
    mp4.audio.codec = AudioCodec::Opus;
    assert_eq!(mp4.audio_codec(), AudioCodec::Aac);
    mp4.format = Format::ProRes;
    assert_eq!(mp4.audio_codec(), AudioCodec::Pcm);
    let preset = crate::presets::find_builtin("Opus Audio 48 kHz 160 kbps").unwrap();
    assert_eq!((preset.settings.format, preset.settings.audio.bitrate_kbps), (Format::Opus, 160));
}

#[test]
fn dsd_settings_round_trip_and_summary() {
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "dsf", "audio": {"dsd": 128, "sample_rate": 48000}})).unwrap();
    assert_eq!((s.format, s.audio_codec(), s.has_video()), (Format::Dsf, AudioCodec::Dsd, false));
    assert_eq!(
        (s.extension(), Format::from_name("DSD (DSF)"), Format::from_name("dsd"), Format::Dsf.id(), Format::Dsf.label()),
        ("dsf", Some(Format::Dsf), Some(Format::Dsf), "dsf", "DSD (DSF)")
    );
    assert!(Format::ALL.contains(&Format::Dsf) && Format::Dsf.is_audio_only() && Format::Dsf.has_builtin_encoder());
    // the modulator takes 88.2 kHz whatever the sample rate asked for
    let sum = s.summary(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND));
    assert_eq!((sum.audio.as_str(), sum.video.as_str()), ("DSD128, 1-bit, 5.6448 MHz, Stereo", "No video"));
    assert_eq!(s.estimate_bytes(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND)), 5_644_800 * 2 / 8);
    assert!(SampleFormat::ALL.iter().all(|&f| !s.supports_sample_format(f)));
    // settings saved before DSD read DSD64; odd values round to the nearer rate
    let old: AudioSettings = serde_json::from_value(serde_json::json!({"bits": 24})).unwrap();
    assert_eq!((old.dsd, dsd_multiple(old.dsd), dsd_multiple(256), dsd_multiple(0)), (64, 64, 128, 64));
    // DSD asked for another format falls back to that format's default
    let mut wav = ExportSettings { format: Format::Wav, ..Default::default() };
    wav.audio.codec = AudioCodec::Dsd;
    assert_eq!(wav.audio_codec(), AudioCodec::Pcm);
    let preset = crate::presets::find_builtin("DSD64 (DSF)").unwrap();
    assert_eq!((preset.settings.format, preset.settings.audio.dsd), (Format::Dsf, 64));
}

#[test]
fn flac_settings_round_trip_and_summary() {
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "flac"})).unwrap();
    assert_eq!((s.format, s.audio_codec(), s.audio.flac_level, s.has_video()), (Format::Flac, AudioCodec::Flac, 5, false));
    assert_eq!((s.extension(), Format::from_name("FLAC"), Format::Flac.id()), ("flac", Some(Format::Flac), "flac"));
    // settings saved before FLAC read the default level
    let old: AudioSettings = serde_json::from_value(serde_json::json!({"bits": 24})).unwrap();
    assert_eq!(old.flac_level, 5);
    let sum = ExportSettings { format: Format::Flac, ..Default::default() }.summary(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND));
    assert!(sum.audio.starts_with("FLAC (lossless) 16-bit, level 5, 48000 Hz"), "{}", sum.audio);
    assert_eq!(sum.video, "No video");
    // estimated below PCM
    let pcm = ExportSettings { format: Format::Wav, ..Default::default() }.estimate_bytes(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND));
    let flac = ExportSettings { format: Format::Flac, ..Default::default() }.estimate_bytes(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND));
    assert!(flac < pcm, "{flac} < {pcm}");
}

#[test]
fn invalid_export_allocations_are_rejected_before_rendering() {
    let (project, sequence, _) = matte([1.0, 0.0, 0.0, 1.0], 64, 36, None);
    for size in [(0, 36), (64, 0), (u32::MAX, u32::MAX), (32768, 16384), (40000, 16)] {
        let settings = ExportSettings { frame_size: Some(size), ..Default::default() };
        assert!(settings.validate().is_err(), "{size:?}");
        assert!(pipeline::Pipeline::new(project.clone(), sequence, &settings, false).is_err());
    }
    for size in [(15360, 8640), (16384, 8192)] {
        assert!(ExportSettings { frame_size: Some(size), ..Default::default() }.validate().is_ok(), "{size:?} is a real output size");
    }
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY, 1e30] {
        let settings = ExportSettings { scale, ..Default::default() };
        assert!(pipeline::Pipeline::new(project.clone(), sequence, &settings, false).is_err(), "scale {scale}");
    }
    for rate in [0, 384_001, u32::MAX] {
        let settings = ExportSettings { audio: AudioSettings { sample_rate: Some(rate), ..Default::default() }, ..Default::default() };
        assert!(settings.validate().is_err());
    }
}

#[test]
fn hostile_export_ranges_are_rejected_before_time_arithmetic() {
    let (project, seq, sources) = matte([1.0, 0.0, 0.0, 1.0], 64, 36, None);
    for range in [
        TimeRange::new(Tick(i64::MIN), Tick(i64::MAX)),
        TimeRange::new(Tick(i64::MAX), Tick(1)),
        TimeRange::new(Tick::ZERO, Tick(-1)),
        TimeRange::new(Tick::ZERO, Tick::ZERO),
    ] {
        let settings = ExportSettings { range: Some(range), ..Default::default() };
        assert!(settings.validate().is_err());
        assert!(export_range(&project, seq, &settings).is_err());
        assert!(export(&project, seq, &settings, &sources, &Progress::default()).is_err());
    }
}

#[test]
fn frame_size_rate_and_scaling() {
    let (p, seq, m) = matte([1.0, 0.0, 0.0, 1.0], 320, 180, Some(-12.0));
    let dir = Scratch::new("size");
    let path = dir.path("square.mp4");
    let s = ExportSettings {
        format: Format::H264,
        path: path.clone(),
        frame_size: Some((256, 256)),
        frame_rate: Some(FrameRate::new(12, 1)),
        scaling: Scaling::ScaleToFit,
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.frames, 12, "1 s at 12 fps");
    let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();
    let src = cfa4_codecs::open_bytes("square.mp4", bytes).unwrap();
    let v = src.info().video.clone().unwrap();
    assert_eq!((v.width, v.height), (256, 256));
    let f = src.video_frame(FrameRequest::full(Tick(TICKS_PER_SECOND / 2))).unwrap().to_rgba8();
    let at = |x: usize, y: usize| &f[(y * 256 + x) * 4..(y * 256 + x) * 4 + 3];
    assert!(at(128, 128)[0] > 200, "picture in the middle: {:?}", at(128, 128));
    assert!(at(128, 10)[0] < 40, "letterbox bar on top: {:?}", at(128, 10));
    assert!(at(128, 245)[0] < 40, "letterbox bar below: {:?}", at(128, 245));
    if let Some(j) = ffprobe_json(&["-count_frames", "-show_streams", "-select_streams", "v:0"], &path) {
        let st = &j["streams"][0];
        assert_eq!(st["r_frame_rate"], "12/1");
        assert_eq!(st["nb_read_frames"], "12");
        assert_eq!(st["width"], 256);
    }
    // fill crops instead of letterboxing
    let path = dir.path("fill.mov");
    let s = ExportSettings {
        format: Format::ProRes,
        path: path.clone(),
        frame_size: Some((200, 200)),
        scaling: Scaling::ScaleToFill,
        include_audio: false,
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();
    let src = cfa4_codecs::open_bytes("fill.mov", bytes).unwrap();
    let f = src.video_frame(FrameRequest::full(Tick(TICKS_PER_SECOND / 2))).unwrap().to_rgba8();
    assert!(f[(5 * 200 + 100) * 4] > 200, "filled to the top edge");
}

/// Integrated loudness of planar audio.
fn lufs(planar: &[Vec<f32>], sr: u32) -> (f64, f64) {
    let refs: Vec<&[f32]> = planar.iter().map(Vec::as_slice).collect();
    let s = cfa4_audio_dsp::loudness::measure(&refs, sr as f64);
    (s.integrated_lufs, s.true_peak_dbtp)
}

fn read_wav16(path: &str) -> Vec<Vec<f32>> {
    let b = std::fs::read(path).unwrap();
    let ch = u16::from_le_bytes([b[22], b[23]]) as usize;
    let data = &b[44..];
    let mut out = vec![Vec::new(); ch];
    for (i, s) in data.as_chunks::<2>().0.iter().enumerate() {
        out[i % ch].push(i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0);
    }
    out
}

#[test]
fn loudness_normalization_hits_target_and_true_peak() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("loud");
    for target in [-23.0, -16.0, -14.0] {
        let path = dir.path(&format!("n{}.wav", -target as i32));
        let mut s = ExportSettings { format: Format::Wav, path: path.clone(), ..Default::default() };
        s.effects.loudness = LoudnessNormalization { enabled: true, target_lufs: target, true_peak_dbtp: -1.0 };
        let prog = Progress::default();
        export(&p, seq, &s, &m, &prog).unwrap();
        let (i, tp) = lufs(&read_wav16(&path), 48_000);
        assert!((i - target).abs() < 0.5, "target {target}: measured {i:.2} LUFS");
        assert!(tp <= -0.9, "true peak {tp:.2} dBTP");
        let rep = prog.loudness.lock().unwrap().unwrap();
        assert!((rep.measured_lufs + rep.gain_db - target).abs() < 0.1, "unlimited tone needs no correction");
    }
    // a target the peaks cannot reach: the limiter holds the true-peak ceiling
    let path = dir.path("hot.wav");
    let mut s = ExportSettings { format: Format::Wav, path: path.clone(), ..Default::default() };
    s.effects.loudness = LoudnessNormalization { enabled: true, target_lufs: -3.0, true_peak_dbtp: -3.0 };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let (_, tp) = lufs(&read_wav16(&path), 48_000);
    assert!(tp <= -2.8, "limited true peak {tp:.2} dBTP");
    // and through the stepped H.264 + AAC path, decoded by our AAC decoder
    let path = dir.path("loud.mp4");
    let mut s = ExportSettings { format: Format::H264, path: path.clone(), ..Default::default() };
    s.effects.loudness = LoudnessNormalization { enabled: true, target_lufs: -20.0, true_peak_dbtp: -1.0 };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();
    let src = cfa4_codecs::open_bytes("loud.mp4", bytes).unwrap();
    let a = src.audio(4800, 38_400, 48_000).unwrap();
    let (i, _) = lufs(&a.channels, 48_000);
    assert!((i + 20.0).abs() < 0.5, "AAC: {i:.2} LUFS");
}

#[test]
fn two_pass_and_cbr_h264() {
    let (p, seq, m) = matte([0.2, 0.5, 0.8, 1.0], 320, 180, None);
    let dir = Scratch::new("2pass");
    for mode in [BitrateMode::Vbr2Pass, BitrateMode::Cbr] {
        let path = dir.path(&format!("{mode:?}.mp4"));
        let s = ExportSettings { format: Format::H264, path: path.clone(), bitrate_mode: mode, bitrate_kbps: 2000, include_audio: false, ..Default::default() };
        let prog = Progress::default();
        let r = export(&p, seq, &s, &m, &prog).unwrap();
        assert_eq!(r.frames, 24);
        let passes = if mode == BitrateMode::Vbr2Pass { 2 } else { 1 };
        assert_eq!(prog.total.load(Ordering::Relaxed), 24 * passes);
        assert_eq!(prog.done.load(Ordering::Relaxed), 24 * passes);
        let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();
        let src = cfa4_codecs::open_bytes("x.mp4", bytes).unwrap();
        let f = src.video_frame(FrameRequest::full(Tick(TICKS_PER_SECOND / 2))).unwrap().to_rgba8();
        assert!((f[2] as i32 - 204).abs() < 12 && (f[1] as i32 - 127).abs() < 12, "{mode:?}: {:?}", &f[..4]);
    }
}

#[test]
fn crf_h264() {
    // settings saved before CRF existed read as the default; the range is checked
    let old: ExportSettings = serde_json::from_value(serde_json::json!({"format": "h264", "bitrateMode": "vbr1Pass"})).unwrap();
    assert_eq!(old.crf, DEFAULT_CRF);
    let c: ExportSettings = serde_json::from_value(serde_json::json!({"bitrateMode": "crf", "crf": 18.0})).unwrap();
    assert_eq!((c.bitrate_mode, c.crf), (BitrateMode::Crf, 18.0));
    for bad in [-1.0, 51.5, f32::NAN, f32::INFINITY] {
        assert!(ExportSettings { bitrate_mode: BitrateMode::Crf, crf: bad, ..Default::default() }.validate().is_err(), "{bad}");
    }
    // the value only matters in CRF mode
    assert!(ExportSettings { crf: f32::NAN, ..Default::default() }.validate().is_ok());
    let summary = c.summary(1920, 1080, FrameRate::FPS_25, 48_000, Tick(10 * TICKS_PER_SECOND));
    assert!(summary.video.contains("CRF (constant quality) 18"), "{}", summary.video);

    // one pass at constant quality: a lower factor spends more bits, and both decode to the picture
    let (p, seq, m) = matte([0.2, 0.5, 0.8, 1.0], 320, 180, None);
    let dir = Scratch::new("crf");
    let mut sizes = Vec::new();
    for crf in [10.0, 40.0] {
        let path = dir.path(&format!("crf{crf}.mp4"));
        let s = ExportSettings { format: Format::H264, path: path.clone(), bitrate_mode: BitrateMode::Crf, crf, include_audio: false, ..Default::default() };
        let prog = Progress::default();
        let r = export(&p, seq, &s, &m, &prog).unwrap();
        assert_eq!((r.frames, prog.total.load(Ordering::Relaxed)), (24, 24));
        let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();
        sizes.push(bytes.len());
        let src = cfa4_codecs::open_bytes("x.mp4", bytes).unwrap();
        let f = src.video_frame(FrameRequest::full(Tick(TICKS_PER_SECOND / 2))).unwrap().to_rgba8();
        assert!((f[2] as i32 - 204).abs() < 12 && (f[1] as i32 - 127).abs() < 12, "CRF {crf}: {:?}", &f[..4]);
    }
    assert!(sizes[0] > sizes[1], "CRF 10 {} bytes, CRF 40 {} bytes", sizes[0], sizes[1]);
}

#[test]
fn h264_profile_level_and_keyframes() {
    let (p, seq, m) = matte([0.5, 0.5, 0.5, 1.0], 320, 180, None);
    let dir = Scratch::new("profile");
    let path = dir.path("main.mp4");
    let s = ExportSettings {
        format: Format::H264,
        path: path.clone(),
        h264_profile: H264Profile::Main,
        h264_level: Some(51),
        keyframe_distance: Some(6),
        include_audio: false,
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    if let Some(j) = ffprobe_json(&["-show_streams"], &path) {
        assert_eq!(j["streams"][0]["profile"], "Main");
        assert_eq!(j["streams"][0]["level"], 51);
    }
    if let Some(j) = ffprobe_json(&["-show_frames", "-select_streams", "v:0", "-show_entries", "frame=key_frame"], &path) {
        let keys = j["frames"].as_array().unwrap().iter().filter(|f| f["key_frame"] == 1).count();
        assert_eq!(keys, 4, "24 frames, a keyframe every 6");
    }
}

#[test]
fn video_limiter_clamps_luma() {
    let (p, seq, m) = matte([1.0, 1.0, 1.0, 1.0], 64, 36, None);
    let dir = Scratch::new("limiter");
    let mut s = ExportSettings { format: Format::PngSequence, path: dir.path("w.png"), ..Default::default() };
    s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(1)));
    s.effects.video_limiter = VideoLimiter { enabled: true, min_percent: 0.0, max_percent: 80.0 };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let img = image::open(dir.0.join("w000.png")).unwrap().to_rgb8();
    let mx = img.pixels().flat_map(|p| p.0).max().unwrap();
    assert!((200..=204).contains(&mx), "white limited to 80 %: {mx}");
    let mut px = vec![255u8, 255, 255, 255, 0, 0, 0, 255];
    limit_rgba8(&mut px, 10.0, 90.0);
    assert!(px[0] <= 230 && px[4] >= 25, "{px:?}");
}

#[test]
fn overlays_draw_where_placed() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 320, 180, None);
    let dir = Scratch::new("overlay");
    // a 10×10 green PNG as the image overlay
    let logo = dir.path("logo.png");
    image::RgbaImage::from_pixel(10, 10, image::Rgba([0, 255, 0, 255])).save(&logo).unwrap();
    let mut s = ExportSettings { format: Format::PngSequence, path: dir.path("o.png"), ..Default::default() };
    s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(1)));
    s.effects.image_overlay = ImageOverlay { enabled: true, path: logo, placement: Placement::TopRight, size_percent: 10.0, ..Default::default() };
    s.effects.name_overlay =
        TextOverlay { enabled: true, text: "CLIENT REVIEW".into(), placement: Placement::BottomCenter, size_percent: 8.0, ..Default::default() };
    s.effects.timecode_overlay = TextOverlay { enabled: true, placement: Placement::TopLeft, size_percent: 8.0, ..Default::default() };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let img = image::open(dir.0.join("o000.png")).unwrap().to_rgb8();
    let count = |x0: u32, x1: u32, y0: u32, y1: u32, f: &dyn Fn([u8; 3]) -> bool| {
        (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| f(img.get_pixel(x, y).0)).count()
    };
    let green = |p: [u8; 3]| p[1] > 200 && p[0] < 60;
    let white = |p: [u8; 3]| p[0] > 200 && p[1] > 200 && p[2] > 200;
    assert!(count(260, 320, 0, 60, &green) > 200, "logo top right");
    assert_eq!(count(0, 160, 0, 180, &green), 0, "no logo on the left");
    assert!(count(60, 260, 140, 180, &white) > 50, "name bottom centre");
    assert!(count(0, 160, 0, 40, &white) > 50, "timecode top left");
    assert_eq!(count(0, 320, 70, 110, &white), 0, "nothing in the middle");
}

#[test]
fn metadata_and_quicktime_multiplexer() {
    let (p, seq, m) = matte([0.0, 0.0, 1.0, 1.0], 160, 90, Some(-12.0));
    let dir = Scratch::new("meta");
    let path = dir.path("m.mov");
    let mut s = ExportSettings { format: Format::H264, path: path.clone(), multiplexer: Multiplexer::Mov, ..Default::default() };
    s.metadata = ExportMetadata { title: "Test Title".into(), creator: "CFA4 Tests".into(), copyright: "CC0".into(), ..Default::default() };
    s.audio.codec = AudioCodec::Pcm;
    s.audio.bits = 24;
    assert_eq!(s.extension(), "mov");
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    if let Some(j) = ffprobe_json(&["-show_format", "-show_streams"], &path) {
        assert!(j["format"]["format_name"].as_str().unwrap().contains("mov"));
        let tags = &j["format"]["tags"];
        assert_eq!(tags["title"], "Test Title");
        assert_eq!(tags["copyright"], "CC0");
        let codecs: Vec<&str> = j["streams"].as_array().unwrap().iter().map(|s| s["codec_name"].as_str().unwrap()).collect();
        assert_eq!(codecs, ["h264", "pcm_s24le"]);
    }
}

#[test]
fn cover_art_is_written_into_an_mp4_and_a_bad_cover_fails_the_export() {
    let (p, seq, m) = matte([0.0, 0.0, 1.0, 1.0], 160, 90, Some(-12.0));
    let dir = Scratch::new("cover");
    let picture: Vec<u8> = [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], b"CFA4-COVER-MARK"].concat();
    let cover = dir.path("cover.png");
    std::fs::write(&cover, &picture).unwrap();
    let path = dir.path("c.mp4");
    let mut s = ExportSettings { format: Format::H264, path: path.clone(), ..Default::default() };
    s.metadata = ExportMetadata { title: "With cover".into(), cover: cover.clone(), ..Default::default() };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let at = |needle: &[u8]| bytes.windows(needle.len()).position(|w| w == needle);
    assert!(at(b"covr").is_some(), "the covr item is in the file");
    assert!(at(&picture).is_some(), "the picture bytes are in the file");
    // the file still opens and keeps its other metadata
    let f = cfa4_isobmff::open(bytes.clone()).expect("opens");
    assert_eq!(f.metadata.title(), Some("With cover"));
    // a cover that is not a JPEG or PNG stops the export instead of dropping the artwork
    let gif = dir.path("cover.gif");
    std::fs::write(&gif, b"GIF89a").unwrap();
    s.metadata.cover = gif;
    s.path = dir.path("d.mp4");
    assert!(export(&p, seq, &s, &m, &Progress::default()).is_err());
}

#[test]
fn interlaced_output_is_rejected_honestly() {
    let (p, seq, m) = matte([0.0, 0.0, 1.0, 1.0], 160, 90, None);
    let s = ExportSettings { format: Format::DnxHr, path: "unused.mov".into(), field_order: FieldOrder::UpperFirst, ..Default::default() };
    let e = export(&p, seq, &s, &m, &Progress::default()).unwrap_err();
    assert!(e.to_string().contains("progressive"), "{e}");
}

#[test]
fn settings_serde_and_estimates() {
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "prores", "frameSize": [1280, 720], "proresProfile": "lt"})).unwrap();
    assert_eq!(s.format, Format::ProRes);
    assert_eq!(s.frame_size, Some((1280, 720)));
    assert!(s.include_audio, "defaults fill the rest");
    let back: ExportSettings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(back.prores_profile, "lt");
    // 10 s of 20 Mbps H.264 + 320 kbps AAC ≈ 25.4 MB
    let h = ExportSettings::default();
    let b = h.estimate_bytes(1920, 1080, FrameRate::FPS_25, 48_000, Tick(10 * TICKS_PER_SECOND));
    assert!((b as f64 - 25.4e6).abs() < 0.2e6, "{b}");
    assert_eq!(format_bytes(b), "25 MB");
    // adaptive bitrate scales with the frame size
    let a = ExportSettings { adaptive_bitrate: Some(0.2), ..Default::default() };
    assert_eq!(a.resolve(1920, 1080, FrameRate::FPS_30, 48_000).target_kbps, 12_442);
    assert_eq!(a.resolve(3840, 2160, FrameRate::FPS_30, 48_000).target_kbps, 49_766);
}

#[test]
fn builtin_presets_are_valid_and_unique() {
    let all = builtin_presets();
    assert!(all.len() >= 24);
    let mut keys: Vec<String> = all.iter().map(|p| presets::preset_key(&p.name)).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), all.len(), "unique names");
    for p in &all {
        p.settings.validate().unwrap();
        assert!(p.builtin && !p.category.is_empty() && !p.description.is_empty(), "{}", p.name);
        // a preset is only offered when an encoder and a container path exist for it
        assert!(available(p.settings.format) && unavailable_reason(p.settings.format).is_none(), "{}", p.name);
    }
    assert_eq!(presets::find_builtin("match source - adaptive high bitrate").unwrap().name, presets::DEFAULT_PRESET);
    let json = serde_json::to_value(&all[0]).unwrap();
    let back: ExportPreset = serde_json::from_value(json).unwrap();
    assert_eq!(back.settings.adaptive_bitrate, Some(0.2));
}

/// CFA4-PROCODEC-002 WP0: every listed format has an encoder in this build, so none carries a reason.
/// The exception is H.266: its encoder (VVenC through FFmpeg) is registered by `cfa4-ffmpeg` when the
/// application starts and only when the linked FFmpeg has `libvvenc`, so here it says why it is missing.
#[test]
fn unavailable_formats_say_why() {
    for f in Format::ALL {
        if f == Format::Vvc {
            assert!(!available(f) && unavailable_reason(f).is_some(), "{}", f.label());
            continue;
        }
        assert_eq!(unavailable_reason(f), None, "{}", f.label());
    }
}

/// The short-form presets: 9:16 1080×1920 H.264 filling the frame at the sequence's rate, with
/// loudness normalization on at the platforms' level, and the sharing site's own bitrate.
#[test]
fn short_form_presets_are_vertical_and_loudness_normalized() {
    for (name, kbps, max_kbps) in
        [("TikTok 1080×1920", 10_000, 12_000), ("Instagram Reels 1080×1920", 8_000, 10_000), ("YouTube Shorts 1080×1920", 12_000, 16_000)]
    {
        let p = presets::find_builtin(name).unwrap_or_else(|| panic!("{name} is a built-in preset"));
        let s = &p.settings;
        assert_eq!((p.category.as_str(), s.format, s.frame_size, s.frame_rate), ("Web & Social", Format::H264, Some((1080, 1920)), None), "{name}");
        assert_eq!(s.scaling, Scaling::ScaleToFill, "{name}");
        assert_eq!((s.bitrate_kbps, s.max_bitrate_kbps, s.bitrate_mode), (kbps, Some(max_kbps), BitrateMode::Vbr1Pass), "{name}");
        assert_eq!((s.audio.codec, s.audio.sample_rate), (AudioCodec::Aac, Some(48_000)), "{name}");
        let l = &s.effects.loudness;
        assert!(l.enabled, "{name}");
        assert_eq!((l.target_lufs, l.true_peak_dbtp), (presets::SHORT_FORM_LUFS, presets::SHORT_FORM_PEAK_DBTP), "{name}");
        // found whatever the case, as `--preset` and the preset browser look names up
        assert_eq!(presets::find_builtin(&name.to_lowercase()).map(|p| p.name), Some(name.to_string()));
    }
}

/// #108: the default 320 kbps is more than AAC can carry in stereo at 22.05 kHz (6 bits per sample
/// and channel). The export failed with "bitrate out of range"; it is now capped to the limit.
#[test]
fn aac_bitrate_is_capped_for_low_sample_rates() {
    let mut s = ExportSettings::default();
    s.audio.bitrate_kbps = 320;
    for (rate, ch) in [(22_050, 2), (16_000, 2), (8_000, 6), (48_000, 2)] {
        let enc = aac_factory(Format::H264, rate, ch, &s).expect("AAC is always available");
        assert!(enc.is_ok(), "{rate} Hz × {ch}: {:?}", enc.err());
    }
}

#[test]
fn a_time_left_reads_like_a_clock() {
    use std::time::Duration;
    let f = |ms: u64| format_eta(Duration::from_millis(ms));
    assert_eq!(f(0), "0 s");
    assert_eq!(f(1), "1 s", "rounded up: never say 0 s while there is time left");
    assert_eq!(f(45_000), "45 s");
    assert_eq!(f(59_001), "1:00");
    assert_eq!(f(60_000), "1:00");
    assert_eq!(f(125_000), "2:05");
    assert_eq!(f(3_599_000), "59:59");
    assert_eq!(f(3_600_000), "1:00:00");
    assert_eq!(f(3_725_000), "1:02:05");
    assert_eq!(f(100 * 3600 * 1000), "100:00:00");
    assert!(!format_eta(Duration::MAX).is_empty(), "the largest duration cannot overflow");
}

#[test]
fn av1_is_an_mp4_format_with_a_builtin_encoder() {
    for name in ["av1", "AV1", "av01"] {
        assert_eq!(Format::from_name(name), Some(Format::Av1), "{name}");
    }
    assert_eq!(Format::from_name(Format::Av1.id()), Some(Format::Av1));
    assert_eq!((Format::Av1.extension(), Format::Av1.label()), ("mp4", "AV1"));
    assert!(Format::ALL.contains(&Format::Av1));
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "av1"})).unwrap();
    assert_eq!(s.format, Format::Av1);
    assert_eq!(serde_json::to_value(&s).unwrap()["format"], "av1");
    // MP4 with AAC only: a QuickTime multiplexer setting left over from H.264 does not apply
    let a = ExportSettings { format: Format::Av1, ..Default::default() };
    assert_eq!((a.audio_codec(), a.extension()), (AudioCodec::Aac, "mp4"));
    let mov = ExportSettings { multiplexer: Multiplexer::Mov, ..a.clone() };
    assert_eq!((mov.audio_codec(), mov.extension()), (AudioCodec::Aac, "mp4"));
    let b = a.estimate_bytes(1920, 1088, FrameRate::FPS_25, 48_000, Tick(10 * TICKS_PER_SECOND));
    assert!((b as f64 - 25.4e6).abs() < 0.2e6, "{b}");
    let summary = a.summary(1920, 1088, FrameRate::FPS_25, 48_000, Tick(10 * TICKS_PER_SECOND));
    assert_eq!(summary.format, "AV1 (MP4)");
    assert!(summary.video.contains("AV1 Main"), "{}", summary.video);
    let e = ExportSettings { bitrate_mode: BitrateMode::Vbr2Pass, ..a.clone() }.validate().unwrap_err();
    assert!(e.to_string().contains("two-pass"), "{e}");
    let crf = ExportSettings { bitrate_mode: BitrateMode::Crf, ..a.clone() };
    assert!(crf.validate().is_ok());
    assert!(crf.summary(1920, 1088, FrameRate::FPS_25, 48_000, Tick(10 * TICKS_PER_SECOND)).video.contains("CRF"));
    assert!(Format::Av1.has_builtin_encoder());
    assert!(available(Format::Av1));
}

#[test]
fn h265_is_a_format_with_a_built_in_encoder() {
    // names, ids, files and serialized settings
    for name in ["hevc", "H.265", "h265", "HVC1", "x265"] {
        assert_eq!(Format::from_name(name), Some(Format::Hevc), "{name}");
    }
    assert_eq!(Format::from_name(Format::Hevc.id()), Some(Format::Hevc));
    assert_eq!((Format::Hevc.extension(), Format::Hevc.label()), ("mp4", "H.265 (HEVC)"));
    assert!(Format::ALL.contains(&Format::Hevc) && Format::ALL.len() == 31);
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "hevc"})).unwrap();
    assert_eq!(s.format, Format::Hevc);
    assert_eq!(serde_json::to_value(&s).unwrap()["format"], "hevc");

    // it is H.264's family: MP4 with AAC, or QuickTime; the same size estimate
    let h = ExportSettings { format: Format::Hevc, ..Default::default() };
    assert_eq!((h.audio_codec(), h.extension()), (AudioCodec::Aac, "mp4"));
    assert_eq!(ExportSettings { multiplexer: Multiplexer::Mov, ..h.clone() }.extension(), "mov");
    // 10 s of 20 Mbps video + 320 kbps AAC ≈ 25.4 MB, like H.264
    let b = h.estimate_bytes(1920, 1080, FrameRate::FPS_25, 48_000, Tick(10 * TICKS_PER_SECOND));
    assert!((b as f64 - 25.4e6).abs() < 0.2e6, "{b}");
    let summary = h.summary(1920, 1080, FrameRate::FPS_25, 48_000, Tick(10 * TICKS_PER_SECOND));
    assert_eq!(summary.format, "H.265 (HEVC) (MP4)");
    assert!(summary.video.contains("HEVC Main") && summary.video.contains("Target 20.00 Mbps"), "{}", summary.video);

    // one pass: CBR, VBR or CRF
    let e = ExportSettings { bitrate_mode: BitrateMode::Vbr2Pass, ..h.clone() }.validate().unwrap_err();
    assert!(e.to_string().contains("two-pass"), "{e}");
    assert!(ExportSettings { bitrate_mode: BitrateMode::Cbr, ..h.clone() }.validate().is_ok());
    assert!(ExportSettings { bitrate_mode: BitrateMode::Crf, ..h.clone() }.validate().is_ok());
    // always available: the software encoder is built in (a registered hardware one goes first)
    assert!(Format::Hevc.has_builtin_encoder() && available(Format::Hevc));
    assert_eq!(crate::hevc_slices(1080), 8);
    assert_eq!(crate::hevc_slices(144), 1);
}

#[test]
fn extreme_bitrates_do_not_overflow_resolution() {
    let s = ExportSettings { bitrate_kbps: u32::MAX, adaptive_bitrate: None, ..Default::default() };
    let resolved = s.resolve(1920, 1080, FrameRate::FPS_30, 48_000);
    assert_eq!(resolved.target_kbps, u32::MAX);
    assert_eq!(resolved.max_kbps, u32::MAX);
}

#[test]
fn extreme_bitrates_do_not_overflow_encoder_setup() {
    for max_bitrate_kbps in [None, Some(u32::MAX)] {
        let settings = ExportSettings { bitrate_kbps: u32::MAX, max_bitrate_kbps, ..Default::default() };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| super::h264_factory(Format::H264, 64, 36, FrameRate::FPS_24, &settings)));
        assert!(result.is_ok(), "an extreme bitrate must return an encoder result without overflowing its fallback");
        assert!(result.unwrap().unwrap().is_err(), "an unrepresentable encoder buffer rate must be rejected");
    }
}

#[test]
fn tiff_size_estimate_tracks_alpha_and_real_output() {
    let (project, sequence, sources) = matte([0.0, 0.0, 1.0, 0.5], 320, 180, None);
    let rate = FrameRate::FPS_24;
    let duration = rate.tick_of(1);
    for alpha in [false, true] {
        let dir = Scratch::new(&format!("tiff-size-{alpha}"));
        let mut settings = ExportSettings { format: Format::TiffSequence, path: dir.path("frame.tif"), alpha, ..Default::default() };
        settings.range = Some(TimeRange::new(Tick::ZERO, duration));
        settings.validate().unwrap();

        let expected = 320_u64 * 180 * if alpha { 4 } else { 3 };
        let summary = settings.summary(320, 180, rate, 48_000, duration);
        assert_eq!(summary.estimated_bytes, expected, "alpha={alpha}");
        assert_eq!(settings.estimate_bytes(320, 180, rate, 48_000, duration), expected);
        let result = export(&project, sequence, &settings, &sources, &Progress::default()).unwrap();
        assert_eq!(result.frames, 1);
        let paths = files_in(&dir.0);
        assert_eq!(paths.len(), 1, "{paths:?}");
        let actual_bytes = std::fs::metadata(dir.0.join(&paths[0])).unwrap().len();
        assert!(actual_bytes.abs_diff(summary.estimated_bytes) < 1024, "alpha={alpha}: estimate={} actual={actual_bytes}", summary.estimated_bytes);
    }

    // Other uncompressed formats already have the correct channel policy.
    for format in [Format::BmpSequence, Format::TgaSequence] {
        let rgb = ExportSettings { format, alpha: false, ..Default::default() };
        let rgba = ExportSettings { format, alpha: true, ..Default::default() };
        assert_eq!(rgb.estimate_bytes(320, 180, rate, 48_000, duration), 320 * 180 * 3);
        let expected = if format == Format::BmpSequence { 3 } else { 4 };
        assert_eq!(rgba.estimate_bytes(320, 180, rate, 48_000, duration), 320 * 180 * expected);
    }
}

#[test]
fn gpu_rendering_is_off_by_default() {
    assert_eq!(ExportSettings::default().gpu_rendering, crate::GpuRendering::Off);
    // settings saved before the field existed get the default too
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "h264"})).unwrap();
    assert_eq!(s.gpu_rendering, crate::GpuRendering::Off);
    let auto: ExportSettings = serde_json::from_value(serde_json::json!({"format": "h264", "gpuRendering": "auto"})).unwrap();
    assert_eq!(auto.gpu_rendering, crate::GpuRendering::Auto);
}

/// Brief large peaks over a quiet bed exercise loudness lost during limiter release.
struct CrestSource(cfa4_media::SharedSource, Arc<std::sync::atomic::AtomicUsize>);
impl MediaSource for CrestSource {
    fn info(&self) -> &cfa4_media::MediaInfo {
        self.0.info()
    }
    fn video_frame(&self, req: FrameRequest) -> cfa4_media::Result<Arc<cfa4_frame::VideoFrame>> {
        self.0.video_frame(req)
    }
    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> cfa4_media::Result<cfa4_frame::AudioBuffer> {
        self.1.fetch_add(1, Ordering::Relaxed);
        let samples: Vec<f32> = (0..frames)
            .map(|i| {
                let at = start + i as i64;
                let phase = at.rem_euclid(sample_rate as i64 / 4);
                let amplitude = if phase < sample_rate as i64 / 500 { 0.9 } else { 0.08 };
                amplitude * (std::f32::consts::TAU * 1000.0 * at as f32 / sample_rate as f32).sin()
            })
            .collect();
        Ok(cfa4_frame::AudioBuffer { sample_rate, channels: vec![samples.clone(), samples] })
    }
}

#[test]
fn loudness_normalization_corrects_limiter_loss_and_bounds_impossible_targets() {
    use std::cell::Cell;
    let (p, seq, mut sources) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for source in sources.0.values_mut() {
        *source = Arc::new(CrestSource(source.clone(), reads.clone()));
    }
    let range = TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND));
    let mut settings = ExportSettings::default();
    settings.effects.loudness = LoudnessNormalization { enabled: true, target_lufs: -14.0, true_peak_dbtp: -2.0 };
    for target in [-14.0, 2.0] {
        settings.effects.loudness.target_lufs = target;
        let mut audio = audio_out::AudioOut::new(p.clone(), seq, &settings, range).unwrap();
        let chunks = Cell::new(0);
        audio
            .measure(&settings, &sources, &|| {
                chunks.set(chunks.get() + 1);
                false
            })
            .unwrap();
        let report = audio.loudness.unwrap();
        let result = audio.rest(&sources).unwrap();
        let (integrated, peak) = lufs(&result, 48_000);
        eprintln!("target {target}: output {integrated:.3} LUFS, {peak:.3} dBTP, gain {:.3}, chunks {}", report.gain_db, chunks.get());
        assert!(chunks.get() <= 5, "one raw pass plus at most four limited trials");
        assert_eq!(result[0].len(), 48_000, "measuring must rewind output and limiter latency");
        assert!(peak <= -1.8, "limiting must remain enabled: {peak}");
        if target == -14.0 {
            assert!((integrated - target).abs() < 0.15, "achieved {integrated}");
            assert!(report.gain_db > target - report.measured_lufs + 0.3, "fixture must require limiter correction");
        } else {
            assert!(integrated < target - 1.0, "impossible target sacrifices loudness, not peak ceiling");
        }
    }
    // Cancel after raw measurement and one limited trial, before further refinement.
    // Record source reads at cancellation to prove no further mixing occurs.
    let mut audio = audio_out::AudioOut::new(p, seq, &settings, range).unwrap();
    let chunks = Cell::new(0);
    let reads_at_cancel = Cell::new(None);
    let cancel = || {
        chunks.set(chunks.get() + 1);
        if chunks.get() > 2 {
            reads_at_cancel.set(Some(reads.load(Ordering::Relaxed)));
            true
        } else {
            false
        }
    };
    assert!(matches!(audio.measure(&settings, &sources, &cancel), Err(ExportError::Cancelled)));
    assert_eq!(chunks.get(), 3);
    assert_eq!(reads_at_cancel.get(), Some(reads.load(Ordering::Relaxed)));
}

/// A 4 s sequence whose audio clip (Studio Reverb on it) reads through [`CrestSource`], which
/// counts the source `audio()` reads.
fn store_fixture() -> (Arc<Project>, ItemId, SourceMap, Arc<std::sync::atomic::AtomicUsize>) {
    let mut p = Project::new("store");
    let r = cfa4_time::FrameRate::FPS_24;
    let dur = Tick(4 * TICKS_PER_SECOND);
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let g = GeneratorSource::new(Generator::Tone { hz: 440.0, db: -6.0 }, 64, 36, r, dur);
    let info = g.info().clone();
    let item = p.add_item(
        "tone",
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
    let mut sources = SourceMap::default();
    sources.0.insert(item, Arc::new(CrestSource(Arc::new(g), reads.clone())) as Arc<dyn MediaSource>);
    let seq = p.new_sequence("s", SequenceSettings { width: 64, height: 36, frame_rate: r, ..Default::default() }, 1, 1, None);
    let mut clip = p.make_track_item(item, TrackKind::Audio, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(96)), r).unwrap();
    clip.effects.extend(cfa4_project::find_effect("studio_reverb").map(|d| d.instance()));
    p.sequence_mut(seq).unwrap().audio_tracks[0].items.push(clip.into());
    (Arc::new(p), seq, sources, reads)
}

/// The export range of the store tests: 3.5 s, so four measuring chunks (the last one short).
fn store_range() -> TimeRange {
    TimeRange::new(Tick::ZERO, Tick(7 * TICKS_PER_SECOND / 2))
}

/// Loudness Normalization on (-14 LUFS, -2 dBTP) with `channels` output channels.
fn loudness_settings(channels: u32) -> ExportSettings {
    let mut settings = ExportSettings::default();
    settings.audio.channels = channels;
    settings.effects.loudness = LoudnessNormalization { enabled: true, target_lufs: -14.0, true_peak_dbtp: -2.0 };
    settings
}

/// The bit patterns of planar samples, so comparisons are exact (NaN and -0.0 included).
fn planar_bits(planar: &[Vec<f32>]) -> Vec<Vec<u32>> {
    planar.iter().map(|c| c.iter().map(|v| v.to_bits()).collect()).collect()
}

/// `measure`, then the output in one `rest` (or `pull`s of `chunk` samples).
fn export_audio(
    f: &(Arc<Project>, ItemId, SourceMap, Arc<std::sync::atomic::AtomicUsize>),
    settings: &ExportSettings,
    chunk: Option<usize>,
    configure: impl FnOnce(&mut audio_out::AudioOut),
    between: impl FnOnce(),
) -> Vec<Vec<f32>> {
    let (p, seq, sources, _) = f;
    let mut audio = audio_out::AudioOut::new(p.clone(), *seq, settings, store_range()).unwrap();
    configure(&mut audio);
    audio.measure(settings, sources, &|| false).unwrap();
    between();
    let Some(chunk) = chunk else {
        return audio.rest(sources).unwrap();
    };
    let mut out: Vec<Vec<f32>> = Vec::new();
    while audio.remaining() > 0 {
        let until = audio.out + chunk as i64;
        if let Some(buf) = audio.pull(until, sources) {
            out.resize(buf.len(), Vec::new());
            for (o, b) in out.iter_mut().zip(buf) {
                o.extend(b);
            }
        }
    }
    out
}

/// The files in `dir`.
fn files_of(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect()
}

#[test]
fn loudness_normalization_mixes_the_range_once() {
    let f = store_fixture();
    let (p, seq, sources, reads) = &f;
    // the baseline: one plain pass over the range in the same 1 s chunks the measuring pass uses
    let mut plain = audio_out::AudioOut::new(p.clone(), *seq, &ExportSettings::default(), store_range()).unwrap();
    while plain.remaining() > 0 {
        let until = plain.out + plain.sr as i64;
        plain.pull(until, sources);
    }
    let one_pass = reads.swap(0, Ordering::Relaxed);
    assert!(one_pass > 0);

    let settings = loudness_settings(2);
    export_audio(&f, &settings, None, |_| {}, || {});
    let with_store = reads.swap(0, Ordering::Relaxed);
    export_audio(&f, &settings, None, audio_out::AudioOut::disable_store, || {});
    let without_store = reads.swap(0, Ordering::Relaxed);
    assert!(without_store > with_store, "live passes mix repeatedly: {without_store} vs {with_store}");
    assert_eq!(with_store, one_pass, "measure + rest must read the sources like one plain pass");
}

#[test]
fn loudness_mix_store_output_is_bit_identical_to_live_mixing() {
    for channels in [1, 2, 6] {
        let f = store_fixture();
        let settings = loudness_settings(channels);
        for chunk in [None, Some(1000)] {
            let live = export_audio(&f, &settings, chunk, audio_out::AudioOut::disable_store, || {});
            let stored = export_audio(&f, &settings, chunk, |_| {}, || {});
            assert_eq!(live.len(), channels as usize);
            assert_eq!(live[0].len(), 168_000);
            assert_eq!(planar_bits(&live), planar_bits(&stored), "channels={channels} chunk={chunk:?}");
        }
    }
}

#[test]
fn loudness_mix_store_falls_back_when_the_file_cannot_be_made() {
    let f = store_fixture();
    let settings = loudness_settings(2);
    let dir = Scratch::new("mixstore-missing");
    let missing = dir.0.join("not-there");
    let live = export_audio(&f, &settings, None, audio_out::AudioOut::disable_store, || {});
    let stored = export_audio(&f, &settings, None, |a| a.set_store_dir(missing.clone()), || {});
    assert_eq!(planar_bits(&live), planar_bits(&stored));
    assert!(!missing.exists());
}

#[test]
fn loudness_mix_store_falls_back_when_the_file_cannot_be_read() {
    let f = store_fixture();
    let settings = loudness_settings(2);
    let dir = Scratch::new("mixstore-truncated");
    let live = export_audio(&f, &settings, None, audio_out::AudioOut::disable_store, || {});
    let stored = export_audio(
        &f,
        &settings,
        None,
        |a| a.set_store_dir(dir.0.clone()),
        || {
            let files = files_of(&dir.0);
            assert_eq!(files.len(), 1, "{files:?}");
            std::fs::OpenOptions::new().write(true).open(&files[0]).unwrap().set_len(0).unwrap();
        },
    );
    assert_eq!(planar_bits(&live), planar_bits(&stored));
}

/// The store holds the user's programme audio: on Unix it is created readable by its owner only.
#[cfg(unix)]
#[test]
fn loudness_mix_store_file_is_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let f = store_fixture();
    let (p, seq, sources, _) = &f;
    let settings = loudness_settings(2);
    let dir = Scratch::new("mixstore-private");
    let mut audio = audio_out::AudioOut::new(p.clone(), *seq, &settings, store_range()).unwrap();
    audio.set_store_dir(dir.0.clone());
    audio.measure(&settings, sources, &|| false).unwrap();
    let files = files_of(&dir.0);
    assert_eq!(files.len(), 1, "{files:?}");
    let mode = std::fs::metadata(&files[0]).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "group/other bits set: {mode:o}");
}

#[test]
fn loudness_mix_store_file_is_removed_after_delivery_and_after_cancel() {
    let f = store_fixture();
    let (p, seq, sources, _) = &f;
    let settings = loudness_settings(2);

    // delivered: the file exists after measuring and is gone once the range has been pulled
    let dir = Scratch::new("mixstore-delivered");
    let mut audio = audio_out::AudioOut::new(p.clone(), *seq, &settings, store_range()).unwrap();
    audio.set_store_dir(dir.0.clone());
    audio.measure(&settings, sources, &|| false).unwrap();
    assert_eq!(files_of(&dir.0).len(), 1);
    audio.rest(sources).unwrap();
    assert!(files_of(&dir.0).is_empty(), "{:?}", files_of(&dir.0));

    // cancelled in the first pass, after a chunk was written
    let dir = Scratch::new("mixstore-cancelled");
    let mut audio = audio_out::AudioOut::new(p.clone(), *seq, &settings, store_range()).unwrap();
    audio.set_store_dir(dir.0.clone());
    let polls = std::cell::Cell::new(0);
    let cancel = || {
        polls.set(polls.get() + 1);
        polls.get() > 2
    };
    assert!(matches!(audio.measure(&settings, sources, &cancel), Err(ExportError::Cancelled)));
    assert!(files_of(&dir.0).is_empty(), "{:?}", files_of(&dir.0));

    // cancelled during a refinement pass
    let dir = Scratch::new("mixstore-cancelled-late");
    let mut audio = audio_out::AudioOut::new(p.clone(), *seq, &settings, store_range()).unwrap();
    audio.set_store_dir(dir.0.clone());
    let polls = std::cell::Cell::new(0);
    let cancel = || {
        polls.set(polls.get() + 1);
        polls.get() > 6
    };
    assert!(matches!(audio.measure(&settings, sources, &cancel), Err(ExportError::Cancelled)));
    assert!(files_of(&dir.0).is_empty(), "{:?}", files_of(&dir.0));
}

/// 32-bit integer and float audio in every container that takes them, read back by ffprobe (an
/// external oracle) and, where CFA4 imports the format, by CFA4's own readers.
#[test]
fn thirty_two_bit_audio_in_every_container() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    let dir = Scratch::new("pcm32");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND / 2)));
    let cases: [(Format, SampleFormat, &str, &str, &str); 8] = [
        (Format::Wav, SampleFormat::Float32, "f.wav", "pcm_f32le", "32"),
        (Format::Wav, SampleFormat::Int32, "i.wav", "pcm_s32le", "32"),
        (Format::Aiff, SampleFormat::Float32, "f.aif", "pcm_f32be", "32"),
        (Format::Aiff, SampleFormat::Int32, "i.aif", "pcm_s32be", "32"),
        (Format::ProRes, SampleFormat::Float32, "f.mov", "pcm_f32le", "32"),
        (Format::ProRes, SampleFormat::Int32, "i.mov", "pcm_s32le", "32"),
        (Format::MxfOp1a, SampleFormat::Int32, "i.mxf", "pcm_s32le", "32"),
        (Format::Flac, SampleFormat::Int32, "i.flac", "flac", "32"),
    ];
    for (format, sf, name, codec, bits) in cases {
        let path = dir.path(name);
        let mut s = ExportSettings { format, path: path.clone(), range, ..Default::default() };
        s.audio.set_sample_format(sf);
        assert!(s.supports_sample_format(sf), "{name}");
        export(&p, seq, &s, &m, &Progress::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let bytes = std::fs::read(&path).unwrap();
        // CFA4's own importer: the -6 dB tone at a peak of 0.5
        if !matches!(format, Format::MxfOp1a) {
            let src = cfa4_codecs::open_bytes(name, bytes.into()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let a = src.audio(0, 24_000, 48_000).unwrap();
            let peak = a.channels[0].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((peak - 0.5).abs() < 0.01, "{name}: peak {peak}");
        }
        if let Some(j) = ffprobe_json(&["-show_streams"], &path) {
            let st = j["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "audio").unwrap().clone();
            assert_eq!(st["codec_name"].as_str(), Some(codec), "{name}");
            let depth = if codec == "flac" { &st["bits_per_raw_sample"] } else { &st["bits_per_sample"] };
            assert_eq!(depth.as_str().map(str::to_string).or_else(|| depth.as_u64().map(|v| v.to_string())).as_deref(), Some(bits), "{name}");
        }
    }
    // every 32-bit file holds the same samples (float exactly, integers within one step of 2^-31)
    if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("32-bit audio") {
        let raw = |name: &str| {
            let out = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-i", &dir.path(name), "-map", "0:a", "-f", "f32le", "-c:a", "pcm_f32le", "-"])
                .output()
                .unwrap();
            assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
            out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect::<Vec<f32>>()
        };
        let reference = raw("f.wav");
        assert_eq!(reference.len(), 24_000 * 2);
        for name in ["f.aif", "f.mov"] {
            assert!(raw(name) == reference, "{name}: float samples differ from the WAV's");
        }
        for name in ["i.wav", "i.aif", "i.mov", "i.mxf", "i.flac"] {
            let got = raw(name);
            assert_eq!(got.len(), reference.len(), "{name}");
            let worst = got.iter().zip(&reference).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(worst < 1e-6, "{name}: differs by {worst}");
        }
    }
}

/// The mix is 32-bit float: 32-bit float export keeps a +6 dB tone's peaks of 2.0, integers clip
/// them at full scale.
#[test]
fn float_export_keeps_peaks_above_full_scale() {
    let (p, seq, m) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(6.0));
    let dir = Scratch::new("pcm-hot");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND / 4)));
    let peak = |sf: SampleFormat, name: &str| {
        let path = dir.path(name);
        let mut s = ExportSettings { format: Format::Wav, path: path.clone(), range, ..Default::default() };
        s.audio.set_sample_format(sf);
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        let src = cfa4_codecs::open_bytes(name, std::fs::read(&path).unwrap().into()).unwrap();
        src.audio(0, 12_000, 48_000).unwrap().channels[0].iter().fold(0.0f32, |m, v| m.max(v.abs()))
    };
    let float = peak(SampleFormat::Float32, "f.wav");
    assert!((float - 2.0).abs() < 0.02, "float keeps +6 dBFS: {float}");
    for (sf, name) in [(SampleFormat::Int32, "i32.wav"), (SampleFormat::Int24, "i24.wav"), (SampleFormat::Int16, "i16.wav")] {
        let p = peak(sf, name);
        assert!(p <= 1.0 && p > 0.99, "{name} clips at full scale: {p}");
    }
}

#[test]
fn sample_formats_each_codec_and_container_stores() {
    use SampleFormat::*;
    let supported = |format: Format, codec: AudioCodec| {
        let s = ExportSettings { format, audio: AudioSettings { codec, ..Default::default() }, ..Default::default() };
        SampleFormat::ALL.iter().filter(|&&f| s.supports_sample_format(f)).copied().collect::<Vec<_>>()
    };
    assert_eq!(supported(Format::Wav, AudioCodec::Auto), [Int16, Int24, Int32, Float32]);
    assert_eq!(supported(Format::Aiff, AudioCodec::Auto), [Int16, Int24, Int32, Float32]);
    assert_eq!(supported(Format::ProRes, AudioCodec::Pcm), [Int16, Int24, Int32, Float32]);
    assert_eq!(supported(Format::MxfOp1a, AudioCodec::Auto), [Int16, Int24, Int32]);
    assert_eq!(supported(Format::MxfOpAtom, AudioCodec::Auto), [Int16, Int24, Int32]);
    assert_eq!(supported(Format::Flac, AudioCodec::Auto), [Int16, Int24, Int32]);
    assert_eq!(supported(Format::ProRes, AudioCodec::Flac), [Int16, Int24, Int32]);
    assert!(supported(Format::H264, AudioCodec::Auto).is_empty(), "MP4 is AAC");
    assert_eq!(supported(Format::Mpeg2, AudioCodec::Auto), [Int16, Int24], "DVD LPCM");
    // `bits` rounds down to a size; `float` only with 32
    let fmt = |bits, float| AudioSettings { bits, float, ..Default::default() }.sample_format();
    assert_eq!(
        [fmt(0, false), fmt(20, false), fmt(24, false), fmt(31, false), fmt(32, false), fmt(64, false), fmt(32, true)],
        [Int16, Int16, Int24, Int24, Int32, Int32, Float32]
    );
}

/// Hostile or contradictory settings (CLI, control channel, MCP, old presets) are errors, never
/// a panic or a silently different file.
#[test]
fn unsupported_sample_formats_are_refused() {
    let refused = |format: Format, codec: AudioCodec, bits: u16, float: bool| {
        let s = ExportSettings { format, path: "x".into(), audio: AudioSettings { codec, bits, float, ..Default::default() }, ..Default::default() };
        s.validate().err().map(|e| e.to_string())
    };
    assert!(refused(Format::Wav, AudioCodec::Auto, 24, true).is_some_and(|e| e.contains("32")));
    assert!(refused(Format::Flac, AudioCodec::Auto, 32, true).is_some_and(|e| e.contains("FLAC")));
    assert!(refused(Format::ProRes, AudioCodec::Flac, 32, true).is_some_and(|e| e.contains("FLAC")));
    assert!(refused(Format::MxfOp1a, AudioCodec::Auto, 32, true).is_some_and(|e| e.contains("MXF")));
    for (format, codec) in [(Format::Wav, AudioCodec::Auto), (Format::Aiff, AudioCodec::Auto), (Format::ProRes, AudioCodec::Pcm)] {
        assert_eq!(refused(format, codec, 32, true), None, "{format:?}");
    }
    assert_eq!(refused(Format::Flac, AudioCodec::Auto, 32, false), None);
    assert_eq!(refused(Format::MxfOp1a, AudioCodec::Auto, 32, false), None);
    // AAC has no sample size: the PCM / FLAC choice is ignored, as before
    assert_eq!(refused(Format::H264, AudioCodec::Auto, 32, true), None);
    // no audio, nothing to refuse
    let s = ExportSettings {
        format: Format::MxfOp1a,
        include_audio: false,
        audio: AudioSettings { bits: 32, float: true, ..Default::default() },
        ..Default::default()
    };
    assert!(s.validate().is_ok());
}

#[test]
fn sample_format_settings_round_trip_summary_and_estimate() {
    let s: ExportSettings = serde_json::from_value(serde_json::json!({"format": "wav", "audio": {"bits": 32, "float": true}})).unwrap();
    assert_eq!(s.audio.sample_format(), SampleFormat::Float32);
    let back: ExportSettings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(back.audio.sample_format(), SampleFormat::Float32);
    // settings saved before 32-bit audio read integers
    let old: AudioSettings = serde_json::from_value(serde_json::json!({"bits": 24})).unwrap();
    assert_eq!((old.float, old.sample_format()), (false, SampleFormat::Int24));
    let sum = |sf: SampleFormat, format: Format| {
        let mut s = ExportSettings { format, ..Default::default() };
        s.audio.set_sample_format(sf);
        (
            s.summary(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND)).audio,
            s.estimate_bytes(64, 36, FrameRate::FPS_24, 48_000, Tick(TICKS_PER_SECOND)),
        )
    };
    let (f, f_bytes) = sum(SampleFormat::Float32, Format::Wav);
    assert!(f.starts_with("Uncompressed 32-bit float PCM, 48000 Hz"), "{f}");
    let (i, _) = sum(SampleFormat::Int32, Format::Wav);
    assert!(i.starts_with("Uncompressed 32-bit PCM"), "{i}");
    let (_, i16_bytes) = sum(SampleFormat::Int16, Format::Wav);
    assert!(f_bytes > i16_bytes * 19 / 10 && f_bytes < i16_bytes * 21 / 10, "{f_bytes} vs {i16_bytes}");
    let (flac, _) = sum(SampleFormat::Int32, Format::Flac);
    assert!(flac.starts_with("FLAC (lossless) 32-bit"), "{flac}");
}

/// CFA4 imports its own 32-bit FLAC (symphonia rejected the frame header's 32-bit size code
/// as reserved: "unsupported media"), at full scale and with noise, sample for sample.
#[test]
fn own_importer_reads_32_bit_flac_at_full_scale() {
    let n = 20_000usize;
    let mut seed = 7u64;
    let noise: Vec<i32> = (0..n)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as u32 as i32
        })
        .collect();
    let extremes: Vec<i32> = (0..n).map(|i| if i % 3 == 0 { i32::MAX } else { i32::MIN + 1 }).collect();
    for level in [0u8, 5, 8] {
        let mut enc = cfa4_flac::Encoder::new(cfa4_flac::EncoderConfig { level, ..cfa4_flac::EncoderConfig::new(48_000, 2, 32) }).unwrap();
        let mut file = enc.header();
        file.extend(enc.encode(&[&extremes, &noise]).unwrap());
        file.extend(enc.finish());
        let at = cfa4_flac::STREAMINFO_OFFSET as usize;
        file[at..at + 34].copy_from_slice(&enc.streaminfo());
        let src = cfa4_codecs::open_bytes("x.flac", file.into()).unwrap_or_else(|e| panic!("level {level}: {e}"));
        let a = src.audio(0, n, 48_000).unwrap();
        for (c, want) in [&extremes, &noise].iter().enumerate() {
            let got = &a.channels[c];
            assert_eq!(got.len(), n, "level {level} channel {c}");
            for (i, (&g, &w)) in got.iter().zip(want.iter()).enumerate() {
                let w = (f64::from(w) / 2_147_483_648.0) as f32;
                assert!((g - w).abs() <= 1e-6, "level {level} channel {c} sample {i}: {g} vs {w}");
            }
        }
    }
}
/// Four blue stripes with alpha 0, 127, 128 and 255. Reverse them on frame two, then
/// clear the whole picture: a decoder must not retain opaque pixels from earlier frames.
struct GifAlphaSource(cfa4_media::SharedSource);

impl MediaSource for GifAlphaSource {
    fn info(&self) -> &cfa4_media::MediaInfo {
        self.0.info()
    }

    fn video_frame(&self, req: FrameRequest) -> cfa4_media::Result<Arc<cfa4_frame::VideoFrame>> {
        let frame = FrameRate::FPS_24.frame_at(req.time);
        let mut rgba = Vec::with_capacity(64 * 36 * 4);
        for _ in 0..36 {
            for x in 0..64 {
                let stripe = if frame == 1 { 3 - x / 16 } else { x / 16 };
                let alpha = if frame >= 2 { 0 } else { [0, 127, 128, 255][stripe] };
                rgba.extend_from_slice(&[0, 0, 255, alpha]);
            }
        }
        Ok(Arc::new(cfa4_frame::VideoFrame::rgba8(64, 36, rgba)))
    }

    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> cfa4_media::Result<cfa4_frame::AudioBuffer> {
        self.0.audio(start, frames, sample_rate)
    }
}

#[test]
fn gif_alpha_threshold_and_disposal_roundtrip() {
    use image::AnimationDecoder;
    let (p, seq, mut sources) = matte([0.0, 0.0, 1.0, 1.0], 64, 36, None);
    for source in sources.0.values_mut() {
        *source = Arc::new(GifAlphaSource(source.clone()));
    }
    for alpha in [false, true] {
        let dir = Scratch::new(&format!("gif-alpha-{alpha}"));
        let settings = ExportSettings {
            format: Format::Gif,
            path: dir.path("alpha.gif"),
            alpha,
            range: Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(3))),
            ..Default::default()
        };
        let result = export(&p, seq, &settings, &sources, &Progress::default()).unwrap();
        assert_eq!(result.frames, 3);
        let bytes = std::fs::read(&settings.path).unwrap();
        let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).unwrap();
        let frames = decoder.into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 3);
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!(frame.buffer().dimensions(), (64, 36));
            assert_eq!(frame.delay().numer_denom_ms(), (u32::from(gif_delay_cs(FrameRate::FPS_24, i as i64)) * 10, 1));
            for stripe in 0..4 {
                let source_alpha = if i == 2 { 0 } else { [0, 127, 128, 255][if i == 1 { 3 - stripe } else { stripe }] };
                let px = frame.buffer().get_pixel(stripe as u32 * 16 + 8, 18).0;
                let expected_alpha = if alpha && source_alpha < 128 { 0 } else { 255 };
                assert_eq!(px[3], expected_alpha, "alpha={alpha}, frame={i}, stripe={stripe}: {px:?}");
                if expected_alpha != 0 {
                    assert!(px[0] < 15 && px[1] < 15, "blue: {px:?}");
                    if source_alpha == 0 {
                        assert!(px[2] < 15, "flattened transparent pixel: {px:?}");
                    } else if alpha || source_alpha == 255 {
                        assert!(px[2] > 240, "straight blue survives palette quantization: {px:?}");
                    } else {
                        assert!((100..240).contains(&px[2]), "partial alpha flattened over black: {px:?}");
                    }
                }
            }
        }
        if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("GIF transparency") {
            let decoded = std::process::Command::new(ffmpeg)
                .args(["-v", "error", "-i", &settings.path, "-frames:v", "3", "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
                .output()
                .unwrap();
            assert!(decoded.status.success(), "{}", String::from_utf8_lossy(&decoded.stderr));
            assert_eq!(decoded.stdout.len(), 3 * 64 * 36 * 4);
            for (actual, expected) in decoded.stdout.as_chunks::<{ 64 * 36 * 4 }>().0.iter().zip(&frames) {
                for (actual, expected) in actual.as_chunks::<4>().0.iter().zip(expected.buffer().pixels()) {
                    assert_eq!(actual[3], expected.0[3], "ffmpeg alpha, alpha={alpha}");
                    if actual[3] == 255 {
                        assert_eq!(*actual, expected.0, "ffmpeg opaque color, alpha={alpha}");
                    }
                }
            }
        }
    }
}

/// A full grayscale ramp, repeated four times, with one transparent pixel surrounded by
/// opaque black / near-black pixels. Moving the hole also exercises animated frame disposal.
struct GifPaletteSource(cfa4_media::SharedSource);

impl MediaSource for GifPaletteSource {
    fn info(&self) -> &cfa4_media::MediaInfo {
        self.0.info()
    }

    fn video_frame(&self, req: FrameRequest) -> cfa4_media::Result<Arc<cfa4_frame::VideoFrame>> {
        let second = FrameRate::FPS_24.frame_at(req.time) != 0;
        let hole = if second { (17, 17) } else { (16, 16) };
        let mut rgba = Vec::with_capacity(32 * 32 * 4);
        for y in 0..32 {
            for x in 0..32 {
                let shade = ((y * 32 + x) % 256) as u8;
                let shade = if second { 255 - shade } else { shade };
                let px = if (x, y) == hole {
                    [0, 0, 0, 0]
                } else if (x, y) == (hole.0 - 1, hole.1) || (x, y) == (hole.0 + 1, hole.1) {
                    [0, 0, 0, 255]
                } else if (x, y) == (hole.0, hole.1 - 1) || (x, y) == (hole.0, hole.1 + 1) {
                    [1, 2, 3, 255]
                } else {
                    [shade, shade, shade, 255]
                };
                rgba.extend_from_slice(&px);
            }
        }
        Ok(Arc::new(cfa4_frame::VideoFrame::rgba8(32, 32, rgba)))
    }

    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> cfa4_media::Result<cfa4_frame::AudioBuffer> {
        self.0.audio(start, frames, sample_rate)
    }
}

#[test]
fn gif_palette_quantization_preserves_isolated_transparency_and_dark_pixels() {
    use image::AnimationDecoder;
    let (p, seq, mut sources) = matte([0.0, 0.0, 0.0, 1.0], 32, 32, None);
    for source in sources.0.values_mut() {
        *source = Arc::new(GifPaletteSource(source.clone()));
    }
    let dir = Scratch::new("gif-palette-alpha");
    let settings = ExportSettings {
        format: Format::Gif,
        path: dir.path("palette.gif"),
        alpha: true,
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(2))),
        ..Default::default()
    };
    // Count the actual rendered colors after binary-alpha conversion, not just source colors:
    // exceeding GIF's 256-entry palette must survive the render pipeline on both frames.
    let pipe = pipeline::Pipeline::new(p.clone(), seq, &settings, false).unwrap();
    let expected: Vec<Vec<[u8; 4]>> = (0..2)
        .map(|i| {
            let rgba = pipe.frame(i, &sources).0;
            let pixels: Vec<_> = rgba.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| if a < 128 { [0; 4] } else { [r, g, b, 255] }).collect();
            let colors: std::collections::HashSet<_> = pixels.iter().copied().collect();
            assert!(colors.len() >= 257, "frame {i}: only {} post-conversion colors", colors.len());
            assert_eq!(pixels.iter().filter(|p| p[3] == 0).count(), 1, "frame {i}: an isolated transparent pixel");
            assert!(colors.contains(&[0, 0, 0, 255]), "frame {i}: opaque black");
            assert!(colors.contains(&[1, 2, 3, 255]), "frame {i}: opaque near-black");
            pixels
        })
        .collect();
    assert_eq!(export(&p, seq, &settings, &sources, &Progress::default()).unwrap().frames, 2);
    let bytes = std::fs::read(&settings.path).unwrap();
    let frames = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).unwrap().into_frames().collect_frames().unwrap();
    assert_eq!(frames.len(), 2);
    for (i, (frame, expected)) in frames.iter().zip(&expected).enumerate() {
        assert_eq!(frame.buffer().dimensions(), (32, 32));
        for (at, (actual, expected)) in frame.buffer().pixels().zip(expected).enumerate() {
            assert_eq!(actual[3], expected[3], "frame {i}, pixel {at}: alpha must be exact, including opaque dark pixels");
            if expected[3] == 255 {
                // Palette reduction is lossy. For this grayscale ramp, allow at most 16/255
                // error per RGB channel (about 6% of the range), never any loss of opacity.
                for channel in 0..3 {
                    assert!(actual[channel].abs_diff(expected[channel]) <= 16, "frame {i}, pixel {at}: {:?} vs {expected:?}", actual.0);
                }
            }
        }
    }
}

/// `matte_secs` with markers on the sequence.
fn with_markers(p: Arc<Project>, seq: ItemId, marks: &[(i64, &str, &str, cfa4_project::MarkerKind)]) -> Arc<Project> {
    let mut p = Arc::try_unwrap(p).unwrap_or_else(|a| (*a).clone());
    let q = p.sequence_mut(seq).unwrap();
    for (i, (ms, name, comment, kind)) in marks.iter().enumerate() {
        q.markers.push(cfa4_project::Marker {
            shot_ref: None,
            id: cfa4_project::MarkerId(i as u64 + 1),
            start: Tick(ms * (TICKS_PER_SECOND / 1000)),
            duration: Tick::ZERO,
            name: name.to_string(),
            comment: comment.to_string(),
            kind: *kind,
            color: Label::Iris,
        });
    }
    Arc::new(p)
}

#[test]
fn chapter_markers_become_export_chapters() {
    use cfa4_project::MarkerKind::{Chapter as C, Comment};
    let (p, seq, _) = matte_secs([0.0, 0.0, 0.0, 1.0], 64, 36, None, 4);
    let p = with_markers(
        p,
        seq,
        &[
            (3_000, "Third", "", C),
            (500, "", "", Comment),
            (1_500, "", "from comment", C),
            (1_000, "First", "x", C),
            (3_500, "", "", C),
            (4_500, "Outside", "", C),
        ],
    );
    let range = TimeRange::new(Tick(TICKS_PER_SECOND), Tick(3 * TICKS_PER_SECOND));
    let got = export_chapters(&p, seq, &ExportSettings::default(), range);
    let want = [(0, "First"), (5_000_000, "from comment"), (20_000_000, "Third"), (25_000_000, "Chapter 4")];
    let got: Vec<(u64, &str)> = got.iter().map(|c| (c.start_100ns, c.title.as_str())).collect();
    assert_eq!(got, want);
    let off = ExportSettings { chapters: false, ..Default::default() };
    assert!(export_chapters(&p, seq, &off, range).is_empty());
}

#[test]
fn chapters_reach_mp4_m4a_and_hls_init() {
    // `chpl` everywhere, plus the QuickTime chapter track in progressive MP4/MOV and M4A
    use cfa4_project::MarkerKind::Chapter as C;
    let (p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 2);
    let p = with_markers(p, seq, &[(0, "Intro", "", C), (1_000, "Ünnep", "", C)]);
    let want = vec![cfa4_isobmff::Chapter { start_100ns: 0, title: "Intro".into() }, cfa4_isobmff::Chapter { start_100ns: 10_000_000, title: "Ünnep".into() }];
    let dir = Scratch::new("chapters");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(2 * TICKS_PER_SECOND)));
    let chapters_of = |path: &str| cfa4_isobmff::open(std::fs::read(path).unwrap()).unwrap().metadata.chapters;
    // the QuickTime chapter track alone: `chpl` renamed away, so the demuxer reads the track
    let track_chapters_of = |path: &str| {
        let mut b = std::fs::read(path).unwrap();
        let at = b.windows(4).position(|w| w == b"chpl").unwrap();
        b[at..at + 4].copy_from_slice(b"skip");
        let f = cfa4_isobmff::open(b).unwrap();
        assert!(f.tracks.iter().any(|t| t.handler == cfa4_isobmff::FourCc(*b"text") && !t.enabled), "{path}: no disabled text track");
        f.metadata.chapters
    };

    let mp4 = dir.path("c.mp4");
    export(&p, seq, &ExportSettings { format: Format::H264, path: mp4.clone(), range, bitrate_kbps: 300, ..Default::default() }, &m, &Progress::default())
        .unwrap();
    assert_eq!(chapters_of(&mp4), want);
    assert_eq!(track_chapters_of(&mp4), want);
    if let Some(j) = ffprobe_json(&["-show_chapters"], &mp4) {
        let titles: Vec<&str> = j["chapters"].as_array().unwrap().iter().map(|c| c["tags"]["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Intro", "Ünnep"]);
    }
    let off = dir.path("off.mp4");
    export(
        &p,
        seq,
        &ExportSettings { format: Format::H264, path: off.clone(), range, bitrate_kbps: 300, chapters: false, ..Default::default() },
        &m,
        &Progress::default(),
    )
    .unwrap();
    assert!(chapters_of(&off).is_empty());
    assert_eq!(cfa4_isobmff::open(std::fs::read(&off).unwrap()).unwrap().tracks.len(), 2, "no chapter track either");

    let m4a = dir.path("c.m4a");
    export(&p, seq, &ExportSettings { format: Format::Aac, path: m4a.clone(), range, ..Default::default() }, &m, &Progress::default()).unwrap();
    assert_eq!(chapters_of(&m4a), want);
    assert_eq!(track_chapters_of(&m4a), want);

    let hls = dir.path("c.m3u8");
    export(&p, seq, &ExportSettings { format: Format::Hls, path: hls.clone(), range, bitrate_kbps: 300, ..Default::default() }, &m, &Progress::default())
        .unwrap();
    assert_eq!(chapters_of(&hls_files(&hls, 36).init), want);
}

#[test]
fn chapters_reach_webm() {
    use cfa4_project::MarkerKind::Chapter as C;
    let (p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 2);
    let p = with_markers(p, seq, &[(0, "Intro", "", C), (1_000, "Ünnep", "", C)]);
    let dir = Scratch::new("webm-chapters");
    let range = Some(TimeRange::new(Tick::ZERO, Tick(2 * TICKS_PER_SECOND)));
    let path = dir.path("c.webm");
    export(&p, seq, &ExportSettings { format: Format::WebM, path: path.clone(), range, bitrate_kbps: 300, ..Default::default() }, &m, &Progress::default())
        .unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let f = cfa4_matroska::open(&bytes[..]).unwrap();
    assert_eq!(f.chapters.len(), 1, "one edition");
    let got: Vec<(u64, Option<u64>, Option<&str>)> = f.chapters[0].chapters.iter().map(|c| (c.start_ns, c.end_ns, c.title())).collect();
    // each chapter ends where the next starts, the last with the export (2 s)
    assert_eq!(got, [(0, Some(1_000_000_000), Some("Intro")), (1_000_000_000, Some(2_000_000_000), Some("Ünnep"))]);
    if let Some(j) = ffprobe_json(&["-show_chapters"], &path) {
        let titles: Vec<&str> = j["chapters"].as_array().unwrap().iter().map(|c| c["tags"]["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Intro", "Ünnep"]);
    }
    // switched off: no Chapters element
    let off = dir.path("off.webm");
    let s = ExportSettings { format: Format::WebM, path: off.clone(), range, bitrate_kbps: 300, chapters: false, ..Default::default() };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert!(cfa4_matroska::open(&std::fs::read(&off).unwrap()[..]).unwrap().chapters.is_empty());
}

#[test]
fn hls_writes_a_dash_manifest_when_asked() {
    let (p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 3);
    let dir = Scratch::new("hls-dash");
    let path = dir.path("Demo.m3u8");
    let mpd = dash_files(&path);
    assert_eq!(mpd, dir.path("Demo.mpd"));
    let s = ExportSettings { format: Format::Hls, path: path.clone(), bitrate_kbps: 300, ..Default::default() };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert!(!Path::new(&mpd).exists() && !r.extra_files.contains(&mpd), "off by default");

    let s = ExportSettings { dash_manifest: true, ..s };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.extra_files.last(), Some(&mpd));
    let x = std::fs::read_to_string(&mpd).unwrap();
    assert!(x.contains("profiles=\"urn:mpeg:dash:profile:isoff-live:2011\" type=\"static\""), "{x}");
    assert!(x.contains("initialization=\"Demo_36p_init.mp4\" media=\"Demo_36p_$Number%05d$.m4s\""), "{x}");
    assert!(x.contains("initialization=\"Demo_audio_init.mp4\" media=\"Demo_audio_$Number%05d$.m4s\""), "{x}");
    assert!(x.contains("width=\"64\" height=\"36\" frameRate=\"24\"") && x.contains("codecs=\"mp4a.40.2\""), "{x}");
}

#[test]
fn hls_segment_length_fits_the_keyframe_distance() {
    use crate::hls_out::segment_keyint;
    // a distance that divides the segment stays; one that does not (or is longer) becomes the segment
    assert_eq!(segment_keyint(48, 6, 24.0), 48);
    assert_eq!(segment_keyint(24, 6, 24.0), 24);
    assert_eq!(segment_keyint(50, 6, 24.0), 144);
    assert_eq!(segment_keyint(300, 2, 24.0), 48);
    assert_eq!(segment_keyint(0, 2, 24.0), 48);
    // an odd rate: 29.97 fps, 4 s are 120 pictures
    assert_eq!(segment_keyint(60, 4, 30000.0 / 1001.0), 60);
    assert_eq!(segment_keyint(u32::MAX, 30, 1000.0), 30_000);
    // the length is 1 to 30 seconds
    for bad in [0, 31, u32::MAX] {
        let s = ExportSettings { format: Format::Hls, hls_segment_seconds: Some(bad), ..Default::default() };
        assert!(s.validate().is_err(), "{bad}");
    }
    for ok in [1, 6, 30] {
        let s = ExportSettings { format: Format::Hls, hls_segment_seconds: Some(ok), ..Default::default() };
        assert!(s.validate().is_ok(), "{ok}");
    }
}

/// A caption track `name` in `language` with cues (start s, end s, text) on sequence `seq`.
fn add_caption_track(p: &mut Arc<Project>, seq: ItemId, name: &str, language: &str, enabled: bool, cues: &[(f64, f64, &str)]) {
    let p = Arc::make_mut(p);
    let tid = cfa4_project::TrackId(p.alloc_id());
    let mut ct = cfa4_project::CaptionTrack::new(tid, name.into(), cfa4_project::CaptionFormat::Subtitle);
    ct.language = language.into();
    ct.enabled = enabled;
    for (start, end, text) in cues {
        let id = cfa4_project::ClipId(p.alloc_id());
        let tick = |s: f64| cfa4_time::Tick((s * TICKS_PER_SECOND as f64) as i64);
        ct.captions.push(cfa4_project::Caption {
            id,
            start: tick(*start),
            duration: tick(*end - *start),
            text: (*text).into(),
            speaker: None,
            cue_id: None,
            settings: String::new(),
            ext: Default::default(),
        });
    }
    if let Some(q) = p.sequence_mut(seq) {
        q.caption_tracks.push(ct);
    }
}

#[test]
fn hls_writes_alternative_sounds_from_chosen_tracks() {
    let (mut p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 7);
    // a second sound track with the same clip, quieter
    let second = {
        let q = Arc::make_mut(&mut p);
        let id = cfa4_project::TrackId(q.alloc_id());
        let sq = q.sequence_mut(seq).unwrap();
        let mut t = sq.audio_tracks[0].clone();
        t.id = id;
        t.volume_db = -30.0;
        sq.audio_tracks.push(t);
        id
    };
    let dir = Scratch::new("hls-alt-audio");
    let path = dir.path("Demo.m3u8");
    let mut s =
        ExportSettings { format: Format::Hls, path: path.clone(), bitrate_kbps: 300, hls_segment_seconds: Some(3), dash_manifest: true, ..Default::default() };
    s.hls_audio_language = "hu".into();
    s.hls_audio_renditions = vec![crate::HlsAudioRendition { name: "Commentary".into(), language: "en".into(), tracks: vec![second], default: false }];
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();

    let m3u8 = std::fs::read_to_string(&path).unwrap();
    let media: Vec<&str> = m3u8.lines().filter(|l| l.starts_with("#EXT-X-MEDIA:TYPE=AUDIO")).collect();
    assert_eq!(media.len(), 2, "{m3u8}");
    assert!(media[0].contains("NAME=\"Main\"") && media[0].contains("LANGUAGE=\"hu\"") && media[0].contains("DEFAULT=YES"), "{}", media[0]);
    assert!(media[1].contains("NAME=\"Commentary\"") && media[1].contains("LANGUAGE=\"en\"") && media[1].contains("URI=\"Demo_audio_1.m3u8\""), "{}", media[1]);
    let main = extinf(&std::fs::read_to_string(dir.path("Demo_audio.m3u8")).unwrap());
    let alt = extinf(&std::fs::read_to_string(dir.path("Demo_audio_1.m3u8")).unwrap());
    assert_eq!(main, alt, "the sounds are cut at the same times");
    assert_eq!(main.len(), 3, "{main:?}");
    for n in 0..3 {
        assert!(r.extra_files.contains(&dir.path(&format!("Demo_audio_1_{n:05}.m4s"))));
    }
    // the mixes differ: the main one has both tracks, the alternative only the quiet one
    let a = std::fs::read(dir.path("Demo_audio_00000.m4s")).unwrap();
    let b = std::fs::read(dir.path("Demo_audio_1_00000.m4s")).unwrap();
    assert_ne!(a, b);
    let mpd = std::fs::read_to_string(dash_files(&path)).unwrap();
    assert!(mpd.contains("lang=\"en\"") && mpd.contains("value=\"commentary\"") && mpd.contains("value=\"main\""), "{mpd}");

    // an unknown track is refused before anything is written
    s.hls_audio_renditions[0].tracks = vec![cfa4_project::TrackId(987_654)];
    assert!(export(&p, seq, &s, &m, &Progress::default()).is_err());
}

#[test]
fn hls_writes_the_caption_tracks_as_webvtt_renditions() {
    let (mut p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 8);
    add_caption_track(&mut p, seq, "English", "en", true, &[(1.0, 2.0, "Hello"), (2.5, 4.0, "Crossing"), (7.0, 7.5, "Late")]);
    add_caption_track(&mut p, seq, "Magyar", "hu", true, &[(0.5, 1.5, "Szia")]);
    add_caption_track(&mut p, seq, "Hidden", "fr", false, &[(0.5, 1.5, "Salut")]);
    add_caption_track(&mut p, seq, "Empty", "de", true, &[]);
    let dir = Scratch::new("hls-subtitles");
    let path = dir.path("Demo.m3u8");
    let s =
        ExportSettings { format: Format::Hls, path: path.clone(), bitrate_kbps: 300, hls_segment_seconds: Some(3), dash_manifest: true, ..Default::default() };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();

    // two renditions (the hidden and the empty track are left out), the first the default one
    let m3u8 = std::fs::read_to_string(&path).unwrap();
    let media: Vec<&str> = m3u8.lines().filter(|l| l.starts_with("#EXT-X-MEDIA:TYPE=SUBTITLES")).collect();
    assert_eq!(media.len(), 2, "{m3u8}");
    assert!(
        media[0].contains("NAME=\"English\"")
            && media[0].contains("LANGUAGE=\"en\"")
            && media[0].contains("DEFAULT=YES")
            && media[0].contains("URI=\"Demo_sub_0.m3u8\""),
        "{m3u8}"
    );
    assert!(
        media[1].contains("NAME=\"Magyar\"") && media[1].contains("LANGUAGE=\"hu\"") && media[1].contains("DEFAULT=NO") && media[1].contains("AUTOSELECT=YES"),
        "{m3u8}"
    );
    assert!(m3u8.contains(",SUBTITLES=\"subs\"") && m3u8.contains(",wvtt\""), "{m3u8}");
    assert!(!Path::new(&dir.path("Demo_sub_2.m3u8")).exists());

    // the segments follow the picture's: 3 s, 3 s, 2 s; the crossing cue is in the first two
    let video = extinf(&std::fs::read_to_string(hls_files(&path, 36).media).unwrap());
    let subs = extinf(&std::fs::read_to_string(dir.path("Demo_sub_0.m3u8")).unwrap());
    assert_eq!(video, subs);
    assert_eq!(video.len(), 3, "{video:?}");
    let seg = |n: usize| std::fs::read_to_string(dir.path(&format!("Demo_sub_0_{n:05}.vtt"))).unwrap();
    for n in 0..3 {
        assert!(seg(n).starts_with("WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:00:00:00.000\n"), "{}", seg(n));
        assert!(r.extra_files.contains(&dir.path(&format!("Demo_sub_0_{n:05}.vtt"))));
    }
    assert!(seg(0).contains("Hello") && seg(0).contains("Crossing") && !seg(0).contains("Late"));
    assert!(seg(1).contains("Crossing") && !seg(1).contains("Hello") && !seg(1).contains("Late"));
    assert!(seg(2).contains("Late") && !seg(2).contains("Crossing"));

    // DASH: one text AdaptationSet per rendition with a whole file
    let mpd = std::fs::read_to_string(dash_files(&path)).unwrap();
    assert!(mpd.contains("contentType=\"text\" mimeType=\"text/vtt\" lang=\"en\"") && mpd.contains("lang=\"hu\""), "{mpd}");
    assert!(mpd.contains("<BaseURL>Demo_sub_0.vtt</BaseURL>") && mpd.contains("<BaseURL>Demo_sub_1.vtt</BaseURL>"), "{mpd}");
    let whole = cfa4_captions::vtt::parse(&std::fs::read_to_string(dir.path("Demo_sub_0.vtt")).unwrap()).unwrap();
    assert_eq!(whole.cues.len(), 3);

    // ffmpeg reads the media playlist back with the cue times of the export (it ignores the
    // SUBTITLES renditions of a multivariant playlist, so the playlist is opened on its own)
    if let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("export settings") {
        let out = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-allowed_extensions", "ALL", "-i", &dir.path("Demo_sub_0.m3u8"), "-f", "srt", "-"])
            .output()
            .unwrap();
        let srt = String::from_utf8_lossy(&out.stdout);
        if out.status.success() && !srt.trim().is_empty() {
            let parsed = cfa4_captions::parse(srt.as_bytes(), cfa4_captions::Format::Srt).unwrap();
            let times: Vec<(i64, &str)> =
                parsed.cues.iter().map(|c| ((c.start.0 as f64 / TICKS_PER_SECOND as f64 * 10.0).round() as i64, c.text.as_str())).collect();
            for (want, text) in [(10, "Hello"), (25, "Crossing"), (70, "Late")] {
                assert!(times.iter().any(|(t, x)| *t == want && x.contains(text)), "{text} at {want}/10 s in {times:?}");
            }
        } else {
            eprintln!("NOTE: ffmpeg could not read the WebVTT playlist back: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    // switched off: no subtitle files and no group
    let off = dir.path("Off.m3u8");
    let r = export(&p, seq, &ExportSettings { path: off.clone(), hls_subtitles: false, ..s }, &m, &Progress::default()).unwrap();
    assert!(!std::fs::read_to_string(&off).unwrap().contains("SUBTITLES") && !r.extra_files.iter().any(|f| f.contains("_sub_")));
}

#[test]
fn an_hls_ladder_is_validated() {
    let rung = |height, bitrate_kbps| HlsRung { height, bitrate_kbps };
    let with = |ladder: Vec<HlsRung>| ExportSettings { format: Format::Hls, hls_ladder: ladder, ..Default::default() };
    assert!(with(vec![rung(720, 3000), rung(360, 800)]).validate().is_ok());
    assert!(with(vec![rung(720, 3000), rung(720, 800)]).validate().is_err(), "a height twice");
    assert!(with(vec![rung(721, 3000)]).validate().is_err(), "odd height");
    assert!(with(vec![rung(720, 50)]).validate().is_err(), "too little bitrate");
    assert!(with((1..=9).map(|n| rung(100 + 2 * n, 500)).collect()).validate().is_err(), "nine renditions");
    let two_pass = ExportSettings { bitrate_mode: BitrateMode::Vbr2Pass, ..with(vec![rung(720, 3000)]) };
    let e = two_pass.validate().unwrap_err().to_string();
    assert!(e.contains("Two-pass VBR is not available with an HLS ladder yet"), "{e}");
    let mp4 = ExportSettings { format: Format::H264, hls_ladder: vec![rung(720, 3000)], ..Default::default() };
    assert!(mp4.validate().is_err(), "a ladder is HLS only");
    let json = serde_json::to_value(with(vec![rung(720, 3000)])).unwrap();
    assert_eq!(json["hlsLadder"], serde_json::json!([{"height": 720, "bitrateKbps": 3000}]));
}

#[test]
fn an_hls_ladder_exports_every_rendition_at_the_same_key_frames() {
    let (p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 128, 72, Some(-6.0), 5);
    let dir = Scratch::new("hls-ladder");
    let path = dir.path("Demo.m3u8");
    let rung = |height, bitrate_kbps| HlsRung { height, bitrate_kbps };
    // 2 s segments; a rendition taller than the sequence (144) is left out
    let s = ExportSettings {
        format: Format::Hls,
        path: path.clone(),
        hls_segment_seconds: Some(2),
        dash_manifest: true,
        hls_ladder: vec![rung(36, 200), rung(144, 900), rung(72, 400), rung(18, 100)],
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let lengths: Vec<Vec<f64>> =
        [72, 36, 18].iter().map(|h| extinf(&std::fs::read_to_string(hls_files(&path, *h).media).unwrap_or_else(|e| panic!("{h}p: {e}")))).collect();
    assert!(lengths[0].len() >= 3, "{lengths:?}");
    assert_eq!(lengths[0], lengths[1], "{lengths:?}");
    assert_eq!(lengths[0], lengths[2], "{lengths:?}");
    assert!(!Path::new(&hls_files(&path, 144).media).exists(), "no enlarging");
    for h in [72, 36, 18] {
        assert!(r.extra_files.contains(&hls_files(&path, h).init), "{h}p");
    }
    let m3u8 = std::fs::read_to_string(&path).unwrap();
    let streams: Vec<&str> = m3u8.lines().filter(|l| l.starts_with("#EXT-X-STREAM-INF")).collect();
    assert_eq!(streams.len(), 3, "{m3u8}");
    for (line, res) in streams.iter().zip(["RESOLUTION=128x72", "RESOLUTION=64x36", "RESOLUTION=32x18"]) {
        assert!(line.contains(res), "{m3u8}");
    }
    let mpd = std::fs::read_to_string(dash_files(&path)).unwrap();
    assert_eq!(mpd.matches("<Representation id=\"video_").count(), 3, "{mpd}");
    // the renditions are different pictures at different sizes
    let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("export settings") else { return };
    let _ = ffprobe;
    for (h, w) in [(72u32, 128u64), (36, 64), (18, 32)] {
        let Some(v) = ffprobe_json(&["-show_streams"], &hls_files(&path, h).media) else { return };
        assert_eq!((v["streams"][0]["width"].as_u64(), v["streams"][0]["height"].as_u64()), (Some(w), Some(u64::from(h))), "{v}");
    }
}

#[test]
fn hls_cuts_segments_at_the_requested_length() {
    let (p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 8);
    let dir = Scratch::new("hls-segment-seconds");
    let path = dir.path("Demo.m3u8");
    // 2 s segments; the 100-picture distance asked for is cut down to the 48-picture segment
    let s = ExportSettings {
        format: Format::Hls,
        path: path.clone(),
        bitrate_kbps: 300,
        keyframe_distance: Some(100),
        hls_segment_seconds: Some(2),
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let files = hls_files(&path, 36);
    let video = extinf(&std::fs::read_to_string(&files.media).unwrap());
    assert!(video.len() >= 4, "{video:?}");
    for d in &video[..video.len() - 1] {
        assert!((d - 2.0).abs() < 1e-3, "{video:?}");
    }
    assert!(video.last().is_some_and(|d| *d <= 2.0 + 1e-3), "{video:?}");
}

/// The segment durations (seconds) of each `SegmentTimeline` in an MPD, in document order.
fn mpd_timelines(mpd: &str) -> Vec<Vec<f64>> {
    let attr = |tag: &str, name: &str| -> Option<u64> {
        let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        tag[at..].split('"').next()?.parse().ok()
    };
    let mut out = Vec::new();
    for template in mpd.split("<SegmentTemplate").skip(1) {
        let timescale = attr(template, "timescale").unwrap() as f64;
        let mut durations = Vec::new();
        for s in template.split("<S ").skip(1) {
            let s = format!(" {}", s.split("/>").next().unwrap());
            let d = attr(&s, "d").unwrap() as f64 / timescale;
            durations.extend(std::iter::repeat_n(d, 1 + attr(&s, "r").unwrap_or(0) as usize));
        }
        out.push(durations);
    }
    out
}

/// The `#EXTINF` durations of a media playlist.
fn extinf(playlist: &str) -> Vec<f64> {
    playlist.lines().filter_map(|l| l.strip_prefix("#EXTINF:")).map(|l| l.trim_end_matches(',').parse().unwrap()).collect()
}

#[test]
fn dash_manifest_matches_the_hls_playlists() {
    let (p, seq, m) = matte_secs([0.2, 0.5, 0.8, 1.0], 64, 36, Some(-6.0), 13);
    let dir = Scratch::new("hls-dash-match");
    let path = dir.path("Demo.m3u8");
    // a key frame every two seconds: segments are cut at 6 and 12 s
    let s =
        ExportSettings { format: Format::Hls, path: path.clone(), bitrate_kbps: 300, keyframe_distance: Some(48), dash_manifest: true, ..Default::default() };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let files = hls_files(&path, 36);
    let mpd = std::fs::read_to_string(dash_files(&path)).unwrap();
    assert!(mpd.contains("mediaPresentationDuration=\"PT13S\""), "{mpd}");

    // the same segments, of the same lengths, as the HLS media playlists (video first, then sound)
    let timelines = mpd_timelines(&mpd);
    let playlists = [extinf(&std::fs::read_to_string(&files.media).unwrap()), extinf(&std::fs::read_to_string(&files.audio_media).unwrap())];
    assert_eq!(timelines.len(), 2, "{mpd}");
    for (dash, hls) in timelines.iter().zip(&playlists) {
        assert_eq!(dash.len(), hls.len(), "{mpd}");
        for (d, h) in dash.iter().zip(hls) {
            assert!((d - h).abs() < 1e-4, "{d} vs {h}\n{mpd}");
        }
    }
    assert_eq!(timelines[0].len(), 3);
    for n in 0..3 {
        assert!(Path::new(&files.segment(n)).exists() && Path::new(&files.audio_segment(n)).exists());
    }

    // ffprobe opens the manifest: one H.264 and one AAC stream, about 13 seconds. ffmpeg's DASH
    // demuxer needs libxml2; the CI's pinned FFmpeg is built without it (--disable-autodetect),
    // so this part is skipped there even with CFA4_REQUIRE_ORACLES=1: the timelines above are
    // the check that counts, and the local ffprobe (distribution builds have libxml2) adds this one.
    let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("export settings") else { return };
    if !ffprobe_has_demuxer(&ffprobe, "dash") {
        eprintln!("SKIPPED (dash_manifest_matches_the_hls_playlists): this ffprobe has no dash demuxer (built without libxml2)");
        return;
    }
    let Some(v) = ffprobe_json(&["-show_streams", "-show_format"], &dash_files(&path)) else { return };
    let codecs: Vec<&str> = v["streams"].as_array().unwrap().iter().map(|s| s["codec_name"].as_str().unwrap()).collect();
    assert_eq!(codecs, ["h264", "aac"], "{v}");
    assert_eq!(v["format"]["format_name"], "dash", "{v}");
    let secs: f64 = v["format"]["duration"].as_str().unwrap().parse().unwrap();
    assert!((secs - 13.0).abs() < 0.1, "{v}");
}

#[test]
fn mxf_op1a_mixes_eight_channels_when_asked() {
    let (p, seq, _sources) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, None);
    let range = TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND));
    let mut settings = ExportSettings { format: Format::MxfOp1a, ..ExportSettings::default() };
    settings.audio.channels = 8;
    assert_eq!(audio_out::AudioOut::new(p.clone(), seq, &settings, range).unwrap().channels, 8, "XDCAM / D-10 take 8 channels");
    settings.format = Format::H264;
    assert_eq!(audio_out::AudioOut::new(p, seq, &settings, range).unwrap().channels, 6, "other formats keep the 5.1 cap");
}

/// A binaural export (B-05): two ears whatever `channels` says, different from the speaker mix,
/// the same every time, and the same in one piece or in blocks (the monitor keeps its history).
#[test]
fn binaural_audio_is_two_ears_deterministic_and_block_independent() {
    let (p, seq, mut sources) = matte([0.0, 0.0, 0.0, 1.0], 64, 36, Some(-6.0));
    for source in sources.0.values_mut() {
        *source = Arc::new(CrestSource(source.clone(), Arc::new(std::sync::atomic::AtomicUsize::new(0))));
    }
    let range = TimeRange::new(Tick::ZERO, Tick(TICKS_PER_SECOND));
    let mut settings = ExportSettings::default();
    settings.audio.channels = 6;
    let plain = audio_out::AudioOut::new(p.clone(), seq, &settings, range).unwrap().rest(&sources).unwrap();
    assert_eq!(plain.len(), 6);
    settings.audio.binaural = Some(BinauralOut::default());
    let whole = audio_out::AudioOut::new(p.clone(), seq, &settings, range).unwrap().rest(&sources).unwrap();
    assert_eq!(whole.len(), 2, "two ears");
    assert_eq!(whole[0].len(), 48_000);
    assert!(whole[0].iter().any(|x| x.abs() > 1e-4) && whole[1].iter().any(|x| x.abs() > 1e-4), "both ears hear it");
    let again = audio_out::AudioOut::new(p.clone(), seq, &settings, range).unwrap().rest(&sources).unwrap();
    assert_eq!(whole, again, "the same settings, the same sound");
    let mut blocks = audio_out::AudioOut::new(p, seq, &settings, range).unwrap();
    let mut joined: Vec<Vec<f32>> = vec![Vec::new(), Vec::new()];
    for step in [10_000_i64, 25_000, 48_000] {
        for (j, c) in joined.iter_mut().zip(blocks.pull(step, &sources).unwrap()) {
            j.extend(c);
        }
    }
    assert_eq!(whole, joined, "blocks give the same file as one piece");
}
