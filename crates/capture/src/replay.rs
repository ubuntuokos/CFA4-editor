//! The replay provider (CFA4-DECKLINK-001 F1a.5): a recorded signal played back as a device, so a
//! capture from real hardware (or from the mock) becomes a regression source for the CI.
//!
//! The file format is `CFA4CAP1`, little-endian: a 36-byte header (magic, version, picture size,
//! frame rate, interlacing, audio channels, sample rate) and then records, each `record_len` u32
//! followed by `seq`, flags, dropped count, time code, ancillary block (`cfa4-anc`), 24-bit PCM
//! as `i32` and the picture as packed `v210`. One mode per file. [`ReplayWriter`] writes it,
//! [`ReplayProvider`] plays it; frames come back exactly as they were recorded, gaps in `seq`
//! included.
//!
//! The file is not trusted: every length is bounded and checked before anything is allocated, a
//! cut or damaged file is an error value, never a panic.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cfa4_color::ColorInfo;
use cfa4_frame::{Chroma, FrameLayout, PixelData, VideoFrame};
use cfa4_time::Tick;

use crate::pixel;
use crate::{
    AncCaps, AudioCaps, Availability, Capabilities, CaptureError, CaptureStats, CaptureStream, CapturedFrame, Connector, DeviceEvent, DeviceId, DeviceInfo,
    DeviceProvider, Direction, DuplexCaps, FrameClocks, FrameFlags, FrameTimecode, HdrCaps, InputConfig, ModeSupport, OutputConfig, PcmBlock, PixelFormat,
    PlayoutStream, ProviderKind, Result, Support, SyncCaps, TimecodeSource, VideoMode,
};

/// First eight bytes of a recording.
pub const MAGIC: &[u8; 8] = b"CFA4CAP1";
/// The format version this build writes and reads.
pub const VERSION: u32 = 1;
/// The largest record accepted, in bytes (a 4K picture in v210 is about 22 MB).
pub const MAX_RECORD: u32 = 256 * 1024 * 1024;
const HEADER: usize = 36;
const MAX_EDGE: u32 = 8192;
const MAX_CHANNELS: u16 = 64;

const FLAG_NO_SIGNAL: u8 = 1;
const FLAG_FORMAT_CHANGED: u8 = 2;

fn bad<T>(what: impl Into<String>) -> Result<T> {
    Err(CaptureError::Provider(format!("recording: {}", what.into())))
}

fn io_err(e: std::io::Error) -> CaptureError {
    CaptureError::Provider(format!("recording: {e}"))
}

/// The fixed properties of a recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayHeader {
    pub mode: VideoMode,
    pub channels: u16,
    pub sample_rate: u32,
}

impl ReplayHeader {
    fn check(&self) -> Result<()> {
        let m = &self.mode;
        if m.width == 0 || m.height == 0 || m.width > MAX_EDGE || m.height > MAX_EDGE || m.rate_num == 0 || m.rate_den == 0 {
            return bad("picture size or frame rate out of range");
        }
        if self.channels > MAX_CHANNELS || self.sample_rate == 0 {
            return bad("audio parameters out of range");
        }
        Ok(())
    }

    fn encode(&self) -> [u8; HEADER] {
        let mut h = [0u8; HEADER];
        h[0..8].copy_from_slice(MAGIC);
        h[8..12].copy_from_slice(&VERSION.to_le_bytes());
        h[12..16].copy_from_slice(&self.mode.width.to_le_bytes());
        h[16..20].copy_from_slice(&self.mode.height.to_le_bytes());
        h[20..24].copy_from_slice(&self.mode.rate_num.to_le_bytes());
        h[24..28].copy_from_slice(&self.mode.rate_den.to_le_bytes());
        h[28] = u8::from(self.mode.interlaced);
        h[30..32].copy_from_slice(&self.channels.to_le_bytes());
        h[32..36].copy_from_slice(&self.sample_rate.to_le_bytes());
        h
    }

