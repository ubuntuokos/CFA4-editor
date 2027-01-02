//! The mock provider (CFA4-DECKLINK-001 F1a.4): a deterministic signal source for the CI, with no
//! hardware and no clock. It gives 10-bit 4:2:2 test pictures, a running RP 188 time code (also
//! drop frame), 1 to 16 channels of 24-bit PCM at 48 kHz in the exact cadence of the frame rate
//! (29.97 Hz: 1602 and 1601 samples), one ancillary packet per frame, and, on request, dropped
//! frames, a signal loss and a format change. The same configuration always gives the same frames,
//! so a recording of it can be compared bit for bit.
//!
//! `next` never sleeps and ignores its timeout: a test or the recorder pulls frames as fast as it
//! wants (`MockConfig::frames` ends the stream). Nothing here panics or allocates from an
//! unchecked size.

use std::sync::Arc;
use std::time::Duration;

use cfa4_anc::{AncLocation, AncPacket, AncStream};
use cfa4_color::ColorInfo;
use cfa4_frame::{Chroma, FrameLayout, PixelData, VideoFrame};
use cfa4_time::Tick;

use crate::{
    AncCaps, AudioCaps, Availability, Capabilities, CaptureError, CaptureStats, CaptureStream, CapturedFrame, Connector, DeviceEvent, DeviceId, DeviceInfo,
    DeviceProvider, Direction, DuplexCaps, FrameClocks, FrameFlags, FrameTimecode, HdrCaps, InputConfig, ModeSupport, OutputConfig, PcmBlock, PixelFormat,
    PlayoutStream, ProviderKind, Result, Support, SyncCaps, TimecodeSource, VideoMode,
};

/// The audio sample rate of the mock signal.
pub const SAMPLE_RATE: u32 = 48_000;
/// The most audio channels the mock gives.
pub const MAX_CHANNELS: u16 = 16;
/// The largest picture edge the mock draws (a test pattern for 8K would be megabytes per frame).
pub const MAX_EDGE: u32 = 4096;

/// What the mock signal does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockConfig {
    /// The persistent device name (the `DeviceId`).
    pub name: String,
    pub mode: VideoMode,
    /// Audio channels, 1 to [`MAX_CHANNELS`].
    pub channels: u16,
    /// Time code of frame 0: hours, minutes, seconds, frames.
    pub start_timecode: (u8, u8, u8, u8),
    /// Drop-frame counting (only 29.97 and 59.94 Hz).
    pub drop_frame: bool,
    /// Frame numbers the provider drops (they are skipped; the next frame reports how many).
    pub drop_seqs: Vec<u64>,
    /// From this frame number on the signal has `mode` instead.
    pub format_change: Option<(u64, VideoMode)>,
    /// `(first frame, count)`: frames without a signal (no video, `no_signal` flag).
    pub signal_loss: Option<(u64, u64)>,
    /// The stream ends after this many frame numbers (`None`: endless).
    pub frames: Option<u64>,
    /// Extra ancillary packets: each is added to the frame with that number (a known AFD or
    /// caption sequence for the tests of the ANC paths; the signal has none of its own).
    pub anc_script: Vec<(u64, AncPacket)>,
}

impl MockConfig {
    /// A 1080p25 signal with two audio channels, time code from 01:00:00:00.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            mode: VideoMode { width: 1920, height: 1080, rate_num: 25, rate_den: 1, interlaced: false },
            channels: 2,
            start_timecode: (1, 0, 0, 0),
            drop_frame: false,
            drop_seqs: Vec::new(),
            format_change: None,
            signal_loss: None,
            frames: None,
            anc_script: Vec::new(),
        }
    }

    fn check(&self) -> Result<()> {
        let bad = |what: &str| Err(CaptureError::Unsupported(format!("mock signal: {what}")));
        for m in std::iter::once(&self.mode).chain(self.format_change.iter().map(|(_, m)| m)) {
            if m.width == 0 || m.height == 0 || m.width > MAX_EDGE || m.height > MAX_EDGE || m.width % 2 != 0 {
                return bad("picture size");
            }
            if m.rate_num == 0 || m.rate_den == 0 {
                return bad("frame rate");
            }
        }
        if !(1..=MAX_CHANNELS).contains(&self.channels) {
            return bad("channel count");
        }
        if self.drop_frame && !matches!((self.mode.rate_num, self.mode.rate_den), (30000, 1001) | (60000, 1001)) {
            return bad("drop frame needs 29.97 or 59.94 Hz");
        }
        Ok(())
    }
}

/// The mock provider: one device.
pub struct MockProvider {
    cfg: MockConfig,
    announced: bool,
}

impl MockProvider {
    pub fn new(cfg: MockConfig) -> Self {
        Self { cfg, announced: false }
    }

    fn id(&self) -> DeviceId {
        DeviceId { provider: ProviderKind::Mock, persistent: self.cfg.name.clone() }
    }
}

