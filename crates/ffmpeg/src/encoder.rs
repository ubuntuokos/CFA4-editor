//! A generic FFmpeg video encoder as a CFA4 Export encoder (`cfa4_export::VideoEncoder`), through
//! rsmedia's safe API: the AMF encoders of part F2e-2 (`crate::encode`), and in the tests any other
//! FFmpeg encoder of the same codec.
//!
//! Pictures arrive as straight sRGB RGBA, are converted to 8-bit 4:2:0 BT.709 limited range with
//! CFA4's own conversion (`cfa4_export::rgba_to_yuv420_8`, the codes the software encoders take) and
//! encoded with B-frames off, so every packet's decode time is its presentation time. The bytes of
//! each packet come from FFmpeg's raw muxer of the codec (`h264`, `hevc`, `obu`) writing into memory;
//! the parameter sets come from the encoder's extradata (global header), or from the first keyframe
//! when an encoder only writes them in band.

use cfa4_export::{EncodedPacket, EncoderFrame, ExportError, Result, VideoEncoder};
use cfa4_isobmff::SampleEntry;
use rsmedia::io::{BufferWriter, Writer};
use rsmedia::stream::StreamInfo;
use rsmedia::{Encoder, EncoderBuilder, MediaFrame, PixelFormat};
use rsmpeg::avcodec::AVPacket;
use rsmpeg::avformat::AVFormatContextOutput;

use crate::encode::{Bitstream, Config, ParameterSets, to_sample};

/// Whether the linked FFmpeg has the encoder `name`.
pub(crate) fn has_encoder(name: &str) -> bool {
    std::ffi::CString::new(name).ok().is_some_and(|n| rsmpeg::avcodec::AVCodec::find_encoder_by_name(&n).is_some())
}

/// Opens (and drops) a small encoder `name`: hardware encoders load their runtime and create their
/// device here, so this tells whether they can start on this machine.
pub(crate) fn try_open(name: &str) -> std::result::Result<(), String> {
    let _ = rsmedia::init();
    EncoderBuilder::new_video(256, 144)
        .with_codec_name(name.to_string())
        .with_fps(30.0)
        .with_pix_fmt(PixelFormat::YUV420P)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The raw muxer that writes a codec's packets as they are.
fn raw_format(b: Bitstream) -> &'static str {
    match b {
        Bitstream::H264 => "h264",
        Bitstream::Hevc => "hevc",
        Bitstream::Av1 => "obu",
    }
}

/// One packet as the raw muxer wrote it.
struct RawPacket {
    bytes: Vec<u8>,
    key: bool,
    pts: i64,
    dts: i64,
}

/// FFmpeg's raw muxer of the codec writing into memory, keeping each packet's bytes apart (the
/// encoder's flush writes straight into a writer).
struct RawWriter(BufferWriter);

impl RawWriter {
    /// Writes one packet, reading its flags and timestamps first (in the encoder's time base:
    /// the muxer may rescale them in place).
    fn write(&mut self, packet: &mut AVPacket, interleaved: bool) -> rsmedia::Result<Vec<RawPacket>> {
        let key = packet.flags & rsmpeg::ffi::AV_PKT_FLAG_KEY as i32 != 0;
        let (pts, dts) = (packet.pts, packet.dts);
        let bytes = if interleaved { self.0.write_interleaved(packet)? } else { self.0.write_frame(packet)? };
        Ok(vec![RawPacket { bytes, key, pts, dts }])
    }
}

impl Writer for RawWriter {
    type Out = Vec<RawPacket>;

    fn write_header(&mut self) -> rsmedia::Result<Vec<RawPacket>> {
        self.0.write_header().map(|_| Vec::new())
    }

    fn write_frame(&mut self, packet: &mut AVPacket) -> rsmedia::Result<Vec<RawPacket>> {
        self.write(packet, false)
    }

    fn write_interleaved(&mut self, packet: &mut AVPacket) -> rsmedia::Result<Vec<RawPacket>> {
        self.write(packet, true)
    }

    fn write_trailer(&mut self) -> rsmedia::Result<Vec<RawPacket>> {
        self.0.write_trailer().map(|_| Vec::new())
    }

    fn output(&self) -> &AVFormatContextOutput {
        self.0.output()
    }

    fn output_mut(&mut self) -> &mut AVFormatContextOutput {
        self.0.output_mut()
    }

    fn merge_out(acc: &mut Vec<RawPacket>, out: Vec<RawPacket>) {
        acc.extend(out);
    }
}

