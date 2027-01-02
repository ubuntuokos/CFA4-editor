//! The live studio's scenes, kept in the project (CFA4-LIVE-STUDIO-001 §I.4, V.5, phase S1).
//!
//! A scene is an ordered list of sources (bottom first). A source is something to show (a solid
//! colour, a picture file, a line of text…) and where to show it on the studio canvas
//! ([`SourceTransform`]). The engine's `live.studio.scene.*` / `live.studio.source.*` commands
//! edit this model as undoable project edits; the live studio host builds its scene from the
//! current one.
//!
//! Everything here is read from project files, so nothing is trusted: [`LiveStudio::repair`]
//! brings every number into range and drops what cannot be shown, and the bounds below keep a
//! hostile file from growing the project or the host's work without limit.
//!
//! Passwords and stream keys never live here (plan V.5): they belong to the user's keyring.
//!
//! A source of a type this version does not know (`"type": "capture"`, written by a hand edit
//! or a build with more source types at the same project schema) does not stop the project from
//! opening: [`read_sources`] leaves that one source out of its scene and logs a warning that
//! names it (`source "Camera 1" (id 7) in scene "Main": type "capture" is not supported by this
//! version; left out`). The rest of the scene, the studio and the project open as usual
//! (READY-V2.6). Saving the project then writes the scene without it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Most scenes in a project.
pub const MAX_SCENES: usize = 100;
/// Most sources in one scene.
pub const MAX_SOURCES: usize = 200;
/// Longest scene or source name (characters).
pub const MAX_NAME_CHARS: usize = 200;
/// Longest text of a text source (characters).
pub const MAX_TEXT_CHARS: usize = 10_000;
/// Longest file path of a picture or media source (bytes).
pub const MAX_PATH_BYTES: usize = 4096;
/// Highest frame rate asked of a camera.
pub const MAX_CAMERA_FPS: u32 = 240;
/// Longest device id of a capture source (bytes): a PulseAudio name or a device path.
pub const MAX_DEVICE_BYTES: usize = 512;
/// Longest SDP text of an ST 2110 source.
pub const MAX_SDP_BYTES: usize = 16 * 1024;
/// Largest Link Offset Delay of an ST 2110 source (microseconds): one second, as the receiver's own limit.
pub const MAX_LINK_OFFSET_US: u32 = 1_000_000;
/// Quietest volume of a sound source, in dB (below it the source is as good as off: mute it).
pub const MIN_VOLUME_DB: f32 = -100.0;
/// Loudest volume of a sound source, in dB.
pub const MAX_VOLUME_DB: f32 = 20.0;
/// Most a sound source's sync offset may move the sound earlier, in milliseconds.
pub const MIN_SYNC_MS: i32 = -950;
/// Most a sound source's sync offset may delay the sound, in milliseconds.
pub const MAX_SYNC_MS: i32 = 20_000;
/// Largest side of a colour source (and of any source picture), in pixels.
pub const MAX_SOURCE_SIDE: u32 = 8192;
/// Largest absolute position on the canvas, in pixels.
pub const MAX_POSITION: f64 = 100_000.0;
/// Largest scale factor (and smallest, as `-MAX_SCALE`: a negative scale flips).
pub const MAX_SCALE: f64 = 100.0;
/// Smallest text size, in pixels.
pub const MIN_TEXT_SIZE: f64 = 4.0;
/// Largest text size, in pixels.
pub const MAX_TEXT_SIZE: f64 = 1000.0;

/// The live studio of a project: its scenes and which one is on the program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveStudio {
    /// The scenes, in the order the scene list shows them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<StudioScene>,
    /// The scene on the program (the host shows it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<u64>,
}

/// One scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioScene {
    /// Project-wide id (from `Project::alloc_id`).
    pub id: u64,
    pub name: String,
    /// The sources, bottom first (the last one is drawn on top). Sources of an unknown type are
    /// left out with a warning ([`read_sources`]).
    #[serde(default, deserialize_with = "tolerant_sources")]
    pub sources: Vec<StudioSource>,
}

/// One source of a scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioSource {
    /// Project-wide id (from `Project::alloc_id`).
    pub id: u64,
    pub name: String,
    /// What it shows.
    pub kind: SourceKind,
    /// Where it shows it.
    #[serde(default)]
    pub transform: SourceTransform,
    /// Hidden sources stay in the scene but are not drawn (the eye in the source list).
    #[serde(default = "yes")]
    pub visible: bool,
    /// The mixer settings of a sound source (S3); the default for every other source.
    #[serde(default, skip_serializing_if = "AudioMix::is_default")]
    pub mix: AudioMix,
    /// The filter chain of a sound source (S3), applied in this order; empty for every other source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<AudioFilter>,
}

/// Most filters one sound source can carry.
pub const MAX_FILTERS: usize = 8;

/// The sound filters of the studio (S3); libobs's `obs-filters` runs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioFilterKind {
    /// RNNoise.
    NoiseSuppression,
    NoiseGate,
    Compressor,
    Limiter,
    Expander,
    Gain,
    /// Three bands.
    Equalizer,
}

