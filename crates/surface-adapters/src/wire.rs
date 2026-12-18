//! The adapter wire protocol (`cfa4-surface-adapter`, version 1): JSON lines between an adapter
//! child process and its supervisor (integration annex E2, E13).
//!
//! The child writes [`Event`]s on stdout and reads [`Command`]s on stdin, one JSON object per
//! line. The supervisor turns the events into `SurfaceEvent`s of `cfa4-surface-model`; keeping
//! this protocol separate lets the event model evolve without touching the child.

use serde::{Deserialize, Serialize};

/// The protocol name in [`Event::Hello`].
pub const PROTOCOL: &str = "cfa4-surface-adapter";
/// The protocol version this crate speaks, sent in [`Event::Hello`] (version 2 adds `family`
/// and `kind`; READY-V4.4).
pub const PROTOCOL_VERSION: u32 = 3;
/// The oldest adapter protocol version the supervisor still accepts (version 1 has no `family`
/// or `kind`; it is a surface adapter).
pub const MIN_PROTOCOL_VERSION: u32 = 1;
/// Largest key image a command may carry, per side, in pixels.
pub const MAX_IMAGE_SIDE: u32 = 1024;

/// Machine-readable error codes (plan §5.3; AC-13).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The device node cannot be opened: the udev `uaccess` rule is missing (plan §5.5).
    PermissionDenied,
    /// Another program holds the device (plan §8.1: CFA4 does not take it).
    DeviceBusy,
    /// The firmware does not answer as the profile expects.
    FirmwareUnknown,
    /// The device answers, but not in the expected protocol.
    ProtocolMismatch,
    /// The device stopped answering.
    IoTimeout,
    /// Any other I/O error.
    IoError,
    /// A command line that is not valid JSON or not a known command.
    BadRequest,
    /// A command for a device this adapter does not have open.
    DeviceNotFound,
    /// A command the model cannot do (no such key, no display).
    Unsupported,
    /// A caught panic or another unexpected failure inside the adapter.
    Internal,
}

impl ErrorCode {
    /// Every code, for tests and for tables that must cover all of them (AC-13).
    pub const ALL: [ErrorCode; 10] = [
        ErrorCode::PermissionDenied,
        ErrorCode::DeviceBusy,
        ErrorCode::FirmwareUnknown,
        ErrorCode::ProtocolMismatch,
        ErrorCode::IoTimeout,
        ErrorCode::IoError,
        ErrorCode::BadRequest,
        ErrorCode::DeviceNotFound,
        ErrorCode::Unsupported,
        ErrorCode::Internal,
    ];

    /// The code as it is written on the wire and in `surfaceError` events.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::PermissionDenied => "permission_denied",
            ErrorCode::DeviceBusy => "device_busy",
            ErrorCode::FirmwareUnknown => "firmware_unknown",
            ErrorCode::ProtocolMismatch => "protocol_mismatch",
            ErrorCode::IoTimeout => "io_timeout",
            ErrorCode::IoError => "io_error",
            ErrorCode::BadRequest => "bad_request",
            ErrorCode::DeviceNotFound => "device_not_found",
            ErrorCode::Unsupported => "unsupported",
            ErrorCode::Internal => "internal",
        }
    }

    /// What happened and what the user can do (English source strings; the clients translate them
    /// through `i18n/<lang>.tsv`, plan §5.3, AC-13).
    pub fn hint(self) -> (&'static str, &'static str) {
        match self {
            ErrorCode::PermissionDenied => {
                // no source-tree path: only a source checkout has one (AC-12, AC-13)
                (
                    "CFA4 may not open the device.",
                    "Plug the device in again. If CFA4 was not installed from the .deb package, open the Controllers page to see the udev rule to install (docs/control-surfaces-access.md).",
                )
            }
            ErrorCode::DeviceBusy => (
                "Another program is using the device.",
                "Close the other program (for example Bitfocus Companion) and plug the device in again; CFA4 does not take it over.",
            ),
            ErrorCode::FirmwareUnknown => (
                "The device's firmware does not answer as expected.",
                "Update or reset the device with its maker's tool, then reconnect it; send the Diagnostics data if it persists.",
            ),
            ErrorCode::ProtocolMismatch => (
                "The device or the adapter speaks a protocol this CFA4 does not know.",
                "Update CFA4 and its adapters to the same version, then restart the adapter.",
            ),
            ErrorCode::IoTimeout => ("The device stopped answering.", "Check the cable and the USB port, then plug the device in again."),
            ErrorCode::IoError => ("Reading or writing the device failed.", "Plug the device in again; if it repeats, save the Diagnostics data."),
            ErrorCode::BadRequest => {
                ("The adapter received a command it could not read.", "Restart the adapter; if it repeats, report it with the Diagnostics data.")
            }
            ErrorCode::DeviceNotFound => ("The device is no longer connected.", "Connect the device again."),
            ErrorCode::Unsupported => ("The device has no such key or output.", "Choose a control the device has (see the Compatibility tab)."),
            ErrorCode::Internal => {
                ("The adapter failed unexpectedly.", "Restart the adapter; the other devices keep working. Report it with the Diagnostics data.")
            }
        }
    }
}

