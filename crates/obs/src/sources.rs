//! Capture sources of the live studio (CFA4-LIVE-STUDIO-001 phase S2): what the engine asks the
//! host to capture ([`AudioRef`]), what the host reports back ([`SourceEvent`]) and the devices
//! it lists ([`Device`]).
//!
//! Sound sources have no picture, so they are not layers of the scene: the scene carries them
//! apart (`HostScene::audio`). Everything here comes from another process or from the sound
//! server, so [`AudioRef::check`] checks it and a bad entry is an error, never a panic.

use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};

/// Most capture sources (sound, later camera and screen) one scene may carry.
pub const MAX_CAPTURES: usize = 32;
/// Longest device id, in bytes (the project's limit, `cfa4_project::studio::MAX_DEVICE_BYTES`).
pub const MAX_DEVICE_BYTES: usize = 512;
/// The quietest level reported, in dB (silence, and anything libobs reports as minus infinity).
pub const SILENCE_DB: f32 = -120.0;

/// Which sound a sound source captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioKind {
    /// A microphone or line input.
    Input,
    /// What the computer plays (the monitor of an output device).
    Output,
}

/// A sound source of the scene.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioRef {
    /// The project's source id.
    pub id: u64,
    pub kind: AudioKind,
    /// The capture device (a PulseAudio / PipeWire-Pulse source name); empty: the default one.
    #[serde(default)]
    pub device: String,
}

impl AudioRef {
    /// Checks the entry: a device id of a sane size and without NUL (it becomes a C string).
    pub fn check(&self) -> Result<()> {
        if self.device.len() > MAX_DEVICE_BYTES || self.device.contains('\0') {
            return Err(StudioError::Invalid(format!("sound source {}: the device id is too long or not an id", self.id)));
        }
        Ok(())
    }
}

/// What a device list is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    AudioInput,
    AudioOutput,
}

impl DeviceKind {
    /// Parses `audioInput` or `audioOutput`.
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "audioInput" => Ok(Self::AudioInput),
            "audioOutput" => Ok(Self::AudioOutput),
            other => Err(StudioError::Invalid(format!("unknown device kind `{other}` (audioInput or audioOutput)"))),
        }
    }
}

/// A capture device the sound server offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// What a source's `device` holds.
    pub id: String,
    /// What to show a person.
    pub name: String,
}

/// How a capture source is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceState {
    /// Running.
    Ok,
    /// Waiting for something outside (the desktop portal's permission, S2d).
    Waiting,
    /// Its device is not there (unplugged, no sound server); it comes back by itself.
    Lost,
    /// It cannot run (the capture module is missing, the user said no…).
    Error,
}

/// What a backend tells about a capture source (the host sends it as a `sourceStatus` or
/// `sourceLevel` event).
#[derive(Clone, Debug, PartialEq)]
pub enum SourceEvent {
    /// The state changed.
    Status { id: u64, state: SourceState, message: String },
    /// A level measurement (at most every 50 ms per source), in dB.
    Level { id: u64, peak_db: f32, rms_db: f32 },
}

/// A level as the status reports it: finite and at least [`SILENCE_DB`].
pub fn clamp_db(v: f32) -> f32 {
    if v.is_nan() { SILENCE_DB } else { v.clamp(SILENCE_DB, 20.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_refs_are_checked() {
        let ok = AudioRef { id: 1, kind: AudioKind::Input, device: "alsa_input.x".into() };
        assert!(ok.check().is_ok());
        assert!(AudioRef { device: String::new(), ..ok.clone() }.check().is_ok(), "the default device");
        assert!(AudioRef { device: "a\0b".into(), ..ok.clone() }.check().is_err());
        assert!(AudioRef { device: "x".repeat(MAX_DEVICE_BYTES + 1), ..ok }.check().is_err());
    }

    #[test]
    fn the_wire_forms_are_stable() {
        let a = AudioRef { id: 7, kind: AudioKind::Output, device: String::new() };
        assert_eq!(serde_json::to_string(&a).expect("json"), r#"{"id":7,"kind":"output","device":""}"#);
        assert_eq!(
            serde_json::from_str::<AudioRef>(r#"{"id":7,"kind":"input"}"#).ok(),
            Some(AudioRef { id: 7, kind: AudioKind::Input, device: String::new() })
        );
        assert_eq!(serde_json::to_string(&SourceState::Lost).expect("json"), r#""lost""#);
        assert!(DeviceKind::parse("audioInput").is_ok() && DeviceKind::parse("camera").is_err());
    }

    #[test]
    fn levels_are_finite() {
        assert_eq!(clamp_db(f32::NEG_INFINITY), SILENCE_DB);
        assert_eq!(clamp_db(f32::NAN), SILENCE_DB);
        assert_eq!(clamp_db(f32::INFINITY), 20.0);
        assert_eq!(clamp_db(-6.0), -6.0);
    }
}
