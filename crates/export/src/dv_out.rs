//! DV export (DV-5b): DV / DVCAM or DVCPRO 25 frames by `cfa4-dv`'s encoder in a QuickTime
//! movie (`dvc ` at 525 lines, `dvcp` at 625 lines, `dvpp` for DVCPRO 25) with the sound as a
//! PCM track. The frames carry silent DV audio blocks, as camcorder-free DV in QuickTime does.
//!
//! A path ending in `.dv` or `.dif` writes a raw DIF stream instead: the sound (two channels of
//! 16-bit PCM at 48 kHz, what [`normalize`] asks the mixer for) goes into the audio blocks of
//! the frames themselves, as a camcorder records it.
//!
//! DV fixes the picture: 720 × 480 at 29.97 frames/s (4:1:1) or 720 × 576 at 25 frames/s
//! (4:2:0, or 4:1:1 for DVCPRO 25), 4:3 or 16:9 (from [`ExportSettings::pixel_aspect`]).

use std::collections::VecDeque;
use std::io::Write;

use cfa4_dv::{Aspect, Encoder, EncoderConfig, EncoderInput, Format as DvFormat, System};
use cfa4_isobmff::{FourCc, SampleEntry};
use cfa4_time::FrameRate;

use crate::{AudioCodec, EncodedPacket, EncoderFrame, ExportError, ExportSettings, Format, Out, Result, SampleFormat, VideoEncoder};

/// The DV flavour named by [`ExportSettings::dv_profile`]: `dvcpro` is DVCPRO 25, anything else
/// DV / DVCAM.
pub fn dv_profile(name: &str) -> DvFormat {
    match name.to_ascii_lowercase().replace([' ', '-', '_'], "").as_str() {
        "dvcpro" | "dvcpro25" => DvFormat::Dvcpro25,
        _ => DvFormat::Dv25,
    }
}

/// The DV system of a picture size and rate, or why it can't be DV.
pub(crate) fn dv_system(w: u32, h: u32, rate: FrameRate) -> Result<System> {
    match (w, h, rate.num, rate.den) {
        (720, 480, 30000, 1001) => Ok(System::Lines525),
        (720, 576, 25, 1) => Ok(System::Lines625),
        _ => Err(ExportError::Unsupported(format!("DV pictures are 720x480 at 29.97 fps or 720x576 at 25 fps, not {w}x{h} at {} fps", rate.label()))),
    }
}