fn connector() -> Connector {
    Connector { kind: "sdi".into(), index: 0, direction: Direction::Input }
}

impl DeviceProvider for MockProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Mock
    }

    fn available(&self) -> Availability {
        Availability::Ready { api_version: "mock-1".into() }
    }

    fn devices(&mut self) -> Result<Vec<DeviceInfo>> {
        self.cfg.check()?;
        let all = Support { hardware: true, api: true, pipeline: true };
        let caps = Capabilities {
            inputs: vec![connector()],
            outputs: Vec::new(),
            modes: vec![ModeSupport { mode: self.cfg.mode, direction: Direction::Input, format: PixelFormat::Yuv10V210, support: all }],
            audio: AudioCaps { max_channels: self.cfg.channels, sample_rate: SAMPLE_RATE },
            anc: AncCaps { input: true, output: false },
            hdr: HdrCaps::default(),
            sync: SyncCaps::default(),
            keyer: None,
            duplex: DuplexCaps::default(),
        };
        Ok(vec![DeviceInfo { id: self.id(), name: format!("Mock {}", self.cfg.name), capabilities: caps }])
    }

    fn open_input(&mut self, id: &DeviceId, _cfg: &InputConfig) -> Result<Box<dyn CaptureStream>> {
        if *id != self.id() {
            return Err(CaptureError::DeviceNotFound(id.persistent.clone()));
        }
        self.cfg.check()?;
        Ok(Box::new(MockStream::new(self.cfg.clone())))
    }

    fn open_output(&mut self, id: &DeviceId, _cfg: &OutputConfig) -> Result<Box<dyn PlayoutStream>> {
        if *id != self.id() {
            return Err(CaptureError::DeviceNotFound(id.persistent.clone()));
        }
        Err(CaptureError::Unsupported("the mock device has no output".into()))
    }

    fn poll_events(&mut self) -> Vec<DeviceEvent> {
        if std::mem::replace(&mut self.announced, true) { Vec::new() } else { vec![DeviceEvent::Added(self.id())] }
    }
}

/// An open mock input.
pub struct MockStream {
    cfg: MockConfig,
    next_seq: u64,
    running: bool,
    stats: CaptureStats,
    /// Frames dropped since the last delivered frame.
    pending_drops: u32,
    /// Audio samples delivered before the current frame (for the exact cadence).
    mode_start_seq: u64,
}

impl MockStream {
    fn new(cfg: MockConfig) -> Self {
        Self { cfg, next_seq: 0, running: false, stats: CaptureStats::default(), pending_drops: 0, mode_start_seq: 0 }
    }

    fn mode_at(&self, seq: u64) -> VideoMode {
        match self.cfg.format_change {
            Some((at, m)) if seq >= at => m,
            _ => self.cfg.mode,
        }
    }

    fn no_signal(&self, seq: u64) -> bool {
        matches!(self.cfg.signal_loss, Some((first, count)) if seq >= first && seq - first < count)
    }
}

impl CaptureStream for MockStream {
    fn start(&mut self) -> Result<()> {
        self.running = true;
        Ok(())
    }

    fn next(&mut self, _timeout: Duration) -> Result<Option<CapturedFrame>> {
        if !self.running {
            return Err(CaptureError::Provider("the mock input is not started".into()));
        }
        loop {
            let seq = self.next_seq;
            if self.cfg.frames.is_some_and(|n| seq >= n) {
                return Ok(None);
            }
            self.next_seq = seq.checked_add(1).ok_or_else(|| CaptureError::Provider("frame numbers exhausted".into()))?;
            if self.cfg.drop_seqs.contains(&seq) {
                self.pending_drops = self.pending_drops.saturating_add(1);
                self.stats.dropped += 1;
                continue;
            }
            let mode = self.mode_at(seq);
            let format_changed = matches!(self.cfg.format_change, Some((at, _)) if at == seq);
            if format_changed {
                self.mode_start_seq = seq;
            }
            let no_signal = self.no_signal(seq);
            let frame = build(&self.cfg, mode, seq, self.mode_start_seq, no_signal, format_changed, std::mem::take(&mut self.pending_drops))?;
            self.stats.received += 1;
            return Ok(Some(frame));
        }
    }

    fn stats(&self) -> CaptureStats {
        self.stats
    }

    fn stop(&mut self) -> Result<()> {
        self.running = false;
        Ok(())
    }
}

/// Samples of frame `n` at `rate`: the difference of the exact running totals, so the cadence
/// is 1602/1601 at 29.97 Hz and the total is exact.
pub fn audio_samples(mode: &VideoMode, n: u64) -> u64 {
    let total = |k: u64| (u128::from(k) * u128::from(SAMPLE_RATE) * u128::from(mode.rate_den) / u128::from(mode.rate_num)) as u64;
    total(n + 1) - total(n)
}

/// Samples of the frames before frame `n`.
fn audio_before(mode: &VideoMode, n: u64) -> u64 {
    (u128::from(n) * u128::from(SAMPLE_RATE) * u128::from(mode.rate_den) / u128::from(mode.rate_num)) as u64
}