    fn read(r: &mut impl Read) -> Result<Self> {
        let mut h = [0u8; HEADER];
        r.read_exact(&mut h).map_err(|_| CaptureError::Provider("recording: file is shorter than its header".into()))?;
        if &h[0..8] != MAGIC {
            return bad("not a CFA4 recording (magic)");
        }
        let u32_at = |at: usize| u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
        if u32_at(8) != VERSION {
            return bad(format!("version {} is not supported", u32_at(8)));
        }
        let header = Self {
            mode: VideoMode { width: u32_at(12), height: u32_at(16), rate_num: u32_at(20), rate_den: u32_at(24), interlaced: h[28] != 0 },
            channels: u16::from_le_bytes([h[30], h[31]]),
            sample_rate: u32_at(32),
        };
        header.check()?;
        Ok(header)
    }
}

/// Writes a recording from captured frames (of the mock, or of a real device in F1b).
pub struct ReplayWriter<W: Write> {
    out: W,
    header: ReplayHeader,
}

impl<W: Write> ReplayWriter<W> {
    pub fn new(mut out: W, header: ReplayHeader) -> Result<Self> {
        header.check()?;
        out.write_all(&header.encode()).map_err(io_err)?;
        Ok(Self { out, header })
    }

    /// Appends a frame. The picture must be 10-bit 4:2:2 of the recording's size (or absent).
    pub fn write_frame(&mut self, f: &CapturedFrame) -> Result<()> {
        let m = &self.header.mode;
        let mut rec: Vec<u8> = Vec::new();
        rec.extend_from_slice(&f.seq.to_le_bytes());
        rec.push((u8::from(f.flags.no_signal) * FLAG_NO_SIGNAL) | (u8::from(f.flags.format_changed) * FLAG_FORMAT_CHANGED));
        rec.extend_from_slice(&f.flags.dropped.to_le_bytes());
        match &f.timecode {
            Some(t) => rec.extend_from_slice(&[1, t.hours, t.minutes, t.seconds, t.frames, u8::from(t.drop_frame)]),
            None => rec.extend_from_slice(&[0; 6]),
        }
        let anc = cfa4_anc::encode_block(&f.anc);
        rec.extend_from_slice(&(anc.len() as u32).to_le_bytes());
        rec.extend_from_slice(&anc);
        let samples: &[i32] = f.audio.as_ref().map_or(&[], |a| a.interleaved.as_slice());
        if self.header.channels == 0 && !samples.is_empty() || self.header.channels > 0 && !samples.len().is_multiple_of(usize::from(self.header.channels)) {
            return bad("audio block does not match the channel count");
        }
        rec.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        for s in samples {
            rec.extend_from_slice(&s.to_le_bytes());
        }
        let video = match &f.video {
            None => Vec::new(),
            Some(v) => {
                let PixelData::Yuv16 { planes, chroma: Chroma::C422, bits: 10, alpha: None } = &v.data else {
                    return bad("the picture must be 10-bit 4:2:2");
                };
                if (v.width, v.height) != (m.width, m.height) {
                    return bad("the picture size differs from the recording's");
                }
                pixel::pack_yuv422(PixelFormat::Yuv10V210, m.width, m.height, [&planes[0], &planes[1], &planes[2]])?
            }
        };
        rec.extend_from_slice(&(video.len() as u32).to_le_bytes());
        rec.extend_from_slice(&video);
        let len = u32::try_from(rec.len()).ok().filter(|n| *n <= MAX_RECORD).ok_or_else(|| CaptureError::Provider("recording: record too large".into()))?;
        self.out.write_all(&len.to_le_bytes()).map_err(io_err)?;
        self.out.write_all(&rec).map_err(io_err)
    }

    /// Flushes and returns the sink.
    pub fn finish(mut self) -> Result<W> {
        self.out.flush().map_err(io_err)?;
        Ok(self.out)
    }
}

/// Reads records of a recording one at a time.
struct Records<R: Read> {
    input: R,
    header: ReplayHeader,
}

