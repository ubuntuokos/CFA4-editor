//! The control protocol between the supervisor and a provider process such as `cfa4-io-host`
//! (CFA4-DECKLINK-001 F1a.3, ADR 0019): one JSON object per line, commands one way and events the
//! other. The pictures do not travel here; they go through the frame ring
//! (`cfa4_io_core::ring`), whose path the host reports in [`Event::InputOpened`].
//!
//! This module is only the vocabulary and the line codec. It opens no socket and starts no
//! process: the supervisor (`cfa4-io`, F1b) chooses the transport (the host's standard streams or
//! a Unix socket) and reads with [`decode_line`]. Every line is bounded, and a line that is too
//! long, not JSON or not a known message is an error value, never a panic.
//!
//! Unknown commands and events do not break an older peer: [`decode_line`] reports them as
//! [`ProtocolError::Unknown`] so the caller can ignore the line and carry on.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Availability, CaptureStats, DeviceEvent, DeviceId, DeviceInfo, InputConfig, PixelFormat, ProviderKind};

/// The protocol version this build speaks. A peer with another major version is refused
/// ([`check_version`]).
pub const PROTOCOL_VERSION: u32 = 1;

/// The longest accepted line, in bytes, newline included (a device list of many cards is far
/// smaller).
pub const MAX_LINE: usize = 1 << 20;

/// Why a line could not be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    #[error("protocol line of {0} bytes is longer than {MAX_LINE}")]
    TooLong(usize),
    #[error("protocol line is not valid JSON: {0}")]
    Malformed(String),
    /// Valid JSON of a kind this version does not know; the caller may ignore it.
    #[error("unknown protocol message: {0}")]
    Unknown(String),
    #[error("protocol version {theirs} is not supported (this is {ours})")]
    Version { theirs: u32, ours: u32 },
}

/// What the supervisor asks of the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum Command {
    /// The first line: the supervisor's protocol version.
    #[serde(rename_all = "camelCase")]
    Hello {
        protocol_version: u32,
    },
    /// List the devices; answered by [`Event::Devices`] carrying `request`.
    Devices {
        request: u64,
    },
    /// Open an input; answered by [`Event::InputOpened`] or [`Event::Error`] carrying `request`.
    OpenInput {
        request: u64,
        device: DeviceId,
        config: InputConfig,
    },
    StartCapture {
        handle: u64,
    },
    StopCapture {
        handle: u64,
    },
    CloseInput {
        handle: u64,
    },
    /// Liveness check; answered by [`Event::Pong`].
    Ping {
        nonce: u64,
    },
    /// End cleanly.
    Quit,
}

/// Why a request failed (a stable code for the UI; `message` is for people).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    DeviceNotFound,
    DeviceBusy,
    Unsupported,
    NoSignal,
    NotInstalled,
    BadRequest,
    Internal,
}

/// What the host tells the supervisor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum Event {
    /// The first line from the host: it runs, speaks `protocol_version`, and `availability` says
    /// whether the vendor software is there.
    #[serde(rename_all = "camelCase")]
    Ready {
        protocol_version: u32,
        provider: ProviderKind,
        availability: Availability,
    },
    Devices {
        request: u64,
        devices: Vec<DeviceInfo>,
    },
    /// An input is open: its pictures go to the ring at `ring_path`.
    #[serde(rename_all = "camelCase")]
    InputOpened {
        request: u64,
        handle: u64,
        ring_path: String,
        width: u32,
        height: u32,
        format: PixelFormat,
    },
    /// Counters of an open input, sent about once a second while capturing.
    Stats {
        handle: u64,
        stats: CaptureStats,
    },
    /// A hot-plug or signal change.
    Device {
        change: DeviceEvent,
    },
    /// A request failed; `request` is the number it carried, if it carried one.
    Error {
        request: Option<u64>,
        code: ErrorCode,
        message: String,
    },
    Pong {
        nonce: u64,
    },
    /// The host is ending (answer to [`Command::Quit`]).
    Stopped,
}

/// Writes one message as a line (with its newline).
pub fn encode_line<T: Serialize>(message: &T) -> Result<String, ProtocolError> {
    let mut line = serde_json::to_string(message).map_err(|e| ProtocolError::Malformed(e.to_string()))?;
    line.push('\n');
    if line.len() > MAX_LINE {
        return Err(ProtocolError::TooLong(line.len()));
    }
    Ok(line)
}

/// Reads one line (with or without its newline).
pub fn decode_line<T: DeserializeOwned>(line: &str) -> Result<T, ProtocolError> {
    if line.len() > MAX_LINE {
        return Err(ProtocolError::TooLong(line.len()));
    }
    let line = line.trim_end_matches(['\n', '\r']);
    match serde_json::from_str::<T>(line) {
        Ok(m) => Ok(m),
        Err(e) => match serde_json::from_str::<serde_json::Value>(line) {
            Ok(serde_json::Value::Object(o)) => {
                let kind = o.get("cmd").or_else(|| o.get("event")).and_then(|v| v.as_str()).unwrap_or("?");
                Err(ProtocolError::Unknown(format!("{kind}: {e}")))
            }
            _ => Err(ProtocolError::Malformed(e.to_string())),
        },
    }
}

/// Accepts a peer's version: the same version is the only one understood today.
pub fn check_version(theirs: u32) -> Result<(), ProtocolError> {
    if theirs == PROTOCOL_VERSION { Ok(()) } else { Err(ProtocolError::Version { theirs, ours: PROTOCOL_VERSION }) }
}

/// What [`read_line`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// One line, without its newline.
    Text(String),
    /// A line longer than [`MAX_LINE`]; its bytes were read and thrown away (never stored), and the
    /// number of bytes is given.
    TooLong(usize),
}

/// Reads one line from `reader` with memory bounded by [`MAX_LINE`]: a peer that never sends a
/// newline cannot make the reader grow. `Ok(None)` is the end of the stream. Bytes that are not
/// UTF-8 are replaced, so they reach [`decode_line`] as a malformed line, not as an I/O error.
pub fn read_line<R: std::io::BufRead>(reader: &mut R) -> std::io::Result<Option<Line>> {
    let mut line: Vec<u8> = Vec::new();
    let mut total = 0usize;
    let mut seen_any = false;
    loop {
        let (used, done) = {
            let buf = match reader.fill_buf() {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if buf.is_empty() {
                break;
            }
            seen_any = true;
            match buf.iter().position(|b| *b == b'\n') {
                Some(i) => {
                    if total.saturating_add(i) <= MAX_LINE {
                        line.extend_from_slice(buf.get(..i).unwrap_or(&[]));
                    }
                    total = total.saturating_add(i).saturating_add(1);
                    (i + 1, true)
                }
                None => {
                    if total.saturating_add(buf.len()) <= MAX_LINE {
                        line.extend_from_slice(buf);
                    }
                    total = total.saturating_add(buf.len());
                    (buf.len(), false)
                }
            }
        };
        reader.consume(used);
        if done {
            break;
        }
    }
    if !seen_any {
        return Ok(None);
    }
    if total > MAX_LINE {
        return Ok(Some(Line::TooLong(total)));
    }
    Ok(Some(Line::Text(String::from_utf8_lossy(&line).into_owned())))
}

#[cfg(test)]
mod tests;
