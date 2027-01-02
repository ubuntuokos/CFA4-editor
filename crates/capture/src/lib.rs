//! The device-independent capture and playout interface (layer L1, CFA4-DECKLINK-001 F0.5, plan 5.1).
//!
//! A hardware provider (DeckLink, later ST 2110, plus the mock and replay providers of F1a) only
//! gives and takes pictures, sound, timecode, ancillary data, HDR metadata, clocks and events.
//! Buffers, encoding, files and projects belong to the recorder (`cfa4-ingest`) and the engine.
//!
//! This is the skeleton: the types and the three traits, so the recorder and the control commands can
//! be written against them. No provider, no `unsafe`, no threads. Every fallible function returns a
//! [`Result`]; a provider never panics (`docs/rules/never-crash.md` §0).

pub mod mock;
pub mod pixel;
pub mod protocol;
pub mod replay;

use std::time::Duration;

use cfa4_anc::AncPacket;
use cfa4_frame::VideoFrame;
use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// Why a call failed. A device problem is a value, never a panic.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CaptureError {
    #[error("device not found: {0}")]
    DeviceNotFound(String),
    #[error("device busy: {0}")]
    DeviceBusy(String),
    #[error("mode or pixel format not supported: {0}")]
    Unsupported(String),
    #[error("no signal")]
    NoSignal,
    #[error("timed out")]
    Timeout,
    #[error("provider error: {0}")]
    Provider(String),
}

pub type Result<T> = std::result::Result<T, CaptureError>;

/// Which provider owns a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    DeckLink,
    St2110,
    Mock,
    Replay,
}

/// A device; `persistent` survives a re-plug and a restart (not a bus address).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceId {
    pub provider: ProviderKind,
    pub persistent: String,
}

/// A feature is offered only if the hardware, the vendor API and the CFA4 path can all do it (spec 5.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Support {
    pub hardware: bool,
    pub api: bool,
    pub pipeline: bool,
}

impl Support {
    /// True only when all three agree.
    pub fn usable(self) -> bool {
        self.hardware && self.api && self.pipeline
    }
}

/// Pixel formats of the capture and playout path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PixelFormat {
    Yuv8Uyvy,
    Yuv10V210,
    Rgb10R210,
    Rgb10R10l,
    Rgb12R12l,
    Bgra8,
    Argb8,
}

/// A video mode: size, frame rate as a fraction, interlacing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMode {
    pub width: u32,
    pub height: u32,
    pub rate_num: u32,
    pub rate_den: u32,
    pub interlaced: bool,
}

/// The largest picture edge the contract accepts (16K).
pub const MAX_EDGE: u32 = 16384;
/// The most audio channels of a block (a DeckLink card has up to 64).
pub const MAX_AUDIO_CHANNELS: u16 = 64;

impl VideoMode {
    /// A mode from a device or a command is hostile input: no empty or huge picture, no zero in
    /// the frame rate. Frames per second are `rate_num / rate_den`.
    pub fn validate(&self) -> Result<()> {
        let bad = |what: &str| Err(CaptureError::Unsupported(format!("video mode: {what}")));
        if self.width == 0 || self.height == 0 || self.width > MAX_EDGE || self.height > MAX_EDGE {
            return bad("picture size");
        }
        if self.rate_num == 0 || self.rate_den == 0 {
            return bad("frame rate");
        }
        Ok(())
    }

    /// The duration of one frame on the `Tick` time scale (a field pair counts as one frame).
    pub fn frame_ticks(&self) -> Result<Tick> {
        self.validate()?;
        Ok(Tick::from_units(i64::from(self.rate_den), i64::from(self.rate_num)))
    }
}

/// Direction of a mode or connector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Input,
    Output,
}