/// A group of controls of a connected device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlGroup {
    /// Control id within the model (`keys`, `buttons`), as in the catalogue.
    pub id: String,
    /// Control type of plan §3.3 (`lcd_key`, `key`).
    #[serde(rename = "type")]
    pub control_type: String,
    pub count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    /// Key image size in pixels, for controls with a display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<(u32, u32)>,
}

/// What an adapter child process is for (`hello.kind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AdapterKind {
    /// A control surface (the default, and what every version 1 adapter is).
    #[default]
    Surface,
    /// A capture or playout device host (DeckLink, CFA4-DECKLINK-001).
    Io,
    /// A kind this supervisor does not know; refused by [`check_hello`].
    #[serde(other)]
    Unknown,
}

/// What a supervisor learns from an accepted hello.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelloInfo {
    pub version: u32,
    pub family: String,
    pub kind: AdapterKind,
}

/// A hello the supervisor refuses; the child is stopped and the rest keeps running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelloRefused {
    /// Always [`ErrorCode::ProtocolMismatch`].
    pub code: ErrorCode,
    pub message: String,
}

/// Checks the first line of a child: protocol name, version range and kind. Never panics; a
/// refused hello is a value the supervisor reports (READY-V4.4).
pub fn check_hello(event: &Event) -> Result<HelloInfo, HelloRefused> {
    let refuse = |message: String| HelloRefused { code: ErrorCode::ProtocolMismatch, message };
    let Event::Hello { protocol, version, adapter, family, kind, .. } = event else {
        return Err(refuse("the first line of an adapter must be hello".into()));
    };
    if protocol != PROTOCOL {
        return Err(refuse(format!("unknown protocol {protocol:?}")));
    }
    if !(MIN_PROTOCOL_VERSION..=PROTOCOL_VERSION).contains(version) {
        return Err(refuse(format!("protocol version {version} is not supported (supported: {MIN_PROTOCOL_VERSION} to {PROTOCOL_VERSION})")));
    }
    if *kind == AdapterKind::Unknown {
        return Err(refuse("unknown adapter kind".into()));
    }
    let family = if family.is_empty() { adapter.clone() } else { family.clone() };
    Ok(HelloInfo { version: *version, family, kind: *kind })
}

