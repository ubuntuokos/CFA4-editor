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

use crate::sources::{AudioKind, AudioRef, CameraSpec, Device, DeviceKind, ScreenSpec, SourceEvent, SourceState, camera_devices, clamp_db};
use crate::{Frame, Result, StudioBackend, StudioError, VideoSettings};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The libobs soname the build installs.
pub const LIBOBS_SONAME: &str = "libobs.so.30";

/// The directory of the CFA4 libobs build: `CFA4_LIBOBS_DIR`, else the relocatable bundle of the tarball and
/// the AppImage (`../lib/cfa4/libobs-VERSION` next to the running program's directory), else the default prefix
/// (the `cfa4-live-studio` .deb).
pub fn default_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CFA4_LIBOBS_DIR") {
        return PathBuf::from(dir);
    }
    let exe = std::env::current_exe().ok();
    bundled_dir(exe.as_deref()).unwrap_or_else(|| PathBuf::from(crate::LIBOBS_DEFAULT_DIR))
}

/// The libobs build bundled next to the program `exe` (`<prefix>/bin/<exe>` and `<prefix>/lib/cfa4/libobs-VERSION`),
/// when it has the libobs library.
fn bundled_dir(exe: Option<&Path>) -> Option<PathBuf> {
    let prefix = exe?.parent()?.parent()?;
    let name = Path::new(crate::LIBOBS_DEFAULT_DIR).file_name()?;
    let dir = prefix.join("lib/cfa4").join(name);
    library_path(&dir).exists().then_some(dir)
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
    /// The running cameras (S2c), kept across scenes: a V4L2 device opens once.
    cameras: Vec<sys::Camera>,
    /// What each camera of the shown scene reports.
    camera_status: Vec<CameraStatus>,
    /// The running portal captures (S2d), kept across scenes: the person is asked once.
    screens: Vec<sys::Screen>,
    screen_status: Vec<ScreenStatus>,
    last_screen_check: Instant,
    /// Events that came from a scene change, handed over by `set_cameras`.
    pending: Vec<SourceEvent>,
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
    /// Why part of the filter chain is not applied; empty: all of it is.
    filter_error: String,
}

/// A camera layer of the shown scene and how it is doing.
struct CameraStatus {
    spec: CameraSpec,
    state: SourceState,
    message: String,
}

/// How long the portal's dialog may stay unanswered before the source is an error (plan S2 §5).
const PORTAL_TIMEOUT: Duration = Duration::from_secs(120);
/// How often the portal captures are looked at (the first frame, the end of the stream, a new token).
const SCREEN_CHECK: Duration = Duration::from_millis(500);

/// A screen layer of the shown scene and how it is doing.
struct ScreenStatus {
    spec: ScreenSpec,
    state: SourceState,
    message: String,
    /// When the source started waiting for the person.
    since: Instant,
    /// The last token reported, so only a new one is.
    token: String,
}

/// Whether a camera's device is there now.
fn camera_presence(spec: &CameraSpec) -> (SourceState, String) {
    if spec.device.is_empty() {
        (SourceState::Waiting, "no camera is chosen".into())
    } else if std::path::Path::new(&spec.device).exists() {
        (SourceState::Ok, String::new())
    } else {
        (SourceState::Lost, format!("the camera {} is not there", spec.device))
    }
}

