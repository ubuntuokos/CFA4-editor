//! DV export (DV-5b): DV / DVCAM or DVCPRO 25 frames by `cfa4-dv`'s encoder in a QuickTime
//! movie (`dvc ` at 525 lines, `dvcp` at 625 lines, `dvpp` for DVCPRO 25) with the sound as a
//! PCM track. The frames carry silent DV audio blocks, as camcorder-free DV in QuickTime does.
//! DV-5f adds DVCPRO 50 (`dv5n` / `dv5p`, 720 × 480 / 720 × 576) and DVCPRO HD (`dvh6` 1280 ×
//! 1080 at 29.97, `dvh5` 1440 × 1080 at 25, `dvhp` / `dvhq` 960 × 720 at 59.94 / 50, always
//! 16:9), the same way.
//!
//! A path ending in `.dv` or `.dif` writes a raw DIF stream instead: the sound (two channels of
//! 16-bit PCM at 48 kHz, four for DVCPRO 50 and DVCPRO HD 1080i, what [`normalize`] asks the
//! mixer for) goes into the audio blocks of the frames themselves, as a camcorder records it.
//! DVCPRO HD 720p has no sound in its raw frames (QuickTime only), and `.avi` is for DV and
//! DVCPRO 25.
//!
//! A path ending in `.avi` writes an AVI (AVI-W2, `cfa4_avi::Writer`): type 2 by default (a video
//! stream of DIF frames, `dvsd` or `dv25`, and the sound as a PCM stream, one chunk of exactly the
//! frame's DV audio samples after each frame), or type 1 with [`ExportSettings::dv_avi_type`] = 1
//! (one `iavs` stream of whole DIF frames with the sound in their audio blocks, a `DVINFO`
//! `strf`).
//!
//! DV fixes the picture: 720 × 480 at 29.97 frames/s (4:1:1) or 720 × 576 at 25 frames/s
//! (4:2:0, or 4:1:1 for DVCPRO 25), 4:3 or 16:9 (from [`ExportSettings::pixel_aspect`]).

use std::collections::VecDeque;
use std::io::Write;

use cfa4_dv::{Aspect, Encoder, EncoderConfig, EncoderInput, Format as DvFormat, HdLayout, System};
use cfa4_isobmff::{FourCc, SampleEntry};
use cfa4_time::FrameRate;

use crate::{AudioCodec, EncodedPacket, EncoderFrame, ExportError, ExportSettings, Format, Out, Result, SampleFormat, VideoEncoder};

/// The DV flavour named by [`ExportSettings::dv_profile`]: `dvcpro` is DVCPRO 25, `dvcpro50`
/// DVCPRO 50, `dvcprohd` DVCPRO HD, anything else DV / DVCAM.
pub fn dv_profile(name: &str) -> DvFormat {
    match name.to_ascii_lowercase().replace([' ', '-', '_'], "").as_str() {
        "dvcpro" | "dvcpro25" => DvFormat::Dvcpro25,
        "dvcpro50" | "dv50" => DvFormat::Dvcpro50,
        "dvcprohd" | "dvcpro100" | "dvhd" => DvFormat::DvcproHd,
        _ => DvFormat::Dv25,
    }
}

/// The DV system and the DVCPRO HD layout of a picture size and rate for `format`, or why it can't
/// be DV: DVCPRO HD is 1280 × 1080 at 29.97 fps, 1440 × 1080 at 25 fps (both interlaced), or
/// 960 × 720 at 59.94 / 50 fps; every other flavour is the SD picture ([`dv_system`]).
pub(crate) fn dv_geometry(format: DvFormat, w: u32, h: u32, rate: FrameRate) -> Result<(System, HdLayout)> {
    if format != DvFormat::DvcproHd {
        return Ok((dv_system(w, h, rate)?, HdLayout::default()));
    }
    match (w, h, rate.num, rate.den) {
        (1280, 1080, 30000, 1001) => Ok((System::Lines525, HdLayout::Interlaced1080)),
        (1440, 1080, 25, 1) => Ok((System::Lines625, HdLayout::Interlaced1080)),
        (960, 720, 60000, 1001) => Ok((System::Lines525, HdLayout::Progressive720)),
        (960, 720, 50, 1) => Ok((System::Lines625, HdLayout::Progressive720)),
        _ => Err(ExportError::Unsupported(format!(
            "DVCPRO HD pictures are 1280x1080 at 29.97 fps, 1440x1080 at 25 fps, or 960x720 at 59.94 or 50 fps, not {w}x{h} at {} fps",
            rate.label()
        ))),
    }
}

