//! Nintendo HVQM4 movies (`.h4m`): `cfa4-hvqm4` indexes the video packets and decodes the pictures
//! (full range YUV) and the stereo IMA ADPCM sound (CB-29.3).
//!
//! A container block is a GOP that starts with an I picture; its pictures are stored in decoding
//! order and carry their presentation index, so the decoder puts them back in presentation order.
//! The sound (first track) is decoded whole at open (small next to the video).

use std::collections::BTreeMap;
use std::sync::Arc;

use cfa4_color::{ColorInfo, Matrix, Range};
use cfa4_frame::{AudioBuffer, Chroma, PixelData, VideoFrame};
use cfa4_hvqm4::{ChromaSampling, FrameType, Header, SliceAudioDecoder, VideoPacketDecoder, VideoPacketRef, video_packets};
use cfa4_media::{AudioStreamInfo, FrameRequest, MediaError, MediaInfo, MediaKind, MediaSource, SharedSource, VideoStreamInfo};
use cfa4_time::{FrameRate, Tick};

use crate::gop::{GopCache, VideoSamples};
use crate::video::{DecodedFrame, VideoDecoder};
use crate::{CodecError, Result};

/// Most decoded sound values (all channels) kept: 2²⁷.
const MAX_AUDIO_VALUES: usize = 1 << 27;

/// Bytes a sample carries before the compressed picture: type, presentation index, first
/// presentation index of its block.
const PREFIX: usize = 9;

pub fn sniff(head: &[u8]) -> bool {
    head.starts_with(b"HVQM4 1.3\0") || head.starts_with(b"HVQM4 1.5\0")
}

fn color() -> ColorInfo {
    // the movies' own conversion: full range, BT.601 matrix (as the reference viewer shows them)
    ColorInfo { matrix: Matrix::Bt601, range: Range::Full, ..ColorInfo::REC709 }
}

struct Audio {
    rate: u32,
    samples: Vec<Vec<f32>>,
}

pub struct Hvqm4Source {
    info: MediaInfo,
    bytes: Arc<[u8]>,
    packets: Vec<VideoPacketRef>,
    /// Decoding index of the picture shown at presentation index `d`.
    by_display: Vec<usize>,
    /// Decoding index of the I picture that starts the block of picture `i`.
    block_start: Vec<usize>,
    header: Header,
    rate: FrameRate,
    cache: GopCache,
    audio: Option<Audio>,
}