/// Whether an export writes a raw DIF stream (a DV export to a `.dv` or `.dif` path).
pub(crate) fn raw_dv(s: &ExportSettings) -> bool {
    s.format == Format::Dv
        && std::path::Path::new(&s.path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dv") || e.eq_ignore_ascii_case("dif"))
}

/// The settings of a raw DV export: its frames carry two channels of 16-bit PCM at 48 kHz.
pub(crate) fn normalize(s: &ExportSettings) -> ExportSettings {
    let mut s = s.clone();
    s.audio.sample_rate = Some(48_000);
    s.audio.channels = 2;
    s.audio.codec = AudioCodec::Pcm;
    s.audio.set_sample_format(SampleFormat::Int16);
    s
}

/// The writer of a raw DIF stream: holds each encoded frame until the mixer delivered the sound it
/// carries, then fills in its audio blocks.
pub(crate) struct DvRawMux {
    out: Out,
    system: System,
    config: EncoderConfig,
    frames: VecDeque<Vec<u8>>,
    audio: [VecDeque<i16>; 2],
    sound: bool,
    index: u64,
    /// Time code of the first frame (frames at the DV rate) and whether it drops frames.
    timecode: (i64, bool),
    rate: FrameRate,
}

impl DvRawMux {
    pub(crate) fn new(s: &ExportSettings, w: u32, h: u32, rate: FrameRate, sound: bool, timecode: (i64, bool)) -> Result<Self> {
        let system = dv_system(w, h, rate)?;
        let config = EncoderConfig { system, format: dv_profile(&s.dv_profile), aspect: Aspect::Ratio4x3 };
        let (frames, audio) = (VecDeque::new(), [VecDeque::new(), VecDeque::new()]);
        let timecode = (timecode.0, timecode.1 && rate.supports_drop_frame());
        Ok(Self { out: Out::create(s)?, system, config, frames, audio, sound, index: 0, timecode, rate })
    }

    /// The time code of the next frame to write (wrapping at 24 hours).
    fn timecode(&self) -> cfa4_dv::Timecode {
        let day = cfa4_time::fields_to_frames(24, 0, 0, 0, self.rate, self.timecode.1);
        let n = (self.timecode.0 + self.index as i64).rem_euclid(day.max(1));
        let (_, h, m, s, f) = cfa4_time::frames_to_fields(n, self.rate, self.timecode.1);
        let b = |v: i64| v.clamp(0, 99) as u8;
        cfa4_dv::Timecode { hours: b(h), minutes: b(m), seconds: b(s), frames: b(f), drop_frame: self.timecode.1 }
    }

    pub(crate) fn write_video(&mut self, packets: Vec<EncodedPacket>) -> Result<()> {
        self.frames.extend(packets.into_iter().map(|p| p.data));
        self.drain(false)
    }

    /// Planar samples in -1..1 (a single channel goes to both).
    pub(crate) fn write_audio(&mut self, planar: &[Vec<f32>]) -> Result<()> {
        let to_i16 = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        for (c, q) in self.audio.iter_mut().enumerate() {
            if let Some(ch) = planar.get(c).or_else(|| planar.first()) {
                q.extend(ch.iter().map(|&v| to_i16(v)));
            }
        }
        self.drain(false)
    }

    /// Write every frame whose sound has arrived (all of them at the end, padding with silence).
    fn drain(&mut self, last: bool) -> Result<()> {
        while !self.frames.is_empty() {
            let n = self.config.audio_samples(self.index);
            if self.sound && !last && self.audio.iter().any(|q| q.len() < n) {
                break;
            }
            let tc = self.timecode();
            let Some(mut frame) = self.frames.pop_front() else { break };
            if self.sound {
                let take = |q: &mut VecDeque<i16>| q.drain(..n.min(q.len())).collect::<Vec<_>>();
                let (l, r) = (take(&mut self.audio[0]), take(&mut self.audio[1]));
                cfa4_dv::put_audio(&mut frame, self.system, n, [&l, &r]);
            }
            cfa4_dv::put_timecode(&mut frame, self.system, tc);
            self.out.write_all(&frame).map_err(|e| ExportError::Io(e.to_string()))?;
            self.index += 1;
        }
        Ok(())
    }

    /// Write the frames still held; returns the file size.
    pub(crate) fn finish(mut self, s: &ExportSettings) -> Result<u64> {
        self.drain(true)?;
        self.out.finish(s)
    }
}

struct DvEncoder {
    enc: Encoder,
    fourcc: FourCc,
    w: u32,
    h: u32,
    rate: FrameRate,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

pub(crate) fn dv_factory(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
    (format == Format::Dv).then(|| {
        let system = dv_system(w, h, rate)?;
        let aspect = match crate::mpeg2_aspect(w, h, s.pixel_aspect) {
            cfa4_mpeg2v::encode::AspectRatio::Dar16x9 => Aspect::Ratio16x9,
            _ => Aspect::Ratio4x3,
        };
        let format = dv_profile(&s.dv_profile);
        let enc = Encoder::new(EncoderConfig { system, format, aspect }).map_err(|e| ExportError::Encode(e.to_string()))?;
        let fourcc = FourCc(match (format, system) {
            (DvFormat::Dvcpro25, _) => *b"dvpp",
            (_, System::Lines525) => *b"dvc ",
            (_, System::Lines625) => *b"dvcp",
        });
        Ok(Box::new(DvEncoder { enc, fourcc, w, h, rate, y: Vec::new(), u: Vec::new(), v: Vec::new() }) as Box<dyn VideoEncoder>)
    })
}

impl VideoEncoder for DvEncoder {
    fn sample_entry(&self) -> SampleEntry {
        SampleEntry::dv(self.fourcc, self.w as u16, self.h as u16)
    }
    fn timescale(&self) -> u32 {
        self.rate.num as u32
    }
    fn encode(&mut self, f: &EncoderFrame<'_>) -> Result<Vec<EncodedPacket>> {
        let (w, h) = (f.width as usize, f.height as usize);
        let cw = w.div_ceil(2);
        self.y.resize(w * h, 0);
        self.u.resize(cw * h, 128);
        self.v.resize(cw * h, 128);
        crate::rgba_to_yuv422_601(f.rgba, w, h, 0, &mut self.y, &mut self.u, &mut self.v);
        let chroma = self.enc.config().chroma();
        let (cb, cr) = match chroma {
            cfa4_dv::ChromaFormat::Yuv411 => (halve_columns(&self.u, cw, h), halve_columns(&self.v, cw, h)),
            _ => (halve_rows(&self.u, cw, h), halve_rows(&self.v, cw, h)),
        };
        let input = EncoderInput { y: &self.y, cb: &cb, cr: &cr, audio: None, timecode: None };
        let data = self.enc.encode(&input).map_err(|e| ExportError::Encode(e.to_string()))?;
        Ok(vec![EncodedPacket { data, key: true, duration: self.rate.den as u32, composition_offset: 0 }])
    }
    fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
        Ok(Vec::new())
    }
}

/// 4:2:2 → 4:1:1: the mean of each pair of chroma samples (co-sited with the even one).
fn halve_columns(p: &[u8], w: usize, h: usize) -> Vec<u8> {
    let half = w / 2;
    let mut out = Vec::with_capacity(half * h);
    for row in p.chunks_exact(w.max(1)).take(h) {
        out.extend(row.chunks_exact(2).map(|c| (u16::from(c[0]) + u16::from(c[1])).div_ceil(2) as u8));
    }
    out
}

/// 4:2:2 → 4:2:0: the mean of each pair of chroma lines.
fn halve_rows(p: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * (h / 2));
    for pair in p.chunks_exact(w * 2).take(h / 2) {
        let (a, b) = pair.split_at(w);
        out.extend(a.iter().zip(b).map(|(&x, &y)| (u16::from(x) + u16::from(y)).div_ceil(2) as u8));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_profiles() {
        assert_eq!(dv_system(720, 480, FrameRate::new(30000, 1001)).ok(), Some(System::Lines525));
        assert_eq!(dv_system(720, 576, FrameRate::new(25, 1)).ok(), Some(System::Lines625));
        assert!(dv_system(1920, 1080, FrameRate::new(25, 1)).is_err());
        assert!(dv_system(720, 576, FrameRate::new(30000, 1001)).is_err());
        assert_eq!(dv_profile("DVCPRO"), DvFormat::Dvcpro25);
        assert_eq!(dv_profile(""), DvFormat::Dv25);
        assert_eq!(halve_columns(&[10, 20, 30, 41], 4, 1), [15, 36]);
        assert_eq!(halve_rows(&[10, 20, 30, 41], 2, 2), [20, 31]);
    }

    /// A sequence exported as DV: QuickTime DV at the DV size and rate, the picture and the PCM
    /// sound read back by CFA4 and (when present) ffprobe.
    #[test]
    fn exports_quicktime_dv() {
        use crate::{AudioCodec, AudioSettings, Progress, export};
        use cfa4_media::FrameRequest;
        use cfa4_time::{TICKS_PER_SECOND, Tick};
        for (profile, size, rate, pal, wide) in [
            ("dv", (720, 576), FrameRate::new(25, 1), true, true),
            ("dv", (720, 480), FrameRate::new(30000, 1001), false, false),
            ("dvcpro", (720, 576), FrameRate::new(25, 1), true, false),
        ] {
            let (p, seq, m) = crate::tests::project();
            let dir = std::env::temp_dir().join(format!("fc-export-dv-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("{profile}-{}.mov", size.1)).to_string_lossy().to_string();
            let s = ExportSettings {
                format: Format::Dv,
                path: path.clone(),
                dv_profile: profile.into(),
                frame_size: Some(size),
                frame_rate: Some(rate),
                pixel_aspect: Some(if wide { (64, 45) } else { (16, 15) }),
                audio: AudioSettings { codec: AudioCodec::Pcm, sample_rate: Some(48_000), channels: 2, bits: 16, ..Default::default() },
                ..Default::default()
            };
            export(&p, seq, &s, &m, &Progress::default()).unwrap();
            let bytes: std::sync::Arc<[u8]> = std::fs::read(&path).unwrap().into();
            let src = cfa4_codecs::open_bytes("out.mov", bytes).unwrap();
            let info = src.info();
            let v = info.video.clone().unwrap();
            assert_eq!((v.width, v.height, v.frame_rate), (size.0, size.1, rate), "{path}");
            assert!(v.codec.contains("DV"), "{path}: {}", v.codec);
            let f = src.video_frame(FrameRequest::full(Tick(TICKS_PER_SECOND / 2))).unwrap().to_rgba8();
            let mid = ((size.1 as usize / 2) * size.0 as usize + size.0 as usize / 2) * 4;
            assert!(f[mid] > 220 && f[mid + 1] < 40 && f[mid + 2] < 40, "{path}: red matte reads {:?}", &f[mid..mid + 4]);
            let a = src.audio(0, 24_000, 48_000).unwrap();
            assert!((a.peaks()[0] - 0.5).abs() < 0.05, "{path}: tone at -6 dB");
            if let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("export dv") {
                let out = std::process::Command::new(ffprobe)
                    .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name,pix_fmt,sample_aspect_ratio", "-of", "csv=p=0", &path])
                    .output()
                    .unwrap();
                let txt = String::from_utf8_lossy(&out.stdout).into_owned();
                let pix = if pal && profile == "dv" { "yuv420p" } else { "yuv411p" };
                assert!(txt.starts_with("dvvideo") && txt.contains(pix), "{path}: ffprobe says {txt}");
                let sar = match (wide, pal) {
                    (true, _) => "64:45",
                    (false, true) => "16:15",
                    (false, false) => "8:9",
                };
                assert!(txt.contains(sar), "{path}: ffprobe says {txt}");
            }
        }
    }
    /// A sequence exported as a raw DIF stream: the frames carry the sound, read back by CFA4 and
    /// (when present) ffprobe.
    #[test]
    fn exports_raw_dv() {
        use crate::{AudioSettings, Progress, export};
        use cfa4_media::FrameRequest;
        use cfa4_time::{TICKS_PER_SECOND, Tick};
        for (size, rate) in [((720, 576), FrameRate::new(25, 1)), ((720, 480), FrameRate::new(30000, 1001))] {
            let (p, seq, m) = crate::tests::project();
            let dir = std::env::temp_dir().join(format!("fc-export-dvraw-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("raw-{}.dv", size.1)).to_string_lossy().to_string();
            // the sound settings are overridden: raw DV is 48 kHz 16-bit stereo
            let s = ExportSettings {
                format: Format::Dv,
                path: path.clone(),
                frame_size: Some(size),
                frame_rate: Some(rate),
                audio: AudioSettings { sample_rate: Some(44_100), channels: 1, ..Default::default() },
                ..Default::default()
            };
            export(&p, seq, &s, &m, &Progress::default()).unwrap();
            let bytes: std::sync::Arc<[u8]> = std::fs::read(&path).unwrap().into();
            let frame_size = if size.1 == 576 { 144_000 } else { 120_000 };
            assert_eq!(bytes.len() % frame_size, 0, "{path}");
            let src = cfa4_codecs::open_bytes("out.dv", bytes).unwrap();
            let info = src.info();
            let v = info.video.clone().unwrap();
            assert_eq!((v.width, v.height, v.frame_rate), (size.0, size.1, rate), "{path}");
            let a = info.audio().cloned().unwrap();
            assert_eq!((a.sample_rate, a.channels), (48_000, 2), "{path}");
            assert_eq!(info.start_timecode, Some(0), "{path}: time code of the first frame");
            let f = src.video_frame(FrameRequest::full(Tick(TICKS_PER_SECOND / 2))).unwrap().to_rgba8();
            let mid = ((size.1 as usize / 2) * size.0 as usize + size.0 as usize / 2) * 4;
            assert!(f[mid] > 220 && f[mid + 1] < 40 && f[mid + 2] < 40, "{path}: red matte reads {:?}", &f[mid..mid + 4]);
            let a = src.audio(0, 24_000, 48_000).unwrap();
            assert!((a.peaks()[0] - 0.5).abs() < 0.05 && (a.peaks()[1] - 0.5).abs() < 0.05, "{path}: tone at -6 dB on both channels");
            if let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("export raw dv") {
                let out = std::process::Command::new(ffprobe)
                    .args(["-v", "error", "-show_entries", "stream=codec_name,sample_rate,channels", "-of", "csv=p=0", &path])
                    .output()
                    .unwrap();
                let txt = String::from_utf8_lossy(&out.stdout).into_owned();
                assert!(txt.contains("dvvideo") && txt.contains("pcm_s16le,48000,2"), "{path}: ffprobe says {txt}");
            }
        }
    }
}
