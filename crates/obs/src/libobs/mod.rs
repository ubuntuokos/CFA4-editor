//! The libobs backend: the pinned CFA4 libobs 33.0.1 build behind [`StudioBackend`].
//!
//! A scene (S1) is a private libobs scene whose items are CFA4 picture sources: an asynchronous
//! video source type registered from Rust (`cfa4_picture`, plan V.3), fed the layer pictures the
//! engine rendered, and placed with OBS's own scene-item transform. No libobs plugin is needed.
//!
//! libobs is loaded at run time from `<dir>/lib/libobs.so.30` (libobs keeps the ABI soname of
//! OBS 30), where `<dir>` is `CFA4_LIBOBS_DIR` or `/opt/cfa4/libobs-33.0.1`. Only that build is
//! used, never the system's libobs (Ubuntu ships an older one), and a version other than
//! [`crate::LIBOBS_VERSION`] is refused.
//!
//! libobs renders with OpenGL through EGL, so it needs a display connection (X11 or Wayland);
//! without one, or without the library, [`LibObsBackend::open`] returns
//! [`StudioError::Unavailable`] and `BackendChoice::Auto` uses the software backend.
//!
//! This backend runs only inside the `cfa4-studio-host` process (plan D2): a libobs crash ends
//! that process, the engine's supervisor restarts it, and the editor carries on.

pub mod ffi;
mod sys;

use crate::sources::{AudioKind, AudioRef, Device, DeviceKind, SourceEvent, SourceState, clamp_db};
use crate::{Frame, Result, StudioBackend, StudioError, VideoSettings};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The libobs soname the build installs.
pub const LIBOBS_SONAME: &str = "libobs.so.30";

