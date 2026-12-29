//! Dithering of 8-bit exports (CFA4-PROFESSIONAL-COLOR-SUITE-001 C5).

use super::*;
use cfa4_media::{FrameRequest, MediaSource};
use cfa4_render::image::Image;

const W: usize = 320;
const H: usize = 180;

/// A dark horizontal ramp, 8 sRGB code values wide: with plain rounding, bands of about 40 pixels.
struct DarkRamp(cfa4_media::SharedSource);

impl MediaSource for DarkRamp {
    fn info(&self) -> &cfa4_media::MediaInfo {
        self.0.info()
    }
    fn video_frame(&self, _: FrameRequest) -> cfa4_media::Result<Arc<cfa4_frame::VideoFrame>> {
        let row: Vec<f32> = (0..W)
            .flat_map(|x| {
                let v = cfa4_color::srgb_to_linear((16.0 + 8.0 * x as f32 / (W - 1) as f32) / 255.0);
                [v, v, v, 1.0]
            })
            .collect();
        Ok(Arc::new(cfa4_frame::VideoFrame::rgba_f32(W as u32, H as u32, row.repeat(H))))
    }
    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> cfa4_media::Result<cfa4_frame::AudioBuffer> {
        self.0.audio(start, frames, sample_rate)
    }
}

fn ramp_project() -> (Arc<Project>, ItemId, cfa4_render::SourceMap) {
    let (p, seq, mut m) = crate::tests::project();
    let item = p.sequence(seq).unwrap().video_tracks[0].items[0].item;
    let src = m.0.get(&item).unwrap().clone();
    m.0.insert(item, Arc::new(DarkRamp(src)));
    (p, seq, m)
}

/// The longest run of one green code along any of the first eight rows.
fn longest_band(rgba: &[u8], w: usize) -> usize {
    rgba.chunks_exact(w * 4)
        .take(8)
        .map(|row| {
            let g: Vec<u8> = row.chunks_exact(4).map(|p| p[1]).collect();
            g.chunk_by(|a, b| a == b).map(<[u8]>::len).max().unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

fn frame(settings: &ExportSettings) -> (Vec<u8>, usize) {
    let (p, seq, m) = ramp_project();
    let pipe = pipeline::Pipeline::new(p, seq, settings, false).unwrap();
    let w = pipe.w as usize;
    (pipe.frame(0, &m).0, w)
}

#[test]
fn dithering_breaks_up_the_bands_of_a_dark_ramp() {
    let off = ExportSettings { format: Format::PngSequence, ..Default::default() };
    assert!(!off.dither, "off by default");
    let on = ExportSettings { dither: true, ..off.clone() };
    let (plain, w) = frame(&off);
    let (dithered, _) = frame(&on);
    assert!(longest_band(&plain, w) >= 20, "{}", longest_band(&plain, w));
    assert!(longest_band(&dithered, w) <= longest_band(&plain, w) / 2, "{} vs {}", longest_band(&dithered, w), longest_band(&plain, w));
    // never more than one code from the plain rounding, grey stays grey, alpha untouched
    for (a, b) in plain.chunks_exact(4).zip(dithered.chunks_exact(4)) {
        assert!(a[0].abs_diff(b[0]) <= 1, "{a:?} {b:?}");
        assert!(b[0] == b[1] && b[1] == b[2] && a[3] == b[3], "{a:?} {b:?}");
    }
    // the same bytes on every run
    assert_eq!(dithered, frame(&on).0);
}

/// Every exact 8-bit value (so black, white and an untouched 8-bit source) comes through
/// unchanged, at every position of the pattern, straight or over black.
#[test]
fn exact_codes_are_not_dithered() {
    for code in 0..=255u8 {
        let v = cfa4_color::srgb_to_linear(f32::from(code) / 255.0);
        for a in [1.0f32, 0.5, 0.0] {
            let mut img = Image::new(8, 8);
            img.px.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[v * a, v * a, v * a, a]));
            let straight = pipeline::dithered_rgba8(&img, true);
            let expect = if a > 0.0 { [code, code, code, (a * 255.0 + 0.5) as u8] } else { [0; 4] };
            assert!(straight.chunks_exact(4).all(|p| p == expect), "code {code} alpha {a}: {:?}", &straight[..4]);
        }
        let mut img = Image::new(8, 8);
        img.px.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[v, v, v, 1.0]));
        assert!(pipeline::dithered_rgba8(&img, false).chunks_exact(4).all(|p| p == [code, code, code, 255]), "code {code}");
    }
}

