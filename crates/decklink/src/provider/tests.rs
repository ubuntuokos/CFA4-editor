use super::*;
use crate::ffi;
#[cfg(feature = "fake")]
use crate::ffi::{Device, Event};
#[cfg(feature = "fake")]
use std::sync::{Mutex, MutexGuard};

/// The fake backend is process-global state: tests that use it run one at a time.
#[cfg(feature = "fake")]
static FAKE: Mutex<()> = Mutex::new(());

#[cfg(feature = "fake")]
fn fake() -> MutexGuard<'static, ()> {
    let g = FAKE.lock().unwrap_or_else(|p| p.into_inner());
    ffi::fake::reset();
    g
}

#[cfg(feature = "fake")]
fn put(s: &mut [u8], v: &str) {
    for (d, b) in s.iter_mut().zip(v.bytes()) {
        *d = b;
    }
}

#[cfg(feature = "fake")]
fn card(id: &str, name: &str) -> Device {
    let mut d = Device::zeroed();
    put(&mut d.persistent_id, id);
    put(&mut d.display_name, name);
    put(&mut d.model_name, "DeckLink 8K Pro");
    d.flags = ffi::CAN_CAPTURE | ffi::CAN_PLAYBACK | ffi::HAS_REFERENCE_INPUT | ffi::HDR_METADATA | ffi::INTERNAL_KEYING;
    d.input_connections = ffi::CONN_SDI;
    d.output_connections = ffi::CONN_SDI | ffi::CONN_HDMI;
    d.max_audio_channels = 16;
    d.profile_id = 0x31_68_64_66;
    d
}

#[cfg(feature = "fake")]
fn add(d: &Device) {
    ffi::fake::add_device(d);
}

#[cfg(feature = "fake")]
fn push(kind: u32, id: &str, f: impl FnOnce(&mut Event)) {
    let mut e = Event::zeroed();
    e.kind = kind;
    put(&mut e.persistent_id, id);
    f(&mut e);
    ffi::fake::push_event(&e);
}

#[cfg(feature = "fake")]
#[test]
fn a_machine_without_desktop_video_is_not_installed_and_lists_nothing() {
    let _g = fake();
    ffi::fake::set_installed(false);
    let mut p = DeckLinkProvider::new();
    assert!(matches!(p.available(), Availability::NotInstalled { .. }));
    assert_eq!(p.devices(), Ok(Vec::new()));
    assert!(p.poll_events().is_empty());
}

#[cfg(feature = "fake")]
#[test]
fn the_cards_the_driver_lists_become_devices_with_the_reported_capabilities() {
    let _g = fake();
    add(&card("1001", "Studio A"));
    add(&card("1002", ""));
    let mut p = DeckLinkProvider::new();
    assert_eq!(p.available(), Availability::Ready { api_version: "15.3.0".into() });
    let list = p.devices().unwrap();
    assert_eq!(list.len(), 2);
    let a = &list[0];
    assert_eq!(a.id, DeviceId { provider: ProviderKind::DeckLink, persistent: "1001".into() });
    assert_eq!(a.name, "Studio A");
    assert_eq!(list[1].name, "DeckLink 8K Pro", "no display name: the model name");
    let caps = &a.capabilities;
    assert_eq!(caps.inputs.iter().map(|c| c.kind.as_str()).collect::<Vec<_>>(), ["sdi"]);
    assert_eq!(caps.outputs.iter().map(|c| c.kind.as_str()).collect::<Vec<_>>(), ["sdi", "hdmi"]);
    assert_eq!(caps.audio.max_channels, 16);
    assert_eq!(caps.audio.sample_rate, 48_000);
    assert!(caps.sync.reference_input);
    assert!(!caps.sync.genlock, "genlock is measured in F4, not claimed");
    assert_eq!(caps.keyer.map(|k| (k.internal, k.external)), Some((true, false)));
    assert!(caps.modes.is_empty(), "modes come with F1b.4");
}

#[test]
fn a_card_that_cannot_capture_lists_no_input() {
    let mut d = DeviceRecord {
        persistent_id: "7".into(),
        display_name: "Out only".into(),
        model_name: String::new(),
        flags: ffi::CAN_PLAYBACK,
        input_connections: ffi::CONN_SDI,
        output_connections: ffi::CONN_SDI,
        max_audio_channels: 100_000,
        profile_id: 0,
    };
    let c = capabilities_of(&d);
    assert!(c.inputs.is_empty() && c.outputs.len() == 1);
    assert_eq!(c.audio.max_channels, cfa4_capture::MAX_AUDIO_CHANNELS, "a hostile channel count is clamped");
    d.max_audio_channels = u32::MAX;
    assert_eq!(capabilities_of(&d).audio.max_channels, cfa4_capture::MAX_AUDIO_CHANNELS);
}