/// A physical connector (`kind` is a label such as `sdi`, `hdmi`, `reference`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connector {
    pub kind: String,
    pub index: u32,
    pub direction: Direction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeSupport {
    pub mode: VideoMode,
    pub direction: Direction,
    pub format: PixelFormat,
    pub support: Support,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioCaps {
    pub max_channels: u16,
    pub sample_rate: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AncCaps {
    pub input: bool,
    pub output: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HdrCaps {
    pub input: bool,
    pub output: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncCaps {
    pub reference_input: bool,
    pub genlock: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyerCaps {
    pub internal: bool,
    pub external: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplexCaps {
    pub full_duplex: bool,
}

/// What a device can do.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub inputs: Vec<Connector>,
    pub outputs: Vec<Connector>,
    pub modes: Vec<ModeSupport>,
    pub audio: AudioCaps,
    pub anc: AncCaps,
    pub hdr: HdrCaps,
    pub sync: SyncCaps,
    pub keyer: Option<KeyerCaps>,
    pub duplex: DuplexCaps,
}

impl Capabilities {
    /// The modes the hardware, the vendor API and the CFA4 path all support in one direction
    /// (spec 5.4: nothing else is offered).
    pub fn usable_modes(&self, direction: Direction) -> impl Iterator<Item = &ModeSupport> {
        self.modes.iter().filter(move |m| m.direction == direction && m.support.usable())
    }

    /// True when `mode` in `format` is usable in `direction`.
    pub fn supports(&self, direction: Direction, mode: &VideoMode, format: PixelFormat) -> bool {
        self.usable_modes(direction).any(|m| m.mode == *mode && m.format == format)
    }
}

/// A listed device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub name: String,
    pub capabilities: Capabilities,
}

/// Whether a provider can work on this machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    /// The vendor software is missing; `hint` tells the user what to install.
    NotInstalled {
        hint: String,
    },
    Ready {
        api_version: String,
    },
    Failed {
        reason: String,
    },
}

impl Availability {
    /// True when the provider can open devices.
    pub fn is_ready(&self) -> bool {
        matches!(self, Availability::Ready { .. })
    }
}

/// Integer PCM, bit-transparent (also for non-PCM data in AES3, ST 337).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcmBlock {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u8,
    pub interleaved: Vec<i32>,
}

impl PcmBlock {
    /// Checks a block from a provider: 16, 24 or 32 significant bits, 1 to [`MAX_AUDIO_CHANNELS`]
    /// channels, a whole number of sample frames.
    pub fn validate(&self) -> Result<()> {
        let bad = |what: &str| Err(CaptureError::Provider(format!("audio block: {what}")));
        if !matches!(self.bits, 16 | 24 | 32) {
            return bad("bit depth");
        }
        if self.channels == 0 || self.channels > MAX_AUDIO_CHANNELS {
            return bad("channel count");
        }
        if self.sample_rate == 0 {
            return bad("sample rate");
        }
        if !self.interleaved.len().is_multiple_of(usize::from(self.channels)) {
            return bad("not a whole number of sample frames");
        }
        Ok(())
    }

    /// Sample frames (one sample per channel).
    pub fn sample_frames(&self) -> usize {
        self.interleaved.len().checked_div(usize::from(self.channels)).unwrap_or(0)
    }
}

/// Where a timecode value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TimecodeSource {
    Rp188Ltc,
    Rp188Vitc1,
    Rp188Vitc2,
    Vitc,
}

/// A frame's timecode as hours, minutes, seconds, frames with the drop-frame flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameTimecode {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
    pub drop_frame: bool,
    pub source: TimecodeSource,
}

/// Transfer function of the signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Eotf {
    Sdr,
    Pq,
    Hlg,
}

/// HDR signalling of a frame: EOTF, ST 2086 mastering display data, MaxCLL and MaxFALL (all optional).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HdrMetadata {
    pub eotf: Eotf,
    pub max_cll: Option<f32>,
    pub max_fall: Option<f32>,
}

/// The clocks of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameClocks {
    pub stream: Tick,
    pub hw_reference_ns: Option<u64>,
    pub host_monotonic_ns: u64,
    pub tai_ns: Option<u64>,
}

/// Frame status flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameFlags {
    pub no_signal: bool,
    pub format_changed: bool,
    /// Frames the provider dropped before this one.
    pub dropped: u32,
    pub late: bool,
}

