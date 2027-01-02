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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioRef {
    /// The project's source id.
    pub id: u64,
    pub kind: AudioKind,
    /// The capture device (a PulseAudio / PipeWire-Pulse source name); empty: the default one.
    #[serde(default)]
    pub device: String,
    /// The mixer strip (S3); a change of it never restarts the capture.
    #[serde(default, skip_serializing_if = "AudioMix::is_default")]
    pub mix: AudioMix,
    /// The filter chain, in the order it is applied (S3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<AudioFilter>,
}

/// Most filters one sound source can carry (the project's limit).
pub const MAX_FILTERS: usize = 8;

/// The sound filters (`obs-filters`, S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterKind {
    NoiseSuppression,
    NoiseGate,
    Compressor,
    Limiter,
    Expander,
    Gain,
    Equalizer,
}

/// One number of a filter: the project's name, the libobs settings key, whether libobs reads it as
/// a whole number, the default and the limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterKey {
    pub name: &'static str,
    pub key: &'static core::ffi::CStr,
    pub int: bool,
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

const fn float(name: &'static str, key: &'static core::ffi::CStr, default: f64, min: f64, max: f64) -> FilterKey {
    FilterKey { name, key, int: false, default, min, max }
}

const fn whole(name: &'static str, key: &'static core::ffi::CStr, default: f64, min: f64, max: f64) -> FilterKey {
    FilterKey { name, key, int: true, default, min, max }
}

impl FilterKind {
    /// The libobs source type id (the newest version of the noise suppression filter).
    pub fn obs_id(self) -> &'static core::ffi::CStr {
        match self {
            Self::NoiseSuppression => c"noise_suppress_filter_v2",
            Self::NoiseGate => c"noise_gate_filter",
            Self::Compressor => c"compressor_filter",
            Self::Limiter => c"limiter_filter",
            Self::Expander => c"expander_filter",
            Self::Gain => c"gain_filter",
            Self::Equalizer => c"basic_eq_filter",
        }
    }

    pub fn keys(self) -> &'static [FilterKey] {
        match self {
            Self::NoiseSuppression => const { &[] },
            Self::NoiseGate => {
                const {
                    &[
                        float("openDb", c"open_threshold", -26.0, -96.0, 0.0),
                        float("closeDb", c"close_threshold", -32.0, -96.0, 0.0),
                        whole("attackMs", c"attack_time", 25.0, 0.0, 10_000.0),
                        whole("holdMs", c"hold_time", 200.0, 0.0, 10_000.0),
                        whole("releaseMs", c"release_time", 150.0, 0.0, 10_000.0),
                    ]
                }
            }
            Self::Compressor => {
                const {
                    &[
                        float("ratio", c"ratio", 10.0, 1.0, 32.0),
                        float("thresholdDb", c"threshold", -18.0, -60.0, 0.0),
                        whole("attackMs", c"attack_time", 6.0, 1.0, 500.0),
                        whole("releaseMs", c"release_time", 60.0, 1.0, 1000.0),
                        float("outputGainDb", c"output_gain", 0.0, -32.0, 32.0),
                    ]
                }
            }
            Self::Limiter => const { &[float("thresholdDb", c"threshold", -6.0, -60.0, 0.0), whole("releaseMs", c"release_time", 60.0, 1.0, 1000.0)] },
            Self::Expander => {
                const {
                    &[
                        float("ratio", c"ratio", 2.0, 1.0, 20.0),
                        float("thresholdDb", c"threshold", -40.0, -60.0, 0.0),
                        whole("attackMs", c"attack_time", 10.0, 1.0, 100.0),
                        whole("releaseMs", c"release_time", 50.0, 1.0, 1000.0),
                        float("outputGainDb", c"output_gain", 0.0, -32.0, 32.0),
                    ]
                }
            }
            Self::Gain => const { &[float("gainDb", c"db", 0.0, -30.0, 30.0)] },
            Self::Equalizer => {
                const { &[float("lowDb", c"low", 0.0, -20.0, 20.0), float("midDb", c"mid", 0.0, -20.0, 20.0), float("highDb", c"high", 0.0, -20.0, 20.0)] }
            }
        }
    }
}