impl LibObsBackend {
    /// Brings the camera pool to what `layers` show, before the scene is built from it. Returns
    /// the ids of the cameras the scene no longer needs (stopped once it is shown), and in
    /// `events` the state of every camera that is new or changed.
    fn sync_cameras(&mut self, layers: &[crate::scene::LoadedLayer], events: &mut Vec<SourceEvent>) -> Vec<u64> {
        let wanted: Vec<&CameraSpec> = layers.iter().filter_map(|l| l.camera.as_ref()).collect();
        let mut status = Vec::with_capacity(wanted.len());
        for spec in &wanted {
            let (mut state, mut message) = camera_presence(spec);
            if !spec.device.is_empty() {
                let error = match self.cameras.iter().position(|c| c.spec.id == spec.id) {
                    Some(i) if self.cameras[i].spec == **spec => None,
                    // a new device or mode: the running source takes it (the device is never opened twice)
                    Some(i) => self.api.update_camera(&mut self.cameras[i], spec).err(),
                    None => match self.api.create_camera(spec) {
                        Ok(c) => {
                            self.cameras.push(c);
                            None
                        }
                        Err(e) => Some(e),
                    },
                };
                if let Some(e) = error {
                    (state, message) = (SourceState::Error, e.to_string());
                }
            }
            let old = self.camera_status.iter().find(|s| s.spec.id == spec.id);
            if old.is_none_or(|o| o.spec != **spec || (o.state, &o.message) != (state, &message)) {
                events.push(SourceEvent::Status { id: spec.id, state, message: message.clone() });
            }
            status.push(CameraStatus { spec: (*spec).clone(), state, message });
        }
        self.camera_status = status;
        let keep = |id: u64| wanted.iter().any(|s| s.id == id && !s.device.is_empty());
        self.cameras.iter().map(|c| c.spec.id).filter(|id| !keep(*id)).collect()
    }

    /// Brings the portal captures to what `layers` show (as [`Self::sync_cameras`] does for
    /// cameras). A capture is the same while its id and target are; a changed pointer setting
    /// updates it. Returns the (id, target) pairs the scene no longer needs.
    fn sync_screens(&mut self, layers: &[crate::scene::LoadedLayer], events: &mut Vec<SourceEvent>) -> Vec<(u64, crate::sources::ScreenTarget)> {
        let wanted: Vec<&ScreenSpec> = layers.iter().filter_map(|l| l.screen.as_ref()).collect();
        let mut status = Vec::with_capacity(wanted.len());
        for spec in &wanted {
            let known = self.screen_status.iter().position(|s| s.spec.id == spec.id && s.spec.target == spec.target);
            let running = self.screens.iter().position(|c| c.spec.id == spec.id && c.spec.target == spec.target);
            let (mut state, mut message, mut since, token) = match known {
                Some(i) => {
                    let o = &self.screen_status[i];
                    (o.state, o.message.clone(), o.since, o.token.clone())
                }
                None => (SourceState::Waiting, "waiting for you to choose what to share in the system's dialog".into(), Instant::now(), spec.token.clone()),
            };
            match running {
                Some(i) if self.screens[i].spec.cursor == spec.cursor => {}
                Some(i) => {
                    if let Err(e) = self.api.update_screen(&mut self.screens[i], spec) {
                        (state, message) = (SourceState::Error, e.to_string());
                    }
                }
                None => match self.api.create_screen(spec) {
                    Ok(c) => {
                        self.screens.push(c);
                        (state, message, since) =
                            (SourceState::Waiting, "waiting for you to choose what to share in the system's dialog".into(), Instant::now());
                    }
                    Err(e) => (state, message) = (SourceState::Error, e.to_string()),
                },
            }
            if known.is_none_or(|i| (self.screen_status[i].state, &self.screen_status[i].message) != (state, &message)) {
                events.push(SourceEvent::Status { id: spec.id, state, message: message.clone() });
            }
            status.push(ScreenStatus { spec: ScreenSpec { token: String::new(), ..(*spec).clone() }, state, message, since, token });
        }
        self.screen_status = status;
        self.screens.iter().map(|c| (c.spec.id, c.spec.target)).filter(|k| !wanted.iter().any(|s| (s.id, s.target) == *k)).collect()
    }

    fn stop_screens(&mut self, gone: &[(u64, crate::sources::ScreenTarget)]) {
        let old = std::mem::take(&mut self.screens);
        for c in old {
            if gone.contains(&(c.spec.id, c.spec.target)) {
                self.api.destroy_screen(c);
            } else {
                self.screens.push(c);
            }
        }
    }