/// One captured frame; a gap in `seq` means a dropped frame.
#[derive(Clone, Debug)]
pub struct CapturedFrame {
    pub seq: u64,
    pub mode: VideoMode,
    pub video: Option<VideoFrame>,
    pub audio: Option<PcmBlock>,
    pub timecode: Option<FrameTimecode>,
    pub anc: Vec<AncPacket>,
    pub hdr: Option<HdrMetadata>,
    pub clocks: FrameClocks,
    pub flags: FrameFlags,
}

/// One frame to play out, at a stream time.
#[derive(Clone, Debug)]
pub struct OutFrame {
    pub at: Tick,
    pub video: Option<VideoFrame>,
    pub audio: Option<PcmBlock>,
    pub timecode: Option<FrameTimecode>,
    pub anc: Vec<AncPacket>,
    pub hdr: Option<HdrMetadata>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputConfig {
    pub connector: Connector,
    pub mode: Option<VideoMode>,
    pub format: PixelFormat,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputConfig {
    pub connector: Connector,
    pub mode: VideoMode,
    pub format: PixelFormat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStats {
    pub received: u64,
    pub dropped: u64,
    pub late: u64,
    pub buffer_depth: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayoutStats {
    pub scheduled: u64,
    pub late: u64,
    pub dropped: u64,
    pub underruns: u64,
}

/// A device event (hot-plug, signal changes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceEvent {
    Added(DeviceId),
    Removed(DeviceId),
    SignalLost(DeviceId),
    SignalRestored(DeviceId),
    FormatChanged(DeviceId, VideoMode),
    /// The provider lost this many frames (F1b.8); also counted in `CaptureStats.dropped`.
    FramesDropped(DeviceId, u64),
    /// Another process took the device (Desktop Video Setup or another application); the input
    /// is gone and nothing is taken over by force.
    Busy(DeviceId),
}

/// A source of devices: DeckLink, ST 2110, mock, replay.
pub trait DeviceProvider: Send {
    fn kind(&self) -> ProviderKind;
    fn available(&self) -> Availability;
    fn devices(&mut self) -> Result<Vec<DeviceInfo>>;
    fn open_input(&mut self, id: &DeviceId, cfg: &InputConfig) -> Result<Box<dyn CaptureStream>>;
    fn open_output(&mut self, id: &DeviceId, cfg: &OutputConfig) -> Result<Box<dyn PlayoutStream>>;
    fn poll_events(&mut self) -> Vec<DeviceEvent>;
}

/// An open input.
pub trait CaptureStream: Send {
    fn start(&mut self) -> Result<()>;
    /// The next frame, or `Ok(None)` when none arrived within `timeout`.
    fn next(&mut self, timeout: Duration) -> Result<Option<CapturedFrame>>;
    fn stats(&self) -> CaptureStats;
    fn stop(&mut self) -> Result<()>;
}

/// An open output.
pub trait PlayoutStream: Send {
    fn preroll(&mut self, frames: &[OutFrame]) -> Result<()>;
    fn schedule(&mut self, frame: OutFrame) -> Result<()>;
    fn start_at(&mut self, at: Tick) -> Result<()>;
    fn stats(&self) -> PlayoutStats;
    fn stop(&mut self) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feature_needs_hardware_api_and_pipeline() {
        assert!(Support { hardware: true, api: true, pipeline: true }.usable());
        assert!(!Support { hardware: true, api: true, pipeline: false }.usable());
        assert!(!Support::default().usable());
    }

    #[test]
    fn a_missing_vendor_library_is_availability_not_an_error() {
        let a = Availability::NotInstalled { hint: "install Desktop Video".into() };
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Availability>(&json).unwrap(), a);
    }

    #[test]
    fn capabilities_round_trip() {
        let c = Capabilities {
            modes: vec![ModeSupport {
                mode: VideoMode { width: 1920, height: 1080, rate_num: 25, rate_den: 1, interlaced: false },
                direction: Direction::Input,
                format: PixelFormat::Yuv10V210,
                support: Support { hardware: true, api: true, pipeline: true },
            }],
            ..Capabilities::default()
        };
        assert_eq!(serde_json::from_str::<Capabilities>(&serde_json::to_string(&c).unwrap()).unwrap(), c);
    }

    fn mode(w: u32, h: u32, n: u32, d: u32) -> VideoMode {
        VideoMode { width: w, height: h, rate_num: n, rate_den: d, interlaced: false }
    }

    #[test]
    fn a_hostile_mode_is_refused() {
        assert!(mode(1920, 1080, 25, 1).validate().is_ok());
        for m in [
            mode(0, 1080, 25, 1),
            mode(1920, 0, 25, 1),
            mode(MAX_EDGE + 1, 1080, 25, 1),
            mode(1920, 1080, 0, 1),
            mode(1920, 1080, 25, 0),
            mode(u32::MAX, u32::MAX, u32::MAX, u32::MAX),
        ] {
            assert!(m.validate().is_err(), "{m:?}");
            assert!(m.frame_ticks().is_err(), "{m:?}");
        }
    }

    #[test]
    fn a_frame_lasts_the_exact_fraction_of_a_second() {
        let t = |m: VideoMode| m.frame_ticks().unwrap();
        assert_eq!(t(mode(1920, 1080, 25, 1)), Tick::from_units(1, 25));
        assert_eq!(t(mode(1920, 1080, 30000, 1001)), Tick::from_units(1001, 30000));
        assert!(t(mode(1920, 1080, 30000, 1001)) > t(mode(1920, 1080, 30, 1)));
    }

    #[test]
    fn only_a_mode_all_three_support_is_offered() {
        let m = mode(1920, 1080, 25, 1);
        let yes = Support { hardware: true, api: true, pipeline: true };
        let no_pipeline = Support { pipeline: false, ..yes };
        let c = Capabilities {
            modes: vec![
                ModeSupport { mode: m, direction: Direction::Input, format: PixelFormat::Yuv10V210, support: yes },
                ModeSupport { mode: m, direction: Direction::Input, format: PixelFormat::Rgb12R12l, support: no_pipeline },
                ModeSupport { mode: m, direction: Direction::Output, format: PixelFormat::Yuv10V210, support: no_pipeline },
            ],
            ..Capabilities::default()
        };
        assert_eq!(c.usable_modes(Direction::Input).count(), 1);
        assert!(c.supports(Direction::Input, &m, PixelFormat::Yuv10V210));
        assert!(!c.supports(Direction::Input, &m, PixelFormat::Rgb12R12l));
        assert!(!c.supports(Direction::Output, &m, PixelFormat::Yuv10V210));
        assert!(!c.supports(Direction::Input, &mode(1280, 720, 25, 1), PixelFormat::Yuv10V210));
    }

    #[test]
    fn availability_tells_whether_devices_can_open() {
        assert!(Availability::Ready { api_version: "1".into() }.is_ready());
        assert!(!Availability::NotInstalled { hint: String::new() }.is_ready());
        assert!(!Availability::Failed { reason: String::new() }.is_ready());
    }

    #[test]
    fn a_pcm_block_is_checked() {
        let ok = PcmBlock { sample_rate: 48_000, channels: 2, bits: 24, interleaved: vec![0; 8] };
        assert!(ok.validate().is_ok());
        assert_eq!(ok.sample_frames(), 4);
        for b in [
            PcmBlock { bits: 8, ..ok.clone() },
            PcmBlock { channels: 0, ..ok.clone() },
            PcmBlock { channels: MAX_AUDIO_CHANNELS + 1, ..ok.clone() },
            PcmBlock { sample_rate: 0, ..ok.clone() },
            PcmBlock { interleaved: vec![0; 7], ..ok.clone() },
        ] {
            assert!(b.validate().is_err(), "{b:?}");
        }
        assert_eq!(PcmBlock { channels: 0, ..ok }.sample_frames(), 0);
    }

    #[test]
    fn the_traits_are_object_safe() {
        fn takes(_: Option<Box<dyn DeviceProvider>>, _: Option<Box<dyn CaptureStream>>, _: Option<Box<dyn PlayoutStream>>) {}
        takes(None, None, None);
    }
}