/// The time code of frame `n` after `start`, counted in whole frames (drop-frame per SMPTE 12M).
pub fn timecode_at(mode: &VideoMode, start: (u8, u8, u8, u8), drop_frame: bool, n: u64) -> FrameTimecode {
    let fps = u64::from(mode.rate_num).div_ceil(u64::from(mode.rate_den)).max(1);
    let (h, m, s, f) = start;
    let start_frames = ((u64::from(h) * 60 + u64::from(m)) * 60 + u64::from(s)) * fps + u64::from(f);
    let mut count = start_frames + n;
    if drop_frame {
        // 2 frames per minute at 30 Hz, 4 at 60 Hz, except every tenth minute
        let drop = fps / 15;
        let per_min = fps * 60 - drop;
        let per_10min = per_min * 10 + drop;
        let (tens, rest) = (count / per_10min, count % per_10min);
        count += drop * 9 * tens;
        if rest >= drop {
            count += drop * ((rest - drop) / per_min);
        }
    }
    let ff = (count % fps) as u8;
    let ss = ((count / fps) % 60) as u8;
    let mm = ((count / (fps * 60)) % 60) as u8;
    let hh = ((count / (fps * 3600)) % 24) as u8;
    FrameTimecode { hours: hh, minutes: mm, seconds: ss, frames: ff, drop_frame, source: TimecodeSource::Rp188Ltc }
}

fn build(cfg: &MockConfig, mode: VideoMode, seq: u64, mode_start: u64, no_signal: bool, format_changed: bool, dropped: u32) -> Result<CapturedFrame> {
    let (w, h) = (mode.width as usize, mode.height as usize);
    let video = if no_signal { None } else { Some(picture(w, h, seq, mode)) };
    let n = audio_samples(&mode, seq - mode_start);
    let first = audio_before(&mode, seq - mode_start);
    let channels = usize::from(cfg.channels);
    let count = usize::try_from(n).map_err(|_| CaptureError::Provider("audio block too large".into()))?;
    let mut interleaved = Vec::with_capacity(count * channels);
    for i in 0..n {
        let global = first + i;
        for c in 0..channels {
            interleaved.push(((global * 37 + c as u64 * 1001) % 0x7F_FFFF) as i32 - 0x40_0000);
        }
    }
    let tc = timecode_at(&mode, cfg.start_timecode, cfg.drop_frame, seq);
    let anc = AncPacket::new(
        0x60,
        0x60,
        AncLocation { line: 9, horizontal_offset: 0, stream: AncStream::Luma },
        vec![tc.hours, tc.minutes, tc.seconds, tc.frames, seq as u8],
    )
    .map_err(|e| CaptureError::Provider(e.to_string()))?;
    let stream = Tick::from_rational(seq as i64, i64::from(mode.rate_den), i64::from(mode.rate_num));
    Ok(CapturedFrame {
        seq,
        mode,
        video,
        audio: Some(PcmBlock { sample_rate: SAMPLE_RATE, channels: cfg.channels, bits: 24, interleaved }),
        timecode: Some(tc),
        anc: std::iter::once(anc).chain(cfg.anc_script.iter().filter(|(n, _)| *n == seq).map(|(_, p)| p.clone())).collect(),
        hdr: None,
        clocks: FrameClocks {
            stream,
            hw_reference_ns: Some(stream.0.max(0) as u64 / 254_016),
            host_monotonic_ns: stream.0.max(0) as u64 / 254_016,
            tai_ns: None,
        },
        flags: FrameFlags { no_signal, format_changed, dropped, late: false },
    })
}

/// A 10-bit 4:2:2 test picture: a moving luma ramp with colour bars in the chroma. A function of
/// the frame number only.
fn picture(w: usize, h: usize, seq: u64, mode: VideoMode) -> VideoFrame {
    let cw = w / 2;
    let shift = (seq % 1024) as usize;
    let mut y = Vec::with_capacity(w * h);
    for row in 0..h {
        for x in 0..w {
            y.push(((x + row + shift) % 1024) as u16);
        }
    }
    let mut cb = Vec::with_capacity(cw * h);
    let mut cr = Vec::with_capacity(cw * h);
    for _ in 0..h {
        for x in 0..cw {
            let bar = (x * 8 / cw.max(1)) as u16;
            cb.push(64 + bar * 112);
            cr.push(960 - bar * 112);
        }
    }
    VideoFrame {
        width: mode.width,
        height: mode.height,
        data: PixelData::Yuv16 { planes: [Arc::new(y), Arc::new(cb), Arc::new(cr)], chroma: Chroma::C422, bits: 10, alpha: None },
        color: ColorInfo::REC709,
        par: (1, 1),
        pts: Tick::from_rational(seq as i64, i64::from(mode.rate_den), i64::from(mode.rate_num)),
        layout: FrameLayout::default(),
    }
}

#[cfg(test)]
mod tests;