/// Channel pairs the sound of a raw DV frame holds: DVCPRO 50 and DVCPRO HD 1080i carry two (four
/// channels, as far as ffmpeg reads them), the others one.
fn audio_pairs(config: &EncoderConfig) -> usize {
    if config.has_audio() && config.format != DvFormat::Dv25 && config.format != DvFormat::Dvcpro25 { 2 } else { 1 }
}

/// The DV system of a picture size and rate, or why it can't be DV.
pub(crate) fn dv_system(w: u32, h: u32, rate: FrameRate) -> Result<System> {
    match (w, h, rate.num, rate.den) {
        (720, 480, 30000, 1001) => Ok(System::Lines525),
        (720, 576, 25, 1) => Ok(System::Lines625),
        _ => Err(ExportError::Unsupported(format!("DV pictures are 720x480 at 29.97 fps or 720x576 at 25 fps, not {w}x{h} at {} fps", rate.label()))),
    }
}

/// How a DV export holds its DIF frames, when it is not a QuickTime movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Container {
    /// A raw DIF stream (`.dv`, `.dif`), the sound in the frames.
    Raw,
    /// AVI type 2: a video stream of DIF frames and a PCM stream.
    AviType2,
    /// AVI type 1: one `iavs` stream of DIF frames, the sound in the frames.
    AviType1,
}

/// The frame-stream container of a DV export, by its path (`.dv`, `.dif` or `.avi`) and
/// [`ExportSettings::dv_avi_type`]; `None` for the QuickTime movie.
pub(crate) fn container(s: &ExportSettings) -> Option<Container> {
    if s.format != Format::Dv {
        return None;
    }
    let ext = std::path::Path::new(&s.path).extension().and_then(|e| e.to_str())?.to_ascii_lowercase();
    match ext.as_str() {
        "dv" | "dif" => Some(Container::Raw),
        "avi" if s.dv_avi_type == 1 => Some(Container::AviType1),
        "avi" => Some(Container::AviType2),
        _ => None,
    }
}

/// Whether an export writes DIF frames itself (a DV export to a `.dv`, `.dif` or `.avi` path)
/// rather than handing them to the QuickTime muxer.
pub(crate) fn raw_dv(s: &ExportSettings) -> bool {
    container(s).is_some()
}

/// The settings of a raw DV export: its frames carry two channels of 16-bit PCM at 48 kHz (four
/// for DVCPRO 50 and DVCPRO HD).
pub(crate) fn normalize(s: &ExportSettings) -> ExportSettings {
    let mut s = s.clone();
    s.audio.sample_rate = Some(48_000);
    s.audio.channels = if matches!(dv_profile(&s.dv_profile), DvFormat::Dvcpro50 | DvFormat::DvcproHd) { 4 } else { 2 };
    s.audio.codec = AudioCodec::Pcm;
    s.audio.set_sample_format(SampleFormat::Int16);
    s
}

/// The writer of a raw DIF stream: holds each encoded frame until the mixer delivered the sound it
/// carries, then fills in its audio blocks.
pub(crate) struct DvRawMux {
    /// The sink until the first frame; an AVI writer takes it then (its `DVINFO` needs a frame).
    out: Option<Out>,
    avi: Option<cfa4_avi::Writer<Out>>,
    container: Container,
    frame_w: u32,
    frame_h: u32,
    system: System,
    config: EncoderConfig,
    frames: VecDeque<Vec<u8>>,
    audio: Vec<VecDeque<i16>>,
    sound: bool,
    index: u64,
    /// Time code of the first frame (frames at the DV rate) and whether it drops frames.
    timecode: (i64, bool),
    rate: FrameRate,
}