#[cfg(feature = "fake")]
#[test]
fn more_cards_than_the_first_buffer_are_all_listed() {
    let _g = fake();
    for i in 0..40 {
        add(&card(&format!("{}", 2000 + i), "Card"));
    }
    let mut p = DeckLinkProvider::new();
    assert_eq!(p.devices().unwrap().len(), 40);
}

#[cfg(feature = "fake")]
#[test]
fn a_card_without_a_persistent_id_is_not_offered() {
    let _g = fake();
    add(&card("", "No id"));
    add(&card("5", "Has id"));
    let mut p = DeckLinkProvider::new();
    let list = p.devices().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Has id");
}

#[cfg(feature = "fake")]
#[test]
fn driver_events_reach_the_engine_as_device_events() {
    let _g = fake();
    let mut p = DeckLinkProvider::new();
    push(ffi::EV_SIGNAL_LOST, "1001", |_| {});
    push(ffi::EV_FORMAT_CHANGED, "1001", |e| {
        e.width = 1920;
        e.height = 1080;
        e.rate_num = 50;
        e.rate_den = 1;
    });
    push(ffi::EV_FRAMES_DROPPED, "1001", |e| e.count = 3);
    push(ffi::EV_DEVICE_BUSY, "1001", |_| {});
    push(ffi::EV_SIGNAL_RESTORED, "1001", |_| {});
    let id = DeckLinkProvider::id("1001");
    let mode = VideoMode { width: 1920, height: 1080, rate_num: 50, rate_den: 1, interlaced: false };
    assert_eq!(
        p.poll_events(),
        vec![
            DeviceEvent::SignalLost(id.clone()),
            DeviceEvent::FormatChanged(id.clone(), mode),
            DeviceEvent::FramesDropped(id.clone(), 3),
            DeviceEvent::Busy(id.clone()),
            DeviceEvent::SignalRestored(id),
        ]
    );
    assert!(p.poll_events().is_empty(), "an event is delivered once");
}

#[cfg(feature = "fake")]
#[test]
fn hostile_events_are_dropped_not_passed_on() {
    let _g = fake();
    let mut p = DeckLinkProvider::new();
    push(ffi::EV_FORMAT_CHANGED, "9", |e| e.rate_den = 0); // zero frame rate, zero size
    push(99, "9", |_| {}); // a kind from a newer shim
    push(ffi::EV_FORMAT_CHANGED, "9", |e| {
        e.width = u32::MAX;
        e.height = 1080;
        e.rate_num = 25;
        e.rate_den = 1;
    });
    assert!(p.poll_events().is_empty());
}

#[cfg(feature = "fake")]
#[test]
fn a_flood_of_events_drops_the_oldest_and_counts_them() {
    let _g = fake();
    let mut ctx = Context::open().unwrap();
    for i in 0..300u64 {
        push(ffi::EV_FRAMES_DROPPED, "1", |e| e.count = i);
    }
    let (events, lost) = ctx.poll_events();
    assert_eq!(events.len(), 256, "the queue holds CFA4_DL_EVENT_QUEUE events");
    assert_eq!(lost, 300 - 256);
    assert_eq!(events.first().map(|e| e.count), Some(44), "the oldest went");
    assert_eq!(events.last().map(|e| e.count), Some(299));
    assert_eq!(ctx.poll_events().1, 0, "the lost counter is taken");
}

#[test]
fn device_text_is_cleaned() {
    assert_eq!(crate::shim::text(b"Card\x1b[31m\x07 A\0garbage"), "Card[31m A");
    assert_eq!(crate::shim::text(&[0xff, b'x', 0]), "\u{fffd}x");
    assert_eq!(crate::shim::text(b"no nul"), "no nul");
    assert_eq!(crate::shim::text(b""), "");
}

#[cfg(feature = "fake")]
#[test]
fn capture_and_playout_are_not_built_yet_and_say_so() {
    let _g = fake();
    add(&card("1", "A"));
    let mut p = DeckLinkProvider::new();
    let id = DeckLinkProvider::id("1");
    let cfg = InputConfig {
        connector: Connector { kind: "sdi".into(), index: 0, direction: Direction::Input },
        mode: None,
        format: cfa4_capture::PixelFormat::Yuv10V210,
    };
    assert!(matches!(p.open_input(&id, &cfg), Err(CaptureError::Unsupported(_))));
    let out = OutputConfig {
        connector: Connector { kind: "sdi".into(), index: 0, direction: Direction::Output },
        mode: VideoMode { width: 1920, height: 1080, rate_num: 25, rate_den: 1, interlaced: false },
        format: cfa4_capture::PixelFormat::Yuv10V210,
    };
    assert!(matches!(p.open_output(&id, &out), Err(CaptureError::Unsupported(_))));
}