/// One filter of the chain, as the host applies it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFilter {
    pub kind: FilterKind,
    /// Numbers by the project's names; a missing one is the default.
    #[serde(default)]
    pub params: Vec<(String, f64)>,
}

impl AudioFilter {
    /// The number of `key`, inside its limits (the host reads it from another process).
    pub fn value(&self, key: &FilterKey) -> f64 {
        let given = self.params.iter().find(|(n, _)| n == key.name).map(|(_, v)| *v);
        given.filter(|v| v.is_finite()).map_or(key.default, |v| v.clamp(key.min, key.max))
    }
}

/// Volume, mute and sync offset of a sound source (S3).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioMix {
    /// Volume in dB (0: unchanged).
    #[serde(default)]
    pub volume_db: f32,
    #[serde(default)]
    pub muted: bool,
    /// Delays the sound against the picture, in milliseconds (negative: advances it).
    #[serde(default)]
    pub sync_offset_ms: i32,
}

impl Default for AudioMix {
    fn default() -> Self {
        AudioMix { volume_db: 0.0, muted: false, sync_offset_ms: 0 }
    }
}

/// Quietest and loudest volume the host accepts, in dB (the project's limits).
pub const MIN_VOLUME_DB: f32 = -100.0;
pub const MAX_VOLUME_DB: f32 = 20.0;
/// Earliest and latest sync offset the host accepts, in milliseconds.
pub const MIN_SYNC_MS: i32 = -950;
pub const MAX_SYNC_MS: i32 = 20_000;

impl AudioMix {
    pub fn is_default(&self) -> bool {
        *self == AudioMix::default()
    }

    /// The strip with every number inside its limits (the host reads it from another process).
    pub fn clamped(self) -> Self {
        let volume_db = if self.volume_db.is_finite() { self.volume_db.clamp(MIN_VOLUME_DB, MAX_VOLUME_DB) } else { 0.0 };
        AudioMix { volume_db, muted: self.muted, sync_offset_ms: self.sync_offset_ms.clamp(MIN_SYNC_MS, MAX_SYNC_MS) }
    }

    /// The linear factor libobs multiplies the samples with.
    pub fn gain(&self) -> f32 {
        10f32.powf(self.clamped().volume_db / 20.0)
    }

    /// The sync offset in nanoseconds, as libobs wants it.
    pub fn sync_offset_ns(&self) -> i64 {
        i64::from(self.clamped().sync_offset_ms) * 1_000_000
    }
}

impl AudioRef {
    /// Whether both entries run the same capture: the strip may differ, it is applied in place.
    pub fn same_capture(&self, other: &AudioRef) -> bool {
        self.id == other.id && self.kind == other.kind && self.device == other.device
    }

    /// Checks the entry: a sane number of filters, a device id of a sane size and without NUL (it becomes a C string).
    pub fn check(&self) -> Result<()> {
        if self.filters.len() > MAX_FILTERS {
            return Err(StudioError::Invalid(format!("sound source {}: too many filters", self.id)));
        }
        if self.device.len() > MAX_DEVICE_BYTES || self.device.contains('\0') {
            return Err(StudioError::Invalid(format!("sound source {}: the device id is too long or not an id", self.id)));
        }
        Ok(())
    }
}

/// A camera of the scene (S2c): a layer whose picture the camera makes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraSpec {
    /// The project's source id (the layer's).
    pub id: u64,
    /// The capture device (a stable `/dev/v4l/by-id/…` path, or `/dev/videoN`); empty: none chosen.
    #[serde(default)]
    pub device: String,
    /// The mode asked for; 0: the camera's own.
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub fps: u32,
}