/// One 8-bit 4:2:0 picture as an FFmpeg frame, BT.709 limited range, at presentation time `index`
/// (in frames: the encoder's time base is one frame).
fn picture(w: usize, h: usize, planes: [&[u8]; 3], index: u64) -> std::result::Result<rsmpeg::avutil::AVFrame, String> {
    let mut frame = MediaFrame::<u8>::new_video_frame(w, h, PixelFormat::YUV420P).map_err(|e| e.to_string())?;
    for (i, src) in planes.into_iter().enumerate() {
        let mut plane = frame.data.plane_mut(i).map_err(|e| e.to_string())?;
        let dst = plane.as_slice_mut().ok_or("a frame plane that is not contiguous")?;
        if dst.len() != src.len() {
            return Err(format!("plane {i}: {} samples for {}", src.len(), dst.len()));
        }
        dst.copy_from_slice(src);
    }
    frame.set_pts(i64::try_from(index).unwrap_or(i64::MAX));
    frame.colorspace = rsmpeg::ffi::AVCOL_SPC_BT709;
    frame.color_primaries = rsmpeg::ffi::AVCOL_PRI_BT709;
    frame.color_trc = rsmpeg::ffi::AVCOL_TRC_BT709;
    frame.color_range = rsmpeg::ffi::AVCOL_RANGE_MPEG;
    frame.to_avframe().map_err(|e| e.to_string())
}

/// The FFmpeg export encoder.
pub(crate) struct FfmpegEncoder {
    name: &'static str,
    enc: Encoder,
    raw: RawWriter,
    cfg: Config,
    params: ParameterSets,
    /// The first packet's composition offset (the encoder's delay), once known.
    first_offset: Option<i64>,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

impl FfmpegEncoder {
    pub(crate) fn open(name: &'static str, cfg: &Config) -> std::result::Result<Self, String> {
        let _ = rsmedia::init();
        // No FFmpeg option dictionary (`with_options`, `with_profile`, `with_level`): the vendored
        // rsmpeg frees a dictionary FFmpeg has already freed when the encoder then fails to open,
        // which a missing AMF runtime does. Only the context fields below are set; `config`
        // declines what would need an option (CBR, a level, Baseline).
        let fps = f64::from(cfg.fps.0) / f64::from(cfg.fps.1);
        let enc = EncoderBuilder::new_video(cfg.width as usize, cfg.height as usize)
            .with_codec_name(name.to_string())
            .with_fps(fps as f32)
            .with_pix_fmt(PixelFormat::YUV420P)
            .with_bit_rate(i64::from(cfg.bitrate_kbps) * 1000)
            .with_gop_size(i32::try_from(cfg.keyint).unwrap_or(i32::MAX))
            .with_max_b_frames(0)
            .with_global_header(true)
            .build()
            .map_err(|e| format!("{name} did not start: {e}"))?;
        let mut raw = RawWriter(BufferWriter::new(raw_format(cfg.bitstream)).map_err(|e| e.to_string())?);
        raw.add_stream(enc.codecpar(), enc.time_base());
        let extradata = StreamInfo::from_writer(&raw, 0).map_err(|e| e.to_string())?.extra_data.unwrap_or_default();
        let params = ParameterSets::from_extradata(cfg.bitstream, &extradata)?;
        raw.write_header().map_err(|e| format!("{name}: {e}"))?;
        Ok(Self { name, enc, raw, cfg: cfg.clone(), params, first_offset: None, y: Vec::new(), u: Vec::new(), v: Vec::new() })
    }

    fn err(&self, e: impl std::fmt::Display) -> ExportError {
        ExportError::Encode(format!("{}: {e} (turn Export ▸ Hardware encoding off to use the software encoder)", self.name))
    }

    /// The muxer's packets as MP4 samples: one frame each, with `(pts - dts) × den` as the
    /// composition offset (0 without B-frames).
    fn samples(&mut self, raw: Vec<RawPacket>) -> Result<Vec<EncodedPacket>> {
        let den = self.cfg.fps.1;
        let mut out = Vec::with_capacity(raw.len());
        for p in raw {
            if p.key && !self.params.complete(self.cfg.bitstream) {
                self.params.collect(self.cfg.bitstream, &p.bytes);
            }
            let offset = p.pts.saturating_sub(p.dts).saturating_mul(i64::from(den));
            let composition_offset =
                i32::try_from(offset).ok().filter(|o| *o >= 0).ok_or_else(|| self.err(format!("a packet with pts {} before its dts {}", p.pts, p.dts)))?;
            self.first_offset.get_or_insert(offset);
            let data = to_sample(self.cfg.bitstream, &p.bytes).map_err(|e| self.err(e))?;
            out.push(EncodedPacket { data, key: p.key, duration: den, composition_offset });
        }
        if !out.is_empty() && !self.params.complete(self.cfg.bitstream) {
            return Err(self.err("the encoder wrote no parameter sets"));
        }
        // parameter sets that do not make a sample entry (a truncated SPS, an unsupported HEVC
        // profile) fail the export here, before `sample_entry` is asked for them
        if !out.is_empty() {
            self.params.sample_entry(self.cfg.bitstream, self.cfg.width, self.cfg.height).map_err(|e| self.err(e))?;
        }
        Ok(out)
    }