/// The directory of the CFA4 libobs build: `CFA4_LIBOBS_DIR` or the default prefix.
pub fn default_dir() -> PathBuf {
    std::env::var_os("CFA4_LIBOBS_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(crate::LIBOBS_DEFAULT_DIR))
}

/// Path of the libobs library in `dir`.
pub fn library_path(dir: &Path) -> PathBuf {
    dir.join("lib").join(LIBOBS_SONAME)
}

/// Whether the libobs build in `dir` is the pinned version, without starting it.
pub fn probe(dir: &Path) -> Result<String> {
    let api = sys::Api::load(&library_path(dir))?;
    let v = api.version();
    check_version(&v)?;
    Ok(v)
}

fn check_version(v: &str) -> Result<()> {
    if v == crate::LIBOBS_VERSION {
        Ok(())
    } else {
        Err(StudioError::Unavailable(format!("libobs {v} found, CFA4 needs the pinned {} build", crate::LIBOBS_VERSION)))
    }
}

/// libobs, started, with an empty scene once [`StudioBackend::show_empty_scene`] ran.
pub struct LibObsBackend {
    video: VideoSettings,
    version: String,
    sink: Arc<sys::FrameSink>,
    raw: Option<sys::RawVideo>,
    scene: Option<sys::Scene>,
    /// The running sound sources of the shown scene (S2b).
    audio: Vec<AudioEntry>,
    started: bool,
    /// When the sound sources' devices were last looked for.
    last_presence: Instant,
    // field order matters for drop: `shutdown` runs first (Drop impl), then the display is
    // closed, then the library is unloaded.
    api: sys::Api,
    display: Option<sys::Display>,
}

/// How often a sound source's device is looked for again, to notice a plug or an unplug.
const PRESENCE_CHECK: Duration = Duration::from_secs(5);
/// The shortest time between two level reports of one source.
const LEVEL_INTERVAL: Duration = Duration::from_millis(50);
/// Output channels 1.. carry the sound sources (channel 0 is the picture).
const FIRST_AUDIO_CHANNEL: u32 = 1;

/// A sound source of the scene and what libobs runs for it.
struct AudioEntry {
    spec: AudioRef,
    /// `None`: libobs could not create it (the state says why).
    capture: Option<sys::AudioCapture>,
    state: SourceState,
    message: String,
    last_level: Instant,
}

impl LibObsBackend {
    /// Whether the device of a sound source is there now: the state and message to report.
    fn audio_presence(&self, spec: &AudioRef) -> (SourceState, String) {
        match self.api.audio_devices(spec.kind) {
            Err(e) => (SourceState::Error, e.to_string()),
            Ok(devices) if spec.device.is_empty() => {
                if devices.is_empty() {
                    (SourceState::Lost, "no audio device is available (is the sound server running?)".into())
                } else {
                    (SourceState::Ok, String::new())
                }
            }
            Ok(devices) if devices.iter().any(|d| d.id == spec.device) => (SourceState::Ok, String::new()),
            Ok(_) => (SourceState::Lost, format!("the audio device {} is not there", spec.device)),
        }
    }

    fn free_audio_channel(&self) -> Option<u32> {
        (FIRST_AUDIO_CHANNEL..FIRST_AUDIO_CHANNEL + crate::sources::MAX_CAPTURES as u32)
            .find(|c| !self.audio.iter().any(|a| a.capture.as_ref().is_some_and(|x| x.channel == *c)))
    }

    fn stop_audio(&mut self, entry: AudioEntry) {
        if let Some(c) = entry.capture {
            self.api.destroy_audio(c);
        }
    }
}

impl LibObsBackend {
    /// Loads libobs from `dir`, opens the display, starts libobs and its video at `video`.
    pub fn open(dir: &Path, video: VideoSettings) -> Result<Self> {
        video.validate()?;
        let api = sys::Api::load(&library_path(dir))?;
        let version = api.version();
        check_version(&version)?;
        let display = sys::Display::open()?;
        api.set_platform(&display);
        let module = CString::new(dir.join("lib").join("libobs-opengl").to_string_lossy().into_owned())
            .map_err(|_| StudioError::Invalid("libobs directory contains NUL".into()))?;
        let mut me = Self {
            video,
            version,
            sink: Arc::new(sys::FrameSink::new(video.width, video.height)),
            raw: None,
            scene: None,
            audio: Vec::new(),
            started: false,
            last_presence: Instant::now(),
            api,
            display: Some(display),
        };
        me.api.startup()?;
        me.started = true;
        me.api.register_picture_source();
        me.api.reset_video(&module, &video)?;
        me.api.reset_audio()?;
        let failed = me.api.load_modules(dir);
        if !failed.is_empty() {
            log::warn!("live studio: libobs capture modules not loaded: {}", failed.join(", "));
        }
        me.raw = Some(me.api.add_raw_video(me.sink.clone()));
        log::info!(
            "live studio: libobs {} started ({}x{} @ {}/{}, {})",
            me.version,
            video.width,
            video.height,
            video.fps_num,
            video.fps_den,
            me.display.as_ref().map_or("?", sys::Display::kind)
        );
        Ok(me)
    }
}

impl StudioBackend for LibObsBackend {
    fn name(&self) -> &'static str {
        "libobs"
    }

    fn version(&self) -> String {
        self.version.clone()
    }

    fn video(&self) -> VideoSettings {
        self.video
    }

    fn source_types(&self) -> Vec<String> {
        // after `shutdown` libobs has freed its state: enumerating would dereference it
        if self.started { self.api.input_types() } else { Vec::new() }
    }

    fn show_empty_scene(&mut self) -> Result<()> {
        if let Some(old) = self.scene.take() {
            self.api.release_scene(old);
        }
        self.scene = Some(self.api.show_empty_scene("CFA4 empty scene")?);
        Ok(())
    }

    fn set_scene(&mut self, scene: &crate::scene::LoadedScene) -> Result<()> {
        let new = self.api.show_layers(&format!("CFA4 scene {}", scene.revision), &scene.layers)?;
        if let Some(old) = self.scene.replace(new) {
            // already off the output: `show_layers` put the new scene there
            self.api.release_offscreen_scene(old);
        }
        Ok(())
    }

    fn update_layer(&mut self, index: usize, picture: &crate::scene::Picture) -> Result<()> {
        if let Some(scene) = &self.scene {
            self.api.update_layer(scene, index, picture);
        }
        Ok(())
    }

    fn set_audio(&mut self, audio: &[AudioRef]) -> Vec<SourceEvent> {
        let mut events = Vec::new();
        // what is gone or changed stops; what is unchanged keeps running
        let old = std::mem::take(&mut self.audio);
        for entry in old {
            if audio.contains(&entry.spec) {
                self.audio.push(entry);
            } else {
                self.stop_audio(entry);
            }
        }
        for spec in audio {
            if self.audio.iter().any(|e| e.spec == *spec) {
                continue;
            }
            let (mut state, mut message) = self.audio_presence(spec);
            let capture = match self.free_audio_channel() {
                None => {
                    (state, message) = (SourceState::Error, "too many sound sources".into());
                    None
                }
                Some(channel) => match self.api.create_audio(spec.id, spec.kind, &spec.device, channel) {
                    Ok(c) => Some(c),
                    Err(e) => {
                        (state, message) = (SourceState::Error, e.to_string());
                        None
                    }
                },
            };
            events.push(SourceEvent::Status { id: spec.id, state, message: message.clone() });
            self.audio.push(AudioEntry { spec: spec.clone(), capture, state, message, last_level: Instant::now() });
        }
        events
    }

    fn poll_sources(&mut self) -> Vec<SourceEvent> {
        let mut events = Vec::new();
        let now = Instant::now();
        for e in &mut self.audio {
            let Some(c) = &e.capture else { continue };
            if now.duration_since(e.last_level) < LEVEL_INTERVAL {
                continue;
            }
            e.last_level = now;
            // a lost source is silent, whatever libobs measured
            let (peak, rms) = c.level.take().filter(|_| e.state == SourceState::Ok).unwrap_or((f32::NEG_INFINITY, f32::NEG_INFINITY));
            events.push(SourceEvent::Level { id: e.spec.id, peak_db: clamp_db(peak), rms_db: clamp_db(rms) });
        }
        // the devices come and go: look again now and then
        if !self.audio.is_empty() && now.duration_since(self.last_presence) >= PRESENCE_CHECK {
            self.last_presence = now;
            let specs: Vec<AudioRef> = self.audio.iter().filter(|e| e.capture.is_some()).map(|e| e.spec.clone()).collect();
            for spec in specs {
                let (state, message) = self.audio_presence(&spec);
                if let Some(e) = self.audio.iter_mut().find(|e| e.spec == spec)
                    && (e.state, &e.message) != (state, &message)
                {
                    (e.state, e.message) = (state, message.clone());
                    events.push(SourceEvent::Status { id: spec.id, state, message });
                }
            }
        }
        events
    }

    fn list_devices(&mut self, kind: DeviceKind) -> Result<Vec<Device>> {
        if !self.started {
            return Err(StudioError::Backend("libobs is not running".into()));
        }
        self.api.audio_devices(match kind {
            DeviceKind::AudioInput => AudioKind::Input,
            DeviceKind::AudioOutput => AudioKind::Output,
        })
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>> {
        if self.raw.is_none() {
            return Err(StudioError::Backend("libobs video is not running".into()));
        }
        Ok(self.sink.take(timeout))
    }

    fn shutdown(&mut self) {
        for entry in std::mem::take(&mut self.audio) {
            self.stop_audio(entry);
        }
        if let Some(raw) = self.raw.take() {
            self.api.remove_raw_video(raw);
        }
        if let Some(scene) = self.scene.take() {
            self.api.release_scene(scene);
        }
        if self.started {
            self.api.shutdown();
            self.started = false;
        }
        // the display outlives libobs's use of it
        self.display = None;
    }
}

impl Drop for LibObsBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_build_is_unavailable_not_a_crash() {
        let dir = Path::new("/nonexistent/cfa4-libobs");
        assert!(matches!(probe(dir), Err(StudioError::Unavailable(_))));
        assert!(matches!(LibObsBackend::open(dir, VideoSettings::default()), Err(StudioError::Unavailable(_))));
    }

    #[test]
    fn only_the_pinned_version_is_accepted() {
        assert!(check_version(crate::LIBOBS_VERSION).is_ok());
        assert!(check_version("32.1.0").is_err());
        assert!(check_version("").is_err());
    }

    /// Runs when the CFA4 libobs build is installed: the library loads and reports the pinned
    /// version. (Starting libobs needs a display; the host's tests do that under Xvfb.)
    #[test]
    fn the_installed_build_reports_the_pinned_version() {
        let dir = default_dir();
        if !library_path(&dir).is_file() {
            eprintln!("skipped: no libobs build in {}", dir.display());
            return;
        }
        assert_eq!(probe(&dir).expect("probe"), crate::LIBOBS_VERSION);
    }
}
