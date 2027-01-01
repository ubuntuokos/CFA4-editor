//! Device-independent control surface types (CFA4-CONTROL-SURFACE-001, [ADR 0012]).
//!
//! Every physical input (HID, MIDI, later OSC) is normalised by the device I/O crate
//! (`cfa4-surface`, L5) into a [`SurfaceEvent`]; the engine (L4) maps it to a command. Feedback
//! flows the other way as [`SurfaceFeedback`]. This crate holds only the shared types and the pure
//! [`midi`] byte-stream parser and the [`gesture`] recogniser: no I/O, no clock, no threads, so L4
//! and L5 can both depend on it.
//!
//! Normalisation never drops what a device needs to work: MIDI channel, controller number,
//! message kind, raw value and its resolution, press and release, the sign of a relative value and
//! the original HID or evdev code all survive, and the raw message is kept in [`SurfaceEvent::raw`]
//! for the MIDI Monitor.
//!
//! [ADR 0012]: ../../../docs/adr/ADR-0012-control-surface.md

pub mod gesture;
pub mod midi;
pub mod midi_out;
pub mod osc;
pub mod timecode_out;

use serde::{Deserialize, Serialize};
use std::fmt;

/// Longest raw message kept with an event (enough for any channel message and short SysEx).
pub const MAX_RAW: usize = 64;

/// A stable device identity: `hid:<vid>:<pid>:<physical path>`, `midi:<client>:<port>`, or
/// `net:<protocol>:<address>` for a source reached over the network (OSC now, TSL UMD later).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeviceId(pub String);

impl DeviceId {
    /// The id of a HID device from its USB ids and its physical path (`HID_PHYS`).
    pub fn hid(vid: u16, pid: u16, phys: &str) -> Self {
        DeviceId(format!("hid:{vid:04x}:{pid:04x}:{phys}"))
    }

    /// The id of a HID device with a unique serial number: `hid:<vid>:<pid>:sn:<hash prefix>`.
    /// `serial_hash` is `sha256:<hex>` (the adapters never pass the serial itself, plan §4.2) or
    /// bare hex; the first 16 hex digits are kept. A profile bound to this id survives a move to
    /// another USB port (plan §7.3, annex E7). Returns `None` when the hash has no hex digit.
    pub fn hid_serial(vid: u16, pid: u16, serial_hash: &str) -> Option<Self> {
        let hex = serial_hash.strip_prefix("sha256:").unwrap_or(serial_hash);
        let prefix: String = hex.chars().filter(char::is_ascii_hexdigit).take(16).map(|c| c.to_ascii_lowercase()).collect();
        if prefix.is_empty() { None } else { Some(DeviceId(format!("hid:{vid:04x}:{pid:04x}:sn:{prefix}"))) }
    }

    /// The id of a network source from its protocol and its address as the user gave it
    /// (`192.168.1.20:9000`, `[fe80::1]:8000`, a host name); surrounding blanks are dropped.
    pub fn net(protocol: SurfaceProtocol, addr: &str) -> Self {
        DeviceId(format!("net:{}:{}", protocol.as_str(), addr.trim()))
    }