/// Child → supervisor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    #[serde(rename_all = "camelCase")]
    Hello {
        protocol: String,
        /// `protocolVersion` on the wire; a version 1 child writes `version`.
        #[serde(rename = "protocolVersion", alias = "version")]
        version: u32,
        adapter: String,
        adapter_version: String,
        models: Vec<String>,
        /// The adapter family; empty (absent in version 1) means `adapter`.
        #[serde(default)]
        family: String,
        /// Absent in version 1: a surface.
        #[serde(default)]
        kind: AdapterKind,
    },
    #[serde(rename_all = "camelCase")]
    Connected {
        /// Stable id while connected: `hid:<vid>:<pid>:<device path>`.
        device: String,
        /// Catalogue model id (`ajazz.akp153e`).
        model: String,
        vid: u16,
        pid: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        firmware: Option<String>,
        /// `sha256:<hex>` of the serial number; never the serial itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        serial_hash: Option<String>,
        /// False when every unit of the model reports the same serial (so the profile must
        /// bind to the USB path instead; plan §7.3).
        serial_unique: bool,
        controls: Vec<ControlGroup>,
    },
    Disconnected {
        device: String,
    },
    Input {
        device: String,
        control: String,
        index: u32,
        action: InputAction,
        /// Protocol 3: the adapter's `CLOCK_MONOTONIC` in nanoseconds when it read the input.
        /// Linux has one such clock for every process, so the supervisor compares it with its
        /// own reading (AC-05). Absent from an older adapter: the latency is then unknown.
        #[serde(default, rename = "tsNs", skip_serializing_if = "Option::is_none")]
        ts_ns: Option<u64>,
    },
    /// The answer to a command that carried a `seq`.
    Ack {
        seq: u64,
    },
    #[serde(rename_all = "camelCase")]
    Error {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seq: Option<u64>,
        code: ErrorCode,
        message: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputAction {
    Press,
    Release,
}

/// Supervisor → child.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Command {
    /// Show an image on one key. `rgba` is base64 of `width × height × 4` bytes.
    #[serde(rename_all = "camelCase")]
    SetImage {
        #[serde(default)]
        seq: Option<u64>,
        device: String,
        control: String,
        index: u32,
        width: u32,
        height: u32,
        rgba: String,
    },
    /// Blank one key, or every key when `index` is absent.
    ClearImage {
        #[serde(default)]
        seq: Option<u64>,
        device: String,
        #[serde(default)]
        index: Option<u32>,
    },
    SetBrightness {
        #[serde(default)]
        seq: Option<u64>,
        device: String,
        percent: u8,
    },
    Sleep {
        #[serde(default)]
        seq: Option<u64>,
        device: String,
    },
    /// Close every device and end the process.
    Quit,
}

impl Command {
    pub fn seq(&self) -> Option<u64> {
        match self {
            Command::SetImage { seq, .. } | Command::ClearImage { seq, .. } | Command::SetBrightness { seq, .. } | Command::Sleep { seq, .. } => *seq,
            Command::Quit => None,
        }
    }

    pub fn device(&self) -> Option<&str> {
        match self {
            Command::SetImage { device, .. } | Command::ClearImage { device, .. } | Command::SetBrightness { device, .. } | Command::Sleep { device, .. } => {
                Some(device)
            }
            Command::Quit => None,
        }
    }
}

/// Decodes and checks the pixels of a [`Command::SetImage`].
pub fn decode_rgba(width: u32, height: u32, rgba: &str) -> Result<image::RgbaImage, String> {
    use base64::Engine as _;
    if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(format!("image size {width}×{height} is outside 1…{MAX_IMAGE_SIDE}"));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(rgba).map_err(|e| format!("rgba is not base64: {e}"))?;
    let want = (width as usize) * (height as usize) * 4;
    if bytes.len() != want {
        return Err(format!("rgba has {} bytes, {width}×{height} needs {want}", bytes.len()));
    }
    image::RgbaImage::from_raw(width, height, bytes).ok_or_else(|| "rgba does not fit the size".to_owned())
}

/// Encodes pixels for a [`Command::SetImage`] (supervisor side and tests).
pub fn encode_rgba(pixels: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(pixels)
}

/// `sha256:<hex>` of a serial number (plan §4.2: the repository and logs never see the serial).
pub fn serial_hash(serial: &str) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(serial.as_bytes());
    let mut out = String::with_capacity(7 + 64);
    out.push_str("sha256:");
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// The system monotonic clock (`CLOCK_MONOTONIC`) in nanoseconds; the same value in every process
/// of the machine, which is what the `tsNs` of an `input` event needs.
pub fn monotonic_ns() -> u64 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    u64::try_from(t.tv_sec).unwrap_or(0).saturating_mul(1_000_000_000).saturating_add(u64::try_from(t.tv_nsec).unwrap_or(0))
}
