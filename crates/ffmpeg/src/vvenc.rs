//! H.266/VVC encoding through FFmpeg's `libvvenc` (VVenC), patent-restricted: present only in the
//! restricted FFmpeg build of `cfa4-restricted-extras` (ADR 0013 §5, docs/licensing.md §7).
//!
//! The encoder writes a raw Annex B stream into memory; the container is written by CFA4's own
//! muxers from it (`cfa4_vvc::mp4::annexb_to_mp4`), which also computes the timestamps (VVC-00: the
//! FFmpeg `libvvenc` writes wrong DTS into MKV and MPEG-TS). Input is 10-bit 4:2:0 (`yuv420p10le`)
//! pictures, VVenC's Main 10 profile.

use rsmedia::avutil::AVFrame;
use rsmedia::io::BufferWriterBuilder;
use rsmedia::{EncoderBuilder, MediaFrame, Muxer, Options, PixelFormat};

use crate::Error;

/// FFmpeg's name of the encoder.
pub const ENCODER: &str = "libvvenc";

/// VVenC speed presets, fastest first (the export profiles pick one, plan VVC-FR-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Faster,
    Fast,
    Medium,
    Slow,
    Slower,
}

impl Preset {
    fn name(self) -> &'static str {
        match self {
            Preset::Faster => "faster",
            Preset::Fast => "fast",
            Preset::Medium => "medium",
            Preset::Slow => "slow",
            Preset::Slower => "slower",
        }
    }
}

/// Rate control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rate {
    /// Constant quantisation parameter, 0..=63 (quality mode).
    Qp(u8),
    /// Target bit rate in kbit/s.
    Kbps(u32),
}

/// What to encode.
#[derive(Clone, Debug)]
pub struct Config {
    pub width: u32,
    pub height: u32,
    /// Frame rate as a fraction.
    pub fps: (u32, u32),
    pub preset: Preset,
    pub rate: Rate,
    /// Keyframe distance in frames, `None` for VVenC's default (about one second).
    pub gop: Option<u32>,
    /// Encoder threads, 0 for the encoder's choice.
    pub threads: usize,
}

/// A running encoder: pictures in, Annex B bytes out.
pub struct VvcEncoder {
    muxer: Muxer<rsmedia::io::BufferWriter>,
    width: usize,
    height: usize,
    index: i64,
    finished: bool,
}

fn media(e: impl std::fmt::Display) -> Error {
    Error::Media(e.to_string())
}

impl VvcEncoder {
    /// Opens the encoder. `Error::Unavailable` when FFmpeg has no `libvvenc`.
    pub fn new(cfg: &Config) -> Result<Self, Error> {
        if !crate::backend::has_encoder(ENCODER) {
            return Err(Error::Unavailable("the linked FFmpeg has no libvvenc encoder (cfa4-restricted-extras)".into()));
        }
        if cfg.width == 0 || cfg.height == 0 || !cfg.width.is_multiple_of(2) || !cfg.height.is_multiple_of(2) || cfg.width > 16384 || cfg.height > 16384 {
            return Err(Error::InvalidInput(format!("VVC export: {}x{} (even sizes up to 16384 only)", cfg.width, cfg.height)));
        }
        if cfg.fps.0 == 0 || cfg.fps.1 == 0 {
            return Err(Error::InvalidInput("VVC export: frame rate".into()));
        }
        let (width, height) = (cfg.width as usize, cfg.height as usize);
        let mut opts = Options::new();
        opts.insert("preset", cfg.preset.name());
        if cfg.threads > 0 {
            opts.insert("threads", cfg.threads.to_string());
        }
        let mut b = EncoderBuilder::new_video(width, height)
            .with_codec_name(Some(ENCODER.to_string()))
            .with_fps(cfg.fps.0 as f32 / cfg.fps.1 as f32)
            .with_pix_fmt(PixelFormat::YUV420P10LE)
            .with_global_header(false);
        match cfg.rate {
            Rate::Qp(q) => {
                opts.insert("qp", q.min(63).to_string());
            }
            Rate::Kbps(k) => b = b.with_bit_rate(i64::from(k.max(1)) * 1000),
        }
        if let Some(g) = cfg.gop.filter(|g| *g > 0) {
            b = b.with_gop_size(i32::try_from(g).unwrap_or(i32::MAX));
        }
        let encoder = b.with_options(opts).build().map_err(media)?;
        let writer = BufferWriterBuilder::new("vvc").build().map_err(media)?;
        let mut muxer = Muxer::new_from_writer(writer);
        muxer.add_encoder(encoder).map_err(media)?;
        Ok(Self { muxer, width, height, index: 0, finished: false })
    }

    /// Encodes one picture given as planar 10-bit samples (`y` is `width*height`, `u` and `v`
    /// `width/2*height/2`, row-major, values 0..=1023). Returns the Annex B bytes that became
    /// ready (possibly none: the encoder buffers pictures).
    pub fn encode(&mut self, y: &[u16], u: &[u16], v: &[u16]) -> Result<Vec<u8>, Error> {
        if self.finished {
            return Err(Error::InvalidInput("the encoder is finished".into()));
        }
        let (w, h) = (self.width, self.height);
        let (cw, ch) = (w / 2, h / 2);
        if y.len() != w * h || u.len() != cw * ch || v.len() != cw * ch {
            return Err(Error::InvalidInput("VVC export: plane sizes do not match the picture".into()));
        }
        let mut frame: MediaFrame<u16> = MediaFrame::new_video_frame(w, h, PixelFormat::YUV420P10LE).map_err(media)?;
        for (plane, (src, pw)) in [(y, w), (u, cw), (v, cw)].into_iter().enumerate() {
            let mut dst = frame.data.plane_mut(plane).map_err(media)?;
            for (row, line) in src.chunks(pw).enumerate() {
                for (col, s) in line.iter().enumerate() {
                    dst[[row, col]] = (*s).min(1023);
                }
            }
        }
        frame.set_pts(self.index);
        self.index += 1;
        let av: AVFrame = frame.to_avframe().map_err(media)?;
        Ok(self.muxer.mux(av, 0).map_err(media)?.unwrap_or_default())
    }

    /// Drains the encoder; returns the remaining Annex B bytes.
    pub fn finish(&mut self) -> Result<Vec<u8>, Error> {
        if self.finished {
            return Ok(Vec::new());
        }
        self.finished = true;
        Ok(self.muxer.finish().map_err(media)?.unwrap_or_default())
    }
}