    /// The id of a generic evdev pointer node (CFA4-CONTROL-SURFACE-GESTURE-001 MG7, plan 9.2,
    /// decisions 6/5 and 6/18): `evdev:<bus>:<vid>:<pid>:<s|p|x>:<anchor>:i<interface>:<role>`.
    ///
    /// The `eventN` number is never part of it. The anchor keeps ASCII letters, digits and
    /// `.`, `_`, `-`, `:`; every other byte is written as `%XX`, so two different keys never give
    /// the same id (the role has no `:`, so the id reads back from the right). Owner decision
    /// t146u, plan 9.2.
    pub fn evdev(key: &DeviceKey) -> Self {
        let (kind, anchor) = match &key.anchor {
            KeyAnchor::Serial(s) => ('s', s),
            KeyAnchor::Port(p) => ('p', p),
            KeyAnchor::Phys(p) => ('x', p),
        };
        let mut id = format!("evdev:{:04x}:{:04x}:{:04x}:{kind}:", key.bus, key.vendor, key.product);
        for b in anchor.bytes() {
            if b.is_ascii_alphanumeric() || b".-_:".contains(&b) {
                id.push(char::from(b));
            } else {
                id.push_str(&format!("%{b:02X}"));
            }
        }
        id.push_str(&format!(":i{}:", key.interface));
        id.extend(key.role.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-'));
        DeviceId(id)
    }

    /// A version of the id that is safe as a file name (`active-<device>.json`).
    pub fn file_stem(&self) -> String {
        self.0.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What tells one evdev pointer node from another (MG7 plan 9.2, decision 6/18): the USB ids,
/// the serial number or the port, the interface number and the role from the node's name. The
/// I/O crate fills it from sysfs; `version`, `name`, `phys` and `uniq` are shown, not keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceKey {
    pub bus: u16,
    pub vendor: u16,
    pub product: u16,
    pub anchor: KeyAnchor,
    /// The `/input<N>` number at the end of a USB `phys` (0 otherwise).
    pub interface: u32,
    /// `mouse`, `keyboard`, `consumer-control`, …, or the cleaned name.
    pub role: String,
}

impl DeviceKey {
    /// The same device as `other` apart from where it is plugged in: bus, vendor, product,
    /// interface and role agree (the R3 offer of plan 9.2).
    pub fn same_model(&self, other: &DeviceKey) -> bool {
        (self.bus, self.vendor, self.product, self.interface, &self.role) == (other.bus, other.vendor, other.product, other.interface, &other.role)
    }
}

/// The part of a [`DeviceKey`] that tells two devices of the same model apart.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "value")]
pub enum KeyAnchor {
    /// The USB serial number (`uniq`), when there is one: the id survives another port.
    Serial(String),
    /// The USB port path from `phys` (`0000:00:14.0-2.1`), for a device without a serial number.
    Port(String),
    /// A `phys` that is not a USB path (Bluetooth, PS/2, virtual), or none: a fallback only.
    Phys(String),
}

/// A monotonic timestamp in nanoseconds, taken by the I/O crate when the input was read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MonoNs(pub u64);

/// Where an event came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceProtocol {
    Hid,
    Midi,
    Osc,
    /// Qt pointer, Wayland or X11. The device id is the fixed `pointer:seat`
    /// ([`gesture::pointer_seat`]): a `wl_pointer` button event names no device.
    Pointer,
}

impl SurfaceProtocol {
    /// The name the protocol has in JSON and in device ids.
    pub fn as_str(self) -> &'static str {
        match self {
            SurfaceProtocol::Hid => "hid",
            SurfaceProtocol::Midi => "midi",
            SurfaceProtocol::Osc => "osc",
            SurfaceProtocol::Pointer => "pointer",
        }
    }
}

/// One normalised input from one device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceEvent {
    pub device: DeviceId,
    pub at: MonoNs,
    pub protocol: SurfaceProtocol,
    pub input: SurfaceInput,
    /// Strictly increasing per device; a gap means events were lost (counted, never silent).
    pub seq: u64,
    /// The raw report or message, at most [`MAX_RAW`] bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw: Vec<u8>,
}

impl SurfaceEvent {
    /// Whether the event is a trigger: never coalesced and never dropped (F0 spec §3).
    pub fn is_trigger(&self) -> bool {
        self.input.is_trigger()
    }
}

/// The MIDI message kinds a control can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MidiKind {
    Cc,
    /// 14-bit controller: MSB on `number` (0–31), LSB on `number + 32`.
    Cc14,
    Note,
    Rpn,
    Nrpn,
    /// Pitch bend on `channel`: the 14-bit fader position of Mackie-style motor faders (`number` is not used).
    PitchBend,
}

/// The physical control an input belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlId {
    Midi {
        channel: u8,
        kind: MidiKind,
        number: u16,
    },
    /// A HID control by its driver-level name (`button1`…, `jog`, `shuttle`) and, when the report
    /// descriptor gives them, its usage page and usage.
    #[serde(rename_all = "camelCase")]
    Hid {
        name: String,
        usage_page: u16,
        usage: u16,
    },
    Evdev {
        ev_type: u16,
        code: u16,
    },
    Osc {
        path: String,
    },
    /// A recognised pointer gesture. `id` is a direction (`direction.right`) or a template id.
    /// Bindings use this control. The input itself stays [`SurfaceInput::Gesture`], which has no
    /// control of its own.
    Gesture {
        id: String,
    },
}

impl ControlId {
    /// A HID control known only by its driver-level name.
    pub fn hid_named(name: &str) -> Self {
        ControlId::Hid { name: name.to_string(), usage_page: 0, usage: 0 }
    }
}