/// One number of a filter: its name, default and limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterParam {
    pub name: &'static str,
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

const fn param(name: &'static str, default: f64, min: f64, max: f64) -> FilterParam {
    FilterParam { name, default, min, max }
}

impl AudioFilterKind {
    pub const ALL: [AudioFilterKind; 7] =
        [Self::NoiseSuppression, Self::NoiseGate, Self::Compressor, Self::Limiter, Self::Expander, Self::Gain, Self::Equalizer];

    /// The name in the project file and in commands.
    pub fn name(self) -> &'static str {
        match self {
            Self::NoiseSuppression => "noiseSuppression",
            Self::NoiseGate => "noiseGate",
            Self::Compressor => "compressor",
            Self::Limiter => "limiter",
            Self::Expander => "expander",
            Self::Gain => "gain",
            Self::Equalizer => "equalizer",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }

    /// The filter's numbers (OBS's own defaults and limits).
    pub fn params(self) -> &'static [FilterParam] {
        match self {
            Self::NoiseSuppression => const { &[] },
            Self::NoiseGate => {
                const {
                    &[
                        param("openDb", -26.0, -96.0, 0.0),
                        param("closeDb", -32.0, -96.0, 0.0),
                        param("attackMs", 25.0, 0.0, 10_000.0),
                        param("holdMs", 200.0, 0.0, 10_000.0),
                        param("releaseMs", 150.0, 0.0, 10_000.0),
                    ]
                }
            }
            Self::Compressor => {
                const {
                    &[
                        param("ratio", 10.0, 1.0, 32.0),
                        param("thresholdDb", -18.0, -60.0, 0.0),
                        param("attackMs", 6.0, 1.0, 500.0),
                        param("releaseMs", 60.0, 1.0, 1000.0),
                        param("outputGainDb", 0.0, -32.0, 32.0),
                    ]
                }
            }
            Self::Limiter => const { &[param("thresholdDb", -6.0, -60.0, 0.0), param("releaseMs", 60.0, 1.0, 1000.0)] },
            Self::Expander => {
                const {
                    &[
                        param("ratio", 2.0, 1.0, 20.0),
                        param("thresholdDb", -40.0, -60.0, 0.0),
                        param("attackMs", 10.0, 1.0, 100.0),
                        param("releaseMs", 50.0, 1.0, 1000.0),
                        param("outputGainDb", 0.0, -32.0, 32.0),
                    ]
                }
            }
            Self::Gain => const { &[param("gainDb", 0.0, -30.0, 30.0)] },
            Self::Equalizer => const { &[param("lowDb", 0.0, -20.0, 20.0), param("midDb", 0.0, -20.0, 20.0), param("highDb", 0.0, -20.0, 20.0)] },
        }
    }
}

/// One filter of a sound source's chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFilter {
    #[serde(rename = "type")]
    pub kind: AudioFilterKind,
    /// A switched-off filter stays in the chain but is not applied.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The numbers that differ from the default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f64>,
}

impl AudioFilter {
    pub fn new(kind: AudioFilterKind) -> Self {
        AudioFilter { kind, enabled: true, params: BTreeMap::new() }
    }

    /// The number `name` as it is applied.
    pub fn value(&self, p: &FilterParam) -> f64 {
        self.params.get(p.name).copied().filter(|v| v.is_finite()).map_or(p.default, |v| v.clamp(p.min, p.max))
    }

    /// The built-in voice chain: noise suppression, gate, compressor, limiter.
    pub fn voice_chain() -> Vec<AudioFilter> {
        let mut compressor = Self::new(AudioFilterKind::Compressor);
        compressor.params.insert("ratio".into(), 4.0);
        let mut limiter = Self::new(AudioFilterKind::Limiter);
        limiter.params.insert("thresholdDb".into(), -3.0);
        vec![Self::new(AudioFilterKind::NoiseSuppression), Self::new(AudioFilterKind::NoiseGate), compressor, limiter]
    }

    fn repair(&mut self) {
        let params = self.kind.params();
        self.params.retain(|name, v| v.is_finite() && params.iter().any(|p| p.name == name));
        for p in params {
            if let Some(v) = self.params.get_mut(p.name) {
                *v = v.clamp(p.min, p.max);
            }
        }
    }
}

/// The mixer strip of a sound source (S3): volume, mute and sync offset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioMix {
    /// Volume in dB: 0 is unchanged, within [`MIN_VOLUME_DB`]..=[`MAX_VOLUME_DB`].
    #[serde(default)]
    pub volume_db: f32,
    /// A muted source is captured (its meter runs) but not heard.
    #[serde(default)]
    pub muted: bool,
    /// Delays (positive) or advances (negative) the sound against the picture, in milliseconds.
    #[serde(default)]
    pub sync_offset_ms: i32,
}

impl Default for AudioMix {
    fn default() -> Self {
        AudioMix { volume_db: 0.0, muted: false, sync_offset_ms: 0 }
    }
}

impl AudioMix {
    pub fn is_default(&self) -> bool {
        *self == AudioMix::default()
    }

