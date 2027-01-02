//! [`DeckLinkProvider`]: the DeckLink as a [`DeviceProvider`] of the `cfa4-capture` contract
//! (CFA4-DECKLINK-001 F1b.2), and the event mapping of F1b.8.
//!
//! Only what the hardware reported is put into the capabilities. Mode support, ancillary data,
//! genlock and duplex need the mode queries and the reference card (F1b.4), so they stay at
//! their "not offered" defaults until then (plan 5.4: a feature is offered only when hardware,
//! API and pipeline all can).

use crate::ffi;
use crate::shim::{Context, DeviceRecord, EventRecord, Load};
use cfa4_capture::{
    AudioCaps, Availability, Capabilities, CaptureError, CaptureStream, Connector, DeviceEvent, DeviceId, DeviceInfo, DeviceProvider, Direction, InputConfig,
    KeyerCaps, OutputConfig, PlayoutStream, ProviderKind, Result, SyncCaps, VideoMode,
};

/// The sample rate of every DeckLink audio path.
const AUDIO_RATE: u32 = 48_000;

/// The DeckLink provider. Creating it loads the vendor library (at run time); a missing library
/// is [`Availability::NotInstalled`], not an error.
pub struct DeckLinkProvider {
    ctx: Option<Context>,
    availability: Availability,
}

impl DeckLinkProvider {
    /// Opens the shim. Never fails: whatever went wrong is in [`DeviceProvider::available`].
    pub fn new() -> Self {
        match Context::open() {
            Ok(ctx) => {
                let availability = availability_of(ctx.load());
                Self { ctx: Some(ctx), availability }
            }
            Err(e) => Self { ctx: None, availability: Availability::Failed { reason: e.to_string() } },
        }
    }

    fn id(persistent: &str) -> DeviceId {
        DeviceId { provider: ProviderKind::DeckLink, persistent: persistent.to_string() }
    }
}

impl Default for DeckLinkProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// The availability a load result means.
pub fn availability_of(load: &Load) -> Availability {
    match load {
        Load::Ready { api_version } => Availability::Ready { api_version: api_version.clone() },
        Load::NotInstalled { message } => Availability::NotInstalled { hint: message.clone() },
        Load::Failed { message } => {
            Availability::Failed { reason: if message.is_empty() { "the DeckLink layer failed to load".into() } else { message.clone() } }
        }
    }
}

fn connectors(mask: u32, direction: Direction) -> Vec<Connector> {
    const KINDS: [(u32, &str); 6] = [
        (ffi::CONN_SDI, "sdi"),
        (ffi::CONN_HDMI, "hdmi"),
        (ffi::CONN_OPTICAL_SDI, "optical-sdi"),
        (ffi::CONN_COMPONENT, "component"),
        (ffi::CONN_COMPOSITE, "composite"),
        (ffi::CONN_SVIDEO, "s-video"),
    ];
    KINDS.iter().filter(|(bit, _)| mask & bit != 0).map(|(_, kind)| Connector { kind: (*kind).to_string(), index: 0, direction }).collect()
}

/// What the hardware reported, as capabilities (no mode, ANC, genlock or duplex claim yet).
pub fn capabilities_of(d: &DeviceRecord) -> Capabilities {
    let capture = d.flags & ffi::CAN_CAPTURE != 0;
    let playback = d.flags & ffi::CAN_PLAYBACK != 0;
    let keyer = (d.flags & (ffi::INTERNAL_KEYING | ffi::EXTERNAL_KEYING) != 0)
        .then_some(KeyerCaps { internal: d.flags & ffi::INTERNAL_KEYING != 0, external: d.flags & ffi::EXTERNAL_KEYING != 0 });
    Capabilities {
        inputs: if capture { connectors(d.input_connections, Direction::Input) } else { Vec::new() },
        outputs: if playback { connectors(d.output_connections, Direction::Output) } else { Vec::new() },
        modes: Vec::new(),
        audio: AudioCaps {
            max_channels: u16::try_from(d.max_audio_channels.min(u32::from(cfa4_capture::MAX_AUDIO_CHANNELS))).unwrap_or(0),
            sample_rate: AUDIO_RATE,
        },
        sync: SyncCaps { reference_input: d.flags & ffi::HAS_REFERENCE_INPUT != 0, genlock: false },
        keyer,
        ..Capabilities::default()
    }
}

/// A listed device. A card without a name gets its model name, then its id.
pub fn device_info(d: &DeviceRecord) -> DeviceInfo {
    let name = [&d.display_name, &d.model_name, &d.persistent_id].into_iter().find(|n| !n.is_empty()).cloned().unwrap_or_default();
    DeviceInfo { id: DeckLinkProvider::id(&d.persistent_id), name, capabilities: capabilities_of(d) }
}

/// A shim event as a [`DeviceEvent`]. `None` for a kind this version does not know and for a
/// format change whose mode is nonsense (hostile or broken driver data is dropped, not passed on).
pub fn map_event(e: &EventRecord) -> Option<DeviceEvent> {
    let id = DeckLinkProvider::id(&e.persistent_id);
    Some(match e.kind {
        ffi::EV_DEVICE_ADDED => DeviceEvent::Added(id),
        ffi::EV_DEVICE_REMOVED => DeviceEvent::Removed(id),
        ffi::EV_SIGNAL_LOST => DeviceEvent::SignalLost(id),
        ffi::EV_SIGNAL_RESTORED => DeviceEvent::SignalRestored(id),
        ffi::EV_FORMAT_CHANGED => {
            let mode = VideoMode { width: e.width, height: e.height, rate_num: e.rate_num, rate_den: e.rate_den, interlaced: e.interlaced };
            mode.validate().ok()?;
            DeviceEvent::FormatChanged(id, mode)
        }
        ffi::EV_FRAMES_DROPPED => DeviceEvent::FramesDropped(id, e.count),
        ffi::EV_DEVICE_BUSY => DeviceEvent::Busy(id),
        _ => return None,
    })
}

impl DeviceProvider for DeckLinkProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::DeckLink
    }

    fn available(&self) -> Availability {
        self.availability.clone()
    }

    fn devices(&mut self) -> Result<Vec<DeviceInfo>> {
        if !self.availability.is_ready() {
            return Ok(Vec::new());
        }
        let Some(ctx) = self.ctx.as_mut() else { return Ok(Vec::new()) };
        let records = ctx.devices().map_err(|e| CaptureError::Provider(e.to_string()))?;
        Ok(records.iter().filter(|d| !d.persistent_id.is_empty()).map(device_info).collect())
    }

    fn open_input(&mut self, _id: &DeviceId, _cfg: &InputConfig) -> Result<Box<dyn CaptureStream>> {
        Err(CaptureError::Unsupported("DeckLink capture is not built yet (F1b.5, needs the reference card)".into()))
    }

    fn open_output(&mut self, _id: &DeviceId, _cfg: &OutputConfig) -> Result<Box<dyn PlayoutStream>> {
        Err(CaptureError::Unsupported("DeckLink playout comes with F1c".into()))
    }

    fn poll_events(&mut self) -> Vec<DeviceEvent> {
        let Some(ctx) = self.ctx.as_mut() else { return Vec::new() };
        let (records, lost) = ctx.poll_events();
        if lost > 0 {
            log::warn!("cfa4-decklink: {lost} device events were dropped (queue full)");
        }
        records.iter().filter_map(map_event).collect()
    }
}

#[cfg(test)]
mod tests;