/// How a relative (endless) control encodes its steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelEncoding {
    /// Two's complement: 1..=63 up, 127..=65 down (profile mode `encoder-2`).
    TwosComplement,
    /// Bit 6 is the sign: 1..=63 up, 65..=127 down (`encoder-left`).
    SignMagnitude,
    /// 64 is zero: 65.. up, ..63 down (`encoder-right`).
    Offset64,
    /// Only the direction: 1 up, 127 down (`encoder-binary`).
    Binary,
}

impl RelEncoding {
    /// The signed step a 7-bit value means; 0 for a value that carries no movement.
    pub fn delta(self, value: u8) -> i32 {
        let v = i32::from(value & 0x7f);
        match self {
            RelEncoding::TwosComplement => {
                if v < 64 {
                    v
                } else {
                    v - 128
                }
            }
            RelEncoding::SignMagnitude => {
                if v & 0x40 == 0 {
                    v
                } else {
                    -(v & 0x3f)
                }
            }
            RelEncoding::Offset64 => v - 64,
            RelEncoding::Binary => match v {
                0 => 0,
                1..=63 => 1,
                _ => -1,
            },
        }
    }
}

/// A normalised input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum SurfaceInput {
    /// Press and release are separate events.
    Button {
        control: ControlId,
        pressed: bool,
    },
    /// A recognised pointer gesture (MG1). `id` is a direction name (`direction.right`, …) or a
    /// template id. `context` is the panel the gesture was made in (`global` when empty). The
    /// engine dispatches a bound gesture on the existing `surface.inject` path (MG2). This variant
    /// has no [`ControlId`] of its own: the binding key is [`ControlId::Gesture`].
    Gesture {
        id: String,
        /// Empty means the global context. Omitted from JSON when empty, so an MG1 gesture still parses.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        context: String,
    },
    /// An absolute value with its resolution (7 or 14 bits); `value` is the raw value.
    Absolute {
        control: ControlId,
        value: u16,
        bits: u8,
    },
    Relative {
        control: ControlId,
        delta: i32,
        encoding: RelEncoding,
    },
    /// Jog wheel steps (ShuttlePRO: one click is one step).
    Jog {
        control: ControlId,
        delta: i32,
    },
    /// Shuttle ring position `-range..=range`, 0 = rest.
    Shuttle {
        control: ControlId,
        position: i8,
        range: i8,
    },
    Touch {
        control: ControlId,
        touched: bool,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    /// 14-bit, 8192 = centre.
    PitchBend {
        channel: u8,
        value: u16,
    },
    /// The bytes are in [`SurfaceEvent::raw`]; SysEx maps only to triggers.
    SysEx {
        len: u32,
    },
    /// Anything else: seen by the Monitor and Learn only.
    Raw,
}

impl SurfaceInput {
    /// Triggers are never coalesced or dropped; continuous values may be coalesced (last value wins).
    pub fn is_trigger(&self) -> bool {
        !matches!(self, SurfaceInput::Absolute { .. } | SurfaceInput::Relative { .. } | SurfaceInput::PitchBend { .. })
    }

    /// The control the input belongs to, when it has one.
    pub fn control(&self) -> Option<&ControlId> {
        match self {
            SurfaceInput::Button { control, .. }
            | SurfaceInput::Absolute { control, .. }
            | SurfaceInput::Relative { control, .. }
            | SurfaceInput::Jog { control, .. }
            | SurfaceInput::Shuttle { control, .. }
            | SurfaceInput::Touch { control, .. } => Some(control),
            _ => None,
        }
    }
}

/// What a feedback value is shown on.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum FeedbackTarget {
    Led {
        control: ControlId,
    },
    Fader {
        control: ControlId,
    },
    Ring {
        control: ControlId,
    },
    Display {
        index: u16,
    },
    Timecode,
    Meter {
        index: u16,
    },
    DeviceState,
    /// The tally light of source or camera `index` (READY-V4.1).
    Tally {
        index: u16,
    },
    /// The image on one display key (integration annex E4); the value is [`FeedbackValue::Image`].
    KeyImage {
        control: ControlId,
    },
    /// The brightness of the whole device; the value is [`FeedbackValue::Percent`].
    Brightness,
}