    /// The settings made usable: a non-finite volume is 0 dB, the others are clamped.
    pub fn repaired(self) -> Self {
        let volume_db = if self.volume_db.is_finite() { self.volume_db.clamp(MIN_VOLUME_DB, MAX_VOLUME_DB) } else { 0.0 };
        AudioMix { volume_db, muted: self.muted, sync_offset_ms: self.sync_offset_ms.clamp(MIN_SYNC_MS, MAX_SYNC_MS) }
    }
}

fn yes() -> bool {
    true
}

/// Reads a scene's sources one by one: the ones this version can read, and one message for each
/// source it cannot (its name, id and type, or why it is unreadable). Never fails.
pub fn read_sources(scene: Option<&str>, values: Vec<serde_json::Value>) -> (Vec<StudioSource>, Vec<String>) {
    let mut sources = Vec::with_capacity(values.len());
    let mut skipped = Vec::new();
    for v in values {
        match serde_json::from_value::<StudioSource>(v.clone()) {
            Ok(s) => sources.push(s),
            Err(e) => {
                let mut name = v.get("name").and_then(|n| n.as_str()).unwrap_or("").to_owned();
                clip_chars(&mut name, MAX_NAME_CHARS);
                let id = v.get("id").and_then(|i| i.as_u64()).map_or_else(String::new, |i| format!(" (id {i})"));
                let what = match v.get("kind").and_then(|k| k.get("type")).and_then(|t| t.as_str()) {
                    Some(t) if !KNOWN_KINDS.contains(&t) => {
                        let mut t = t.to_owned();
                        clip_chars(&mut t, MAX_NAME_CHARS);
                        format!("type {t:?} is not supported by this version")
                    }
                    _ => format!("it cannot be read ({e})"),
                };
                let place = scene.map_or_else(String::new, |s| {
                    let mut s = s.to_owned();
                    clip_chars(&mut s, MAX_NAME_CHARS);
                    format!(" in scene {s:?}")
                });
                skipped.push(format!("source {name:?}{id}{place}: {what}; left out"));
            }
        }
    }
    (sources, skipped)
}

/// The `type` names of [`SourceKind`].
const KNOWN_KINDS: &[&str] = &["color", "image", "text", "media", "liveGraphics", "audioInput", "audioOutput", "camera", "screen", "st2110"];

fn tolerant_sources<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<StudioSource>, D::Error> {
    let values = Vec::<serde_json::Value>::deserialize(d)?;
    // the scene's name is a sibling field, not known here: the messages name the source
    let (sources, skipped) = read_sources(None, values);
    for m in skipped {
        log::warn!("live studio: {m}");
    }
    Ok(sources)
}

/// What a source shows. Colours are sRGB-encoded straight RGBA, 8 bits per channel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SourceKind {
    /// A solid rectangle.
    Color { color: [u8; 4], width: u32, height: u32 },
    /// A still picture file (any format the editor imports).
    Image { path: String },
    /// A line (or lines) of text in a font of the editor.
    #[serde(rename_all = "camelCase")]
    Text {
        text: String,
        #[serde(default = "default_font")]
        font: String,
        #[serde(default = "default_text_size")]
        size: f64,
        #[serde(default = "white")]
        color: [u8; 4],
    },
    /// A video file (any format the editor imports) playing on its own clock, from the start
    /// again at the end when `looping`.
    Media {
        path: String,
        #[serde(default = "yes", rename = "loop")]
        looping: bool,
    },
    /// CFA4's live graphics program (credits plan C10): what is on air after TAKE, at the
    /// program size, transparent while nothing is.
    LiveGraphics {},
    /// A microphone or line input (CFA4-LIVE-STUDIO-001 S2b): the sound server's capture device
    /// `device` (a PulseAudio / PipeWire-Pulse source name; empty: the default input). Shows no
    /// picture; the host mixes its sound and measures its level.
    AudioInput {
        #[serde(default)]
        device: String,
    },
    /// A camera or capture card (S2c): the V4L2 device `device` (a stable id from
    /// `live.studio.device.list`: `/dev/v4l/by-id/…`, else `by-path/…`; never the `/dev/videoN`
    /// number, which changes at every boot), at `width` × `height` and `fps`. 0 is automatic: the
    /// camera's best mode. A moving picture the host captures itself (not a feed of the engine).
    Camera {
        #[serde(default)]
        device: String,
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        #[serde(default)]
        fps: u32,
    },
    /// A screen or a window (S2d): the XDG desktop portal's ScreenCast asks the person what to
    /// share (the system's own dialog, not CFA4's), `target` says what it offers. The permission
    /// token the portal gives back is not here: the engine keeps it in the user's keyring (D-S2-3).
    Screen {
        #[serde(default)]
        target: ScreenTarget,
        /// Whether the mouse pointer is in the picture.
        #[serde(default)]
        cursor: bool,
    },
    /// "What the computer plays" (S2b): the monitor of the output device `device` (a PulseAudio
    /// monitor source name; empty: the default output). Shows no picture.
    AudioOutput {
        #[serde(default)]
        device: String,
    },
    /// An ST 2110-20 video stream from the network (ST 2110 plan, phase T3): `sdp` is the sender's
    /// SDP text (it names the multicast group, the port, the format and, for an ST 2022-7 pair, the
    /// second leg); `link_offset_us` is the receiver's Link Offset Delay in microseconds (0: the
    /// default). A moving picture; the engine receives it and feeds the host.
    #[serde(rename_all = "camelCase")]
    St2110 {
        sdp: String,
        #[serde(default)]
        link_offset_us: u32,
    },
}