impl Hvqm4Source {
    pub fn open(name: &str, bytes: Arc<[u8]>) -> Result<Self> {
        let bad = |e: cfa4_hvqm4::Error| CodecError::Container(format!("{name}: {e}"));
        let header = Header::parse(&bytes).map_err(bad)?;
        let packets = video_packets(&bytes).map_err(bad)?;
        if packets.is_empty() {
            return Err(CodecError::Container(format!("{name}: no frames")));
        }
        let mut by_display = vec![usize::MAX; packets.len()];
        let mut block_start = Vec::with_capacity(packets.len());
        let mut start = 0usize;
        for (i, p) in packets.iter().enumerate() {
            if p.kind == FrameType::I && (i == 0 || p.block_first != packets[i - 1].block_first) {
                start = i;
            }
            block_start.push(start);
            let slot = by_display.get_mut(p.display_index as usize).filter(|s| **s == usize::MAX);
            match slot {
                Some(s) => *s = i,
                None => return Err(CodecError::Container(format!("{name}: presentation indexes are not a permutation"))),
            }
        }
        let rate = FrameRate::new(1_000_000, i64::from(header.microseconds_per_frame().max(1))).sane();
        let video = header.video();
        let mut duration = rate.tick_of(packets.len() as i64);
        let total: usize = packets.iter().map(|p| p.len).sum();
        let secs = duration.seconds();
        let video_info = VideoStreamInfo {
            width: u32::from(video.width()),
            height: u32::from(video.height()),
            frame_rate: rate,
            par: (1, 1),
            codec: "Nintendo HVQM4".into(),
            pixel_format: match video.sampling() {
                ChromaSampling::Yuv420 => "YUV 4:2:0 8-bit, full range, progressive",
                ChromaSampling::Yuv422 => "YUV 4:2:2 8-bit, full range, progressive",
                ChromaSampling::Yuv444 => "YUV 4:4:4 8-bit, full range, progressive",
            }
            .into(),
            color: color(),
            has_alpha: false,
            bitrate: (secs > 0.0).then(|| (total as f64 * 8.0 / secs) as u64),
            hdr: None,
        };
        let mut audio = None;
        let mut audio_streams = Vec::new();
        if let Ok(info) = header.audio_info(1) {
            let n = info.buffer_requirements().pcm_samples;
            if let Ok(mut dec) = SliceAudioDecoder::with_buffer(&bytes, 1, vec![0i16; n]) {
                let mut pcm: Vec<i16> = Vec::new();
                // a packet that does not decode ends the sound, the pictures stay playable
                while pcm.len() < MAX_AUDIO_VALUES {
                    match dec.next_block() {
                        Ok(Some(block)) => pcm.extend_from_slice(block),
                        _ => break,
                    }
                }
                let frames = pcm.len() / 2;
                let rate_hz = header.audio_sample_rate();
                let samples: Vec<Vec<f32>> = (0..2).map(|c| pcm.iter().skip(c).step_by(2).take(frames).map(|&v| f32::from(v) / 32768.0).collect()).collect();
                duration = duration.max(Tick::from_units(frames as i64, i64::from(rate_hz)));
                audio_streams.push(AudioStreamInfo {
                    sample_rate: rate_hz,
                    channels: 2,
                    codec: "HVQM4 IMA ADPCM".into(),
                    bits_per_sample: Some(16),
                    ..AudioStreamInfo::default()
                });
                audio = Some(Audio { rate: rate_hz, samples });
            }
        }
        let info = MediaInfo {
            name: name.to_string(),
            kind: MediaKind::Movie,
            duration,
            video: Some(video_info),
            audio_streams,
            container: "Nintendo HVQM4".into(),
            start_timecode: None,
            file_size: Some(bytes.len() as u64),
        };
        Ok(Self { info, bytes, packets, by_display, block_start, header, rate, cache: GopCache::new(Some(color())), audio })
    }
}

fn plane(v: &[u8]) -> Arc<Vec<u8>> {
    Arc::new(v.to_vec())
}

struct Hvqm4Decoder {
    header: Header,
    rate: FrameRate,
    inner: Option<VideoPacketDecoder<Vec<u8>, Vec<cfa4_hvqm4::BlockState>>>,
    /// Decoded pictures waiting for the ones that come before them in presentation order.
    pending: BTreeMap<u32, DecodedFrame>,
    next_display: u32,
}

impl Hvqm4Decoder {
    fn new(header: Header, rate: FrameRate) -> Self {
        Self { header, rate, inner: None, pending: BTreeMap::new(), next_display: 0 }
    }

    fn drain_ready(&mut self) -> Vec<DecodedFrame> {
        let mut out = Vec::new();
        while let Some(f) = self.pending.remove(&self.next_display) {
            out.push(f);
            self.next_display += 1;
        }
        out
    }

    fn take_all(&mut self) -> Vec<DecodedFrame> {
        std::mem::take(&mut self.pending).into_values().collect()
    }
}

impl VideoDecoder for Hvqm4Decoder {
    fn decode(&mut self, sample: &[u8], _pts: i64) -> Result<Vec<DecodedFrame>> {
        let (head, payload) = sample.split_at_checked(PREFIX).ok_or_else(|| CodecError::Decode("short HVQM4 sample".into()))?;
        let kind = match head[0] {
            0 => FrameType::I,
            1 => FrameType::P,
            _ => FrameType::B,
        };
        let display = u32::from_be_bytes([head[1], head[2], head[3], head[4]]);
        let first = u32::from_be_bytes([head[5], head[6], head[7], head[8]]);
        let mut out = Vec::new();
        if kind == FrameType::I {
            // a new block: what is still waiting belongs to the block before
            out = self.take_all();
            self.next_display = first;
        }
        let info = self.header.video();
        if self.inner.is_none() {
            self.inner = Some(VideoPacketDecoder::new(info).map_err(|e| CodecError::Decode(e.to_string()))?);
        }
        let Some(dec) = self.inner.as_mut() else { return Ok(out) };
        let f = match dec.decode(kind, display, payload) {
            Ok(f) => f,
            Err(e) => {
                // a failed decode poisons the decoder: start afresh at the next I picture
                self.inner = None;
                return Err(CodecError::Decode(e.to_string()));
            }
        };
        let (w, h) = (f.y().width(), f.y().height());
        let chroma = match info.sampling() {
            ChromaSampling::Yuv420 => Chroma::C420,
            ChromaSampling::Yuv422 => Chroma::C422,
            ChromaSampling::Yuv444 => Chroma::C444,
        };
        let frame = VideoFrame {
            width: w as u32,
            height: h as u32,
            data: PixelData::Yuv8 { planes: [plane(f.y().data()), plane(f.u().data()), plane(f.v().data())], chroma, alpha: None },
            color: color(),
            par: (1, 1),
            pts: Tick::from_rational(i64::from(display), self.rate.den, self.rate.num),
            layout: Default::default(),
        };
        self.pending.insert(display, DecodedFrame { pts: i64::from(display), frame, draft: false });
        out.extend(self.drain_ready());
        Ok(out)
    }