/// A cursor over one record's bytes; every read is checked.
struct Cur<'a>(&'a [u8]);

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.0.len() {
            return bad("record is cut short");
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

impl<R: Read> Records<R> {
    /// The next frame, `None` at the end of the file. A file cut inside a record is an error.
    fn next(&mut self) -> Result<Option<CapturedFrame>> {
        let mut len = [0u8; 4];
        match self.input.read(&mut len[..1]).map_err(io_err)? {
            0 => return Ok(None),
            _ => self.input.read_exact(&mut len[1..]).map_err(|_| CaptureError::Provider("recording: record is cut short".into()))?,
        }
        let len = u32::from_le_bytes(len);
        if len > MAX_RECORD {
            return bad(format!("record of {len} bytes is larger than {MAX_RECORD}"));
        }
        let mut rec = vec![0u8; len as usize];
        self.input.read_exact(&mut rec).map_err(|_| CaptureError::Provider("recording: record is cut short".into()))?;
        let mut c = Cur(&rec);
        let seq = u64::from_le_bytes(c.take(8)?.try_into().map_err(|_| CaptureError::Provider("recording: bad record".into()))?);
        let flags = c.take(1)?[0];
        let dropped = c.u32()?;
        let t = c.take(6)?;
        let timecode = (t[0] == 1).then_some(FrameTimecode {
            hours: t[1],
            minutes: t[2],
            seconds: t[3],
            frames: t[4],
            drop_frame: t[5] != 0,
            source: TimecodeSource::Rp188Ltc,
        });
        let anc_len = c.u32()? as usize;
        let anc = cfa4_anc::decode_block(c.take(anc_len)?).map_err(|e| CaptureError::Provider(format!("recording: {e}")))?;
        let n = c.u32()? as usize;
        let channels = self.header.channels;
        if n > 0 && (channels == 0 || !n.is_multiple_of(usize::from(channels))) {
            return bad("audio block does not match the channel count");
        }
        let raw = c.take(n.checked_mul(4).ok_or_else(|| CaptureError::Provider("recording: bad audio length".into()))?)?;
        let interleaved: Vec<i32> = raw.chunks_exact(4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let audio = (!interleaved.is_empty()).then_some(PcmBlock { sample_rate: self.header.sample_rate, channels, bits: 24, interleaved });
        let video_len = c.u32()? as usize;
        let mode = self.header.mode;
        let video = if video_len == 0 {
            None
        } else {
            let y = pixel::unpack_yuv422(PixelFormat::Yuv10V210, mode.width, mode.height, c.take(video_len)?)?;
            let [py, pcb, pcr] = y.planes;
            let pts = frame_time(&mode, seq);
            Some(VideoFrame {
                width: mode.width,
                height: mode.height,
                data: PixelData::Yuv16 { planes: [Arc::new(py), Arc::new(pcb), Arc::new(pcr)], chroma: Chroma::C422, bits: 10, alpha: None },
                color: ColorInfo::REC709,
                par: (1, 1),
                pts,
                layout: FrameLayout::default(),
            })
        };
        let stream = frame_time(&mode, seq);
        let ns = u64::try_from(stream.0).unwrap_or(0) / 254_016;
        Ok(Some(CapturedFrame {
            seq,
            mode,
            video,
            audio,
            timecode,
            anc,
            hdr: None,
            clocks: FrameClocks { stream, hw_reference_ns: Some(ns), host_monotonic_ns: ns, tai_ns: None },
            flags: FrameFlags { no_signal: flags & FLAG_NO_SIGNAL != 0, format_changed: flags & FLAG_FORMAT_CHANGED != 0, dropped, late: false },
        }))
    }
}

fn frame_time(mode: &VideoMode, seq: u64) -> Tick {
    Tick::from_rational(i64::try_from(seq).unwrap_or(i64::MAX), i64::from(mode.rate_den), i64::from(mode.rate_num))
}

/// A recording played as one device.
pub struct ReplayProvider {
    path: PathBuf,
    name: String,
    announced: bool,
}

impl ReplayProvider {
    pub fn new(path: impl Into<PathBuf>, name: &str) -> Self {
        Self { path: path.into(), name: name.to_string(), announced: false }
    }

    fn id(&self) -> DeviceId {
        DeviceId { provider: ProviderKind::Replay, persistent: self.name.clone() }
    }

    fn header(&self) -> Result<ReplayHeader> {
        ReplayHeader::read(&mut File::open(&self.path).map_err(io_err)?)
    }
}

impl DeviceProvider for ReplayProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Replay
    }

    fn available(&self) -> Availability {
        match self.header() {
            Ok(_) => Availability::Ready { api_version: format!("cfa4cap-{VERSION}") },
            Err(e) => Availability::Failed { reason: e.to_string() },
        }
    }

    fn devices(&mut self) -> Result<Vec<DeviceInfo>> {
        let h = self.header()?;
        let all = Support { hardware: true, api: true, pipeline: true };
        let caps = Capabilities {
            inputs: vec![Connector { kind: "file".into(), index: 0, direction: Direction::Input }],
            outputs: Vec::new(),
            modes: vec![ModeSupport { mode: h.mode, direction: Direction::Input, format: PixelFormat::Yuv10V210, support: all }],
            audio: AudioCaps { max_channels: h.channels, sample_rate: h.sample_rate },
            anc: AncCaps { input: true, output: false },
            hdr: HdrCaps::default(),
            sync: SyncCaps::default(),
            keyer: None,
            duplex: DuplexCaps::default(),
        };
        Ok(vec![DeviceInfo { id: self.id(), name: format!("Replay {}", self.name), capabilities: caps }])
    }

    fn open_input(&mut self, id: &DeviceId, _cfg: &InputConfig) -> Result<Box<dyn CaptureStream>> {
        if *id != self.id() {
            return Err(CaptureError::DeviceNotFound(id.persistent.clone()));
        }
        let mut file = BufReader::new(File::open(&self.path).map_err(io_err)?);
        let header = ReplayHeader::read(&mut file)?;
        Ok(Box::new(ReplayStream { records: Records { input: file, header }, running: false, stats: CaptureStats::default() }))
    }

    fn open_output(&mut self, id: &DeviceId, _cfg: &OutputConfig) -> Result<Box<dyn PlayoutStream>> {
        if *id != self.id() {
            return Err(CaptureError::DeviceNotFound(id.persistent.clone()));
        }
        Err(CaptureError::Unsupported("a recording has no output".into()))
    }

    fn poll_events(&mut self) -> Vec<DeviceEvent> {
        if std::mem::replace(&mut self.announced, true) { Vec::new() } else { vec![DeviceEvent::Added(self.id())] }
    }
}

/// A recording being played; ends with `Ok(None)` at the end of the file.
pub struct ReplayStream<R: Read + Send> {
    records: Records<R>,
    running: bool,
    stats: CaptureStats,
}

impl<R: Read + Send> ReplayStream<R> {
    /// Plays a recording from any reader (tests use memory).
    pub fn from_reader(mut input: R) -> Result<Self> {
        let header = ReplayHeader::read(&mut input)?;
        Ok(Self { records: Records { input, header }, running: false, stats: CaptureStats::default() })
    }
}

impl<R: Read + Send> CaptureStream for ReplayStream<R> {
    fn start(&mut self) -> Result<()> {
        self.running = true;
        Ok(())
    }

    fn next(&mut self, _timeout: Duration) -> Result<Option<CapturedFrame>> {
        if !self.running {
            return Err(CaptureError::Provider("the recording is not started".into()));
        }
        let f = self.records.next()?;
        if let Some(f) = &f {
            self.stats.received += 1;
            self.stats.dropped += u64::from(f.flags.dropped);
        }
        Ok(f)
    }

    fn stats(&self) -> CaptureStats {
        self.stats
    }

    fn stop(&mut self) -> Result<()> {
        self.running = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
