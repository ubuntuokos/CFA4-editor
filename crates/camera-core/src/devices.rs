//! Structured multi-camera device-compatibility list (F6).
//!
//! Hardware trigger and physical capture need real devices and stay `BLOCKED`
//! (BL-4, R1.15). Software paths (mock, replay, synthetic clocks) are testable.

use serde::{Deserialize, Serialize};

/// Support for one capability of a device class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compat {
    Supported,
    SoftwareOnly,
    DiscoveryOnly,
    Blocked,
    NoGo,
}

/// One row of the F6 device-compatibility list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCompat {
    pub id: &'static str,
    pub name: &'static str,
    pub capture: Compat,
    pub timestamps: Compat,
    pub hardware_trigger: Compat,
    pub notes: &'static str,
}

/// F6 device-compatibility list. Physical rows stay blocked until a reference-machine run.
pub const DEVICE_COMPAT: &[DeviceCompat] = &[
    DeviceCompat {
        id: "capture-mock",
        name: "cfa4-capture Mock provider",
        capture: Compat::SoftwareOnly,
        timestamps: Compat::Supported,
        hardware_trigger: Compat::Blocked,
        notes: "Synthetic frames and Tick stream clocks; used by F6 acceptance tests.",
    },
    DeviceCompat {
        id: "capture-replay",
        name: "cfa4-capture Replay (CFA4CAP1)",
        capture: Compat::SoftwareOnly,
        timestamps: Compat::Supported,
        hardware_trigger: Compat::Blocked,
        notes: "Recorded capture files; no live hardware.",
    },
    DeviceCompat {
        id: "capture-decklink",
        name: "DeckLink SDI/HDMI capture",
        capture: Compat::Blocked,
        timestamps: Compat::Blocked,
        hardware_trigger: Compat::Blocked,
        notes: "Provider kind exists on cfa4-capture; physical DeckLink capture is BL-4.",
    },
    DeviceCompat {
        id: "st2110-ptp",
        name: "ST 2110 / PTP (SMPTE Epoch, 90 kHz RTP)",
        capture: Compat::Blocked,
        timestamps: Compat::SoftwareOnly,
        hardware_trigger: Compat::Blocked,
        notes: "Clock math is in cfa4-st2110; a PTP NIC and live 2110 flow are physical (BL-4).",
    },
    DeviceCompat {
        id: "tcsync-ltc",
        name: "LTC timecode (cfa4-tcsync)",
        capture: Compat::SoftwareOnly,
        timestamps: Compat::Supported,
        hardware_trigger: Compat::Blocked,
        notes: "LTC encode/decode is software; a physical LTC generator is deferred.",
    },
    DeviceCompat {
        id: "tcsync-mtc",
        name: "MIDI Timecode (cfa4-tcsync)",
        capture: Compat::SoftwareOnly,
        timestamps: Compat::Supported,
        hardware_trigger: Compat::Blocked,
        notes: "MTC parse/generate is software; a physical MIDI interface is deferred.",
    },
    DeviceCompat {
        id: "usb-ptp-mtp",
        name: "USB PTP/MTP stills cameras",
        capture: Compat::DiscoveryOnly,
        timestamps: Compat::DiscoveryOnly,
        hardware_trigger: Compat::Blocked,
        notes: "cfa4-route usb lists devices; CFA4 has no tethering image path.",
    },
    DeviceCompat {
        id: "hw-trigger-gpio",
        name: "Hardware frame trigger (GPIO / genlock pulse)",
        capture: Compat::Blocked,
        timestamps: Compat::Blocked,
        hardware_trigger: Compat::Blocked,
        notes: "No supported trigger device on the reference machine in this environment.",
    },
    DeviceCompat {
        id: "motmot-camtrig",
        name: "motmot-camtrig hardware trigger",
        capture: Compat::NoGo,
        timestamps: Compat::NoGo,
        hardware_trigger: Compat::NoGo,
        notes: "Unlicensed firmware; F0 NO-GO. Idea only, no code.",
    },
];

/// Look up one device row by id.
pub fn device_compat(id: &str) -> Option<&'static DeviceCompat> {
    DEVICE_COMPAT.iter().find(|d| d.id == id)
}

/// True when every hardware-trigger row is blocked or no-go (F6 gate without hardware).
pub fn hardware_trigger_blocked() -> bool {
    DEVICE_COMPAT.iter().filter(|d| d.hardware_trigger != Compat::NoGo).all(|d| d.hardware_trigger != Compat::Supported)
}