impl CameraSpec {
    /// Checks the entry: a device that is a `/dev/` path of a sane size and without NUL (it becomes
    /// a C string and a file name), and a mode that is both sides or none.
    pub fn check(&self) -> Result<()> {
        let bad = |why: &str| Err(StudioError::Invalid(format!("camera {}: {why}", self.id)));
        if self.device.len() > MAX_DEVICE_BYTES || self.device.contains('\0') {
            return bad("the device id is too long or not an id");
        }
        if !self.device.is_empty() && !self.device.starts_with("/dev/") {
            return bad("the device must be a /dev/ path");
        }
        if (self.width == 0) != (self.height == 0) || self.width > 0xffff || self.height > 0xffff || self.fps > crate::MAX_FPS {
            return bad("the mode is out of range");
        }
        Ok(())
    }
}

/// What a screen source offers to share.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScreenTarget {
    Monitor,
    Window,
    #[default]
    Either,
}

/// Longest permission token, in bytes.
pub const MAX_TOKEN_BYTES: usize = 512;

/// A screen or window of the scene (S2d): the desktop portal's own dialog asks the person what
/// to share.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenSpec {
    /// The project's source id (the layer's).
    pub id: u64,
    #[serde(default)]
    pub target: ScreenTarget,
    /// Whether the mouse pointer is in the picture.
    #[serde(default)]
    pub cursor: bool,
    /// The portal's restore token from an earlier permission (empty: ask). A permission, not a
    /// password, but it is kept out of logs: `Debug` leaves it out.
    #[serde(default)]
    pub token: String,
}

impl std::fmt::Debug for ScreenSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenSpec")
            .field("id", &self.id)
            .field("target", &self.target)
            .field("cursor", &self.cursor)
            .field("token", &!self.token.is_empty())
            .finish()
    }
}