/// What a screen source offers to share.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScreenTarget {
    /// A whole monitor.
    Monitor,
    /// One window.
    Window,
    /// The person picks either.
    #[default]
    Either,
}

impl ScreenTarget {
    /// Parses `monitor`, `window` or `either`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "monitor" => Some(Self::Monitor),
            "window" => Some(Self::Window),
            "either" => Some(Self::Either),
            _ => None,
        }
    }
}

fn default_font() -> String {
    "Inter".into()
}

fn default_text_size() -> f64 {
    96.0
}

fn white() -> [u8; 4] {
    [255, 255, 255, 255]
}

impl SourceKind {
    /// The type name used by the commands (`color`, `image`, `text`, `media`, `liveGraphics`).
    pub fn type_name(&self) -> &'static str {
        match self {
            SourceKind::Color { .. } => "color",
            SourceKind::Image { .. } => "image",
            SourceKind::Text { .. } => "text",
            SourceKind::Media { .. } => "media",
            SourceKind::LiveGraphics {} => "liveGraphics",
            SourceKind::AudioInput { .. } => "audioInput",
            SourceKind::AudioOutput { .. } => "audioOutput",
            SourceKind::Camera { .. } => "camera",
            SourceKind::Screen { .. } => "screen",
            SourceKind::St2110 { .. } => "st2110",
        }
    }

    /// Whether the source is sound only: it has no picture, so it is no layer of the program.
    pub fn is_audio(&self) -> bool {
        matches!(self, SourceKind::AudioInput { .. } | SourceKind::AudioOutput { .. })
    }

    /// Whether the source's picture keeps changing (a playing file, the live program): the host
    /// takes it as a feed of frames, not as one picture.
    pub fn is_moving(&self) -> bool {
        matches!(self, SourceKind::Media { .. } | SourceKind::LiveGraphics {} | SourceKind::St2110 { .. })
    }

    /// A default text source.
    pub fn text(text: &str) -> Self {
        SourceKind::Text { text: text.into(), font: default_font(), size: default_text_size(), color: white() }
    }
}

/// Where a source sits on the studio canvas, as OBS Studio's scene items place it: the cropped
/// picture is scaled, rotated (degrees, clockwise on screen) about its top-left corner, and that
/// corner is put at `x`, `y` (canvas pixels).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTransform {
    pub x: f64,
    pub y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    /// Degrees, clockwise on screen.
    pub rotation: f64,
    /// Pixels cut from each edge of the source picture before scaling: left, top, right, bottom.
    #[serde(default)]
    pub crop: [u32; 4],
}

impl Default for SourceTransform {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, scale_x: 1.0, scale_y: 1.0, rotation: 0.0, crop: [0; 4] }
    }
}

impl SourceTransform {
    /// The transform with every number in range, or `None` when one is not finite.
    pub fn checked(self) -> Option<Self> {
        let all = [self.x, self.y, self.scale_x, self.scale_y, self.rotation];
        if all.iter().any(|v| !v.is_finite()) {
            return None;
        }
        Some(Self {
            x: self.x.clamp(-MAX_POSITION, MAX_POSITION),
            y: self.y.clamp(-MAX_POSITION, MAX_POSITION),
            scale_x: self.scale_x.clamp(-MAX_SCALE, MAX_SCALE),
            scale_y: self.scale_y.clamp(-MAX_SCALE, MAX_SCALE),
            rotation: self.rotation.rem_euclid(360.0),
            crop: self.crop.map(|c| c.min(MAX_SOURCE_SIDE)),
        })
    }
}

fn clip_chars(s: &mut String, max: usize) {
    if let Some((i, _)) = s.char_indices().nth(max) {
        s.truncate(i);
    }
}