    /// The portal captures' news: the first frame (`ok`), the end of the stream (`lost`), an
    /// unanswered dialog (`error` after 120 s) and a new restore token.
    fn poll_screens(&mut self, events: &mut Vec<SourceEvent>) {
        let now = Instant::now();
        if self.screen_status.is_empty() || now.duration_since(self.last_screen_check) < SCREEN_CHECK {
            return;
        }
        self.last_screen_check = now;
        for st in &mut self.screen_status {
            let Some(scr) = self.screens.iter().find(|c| c.spec.id == st.spec.id && c.spec.target == st.spec.target) else { continue };
            if st.state == SourceState::Error {
                continue;
            }
            let shown = self.api.screen_width(scr) > 0;
            let next = match (st.state, shown) {
                (SourceState::Waiting | SourceState::Lost, true) => Some((SourceState::Ok, String::new())),
                (SourceState::Ok, false) => Some((SourceState::Lost, "the shared screen or window is gone (share it again)".to_string())),
                (SourceState::Waiting, false) if now.duration_since(st.since) >= PORTAL_TIMEOUT => {
                    Some((SourceState::Error, "nobody chose what to share within 2 minutes, or the portal refused; change the source to ask again".to_string()))
                }
                _ => None,
            };
            if let Some((state, message)) = next {
                (st.state, st.message) = (state, message.clone());
                events.push(SourceEvent::Status { id: st.spec.id, state, message });
            }
            // the module keeps the portal's restore token in its settings: pass on a new one
            let token = self.api.screen_token(scr);
            if !token.is_empty() && token != st.token && token.len() <= crate::sources::MAX_TOKEN_BYTES {
                st.token.clone_from(&token);
                events.push(SourceEvent::Token { id: st.spec.id, token });
            }
        }
    }