impl ScreenSpec {
    /// Checks the entry: a token of a sane size and without NUL (it becomes a C string).
    pub fn check(&self) -> Result<()> {
        if self.token.len() > MAX_TOKEN_BYTES || self.token.contains('\0') {
            return Err(StudioError::Invalid(format!("screen {}: the permission token is too long or not a token", self.id)));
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
    /// A V4L2 camera (S2c).
    Camera,
}

impl DeviceKind {
    /// Parses `audioInput`, `audioOutput` or `camera`.
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "audioInput" => Ok(Self::AudioInput),
            "audioOutput" => Ok(Self::AudioOutput),
            "camera" => Ok(Self::Camera),
            other => Err(StudioError::Invalid(format!("unknown device kind `{other}` (audioInput, audioOutput or camera)"))),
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
    /// The portal gave a new restore token (S2d); the engine keeps it for next time.
    Token { id: u64, token: String },
}

/// Most cameras a device list returns.
const MAX_CAMERAS: usize = 64;

/// The V4L2 cameras of the machine under `root` (`/` in the program; a fake tree in tests).
///
/// Each capture node (`/sys/class/video4linux/videoN`, index 0: the other nodes of a camera carry
/// metadata) is one camera. Its id is the most stable name it has: the `/dev/v4l/by-id` link
/// (the camera's own serial, so it survives a replug into another port), else `by-path`, else
/// `/dev/videoN` (D-S2-6). Sorted by id; at most 64.
pub fn camera_devices(root: &std::path::Path) -> Vec<Device> {
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).ok().map(|s| s.trim().to_string());
    let Ok(entries) = std::fs::read_dir(root.join("sys/class/video4linux")) else { return Vec::new() };
    let mut nodes: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.strip_prefix("video").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))
        .collect();
    nodes.sort();
    // the links of /dev/v4l/by-id and by-path: link name → node name
    let links = |dir: &str| -> Vec<(String, String)> {
        let Ok(rd) = std::fs::read_dir(root.join("dev/v4l").join(dir)) else { return Vec::new() };
        rd.filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().into_string().ok()?;
            let target = std::fs::read_link(e.path()).ok()?;
            Some((name, target.file_name()?.to_str()?.to_string()))
        })
        .collect()
    };
    let (by_id, by_path) = (links("by-id"), links("by-path"));
    let mut out = Vec::new();
    for node in nodes.into_iter().take(MAX_CAMERAS * 4) {
        let dir = root.join("sys/class/video4linux").join(&node);
        if read(dir.join("index")).is_some_and(|i| i != "0") || !root.join("dev").join(&node).exists() {
            continue;
        }
        let pick = |set: &[(String, String)], sub: &str| {
            let mut m: Vec<&String> = set.iter().filter(|(_, t)| *t == node).map(|(n, _)| n).collect();
            m.sort();
            m.first().map(|n| format!("/dev/v4l/{sub}/{n}"))
        };
        let id = pick(&by_id, "by-id").or_else(|| pick(&by_path, "by-path")).unwrap_or_else(|| format!("/dev/{node}"));
        if id.len() > MAX_DEVICE_BYTES {
            continue;
        }
        let name = read(dir.join("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| node.clone());
        out.push(Device { id, name });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.truncate(MAX_CAMERAS);
    out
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
        let ok = AudioRef { id: 1, kind: AudioKind::Input, device: "alsa_input.x".into(), mix: Default::default(), filters: Vec::new() };
        assert!(ok.check().is_ok());
        assert!(AudioRef { device: String::new(), ..ok.clone() }.check().is_ok(), "the default device");
        assert!(AudioRef { device: "a\0b".into(), ..ok.clone() }.check().is_err());
        assert!(AudioRef { device: "x".repeat(MAX_DEVICE_BYTES + 1), ..ok }.check().is_err());
    }

    #[test]
    fn the_wire_forms_are_stable() {
        let a = AudioRef { id: 7, kind: AudioKind::Output, device: String::new(), mix: Default::default(), filters: Vec::new() };
        assert_eq!(serde_json::to_string(&a).expect("json"), r#"{"id":7,"kind":"output","device":""}"#);
        assert_eq!(
            serde_json::from_str::<AudioRef>(r#"{"id":7,"kind":"input"}"#).ok(),
            Some(AudioRef { id: 7, kind: AudioKind::Input, device: String::new(), mix: Default::default(), filters: Vec::new() })
        );
        assert_eq!(serde_json::to_string(&SourceState::Lost).expect("json"), r#""lost""#);
        assert!(DeviceKind::parse("audioInput").is_ok() && DeviceKind::parse("camera").is_ok() && DeviceKind::parse("screen").is_err());
    }

    #[test]
    fn cameras_are_checked() {
        let ok = CameraSpec { id: 1, device: "/dev/video0".into(), width: 1280, height: 720, fps: 30 };
        assert!(ok.check().is_ok());
        assert!(CameraSpec { device: String::new(), width: 0, height: 0, fps: 0, ..ok.clone() }.check().is_ok());
        assert!(CameraSpec { device: "video0".into(), ..ok.clone() }.check().is_err(), "not a /dev path");
        assert!(CameraSpec { device: "/dev/a\0b".into(), ..ok.clone() }.check().is_err());
        assert!(CameraSpec { width: 0, ..ok.clone() }.check().is_err(), "half a mode");
        assert!(CameraSpec { width: 70_000, ..ok.clone() }.check().is_err());
        assert!(CameraSpec { fps: 241, ..ok }.check().is_err());
    }

    #[test]
    fn cameras_are_listed_with_their_most_stable_id() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("cfa4-obs-cams-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let node = |n: &str, name: &str, index: &str| {
            let d = root.join("sys/class/video4linux").join(n);
            std::fs::create_dir_all(&d).expect("sys");
            std::fs::write(d.join("name"), format!("{name}\n")).expect("name");
            std::fs::write(d.join("index"), format!("{index}\n")).expect("index");
            std::fs::create_dir_all(root.join("dev")).expect("dev");
            std::fs::write(root.join("dev").join(n), "").expect("node");
        };
        node("video0", "HD Webcam", "0");
        node("video1", "HD Webcam (metadata)", "1");
        node("video2", "Capture card", "0");
        node("video3", "Loopback", "0");
        node("video9x", "not a node", "0");
        std::fs::create_dir_all(root.join("dev/v4l/by-id")).expect("by-id");
        std::fs::create_dir_all(root.join("dev/v4l/by-path")).expect("by-path");
        symlink("../../video0", root.join("dev/v4l/by-id/usb-Acme_HD_Webcam-video-index0")).expect("link");
        symlink("../../video2", root.join("dev/v4l/by-path/pci-0000:00:14.0-usb-0:2:1.0-video-index0")).expect("link");
        let devices = camera_devices(&root);
        let ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            ["/dev/video3", "/dev/v4l/by-id/usb-Acme_HD_Webcam-video-index0", "/dev/v4l/by-path/pci-0000:00:14.0-usb-0:2:1.0-video-index0"]
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>(),
            "sorted by id; the metadata node and the odd name are left out"
        );
        assert_eq!(devices.iter().find(|d| d.id.contains("by-id")).map(|d| d.name.as_str()), Some("HD Webcam"));
        // a machine with no cameras, or no /sys at all, has an empty list
        assert!(camera_devices(&root.join("nothing")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn screens_are_checked_and_never_log_their_token() {
        let ok = ScreenSpec { id: 2, target: ScreenTarget::Window, cursor: true, token: "abc".into() };
        assert!(ok.check().is_ok());
        assert!(ScreenSpec { token: "a\0b".into(), ..ok.clone() }.check().is_err());
        assert!(ScreenSpec { token: "x".repeat(MAX_TOKEN_BYTES + 1), ..ok.clone() }.check().is_err());
        assert!(!format!("{ok:?}").contains("abc"), "the token stays out of logs");
        let back: ScreenSpec = serde_json::from_str(r#"{"id":2}"#).expect("defaults");
        assert_eq!(back, ScreenSpec { id: 2, ..Default::default() });
    }

    #[test]
    fn levels_are_finite() {
        assert_eq!(clamp_db(f32::NEG_INFINITY), SILENCE_DB);
        assert_eq!(clamp_db(f32::NAN), SILENCE_DB);
        assert_eq!(clamp_db(f32::INFINITY), 20.0);
        assert_eq!(clamp_db(-6.0), -6.0);
    }

    /// S3: the strip is not written when it is the default, the gain follows the dB, a hostile
    /// strip is clamped, and a changed strip is still the same capture.
    #[test]
    fn the_mixer_strip_is_clamped_and_does_not_change_the_capture() {
        let a = AudioRef { id: 1, kind: AudioKind::Input, device: String::new(), mix: AudioMix::default(), filters: Vec::new() };
        assert_eq!(serde_json::to_string(&a).expect("json"), r#"{"id":1,"kind":"input","device":""}"#);
        let b = AudioRef { mix: AudioMix { volume_db: -6.0, muted: true, sync_offset_ms: 40 }, ..a.clone() };
        let line = serde_json::to_string(&b).expect("json");
        assert_eq!(line, r#"{"id":1,"kind":"input","device":"","mix":{"volumeDb":-6.0,"muted":true,"syncOffsetMs":40}}"#);
        assert_eq!(serde_json::from_str::<AudioRef>(&line).ok(), Some(b.clone()));
        assert!(a.same_capture(&b) && a != b);
        assert!(!a.same_capture(&AudioRef { id: 2, ..a.clone() }));
        assert!((AudioMix::default().gain() - 1.0).abs() < 1e-6);
        assert!((AudioMix { volume_db: -20.0, ..Default::default() }.gain() - 0.1).abs() < 1e-6);
        assert_eq!(AudioMix { sync_offset_ms: 40, ..Default::default() }.sync_offset_ns(), 40_000_000);
        let wild = AudioMix { volume_db: f32::INFINITY, muted: false, sync_offset_ms: i32::MIN }.clamped();
        assert_eq!((wild.volume_db, wild.sync_offset_ms), (0.0, MIN_SYNC_MS));
        assert_eq!(AudioMix { volume_db: 1e9, ..Default::default() }.clamped().volume_db, MAX_VOLUME_DB);
        // a line of another version with a strip field missing or extra still reads
        assert!(serde_json::from_str::<AudioRef>(r#"{"id":1,"kind":"output","mix":{"muted":true},"later":1}"#).is_ok());
    }
}