/// A feedback value; the I/O crate turns it into the device's own protocol.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", content = "value")]
pub enum FeedbackValue {
    Bool(bool),
    U14(u16),
    Text(String),
    /// dBFS.
    Level(f32),
    /// `cfa4_time::Tick` units (254 016 000 000 per second).
    Tick(i64),
    /// A tally light state (READY-V4.1).
    Tally(TallyState),
    /// A reference to an image the Qt side rendered, `"<ring>:<slot>:<w>x<h>"` into the key image
    /// ring of `surface.imageRing`; the pixels never travel in JSON (annex E4).
    Image(String),
    /// 0–100 per cent.
    Percent(u8),
}

/// Which tally lights a source has on. A source on air is `program`; one lined up is `preview`;
/// `aux` is a third output (an isolated recording, an aux bus). Any combination can be set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TallyState {
    pub program: bool,
    pub preview: bool,
    pub aux: bool,
}

/// What a tally light shows when only one thing can be shown at a time. Program beats preview,
/// preview beats aux.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TallyLevel {
    Program,
    Preview,
    Aux,
}

impl TallyState {
    /// The one thing to show: program before preview before aux; `None` when all are off.
    pub fn dominant(self) -> Option<TallyLevel> {
        if self.program {
            Some(TallyLevel::Program)
        } else if self.preview {
            Some(TallyLevel::Preview)
        } else if self.aux {
            Some(TallyLevel::Aux)
        } else {
            None
        }
    }
}

/// How urgently feedback goes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FeedbackPriority {
    Immediate,
    Coalesce,
}

/// Feedback produced by the engine for one device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceFeedback {
    pub device: DeviceId,
    pub target: FeedbackTarget,
    pub value: FeedbackValue,
    pub priority: FeedbackPriority,
    pub at: MonoNs,
}

/// The state of a device as the I/O crate reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceState {
    Online,
    Offline,
    Error,
    Disabled,
}