    fn stop_cameras(&mut self, ids: &[u64]) {
        let old = std::mem::take(&mut self.cameras);
        for c in old {
            if ids.contains(&c.spec.id) {
                self.api.destroy_camera(c);
            } else {
                self.cameras.push(c);
            }
        }
    }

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
            cameras: Vec::new(),
            camera_status: Vec::new(),
            screens: Vec::new(),
            screen_status: Vec::new(),
            last_screen_check: Instant::now(),
            pending: Vec::new(),
            started: false,
            last_presence: Instant::now(),
            api,
            display: Some(display),
        };
        me.api.startup()?;
        me.started = true;
        // before the video: its graphics module reads libobs's shaders (`opaque.effect`) from the data path
        me.api.add_data_path(dir)?;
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
        let mut events = Vec::new();
        let stale = self.sync_cameras(&scene.layers, &mut events);
        let gone = self.sync_screens(&scene.layers, &mut events);
        let new = self.api.show_layers(&format!("CFA4 scene {}", scene.revision), &scene.layers, &self.cameras, &self.screens)?;
        if let Some(old) = self.scene.replace(new) {
            // already off the output: `show_layers` put the new scene there
            self.api.release_offscreen_scene(old);
        }
        // the cameras only the old scene showed stop now that it is gone
        self.stop_cameras(&stale);
        self.stop_screens(&gone);
        self.pending.append(&mut events);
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
        for mut entry in old {
            if let Some(spec) = audio.iter().find(|a| a.same_capture(&entry.spec)) {
                // the same capture keeps running; a changed mixer strip is applied in place
                if spec.filters != entry.spec.filters {
                    if let Some(c) = &mut entry.capture {
                        entry.filter_error = self.api.set_audio_filters(c, &spec.filters).err().map(|e| e.to_string()).unwrap_or_default();
                        if entry.state == SourceState::Ok {
                            entry.message.clone_from(&entry.filter_error);
                            events.push(SourceEvent::Status { id: spec.id, state: entry.state, message: entry.message.clone() });
                        }
                    }
                    entry.spec.filters.clone_from(&spec.filters);
                }
                if spec.mix != entry.spec.mix {
                    if let Some(c) = &entry.capture {
                        self.api.set_audio_mix(c, spec.mix);
                    }
                    entry.spec.mix = spec.mix;
                }
                self.audio.push(entry);
            } else {
                self.stop_audio(entry);
            }
        }
        for spec in audio {
            if self.audio.iter().any(|e| e.spec.same_capture(spec)) {
                continue;
            }
            let (mut state, mut message) = self.audio_presence(spec);
            let capture = match self.free_audio_channel() {
                None => {
                    (state, message) = (SourceState::Error, "too many sound sources".into());
                    None
                }
                Some(channel) => match self.api.create_audio(spec.id, spec.kind, &spec.device, channel, spec.mix) {
                    Ok(c) => Some(c),
                    Err(e) => {
                        (state, message) = (SourceState::Error, e.to_string());
                        None
                    }
                },
            };
            let mut capture = capture;
            let filter_error = match &mut capture {
                Some(c) => self.api.set_audio_filters(c, &spec.filters).err().map(|e| e.to_string()).unwrap_or_default(),
                None => String::new(),
            };
            if state == SourceState::Ok {
                message.clone_from(&filter_error);
            }
            events.push(SourceEvent::Status { id: spec.id, state, message: message.clone() });
            self.audio.push(AudioEntry { spec: spec.clone(), capture, state, message, last_level: Instant::now(), filter_error });
        }
        events
    }

    fn set_captures(&mut self, _scene: &crate::scene::LoadedScene) -> Vec<SourceEvent> {
        // `set_scene` already did it; this hands over what it found
        std::mem::take(&mut self.pending)
    }

    fn poll_sources(&mut self) -> Vec<SourceEvent> {
        let mut events = std::mem::take(&mut self.pending);
        self.poll_screens(&mut events);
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
        if (!self.audio.is_empty() || !self.camera_status.is_empty()) && now.duration_since(self.last_presence) >= PRESENCE_CHECK {
            self.last_presence = now;
            for i in 0..self.camera_status.len() {
                let spec = self.camera_status[i].spec.clone();
                if self.camera_status[i].state == SourceState::Error {
                    continue;
                }
                let (state, message) = camera_presence(&spec);
                let was = self.camera_status[i].state;
                if (was, &self.camera_status[i].message) == (state, &message) {
                    continue;
                }
                // a camera that came back needs its device opened again
                if state == SourceState::Ok
                    && was == SourceState::Lost
                    && let Some(c) = self.cameras.iter_mut().find(|c| c.spec.id == spec.id)
                    && let Err(e) = self.api.update_camera(c, &spec)
                {
                    log::warn!("live studio: camera {}: {e}", spec.id);
                }
                self.camera_status[i].state = state;
                self.camera_status[i].message = message.clone();
                events.push(SourceEvent::Status { id: spec.id, state, message });
            }
            let specs: Vec<AudioRef> = self.audio.iter().filter(|e| e.capture.is_some()).map(|e| e.spec.clone()).collect();
            for spec in specs {
                let (state, mut message) = self.audio_presence(&spec);
                let Some(e) = self.audio.iter_mut().find(|e| e.spec.same_capture(&spec)) else { continue };
                if state == SourceState::Ok {
                    message.clone_from(&e.filter_error);
                }
                if (e.state, &e.message) != (state, &message) {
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
        match kind {
            DeviceKind::AudioInput => self.api.audio_devices(AudioKind::Input),
            DeviceKind::AudioOutput => self.api.audio_devices(AudioKind::Output),
            DeviceKind::Camera => Ok(camera_devices(Path::new("/"))),
        }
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
        for c in std::mem::take(&mut self.cameras) {
            self.api.destroy_camera(c);
        }
        for c in std::mem::take(&mut self.screens) {
            self.api.destroy_screen(c);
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
    fn the_bundle_next_to_the_program_is_found_only_when_it_has_libobs() {
        let tmp = std::env::temp_dir().join(format!("cfa4-obs-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let exe = tmp.join("bin/cfa4-cli");
        assert_eq!(bundled_dir(Some(&exe)), None);
        let name = Path::new(crate::LIBOBS_DEFAULT_DIR).file_name().unwrap();
        let dir = tmp.join("lib/cfa4").join(name);
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        assert_eq!(bundled_dir(Some(&exe)), None, "an empty directory is not a build");
        std::fs::write(library_path(&dir), b"").unwrap();
        assert_eq!(bundled_dir(Some(&exe)), Some(dir));
        assert_eq!(bundled_dir(None), None);
        let _ = std::fs::remove_dir_all(&tmp);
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