    fn write(&mut self, packets: Vec<AVPacket>) -> Result<Vec<EncodedPacket>> {
        let mut raw = Vec::with_capacity(packets.len());
        for mut p in packets {
            raw.extend(self.raw.write(&mut p, false).map_err(|e| self.err(e))?);
        }
        self.samples(raw)
    }
}

impl VideoEncoder for FfmpegEncoder {
    fn sample_entry(&self) -> SampleEntry {
        // `open` and the first keyframe fill the parameter sets, and `samples` has already failed the
        // export when they are missing or do not make a sample entry
        self.params.sample_entry(self.cfg.bitstream, self.cfg.width, self.cfg.height).unwrap_or_else(|e| {
            log::error!("{}: {e}", self.name);
            SampleEntry::avc(cfa4_isobmff::AvcConfig::new(Vec::new(), Vec::new(), 4), 0, 0)
        })
    }

    fn timescale(&self) -> u32 {
        self.cfg.fps.0
    }

    fn encode(&mut self, f: &EncoderFrame<'_>) -> Result<Vec<EncodedPacket>> {
        let (w, h) = (self.cfg.width as usize, self.cfg.height as usize);
        if f.width != self.cfg.width || f.height != self.cfg.height {
            return Err(self.err(format!("a {}x{} picture for a {w}x{h} encoder", f.width, f.height)));
        }
        if f.hdr.is_some() {
            return Err(ExportError::Unsupported(format!("{} takes SDR pictures only", self.name)));
        }
        cfa4_export::timed(cfa4_export::Stage::Convert, || cfa4_export::rgba_to_yuv420_8(f.rgba, w, h, &mut self.y, &mut self.u, &mut self.v));
        let av = picture(w, h, [&self.y, &self.u, &self.v], f.index).map_err(|e| self.err(e))?;
        let ps = self.enc.encode_raw(av).map_err(|e| self.err(e))?;
        if self.name.ends_with("_amf") {
            cfa4_export::note_hw_encode_frame();
        }
        self.write(ps)
    }

    fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
        let tb = self.enc.time_base();
        let raw = self.enc.flush(&mut self.raw, false, 0, tb).map_err(|e| self.err(e))?.unwrap_or_default();
        self.samples(raw)
    }

    fn media_start(&self) -> Option<i64> {
        self.first_offset.filter(|o| *o > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rsmedia mechanics the encoder relies on, with an encoder every FFmpeg build has (MPEG-4
    /// Part 2 and its raw muxer; the base build has no software H.264 / H.265 / AV1 encoder): the
    /// extradata of a global-header encoder read back through the muxer's stream, every packet's
    /// bytes kept apart with its key flag and timestamps, also those the flush writes.
    #[test]
    fn packets_stay_apart_through_encode_and_flush() {
        let _ = rsmedia::init();
        let (w, h) = (64usize, 48usize);
        let mut enc = EncoderBuilder::new_video(w, h)
            .with_codec_name("mpeg4".to_string())
            .with_fps(24.0)
            .with_pix_fmt(PixelFormat::YUV420P)
            .with_bit_rate(1_000_000)
            .with_gop_size(4)
            .with_max_b_frames(0)
            .with_global_header(true)
            .build()
            .unwrap();
        let mut raw = RawWriter(BufferWriter::new("m4v").unwrap());
        raw.add_stream(enc.codecpar(), enc.time_base());
        let extradata = StreamInfo::from_writer(&raw, 0).unwrap().extra_data.unwrap_or_default();
        assert!(extradata.starts_with(&[0, 0, 1]), "the stream headers as extradata: {extradata:02x?}");
        raw.write_header().unwrap();
        let (y, c) = (vec![128u8; w * h], vec![128u8; w * h / 4]);
        let mut got = Vec::new();
        for i in 0..10u64 {
            for mut p in enc.encode_raw(picture(w, h, [&y, &c, &c], i).unwrap()).unwrap() {
                got.extend(raw.write(&mut p, false).unwrap());
            }
        }
        let tb = enc.time_base();
        got.extend(enc.flush(&mut raw, false, 0, tb).unwrap().unwrap_or_default());
        assert_eq!(got.len(), 10, "one packet per picture");
        assert_eq!(got.iter().map(|p| p.pts).collect::<Vec<_>>(), (0..10).collect::<Vec<i64>>());
        assert!(got.iter().all(|p| p.pts == p.dts), "no B-frames");
        assert_eq!(got.iter().map(|p| p.key).collect::<Vec<_>>(), (0..10).map(|i| i % 4 == 0).collect::<Vec<_>>());
        // each packet's own bytes: one VOP start code in every one
        assert!(got.iter().all(|p| p.bytes.windows(4).filter(|x| *x == [0, 0, 1, 0xb6]).count() == 1), "one picture per packet");
        // a wrong plane size is an error, not a panic
        assert!(picture(w, h, [&y, &c, &y], 0).is_err());
    }
}