    fn flush(&mut self) -> Vec<DecodedFrame> {
        self.take_all()
    }

    fn reset(&mut self) {
        self.inner = None;
        self.pending.clear();
        self.next_display = 0;
    }

    fn name(&self) -> &str {
        "CFA4 Nintendo HVQM4"
    }
}

struct Hvqm4Video<'a>(&'a Hvqm4Source);

impl VideoSamples for Hvqm4Video<'_> {
    fn count(&self) -> usize {
        self.0.packets.len()
    }
    fn pts(&self, i: usize) -> i64 {
        self.0.packets.get(i).map_or(0, |p| i64::from(p.display_index))
    }
    fn sync_before(&self, i: usize) -> usize {
        self.0.block_start.get(i).copied().unwrap_or(0)
    }
    fn sample_at(&self, t: i64) -> Option<usize> {
        let n = self.0.by_display.len();
        (n > 0).then(|| self.0.by_display[t.clamp(0, n as i64 - 1) as usize])
    }
    fn read(&self, i: usize) -> Result<Vec<u8>> {
        let p = self.0.packets.get(i).ok_or_else(|| CodecError::Container("frame index out of range".into()))?;
        let mut v = Vec::with_capacity(PREFIX + p.len);
        v.push(match p.kind {
            FrameType::I => 0,
            FrameType::P => 1,
            FrameType::B => 2,
        });
        v.extend_from_slice(&p.display_index.to_be_bytes());
        v.extend_from_slice(&p.block_first.to_be_bytes());
        v.extend_from_slice(p.of(&self.0.bytes));
        Ok(v)
    }
    fn sample_size(&self, i: usize) -> Option<u64> {
        self.0.packets.get(i).map(|p| (PREFIX + p.len) as u64)
    }
    fn make_decoder(&self) -> Result<Box<dyn VideoDecoder>> {
        Ok(Box::new(Hvqm4Decoder::new(self.0.header, self.0.rate)))
    }
}

impl MediaSource for Hvqm4Source {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    fn video_frame(&self, req: FrameRequest) -> std::result::Result<Arc<VideoFrame>, MediaError> {
        let t = req.time.max(Tick::ZERO);
        let target = self.rate.frame_at(t);
        let late = cfa4_media::cancel::catch_up().map(|m| self.rate.frame_at(t - m));
        Ok(self.cache.frame_late(&Hvqm4Video(self), target, late)?)
    }

    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> std::result::Result<AudioBuffer, MediaError> {
        let a = self.audio.as_ref().ok_or(MediaError::NoStream("audio"))?;
        cfa4_media::validate_audio_buffer_shape(2, frames)?;
        crate::audio::read_resampled(&a.samples, a.rate, start, frames, sample_rate)
    }
}

pub fn opener(name: &str, bytes: Arc<[u8]>) -> Option<std::result::Result<SharedSource, MediaError>> {
    if !sniff(&bytes) {
        return None;
    }
    Some(Hvqm4Source::open(name, bytes).map(|s| Arc::new(s) as SharedSource).map_err(Into::into))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_and_garbage() {
        assert!(!sniff(b""));
        assert!(!sniff(b"RIFF\0\0\0\0AVI "));
        assert!(sniff(b"HVQM4 1.5\0\0\0\0\0\0\0"));
        assert!(opener("x.h4m", Arc::from(&b"HVQM4 1.5\0\0\0\0\0\0\0\0\0\0\0"[..])).is_some_and(|r| r.is_err()));
    }
}