/// Per-device counters (F0 spec §3), as `surface.state` reports them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCounters {
    pub received: u64,
    pub dispatched: u64,
    pub coalesced: u64,
    pub stalls: u64,
    pub gaps: u64,
    pub errors: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_device_id_is_stable_and_never_the_serial() {
        let a = DeviceId::hid_serial(0x0300, 0x1010, "sha256:ABCDEF0123456789aabbccdd").expect("id");
        assert_eq!(a.0, "hid:0300:1010:sn:abcdef0123456789");
        assert_eq!(a, DeviceId::hid_serial(0x0300, 0x1010, "abcdef0123456789ffff").expect("id"));
        assert!(DeviceId::hid_serial(1, 2, "sha256:zz").is_none());
        assert!(DeviceId::hid_serial(1, 2, "").is_none());
    }

    #[test]
    fn key_image_feedback_roundtrips() {
        let f = SurfaceFeedback {
            device: DeviceId("hid:0300:1010:sn:ab".into()),
            target: FeedbackTarget::KeyImage { control: ControlId::hid_named("key3") },
            value: FeedbackValue::Image("ring:7".into()),
            priority: FeedbackPriority::Immediate,
            at: MonoNs(1),
        };
        let back: SurfaceFeedback = serde_json::from_str(&serde_json::to_string(&f).expect("ser")).expect("de");
        assert_eq!(back, f);
        let b = SurfaceFeedback { target: FeedbackTarget::Brightness, value: FeedbackValue::Percent(60), ..f };
        assert_eq!(serde_json::from_str::<SurfaceFeedback>(&serde_json::to_string(&b).expect("ser")).expect("de"), b);
    }

    #[test]
    fn relative_encodings() {
        assert_eq!(RelEncoding::TwosComplement.delta(1), 1);
        assert_eq!(RelEncoding::TwosComplement.delta(127), -1);
        assert_eq!(RelEncoding::TwosComplement.delta(65), -63);
        assert_eq!(RelEncoding::SignMagnitude.delta(3), 3);
        assert_eq!(RelEncoding::SignMagnitude.delta(65), -1);
        assert_eq!(RelEncoding::Offset64.delta(66), 2);
        assert_eq!(RelEncoding::Offset64.delta(63), -1);
        assert_eq!(RelEncoding::Binary.delta(1), 1);
        assert_eq!(RelEncoding::Binary.delta(127), -1);
        assert_eq!(RelEncoding::Binary.delta(0), 0);
        // the top bit of a corrupt byte is ignored, not a panic
        assert_eq!(RelEncoding::TwosComplement.delta(0x81), 1);
    }

    #[test]
    fn triggers_and_continuous() {
        let c = ControlId::hid_named("jog");
        assert!(SurfaceInput::Jog { control: c.clone(), delta: 1 }.is_trigger());
        assert!(SurfaceInput::Shuttle { control: c.clone(), position: 0, range: 7 }.is_trigger());
        assert!(SurfaceInput::Button { control: c.clone(), pressed: false }.is_trigger());
        assert!(!SurfaceInput::Absolute { control: c.clone(), value: 3, bits: 7 }.is_trigger());
        assert!(!SurfaceInput::PitchBend { channel: 0, value: 8192 }.is_trigger());
        assert_eq!(SurfaceInput::Raw.control(), None);
    }

    #[test]
    fn device_ids() {
        let d = DeviceId::hid(0x0b33, 0x0030, "usb-0000:00:14.0-3/input0");
        assert_eq!(d.0, "hid:0b33:0030:usb-0000:00:14.0-3/input0");
        assert_eq!(d.file_stem(), "hid_0b33_0030_usb-0000_00_14.0-3_input0");
    }

    fn evdev_key(anchor: KeyAnchor, interface: u32, role: &str) -> DeviceKey {
        DeviceKey { bus: 3, vendor: 0x046d, product: 0xc08b, anchor, interface, role: role.into() }
    }

    /// MG7 plan 9.2: the id format, with the event number nowhere in it.
    #[test]
    fn evdev_device_ids() {
        let port = DeviceId::evdev(&evdev_key(KeyAnchor::Port("0000:00:14.0-2.1".into()), 1, "keyboard"));
        assert_eq!(port.0, "evdev:0003:046d:c08b:p:0000:00:14.0-2.1:i1:keyboard");
        let serial = DeviceId::evdev(&evdev_key(KeyAnchor::Serial("1A2B3C".into()), 0, "mouse"));
        assert_eq!(serial.0, "evdev:0003:046d:c08b:s:1A2B3C:i0:mouse");
        let phys = DeviceId::evdev(&evdev_key(KeyAnchor::Phys("".into()), 0, "mouse"));
        assert_eq!(phys.0, "evdev:0003:046d:c08b:x::i0:mouse");
        assert_eq!(port.file_stem(), "evdev_0003_046d_c08b_p_0000_00_14.0-2.1_i1_keyboard");
    }

    /// Hostile serial numbers and roles cannot make two keys share an id.
    #[test]
    fn evdev_ids_do_not_collide() {
        let a = DeviceId::evdev(&evdev_key(KeyAnchor::Serial("a:i1:keyboard".into()), 0, "mouse"));
        let b = DeviceId::evdev(&evdev_key(KeyAnchor::Serial("a".into()), 1, "keyboard:i0:mouse"));
        assert_ne!(a, b);
        assert!(!b.0.ends_with("keyboard:i0:mouse"), "the role loses its colons: {b}");
        let c = DeviceId::evdev(&evdev_key(KeyAnchor::Serial("x y/%".into()), 0, "mouse"));
        assert_eq!(c.0, "evdev:0003:046d:c08b:s:x%20y%2F%25:i0:mouse");
        let d = DeviceId::evdev(&evdev_key(KeyAnchor::Serial("x%20y/%".into()), 0, "mouse"));
        assert_ne!(c, d, "a literal %20 is encoded too");
        let e = DeviceId::evdev(&evdev_key(KeyAnchor::Serial("é".into()), 0, "mouse"));
        assert_eq!(e.0, "evdev:0003:046d:c08b:s:%C3%A9:i0:mouse");
        assert_ne!(
            DeviceId::evdev(&evdev_key(KeyAnchor::Serial("1".into()), 0, "mouse")),
            DeviceId::evdev(&evdev_key(KeyAnchor::Port("1".into()), 0, "mouse"))
        );
    }

    #[test]
    fn evdev_same_model_ignores_the_anchor_only() {
        let a = evdev_key(KeyAnchor::Port("1-2".into()), 0, "mouse");
        assert!(a.same_model(&evdev_key(KeyAnchor::Port("1-3".into()), 0, "mouse")));
        assert!(!a.same_model(&evdev_key(KeyAnchor::Port("1-2".into()), 1, "mouse")));
        assert!(!a.same_model(&evdev_key(KeyAnchor::Port("1-2".into()), 0, "keyboard")));
        let json = serde_json::to_string(&a).unwrap_or_default();
        assert_eq!(serde_json::from_str::<DeviceKey>(&json).ok(), Some(a));
    }

    /// READY-V4.5: network sources get an id, and its file stem is a safe file name.
    #[test]
    fn network_device_ids() {
        assert_eq!(DeviceId::net(SurfaceProtocol::Osc, " 192.168.1.20:9000 ").0, "net:osc:192.168.1.20:9000");
        assert_eq!(DeviceId::net(SurfaceProtocol::Osc, "192.168.1.20:9000").file_stem(), "net_osc_192.168.1.20_9000");
        assert_eq!(DeviceId::net(SurfaceProtocol::Osc, "[fe80::1%eth0]:8000").file_stem(), "net_osc__fe80__1_eth0__8000");
        for hostile in ["../../etc/passwd", "a/b\\c", "x\0y", "", "..", "名前:1"] {
            let stem = DeviceId::net(SurfaceProtocol::Osc, hostile).file_stem();
            assert!(stem.starts_with("net_osc_"), "{stem}");
            assert!(stem.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)), "{stem}");
            assert!(!stem.contains('/') && !stem.contains('\\'), "{stem}");
        }
        for p in [SurfaceProtocol::Hid, SurfaceProtocol::Midi, SurfaceProtocol::Osc, SurfaceProtocol::Pointer] {
            assert_eq!(serde_json::to_value(p).ok(), Some(serde_json::Value::String(p.as_str().into())));
        }
    }

    #[test]
    fn events_round_trip_through_json() {
        let e = SurfaceEvent {
            device: DeviceId("midi:nanoKONTROL2:0".into()),
            at: MonoNs(42),
            protocol: SurfaceProtocol::Midi,
            input: SurfaceInput::Relative {
                control: ControlId::Midi { channel: 0, kind: MidiKind::Cc, number: 16 },
                delta: -2,
                encoding: RelEncoding::TwosComplement,
            },
            seq: 7,
            raw: vec![0xb0, 16, 126],
        };
        let j = serde_json::to_value(&e).unwrap_or_default();
        assert_eq!(j["input"]["type"], "relative");
        assert_eq!(j["input"]["encoding"], "twos-complement");
        assert_eq!(j["device"], "midi:nanoKONTROL2:0");
        let back: Option<SurfaceEvent> = serde_json::from_value(j).ok();
        assert_eq!(back, Some(e));
        let f = SurfaceFeedback {
            device: DeviceId("x".into()),
            target: FeedbackTarget::Timecode,
            value: FeedbackValue::Tick(254_016_000_000),
            priority: FeedbackPriority::Coalesce,
            at: MonoNs(1),
        };
        let fj = serde_json::to_value(&f).unwrap_or_default();
        assert_eq!(fj["value"]["type"], "tick");
        let fb: Option<SurfaceFeedback> = serde_json::from_value(fj).ok();
        assert_eq!(fb, Some(f));
    }

    #[test]
    fn tally_feedback_round_trips_and_program_beats_preview() {
        let f = SurfaceFeedback {
            device: DeviceId("midi:x:0".into()),
            target: FeedbackTarget::Tally { index: 3 },
            value: FeedbackValue::Tally(TallyState { program: true, preview: true, aux: false }),
            priority: FeedbackPriority::Immediate,
            at: MonoNs(7),
        };
        let j = serde_json::to_value(&f).unwrap_or_default();
        assert_eq!(j["target"], serde_json::json!({"type": "tally", "index": 3}));
        assert_eq!(j["value"], serde_json::json!({"type": "tally", "value": {"program": true, "preview": true, "aux": false}}));
        assert_eq!(serde_json::from_value::<SurfaceFeedback>(j).ok(), Some(f));
        // missing fields read as off
        let t: Option<TallyState> = serde_json::from_value(serde_json::json!({"preview": true})).ok();
        assert_eq!(t, Some(TallyState { program: false, preview: true, aux: false }));
        let all = TallyState { program: true, preview: true, aux: true };
        assert_eq!(all.dominant(), Some(TallyLevel::Program));
        assert_eq!(TallyState { preview: true, aux: true, ..TallyState::default() }.dominant(), Some(TallyLevel::Preview));
        assert_eq!(TallyState { aux: true, ..TallyState::default() }.dominant(), Some(TallyLevel::Aux));
        assert_eq!(TallyState::default().dominant(), None);
    }
}