impl StudioSource {
    /// The source made usable, or `None` when it cannot be shown at all (a non-finite number,
    /// an empty or too long path).
    fn repaired(mut self) -> Option<Self> {
        clip_chars(&mut self.name, MAX_NAME_CHARS);
        self.transform = self.transform.checked()?;
        self.mix = self.mix.repaired();
        self.filters.truncate(MAX_FILTERS);
        self.filters.iter_mut().for_each(AudioFilter::repair);
        match &mut self.kind {
            SourceKind::Color { width, height, .. } => {
                *width = (*width).clamp(1, MAX_SOURCE_SIDE);
                *height = (*height).clamp(1, MAX_SOURCE_SIDE);
            }
            SourceKind::Image { path } | SourceKind::Media { path, .. } => {
                if path.is_empty() || path.len() > MAX_PATH_BYTES || path.contains('\0') {
                    return None;
                }
            }
            SourceKind::LiveGraphics {} | SourceKind::Screen { .. } => {}
            SourceKind::St2110 { sdp, link_offset_us } => {
                if sdp.len() > MAX_SDP_BYTES || sdp.contains('\0') {
                    return None;
                }
                *link_offset_us = (*link_offset_us).min(MAX_LINK_OFFSET_US);
            }
            SourceKind::AudioInput { device } | SourceKind::AudioOutput { device } => {
                if device.len() > MAX_DEVICE_BYTES || device.contains('\0') {
                    return None;
                }
            }
            SourceKind::Camera { device, width, height, fps } => {
                if device.len() > MAX_DEVICE_BYTES || device.contains('\0') {
                    return None;
                }
                // both sides or none: 0 is automatic
                if *width == 0 || *height == 0 {
                    (*width, *height) = (0, 0);
                }
                *width = (*width).min(MAX_SOURCE_SIDE);
                *height = (*height).min(MAX_SOURCE_SIDE);
                *fps = (*fps).min(MAX_CAMERA_FPS);
            }
            SourceKind::Text { text, font, size, .. } => {
                clip_chars(text, MAX_TEXT_CHARS);
                clip_chars(font, MAX_NAME_CHARS);
                if !size.is_finite() {
                    return None;
                }
                *size = size.clamp(MIN_TEXT_SIZE, MAX_TEXT_SIZE);
            }
        }
        Some(self)
    }
}

impl LiveStudio {
    /// True when there are no scenes (the project file then has no `studio` key).
    pub fn is_empty(&self) -> bool {
        self.scenes.is_empty() && self.current.is_none()
    }

    /// The scene `id`.
    pub fn scene(&self, id: u64) -> Option<&StudioScene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    /// The scene `id`, to change it.
    pub fn scene_mut(&mut self, id: u64) -> Option<&mut StudioScene> {
        self.scenes.iter_mut().find(|s| s.id == id)
    }

    /// The scene on the program.
    pub fn current_scene(&self) -> Option<&StudioScene> {
        self.current.and_then(|id| self.scene(id))
    }

    /// The scene holding source `id`, and the source's index in it.
    pub fn find_source(&self, id: u64) -> Option<(u64, usize)> {
        self.scenes.iter().find_map(|s| s.sources.iter().position(|x| x.id == id).map(|i| (s.id, i)))
    }