impl DvRawMux {
    pub(crate) fn new(s: &ExportSettings, w: u32, h: u32, rate: FrameRate, sound: bool, timecode: (i64, bool)) -> Result<Self> {
        let format = dv_profile(&s.dv_profile);
        let (system, hd) = dv_geometry(format, w, h, rate)?;
        let container = container(s).ok_or_else(|| ExportError::Unsupported("a DV frame stream goes to a .dv, .dif or .avi path".into()))?;
        if s.dv_avi_type > 2 {
            return Err(ExportError::Unsupported(format!("DV in AVI is type 1 or 2, not {}", s.dv_avi_type)));
        }
        if container != Container::Raw && !matches!(format, DvFormat::Dv25 | DvFormat::Dvcpro25) {
            return Err(ExportError::Unsupported("DVCPRO 50 and DVCPRO HD go to QuickTime or a .dv / .dif stream, not to AVI".into()));
        }
        let aspect = if format == DvFormat::DvcproHd { Aspect::Ratio16x9 } else { Aspect::Ratio4x3 };
        let config = EncoderConfig { system, format, aspect, hd };
        if sound && !config.has_audio() {
            return Err(ExportError::Unsupported("DVCPRO HD 720p frames carry no sound here: export it to QuickTime (a PCM track) or without sound".into()));
        }
        let frames = VecDeque::new();
        let audio = (0..2 * audio_pairs(&config)).map(|_| VecDeque::new()).collect();
        let timecode = (timecode.0, timecode.1 && rate.supports_drop_frame());
        Ok(Self { out: Some(Out::create(s)?), avi: None, container, frame_w: w, frame_h: h, system, config, frames, audio, sound, index: 0, timecode, rate })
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

    /// Planar samples in -1..1 (a single channel goes to both of the first pair; the channels of
    /// a further pair that the mix does not have are silent).
    pub(crate) fn write_audio(&mut self, planar: &[Vec<f32>]) -> Result<()> {
        let to_i16 = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let len = planar.first().map_or(0, Vec::len);
        for (c, q) in self.audio.iter_mut().enumerate() {
            let ch = if c < 2 { planar.get(c).or_else(|| planar.first()) } else { planar.get(c) };
            match ch {
                Some(ch) => q.extend(ch.iter().map(|&v| to_i16(v))),
                None if c >= 2 => q.extend(std::iter::repeat_n(0i16, len)),
                None => {}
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
            let mut pcm = None;
            if self.sound {
                let take = |q: &mut VecDeque<i16>| q.drain(..n.min(q.len())).collect::<Vec<_>>();
                let channels: Vec<Vec<i16>> = self.audio.iter_mut().map(take).collect();
                let silent = Vec::new();
                let (l, r) = (channels.first().unwrap_or(&silent), channels.get(1).unwrap_or(&silent));
                if self.container == Container::AviType2 {
                    // the sound is a stream of its own: the frame keeps its silent audio blocks
                    let mut bytes = Vec::with_capacity(n * 4);
                    for k in 0..n {
                        bytes.extend_from_slice(&l.get(k).copied().unwrap_or(0).to_le_bytes());
                        bytes.extend_from_slice(&r.get(k).copied().unwrap_or(0).to_le_bytes());
                    }
                    pcm = Some(bytes);
                } else {
                    let pairs: Vec<[&[i16]; 2]> = channels.chunks(2).map(|p| [&p[0][..], p.get(1).map_or(&[][..], |v| &v[..])]).collect();
                    cfa4_dv::put_audio_pairs(&mut frame, self.system, n, &pairs);
                }
            }
            cfa4_dv::put_timecode(&mut frame, self.system, tc);
            self.write_frame(&frame, pcm.as_deref())?;
            self.index += 1;
        }
        Ok(())
    }

    fn write_frame(&mut self, frame: &[u8], pcm: Option<&[u8]>) -> Result<()> {
        if self.container == Container::Raw {
            let out = self.out.as_mut().ok_or_else(|| ExportError::Io("internal: the DV output was already closed".into()))?;
            return out.write_all(frame).map_err(|e| ExportError::Io(e.to_string()));
        }
        let w = self.avi_writer(Some(frame))?;
        w.write_chunk(0, frame, true).map_err(avi_err)?;
        if let Some(p) = pcm {
            w.write_chunk(1, p, true).map_err(avi_err)?;
        }
        Ok(())
    }

    /// The AVI writer, created at the first frame (or, for a file without frames, at the end).
    fn avi_writer(&mut self, first: Option<&[u8]>) -> Result<&mut cfa4_avi::Writer<Out>> {
        if self.avi.is_none() {
            let out = self.out.take().ok_or_else(|| ExportError::Io("internal: the DV output was already closed".into()))?;
            let (main, streams) = avi_streams(self.container, self.system, self.config.format, self.rate, self.sound, (self.frame_w, self.frame_h), first);
            self.avi = Some(cfa4_avi::Writer::new(out, main, streams).map_err(avi_err)?);
        }
        self.avi.as_mut().ok_or_else(|| ExportError::Io("internal: no AVI writer".into()))
    }

    /// Write the frames still held; returns the file size.
    pub(crate) fn finish(mut self, s: &ExportSettings) -> Result<u64> {
        self.drain(true)?;
        if self.container != Container::Raw {
            self.avi_writer(None)?;
        }
        let out = match self.avi.take() {
            Some(w) => w.finish().map_err(avi_err)?,
            None => self.out.take().ok_or_else(|| ExportError::Io("internal: the DV output was already closed".into()))?,
        };
        out.finish(s)
    }
}

fn avi_err(e: cfa4_avi::Error) -> ExportError {
    ExportError::Io(e.to_string())
}

/// The streams of a DV AVI. A type-1 file's `strf` is a `DVINFO`, taken from the packs of the
/// first frame.
fn avi_streams(
    container: Container,
    system: System,
    format: DvFormat,
    rate: FrameRate,
    sound: bool,
    (w, h): (u32, u32),
    first: Option<&[u8]>,
) -> (cfa4_avi::MainConfig, Vec<cfa4_avi::StreamConfig>) {
    let (num, den) = (u32::try_from(rate.num).unwrap_or(1).max(1), u32::try_from(rate.den).unwrap_or(1).max(1));
    let main = cfa4_avi::MainConfig {
        micro_sec_per_frame: u32::try_from((1_000_000u64 * u64::from(den) + u64::from(num) / 2) / u64::from(num)).unwrap_or(0),
        width: w,
        height: h,
    };
    let handler = if format == DvFormat::Dvcpro25 { *b"dv25" } else { *b"dvsd" };
    let mut streams = Vec::new();
    if container == Container::AviType1 {
        // type 1 is `dvsd` for every DV flavour (ffmpeg's demuxer refuses `dv25` in an `iavs` stream)
        streams.push(cfa4_avi::StreamConfig::other(*b"iavs", *b"dvsd", num, den, dvinfo(first), *b"__"));
    } else {
        let size_image = match system {
            System::Lines525 => 120_000,
            System::Lines625 => 144_000,
        };
        let info = cfa4_avi::BitmapInfo { width: w as i32, height: h as i32, bit_count: 24, compression: handler, size_image, extra: Vec::new() };
        streams.push(cfa4_avi::StreamConfig::video(handler, num, den, &info));
        if sound {
            streams.push(cfa4_avi::StreamConfig::audio(&cfa4_avi::WaveFormat {
                format_tag: 1,
                channels: 2,
                sample_rate: 48_000,
                avg_bytes_per_sec: 192_000,
                block_align: 4,
                bits_per_sample: 16,
                extra: Vec::new(),
            }));
        }
    }
    (main, streams)
}

/// A `DVINFO` (32 bytes): the audio source and control packs (`0x50`, `0x51`) and the video
/// source and control packs (`0x60`, `0x61`) of the first frame, four data bytes each, at
/// offsets 0, 4, 16 and 20. The second audio channel pair and the reserved words stay zero.
fn dvinfo(first: Option<&[u8]>) -> Vec<u8> {
    let mut v = vec![0u8; 32];
    let Some(frame) = first else { return v };
    let mut found = [false; 4];
    for block in frame.chunks_exact(80) {
        // section type: 2 = VAUX, 3 = audio; the packs start after the 3-byte block id
        if !matches!(block[0] >> 5, 2 | 3) {
            continue;
        }
        for pack in block[3..78].chunks_exact(5) {
            let slot = match pack[0] {
                0x50 => 0,
                0x51 => 1,
                0x60 => 2,
                0x61 => 3,
                _ => continue,
            };
            if !found[slot] {
                found[slot] = true;
                let at = [0usize, 4, 16, 20][slot];
                v[at..at + 4].copy_from_slice(&pack[1..5]);
            }
        }
    }
    v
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
        let format = dv_profile(&s.dv_profile);
        let (system, hd) = dv_geometry(format, w, h, rate)?;
        let aspect = match crate::mpeg2_aspect(w, h, s.pixel_aspect) {
            _ if format == DvFormat::DvcproHd => Aspect::Ratio16x9,
            cfa4_mpeg2v::encode::AspectRatio::Dar16x9 => Aspect::Ratio16x9,
            _ => Aspect::Ratio4x3,
        };
        let enc = Encoder::new(EncoderConfig { system, format, aspect, hd }).map_err(|e| ExportError::Encode(e.to_string()))?;
        let fourcc = FourCc(match (format, system, hd) {
            (DvFormat::Dvcpro25, _, _) => *b"dvpp",
            (DvFormat::Dvcpro50, System::Lines525, _) => *b"dv5n",
            (DvFormat::Dvcpro50, System::Lines625, _) => *b"dv5p",
            (DvFormat::DvcproHd, System::Lines525, HdLayout::Interlaced1080) => *b"dvh6",
            (DvFormat::DvcproHd, System::Lines625, HdLayout::Interlaced1080) => *b"dvh5",
            (DvFormat::DvcproHd, System::Lines525, HdLayout::Progressive720) => *b"dvhp",
            (DvFormat::DvcproHd, System::Lines625, HdLayout::Progressive720) => *b"dvhq",
            (_, System::Lines525, _) => *b"dvc ",
            (_, System::Lines625, _) => *b"dvcp",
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
        let cfg = *self.enc.config();
        if cfg.format == DvFormat::DvcproHd {
            // DVCPRO HD is BT.709 (the decoder reads it so)
            crate::rgba_to_yuv422_8(f.rgba, w, h, &mut self.y, &mut self.u, &mut self.v);
        } else {
            crate::rgba_to_yuv422_601(f.rgba, w, h, 0, &mut self.y, &mut self.u, &mut self.v);
        }
        let (cb, cr) = match cfg.chroma() {
            cfa4_dv::ChromaFormat::Yuv411 => (halve_columns(&self.u, cw, h), halve_columns(&self.v, cw, h)),
            cfa4_dv::ChromaFormat::Yuv422 => (self.u.clone(), self.v.clone()),
            cfa4_dv::ChromaFormat::Yuv420 => (halve_rows(&self.u, cw, h), halve_rows(&self.v, cw, h)),
        };
        let input = EncoderInput { y: &self.y, cb: &cb, cr: &cr, audio: None, more_audio: &[], timecode: None };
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

    /// DV-5f: DVCPRO 50 and DVCPRO HD in QuickTime (`dv5n`, `dv5p`, `dvh6`, `dvh5`, `dvhp`, `dvhq`)
    /// and, with four channels of sound in the frames, as raw DIF streams.
    #[test]
    fn exports_dvcpro_50_and_hd() {
        use crate::{AudioCodec, AudioSettings, Progress, export};
        use cfa4_media::FrameRequest;
        use cfa4_time::{TICKS_PER_SECOND, Tick};
        let pal = FrameRate::new(25, 1);
        let ntsc = FrameRate::new(30000, 1001);
        let cases = [
            ("dvcpro50", (720, 480), ntsc, "dv5n", 240_000usize),
            ("dvcpro50", (720, 576), pal, "dv5p", 288_000),
            ("dvcprohd", (1280, 1080), ntsc, "dvh6", 480_000),
            ("dvcprohd", (1440, 1080), pal, "dvh5", 576_000),
            ("dvcprohd", (960, 720), FrameRate::new(60000, 1001), "dvhp", 240_000),
            ("dvcprohd", (960, 720), FrameRate::new(50, 1), "dvhq", 288_000),
        ];
        for (profile, size, rate, tag, frame_bytes) in cases {
            let dir = std::env::temp_dir().join(format!("fc-export-dv50hd-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let hd720 = size.1 == 720;
            for raw in [false, true] {
                let (p, seq, m) = crate::tests::project();
                let path = dir
                    .join(format!("{profile}-{}x{}-{rate_n}.{}", size.0, size.1, if raw { "dv" } else { "mov" }, rate_n = rate.num))
                    .to_string_lossy()
                    .to_string();
                let s = ExportSettings {
                    format: Format::Dv,
                    path: path.clone(),
                    dv_profile: profile.into(),
                    frame_size: Some(size),
                    frame_rate: Some(rate),
                    audio: AudioSettings { codec: AudioCodec::Pcm, sample_rate: Some(48_000), channels: 2, bits: 16, ..Default::default() },
                    ..Default::default()
                };
                if raw && hd720 {
                    let err = export(&p, seq, &s, &m, &Progress::default()).unwrap_err();
                    assert!(err.to_string().contains("720p"), "{path}: {err}");
                    continue;
                }
                export(&p, seq, &s, &m, &Progress::default()).unwrap();
                let bytes: std::sync::Arc<[u8]> = std::fs::read(&path).unwrap().into();
                if raw {
                    assert_eq!(bytes.len() % frame_bytes, 0, "{path}");
                }
                let src = cfa4_codecs::open_bytes(if raw { "out.dv" } else { "out.mov" }, bytes).unwrap();
                let info = src.info();
                let v = info.video.clone().unwrap();
                assert_eq!((v.width, v.height, v.frame_rate), (size.0, size.1, rate), "{path}");
                assert!(v.codec.contains("DVCPRO"), "{path}: {}", v.codec);
                let f = src.video_frame(FrameRequest::full(Tick(TICKS_PER_SECOND / 2))).unwrap().to_rgba8();
                let mid = ((size.1 as usize / 2) * size.0 as usize + size.0 as usize / 2) * 4;
                assert!(f[mid] > 200 && f[mid + 1] < 60 && f[mid + 2] < 60, "{path}: red matte reads {:?}", &f[mid..mid + 4]);
                let a = src.audio(0, 24_000, 48_000).unwrap();
                assert!((a.peaks()[0] - 0.5).abs() < 0.05, "{path}: tone at -6 dB");
                if raw {
                    assert_eq!(info.audio().map(|a| a.channels), Some(4), "{path}: four channels in the frames");
                    assert!((a.peaks()[1] - 0.5).abs() < 0.05, "{path}: tone on the second channel");
                }
                if let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("export dvcpro 50 hd") {
                    let out = std::process::Command::new(ffprobe)
                        .args([
                            "-v",
                            "error",
                            "-select_streams",
                            if raw { "a" } else { "v:0" },
                            "-show_entries",
                            if raw { "stream=sample_rate,channels" } else { "stream=codec_name,codec_tag_string,pix_fmt" },
                            "-of",
                            "csv=p=0",
                            &path,
                        ])
                        .output()
                        .unwrap();
                    let txt = String::from_utf8_lossy(&out.stdout).into_owned();
                    if raw {
                        assert!(txt.lines().filter(|l| *l == "48000,2").count() >= 2, "{path}: ffprobe says {txt}");
                    } else {
                        assert!(txt.starts_with("dvvideo") && txt.contains(tag) && txt.contains("yuv422p"), "{path}: ffprobe says {txt}");
                    }
                }
            }
        }
    }

    /// DVCPRO 50 and HD do not go to AVI (that is DV and DVCPRO 25).
    #[test]
    fn dvcpro_50_in_avi_is_refused() {
        use crate::{Progress, export};
        let (p, seq, m) = crate::tests::project();
        let path = std::env::temp_dir().join(format!("fc-export-dv50avi-{}.avi", std::process::id())).to_string_lossy().to_string();
        let s = ExportSettings {
            format: Format::Dv,
            path,
            dv_profile: "dvcpro50".into(),
            frame_size: Some((720, 576)),
            frame_rate: Some(FrameRate::new(25, 1)),
            ..Default::default()
        };
        let err = export(&p, seq, &s, &m, &Progress::default()).unwrap_err();
        assert!(err.to_string().contains("AVI"), "{err}");
    }

    #[test]
    fn dvcpro_50_and_hd_pictures_and_containers() {
        assert_eq!(dv_profile("DVCPRO 50"), DvFormat::Dvcpro50);
        assert_eq!(dv_profile("dvcpro-hd"), DvFormat::DvcproHd);
        let ntsc = FrameRate::new(30000, 1001);
        assert!(dv_geometry(DvFormat::DvcproHd, 1280, 1080, ntsc).is_ok());
        assert!(dv_geometry(DvFormat::DvcproHd, 1920, 1080, ntsc).is_err());
        assert!(dv_geometry(DvFormat::Dvcpro50, 720, 480, ntsc).is_ok());
        assert!(dv_geometry(DvFormat::Dvcpro50, 1280, 1080, ntsc).is_err());
        let s = ExportSettings { format: Format::Dv, dv_profile: "dvcpro50".into(), ..Default::default() };
        assert_eq!(normalize(&s).audio.channels, 4);
        assert_eq!(normalize(&ExportSettings { format: Format::Dv, ..Default::default() }).audio.channels, 2);
    }

    /// A sequence exported as DV in AVI, type 2 (video and PCM streams) and type 1 (`iavs`): read
    /// back by CFA4 (picture, sound, time code) and by ffprobe.
    #[test]
    fn exports_avi_dv() {
        use crate::{AudioSettings, Progress, export};
        use cfa4_media::FrameRequest;
        use cfa4_time::{TICKS_PER_SECOND, Tick};
        for avi_type in [2u8, 1] {
            for (size, rate) in [((720, 576), FrameRate::new(25, 1)), ((720, 480), FrameRate::new(30000, 1001))] {
                for profile in ["dv", "dvcpro"] {
                    let (p, seq, m) = crate::tests::project();
                    let dir = std::env::temp_dir().join(format!("fc-export-dvavi-{}", std::process::id()));
                    std::fs::create_dir_all(&dir).unwrap();
                    let path = dir.join(format!("t{avi_type}-{}-{profile}.avi", size.1)).to_string_lossy().to_string();
                    let s = ExportSettings {
                        format: Format::Dv,
                        path: path.clone(),
                        frame_size: Some(size),
                        frame_rate: Some(rate),
                        dv_profile: profile.into(),
                        dv_avi_type: avi_type,
                        audio: AudioSettings { sample_rate: Some(44_100), channels: 1, ..Default::default() },
                        ..Default::default()
                    };
                    export(&p, seq, &s, &m, &Progress::default()).unwrap();
                    let bytes: std::sync::Arc<[u8]> = std::fs::read(&path).unwrap().into();
                    let avi = cfa4_avi::open(&bytes[..]).unwrap();
                    assert_eq!(avi.streams.len(), if avi_type == 1 { 1 } else { 2 }, "{path}");
                    if avi_type == 1 {
                        assert_eq!(avi.streams[0].kind, cfa4_avi::StreamKind::Other(*b"iavs"), "{path}");
                        let first = avi.read_chunk(&bytes[..], 0, 0).unwrap();
                        let di = dvinfo(Some(&first));
                        assert!(di[16..20].iter().any(|&b| b != 0) && di[0..4].iter().any(|&b| b != 0), "{path}: DVINFO {di:?}");
                        let info = &avi.streams[0].chunks;
                        assert!(info.iter().all(|c| c.size == if size.1 == 576 { 144_000 } else { 120_000 }), "{path}: whole DIF frames");
                    } else {
                        let want = if profile == "dvcpro" { *b"dv25" } else { *b"dvsd" };
                        assert_eq!(avi.streams[0].video.as_ref().unwrap().compression, want, "{path}");
                        // one sound chunk per frame, the frame's own sample count
                        assert_eq!(avi.streams[0].chunks.len(), avi.streams[1].chunks.len(), "{path}");
                        let system = if size.1 == 576 { System::Lines625 } else { System::Lines525 };
                        let config = EncoderConfig { system, format: dv_profile(profile), aspect: Aspect::Ratio4x3, hd: HdLayout::default() };
                        for (i, c) in avi.streams[1].chunks.iter().enumerate() {
                            assert_eq!(c.size as usize, config.audio_samples(i as u64) * 4, "{path}: sound of frame {i}");
                        }
                    }
                    let src = cfa4_codecs::open_bytes("out.avi", bytes).unwrap();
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
                    if let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("export avi dv") {
                        let out = std::process::Command::new(ffprobe)
                            .args(["-v", "error", "-show_entries", "stream=codec_name,sample_rate,channels", "-of", "csv=p=0", &path])
                            .output()
                            .unwrap();
                        let txt = String::from_utf8_lossy(&out.stdout).into_owned();
                        assert!(txt.contains("dvvideo"), "{path}: ffprobe says {txt}");
                        assert!(txt.contains("pcm_s16le,48000,2") || avi_type == 1, "{path}: ffprobe says {txt}");
                    }
                }
            }
        }
    }
}