#[test]
fn only_8_bit_coders_are_dithered() {
    let s = |format| ExportSettings { format, ..Default::default() };
    for f in [Format::H264, Format::Hevc, Format::Av1, Format::WebM, Format::Hls, Format::Mjpeg, Format::Mpeg2, Format::PngSequence, Format::Gif] {
        assert!(s(f).codes_8_bit(), "{f:?}");
    }
    for f in [Format::ProRes, Format::Apv, Format::Cineform, Format::Vvc, Format::DpxSequence, Format::ExrSequence, Format::Dcp, Format::Imf] {
        assert!(!s(f).codes_8_bit(), "{f:?}");
    }
    for (profile, eight) in [("lb", true), ("sq", true), ("hq", true), ("hqx", false), ("hd1235", false), ("hd1238", true), ("hd1250", false)] {
        assert_eq!(ExportSettings { dnx_profile: profile.into(), ..s(Format::DnxHr) }.codes_8_bit(), eight, "{profile}");
    }
    for (codec, eight) in [(MxfVideoCodec::H264, true), (MxfVideoCodec::Uyvy, true), (MxfVideoCodec::V210, false), (MxfVideoCodec::ProRes, false)] {
        assert_eq!(ExportSettings { mxf_video_codec: codec, ..s(Format::MxfOp1a) }.codes_8_bit(), eight, "{codec:?}");
    }
}

/// Whole exports: the switch changes an 8-bit file, two runs give the same bytes, a 10-bit file
/// is the same with and without it, and an 8-bit DNx export takes the dithered picture although
/// DNxHR normally gets floats.
#[test]
fn exports_with_dithering() {
    let (p, seq, m) = ramp_project();
    let dir = std::env::temp_dir().join(format!("fc-dither-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |name: &str, mut s: ExportSettings| {
        s.path = dir.join(name).to_string_lossy().into_owned();
        s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(2)));
        s.include_audio = false;
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        // image sequences are numbered; video is one file
        let path = if s.format.is_image_sequence() { pcm::image_sequence_path(&s.path, 0, 2) } else { s.path.clone() };
        let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();
        let src = cfa4_codecs::open_bytes(&path, bytes).unwrap();
        src.video_frame(FrameRequest::full(Tick::ZERO)).unwrap().to_rgba8()
    };
    let cases = [
        ("png", "png", ExportSettings { format: Format::PngSequence, ..Default::default() }, true),
        ("h264", "mp4", ExportSettings { format: Format::H264, bitrate_mode: BitrateMode::Crf, crf: 0.0, ..Default::default() }, true),
        ("dnxhq", "mov", ExportSettings { format: Format::DnxHr, ..Default::default() }, true),
        ("dnxhqx", "mov", ExportSettings { format: Format::DnxHr, dnx_profile: "hqx".into(), ..Default::default() }, false),
        ("prores", "mov", ExportSettings { format: Format::ProRes, ..Default::default() }, false),
    ];
    for (name, ext, s, changes) in cases {
        let off = run(&format!("{name}-off.{ext}"), s.clone());
        let on = run(&format!("{name}-on.{ext}"), ExportSettings { dither: true, ..s.clone() });
        let again = run(&format!("{name}-again.{ext}"), ExportSettings { dither: true, ..s });
        assert_eq!(on, again, "{name}: two runs");
        assert_eq!(on != off, changes, "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