    /// Every id in use (scenes and sources).
    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.scenes.iter().flat_map(|s| std::iter::once(s.id).chain(s.sources.iter().map(|x| x.id)))
    }

    /// Makes a studio read from a file usable: at most [`MAX_SCENES`] scenes of at most
    /// [`MAX_SOURCES`] sources, names and texts cut to their limits, numbers in range, duplicate
    /// ids and sources that cannot be shown dropped, and `current` pointing at a scene (or none).
    /// Returns how many scenes and sources were dropped.
    pub fn repair(&mut self) -> usize {
        let mut dropped = 0;
        let mut seen = std::collections::HashSet::new();
        if self.scenes.len() > MAX_SCENES {
            dropped += self.scenes.len() - MAX_SCENES;
            self.scenes.truncate(MAX_SCENES);
        }
        let scenes = std::mem::take(&mut self.scenes);
        for mut scene in scenes {
            if !seen.insert(scene.id) {
                dropped += 1;
                continue;
            }
            clip_chars(&mut scene.name, MAX_NAME_CHARS);
            if scene.sources.len() > MAX_SOURCES {
                dropped += scene.sources.len() - MAX_SOURCES;
                scene.sources.truncate(MAX_SOURCES);
            }
            let sources = std::mem::take(&mut scene.sources);
            for src in sources {
                if !seen.insert(src.id) {
                    dropped += 1;
                    continue;
                }
                match src.repaired() {
                    Some(s) => scene.sources.push(s),
                    None => dropped += 1,
                }
            }
            self.scenes.push(scene);
        }
        if self.current.is_some_and(|c| self.scene(c).is_none()) {
            self.current = self.scenes.first().map(|s| s.id);
        }
        dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(id: u64) -> StudioSource {
        StudioSource {
            id,
            name: format!("Color {id}"),
            kind: SourceKind::Color { color: [10, 20, 30, 255], width: 100, height: 50 },
            transform: SourceTransform::default(),
            visible: true,
            mix: AudioMix::default(),
            filters: Vec::new(),
        }
    }

    #[test]
    fn the_wire_form_is_stable_and_reads_back() {
        let st = LiveStudio {
            scenes: vec![StudioScene { id: 3, name: "Main".into(), sources: vec![color(4), StudioSource { kind: SourceKind::text("Hi"), ..color(5) }] }],
            current: Some(3),
        };
        let json = serde_json::to_string(&st).expect("json");
        assert!(json.contains(r#""kind":{"type":"color","color":[10,20,30,255],"width":100,"height":50}"#), "{json}");
        assert!(json.contains(r#""type":"text","text":"Hi","font":"Inter","size":96.0"#), "{json}");
        assert!(json.contains(r#""scaleX":1.0"#), "{json}");
        let back: LiveStudio = serde_json::from_str(&json).expect("read");
        assert_eq!(back, st);
        // missing optional fields take their defaults
        let short: StudioSource = serde_json::from_str(r#"{"id":1,"name":"T","kind":{"type":"text","text":"x"}}"#).expect("short");
        assert!(short.visible);
        assert_eq!(short.transform, SourceTransform::default());
        assert_eq!(short.kind, SourceKind::text("x"));
        assert!(LiveStudio::default().is_empty());
        // the moving sources (S1b)
        let media = SourceKind::Media { path: "/v/clip.mp4".into(), looping: false };
        assert_eq!(serde_json::to_string(&media).expect("json"), r#"{"type":"media","path":"/v/clip.mp4","loop":false}"#);
        assert_eq!(
            serde_json::from_str::<SourceKind>(r#"{"type":"media","path":"/v/a.mkv"}"#).ok(),
            Some(SourceKind::Media { path: "/v/a.mkv".into(), looping: true })
        );
        assert_eq!(serde_json::to_string(&SourceKind::LiveGraphics {}).expect("json"), r#"{"type":"liveGraphics"}"#);
        assert_eq!(serde_json::from_str::<SourceKind>(r#"{"type":"liveGraphics"}"#).ok(), Some(SourceKind::LiveGraphics {}));
        assert!(media.is_moving() && SourceKind::LiveGraphics {}.is_moving() && !SourceKind::text("x").is_moving());
    }

    /// READY-V2.6: a source of an unknown type is left out with a message that names it; the
    /// other sources of its scene and the other scenes load.
    #[test]
    fn unknown_source_types_are_left_out_and_named() {
        let json = r#"{"scenes":[
            {"id":1,"name":"Main","sources":[
                {"id":2,"name":"Logo","kind":{"type":"color","color":[1,2,3,4],"width":10,"height":10}},
                {"id":7,"name":"Camera 1","kind":{"type":"capture","device":"x","input":0}},
                {"id":8,"name":"Broken","kind":{"type":"text"}},
                {"id":3,"name":"Title","kind":{"type":"text","text":"Hi"}}
            ]},
            {"id":4,"name":"Second","sources":[]}
        ],"current":1}"#;
        let st: LiveStudio = serde_json::from_str(json).expect("an unknown source type does not fail the studio");
        assert_eq!(st.scenes.len(), 2);
        let names: Vec<&str> = st.scenes[0].sources.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Logo", "Title"]);
        assert_eq!(st.current, Some(1));
        let values: Vec<serde_json::Value> =
            serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v["scenes"][0]["sources"].as_array().cloned()).unwrap_or_default();
        let (kept, skipped) = read_sources(Some("Main"), values);
        assert_eq!(kept.len(), 2);
        assert_eq!(skipped[0], r#"source "Camera 1" (id 7) in scene "Main": type "capture" is not supported by this version; left out"#);
        assert!(skipped[1].starts_with(r#"source "Broken" (id 8) in scene "Main": it cannot be read ("#), "{}", skipped[1]);
        // a hostile name or type is cut, not echoed at any length
        let long = serde_json::json!({"id": 1, "name": "n".repeat(100_000), "kind": {"type": "t".repeat(100_000)}});
        let (_, skipped) = read_sources(Some("S"), vec![long, serde_json::json!(42)]);
        assert!(skipped[0].len() < 1000, "{}", skipped[0].len());
        assert!(skipped[1].starts_with(r#"source "" in scene "S": it cannot be read"#), "{}", skipped[1]);
    }

    #[test]
    fn screens_have_a_target_and_a_cursor() {
        let k = SourceKind::Screen { target: ScreenTarget::Window, cursor: true };
        assert_eq!(serde_json::to_string(&k).expect("json"), r#"{"type":"screen","target":"window","cursor":true}"#);
        let back: SourceKind = serde_json::from_str(r#"{"type":"screen"}"#).expect("defaults");
        assert_eq!(back, SourceKind::Screen { target: ScreenTarget::Either, cursor: false });
        assert_eq!(ScreenTarget::parse("monitor"), Some(ScreenTarget::Monitor));
        assert_eq!(ScreenTarget::parse("desktop"), None);
        assert_eq!(k.type_name(), "screen");
    }

    #[test]
    fn hostile_studios_are_repaired() {
        let mut bad_t = color(11);
        bad_t.transform.x = f64::NAN;
        let mut huge = color(12);
        huge.kind = SourceKind::Color { color: [0; 4], width: u32::MAX, height: 0 };
        huge.transform = SourceTransform { x: 1e12, y: -1e12, scale_x: 1e9, scale_y: -1e9, rotation: -90.0, crop: [u32::MAX; 4] };
        huge.name = "n".repeat(10_000);
        let empty_path = StudioSource { kind: SourceKind::Image { path: String::new() }, ..color(13) };
        let nul_media = StudioSource { kind: SourceKind::Media { path: "a\0b".into(), looping: true }, ..color(16) };
        let nan_text = StudioSource { kind: SourceKind::Text { text: "x".repeat(20_000), font: "F".into(), size: f64::INFINITY, color: [0; 4] }, ..color(14) };
        let big_text = StudioSource { kind: SourceKind::Text { text: "t".into(), font: "F".into(), size: 1e9, color: [0; 4] }, ..color(15) };
        let mut st = LiveStudio {
            scenes: vec![
                StudioScene { id: 1, name: "A".into(), sources: vec![bad_t, huge, empty_path, nul_media, nan_text, big_text, color(1)] },
                StudioScene { id: 1, name: "duplicate".into(), sources: vec![] },
            ],
            current: Some(99),
        };
        let dropped = st.repair();
        assert_eq!(dropped, 6, "NaN transform, empty path, NUL in a media path, infinite text size, duplicate source id, duplicate scene");
        assert_eq!(st.scenes.len(), 1);
        assert_eq!(st.current, Some(1));
        let s = &st.scenes[0].sources;
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].kind, SourceKind::Color { color: [0; 4], width: MAX_SOURCE_SIDE, height: 1 });
        assert_eq!(s[0].transform.x, MAX_POSITION);
        assert_eq!(s[0].transform.scale_y, -MAX_SCALE);
        assert_eq!(s[0].transform.rotation, 270.0);
        assert_eq!(s[0].transform.crop, [MAX_SOURCE_SIDE; 4]);
        assert_eq!(s[0].name.chars().count(), MAX_NAME_CHARS);
        assert!(matches!(s[1].kind, SourceKind::Text { size, .. } if size == MAX_TEXT_SIZE));

        let mut many = LiveStudio {
            scenes: (0..MAX_SCENES as u64 + 5).map(|i| StudioScene { id: 1000 + i, name: String::new(), sources: vec![] }).collect(),
            current: None,
        };
        assert_eq!(many.repair(), 5);
        assert_eq!(many.scenes.len(), MAX_SCENES);
        assert_eq!(many.current, None, "no current scene stays none");
    }

    /// S2b: the audio sources keep their device id, an absent device is the default one, and a
    /// hostile device id is dropped by `repair`.
    #[test]
    fn an_st2110_source_is_read_written_and_repaired() {
        let k = SourceKind::St2110 { sdp: "v=0".into(), link_offset_us: 2500 };
        assert_eq!(serde_json::to_string(&k).expect("json"), r#"{"type":"st2110","sdp":"v=0","linkOffsetUs":2500}"#);
        let back: SourceKind = serde_json::from_str(r#"{"type":"st2110","sdp":"v=0"}"#).expect("defaults");
        assert_eq!(back, SourceKind::St2110 { sdp: "v=0".into(), link_offset_us: 0 });
        assert_eq!((k.type_name(), k.is_moving(), k.is_audio()), ("st2110", true, false));
        let src = |id, kind| StudioSource { kind, ..color(id) };
        let mut st = LiveStudio {
            scenes: vec![StudioScene {
                id: 1,
                name: "A".into(),
                sources: vec![
                    src(2, SourceKind::St2110 { sdp: "ok".into(), link_offset_us: u32::MAX }),
                    src(3, SourceKind::St2110 { sdp: "a\0b".into(), link_offset_us: 0 }),
                    src(4, SourceKind::St2110 { sdp: "x".repeat(MAX_SDP_BYTES + 1), link_offset_us: 0 }),
                ],
            }],
            current: Some(1),
        };
        assert_eq!(st.repair(), 2, "an SDP with a NUL or too long is dropped");
        assert_eq!(st.scenes[0].sources.iter().map(|s| s.id).collect::<Vec<_>>(), [2]);
        assert!(matches!(&st.scenes[0].sources[0].kind, SourceKind::St2110 { link_offset_us: MAX_LINK_OFFSET_US, .. }), "the offset is clamped");
    }

    #[test]
    fn audio_sources_have_a_device_and_are_repaired() {
        let mic = SourceKind::AudioInput { device: "alsa_input.usb-Mic.analog-stereo".into() };
        let json = serde_json::to_string(&mic).expect("json");
        assert_eq!(json, r#"{"type":"audioInput","device":"alsa_input.usb-Mic.analog-stereo"}"#);
        assert_eq!(serde_json::from_str::<SourceKind>(&json).ok(), Some(mic.clone()));
        assert_eq!(serde_json::from_str::<SourceKind>(r#"{"type":"audioOutput"}"#).ok(), Some(SourceKind::AudioOutput { device: String::new() }));
        assert_eq!((mic.type_name(), mic.is_audio(), mic.is_moving()), ("audioInput", true, false));
        assert!(!SourceKind::text("x").is_audio());
        let src = |id, kind| StudioSource { kind, ..color(id) };
        let mut st = LiveStudio {
            scenes: vec![StudioScene {
                id: 1,
                name: "A".into(),
                sources: vec![
                    src(2, mic),
                    src(3, SourceKind::AudioOutput { device: String::new() }),
                    src(4, SourceKind::AudioInput { device: "x".repeat(MAX_DEVICE_BYTES + 1) }),
                    src(5, SourceKind::AudioOutput { device: "a\0b".into() }),
                ],
            }],
            current: Some(1),
        };
        assert_eq!(st.repair(), 2, "a device id that is too long or has a NUL is dropped");
        assert_eq!(st.scenes[0].sources.iter().map(|s| s.id).collect::<Vec<_>>(), [2, 3]);
    }

    /// S2c: a camera has a device and an optional mode (0: automatic); it is a moving picture.
    #[test]
    fn cameras_have_a_device_and_a_mode_and_are_repaired() {
        let cam = SourceKind::Camera { device: "/dev/v4l/by-id/usb-X-video-index0".into(), width: 1920, height: 1080, fps: 30 };
        let json = serde_json::to_string(&cam).expect("json");
        assert_eq!(json, r#"{"type":"camera","device":"/dev/v4l/by-id/usb-X-video-index0","width":1920,"height":1080,"fps":30}"#);
        assert_eq!(serde_json::from_str::<SourceKind>(&json).ok(), Some(cam.clone()));
        assert_eq!(
            serde_json::from_str::<SourceKind>(r#"{"type":"camera"}"#).ok(),
            Some(SourceKind::Camera { device: String::new(), width: 0, height: 0, fps: 0 })
        );
        assert_eq!((cam.type_name(), cam.is_moving(), cam.is_audio()), ("camera", false, false), "the host captures it itself, no feed");
        let src = |id, kind| StudioSource { kind, ..color(id) };
        let mut st = LiveStudio {
            scenes: vec![StudioScene {
                id: 1,
                name: "A".into(),
                sources: vec![
                    src(2, cam),
                    src(3, SourceKind::Camera { device: String::new(), width: 1920, height: 0, fps: u32::MAX }),
                    src(4, SourceKind::Camera { device: String::new(), width: u32::MAX, height: u32::MAX, fps: 5 }),
                    src(5, SourceKind::Camera { device: "a\0b".into(), width: 0, height: 0, fps: 0 }),
                ],
            }],
            current: Some(1),
        };
        assert_eq!(st.repair(), 1, "a device id with a NUL is dropped");
        let k = |i: usize| st.scenes[0].sources[i].kind.clone();
        assert_eq!(k(1), SourceKind::Camera { device: String::new(), width: 0, height: 0, fps: MAX_CAMERA_FPS }, "half a size is automatic");
        assert_eq!(k(2), SourceKind::Camera { device: String::new(), width: MAX_SOURCE_SIDE, height: MAX_SOURCE_SIDE, fps: 5 });
    }

    #[test]
    fn sources_are_found_by_id() {
        let st = LiveStudio { scenes: vec![StudioScene { id: 1, name: "A".into(), sources: vec![color(2), color(3)] }], current: Some(1) };
        assert_eq!(st.find_source(3), Some((1, 1)));
        assert_eq!(st.find_source(9), None);
        assert_eq!(st.current_scene().map(|s| s.id), Some(1));
        assert_eq!(st.ids().collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    /// S3: the mixer strip is written only when it is not the default, reads back, and a hostile
    /// value is made usable.
    #[test]
    fn a_filter_chain_is_repaired() {
        let mut gain = AudioFilter::new(AudioFilterKind::Gain);
        gain.params.insert("gainDb".into(), 1e9);
        gain.params.insert("nonsense".into(), 1.0);
        let src = StudioSource {
            id: 1,
            name: "Mic".into(),
            kind: SourceKind::AudioInput { device: String::new() },
            transform: SourceTransform::default(),
            visible: true,
            mix: AudioMix::default(),
            filters: vec![gain; MAX_FILTERS + 3],
        };
        let out = src.repaired().expect("usable");
        assert_eq!(out.filters.len(), MAX_FILTERS);
        assert_eq!(out.filters[0].params.iter().collect::<Vec<_>>(), [(&"gainDb".to_string(), &30.0)]);
        let json = serde_json::to_string(&out).expect("json");
        assert_eq!(serde_json::from_str::<StudioSource>(&json).expect("read"), out);
    }

    #[test]
    fn the_mixer_strip_is_kept_and_repaired() {
        let mic = StudioSource { kind: SourceKind::AudioInput { device: String::new() }, ..color(1) };
        assert!(!serde_json::to_string(&mic).expect("json").contains("mix"), "the default is not written");
        let tuned = StudioSource { mix: AudioMix { volume_db: -6.0, muted: true, sync_offset_ms: 120 }, ..mic.clone() };
        let json = serde_json::to_string(&tuned).expect("json");
        assert!(json.contains(r#""mix":{"volumeDb":-6.0,"muted":true,"syncOffsetMs":120}"#), "{json}");
        assert_eq!(serde_json::from_str::<StudioSource>(&json).ok(), Some(tuned));
        let wild = AudioMix { volume_db: f32::NAN, muted: false, sync_offset_ms: i32::MAX }.repaired();
        assert_eq!((wild.volume_db, wild.sync_offset_ms), (0.0, MAX_SYNC_MS));
        let loud = AudioMix { volume_db: 1e9, muted: false, sync_offset_ms: i32::MIN }.repaired();
        assert_eq!((loud.volume_db, loud.sync_offset_ms), (MAX_VOLUME_DB, MIN_SYNC_MS));
        let st = StudioSource { mix: AudioMix { volume_db: -1e9, muted: false, sync_offset_ms: 0 }, ..mic }.repaired().expect("usable");
        assert_eq!(st.mix.volume_db, MIN_VOLUME_DB);
    }
}
