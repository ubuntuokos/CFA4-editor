//! The supervisor of the `cfa4-studio-host` process (plan D2, V.1).
//!
//! libobs is C code; a fault in it must not take the editor with it (docs/rules/never-crash.md §0). So it runs
//! in its own process, `cfa4-studio-host`, which the engine starts through [`Supervisor`]:
//!
//! - the supervisor creates the frame ring ([`crate::ring`]) and passes its path to the host, so
//!   the ring (and the newest frame in it) outlives a host crash;
//! - a monitor thread waits for the host; when it ends without being asked to, the crash is
//!   recorded and the host restarted after a short back-off (100 ms, doubling, at most 5 s);
//! - more than [`HostOptions::max_restarts`] crashes within a minute stop the restarts
//!   (`HostState::Failed`, with the reason), so a host that cannot run does not spin;
//! - [`Supervisor::stop`] (and drop) ask the host to quit over its stdin, wait briefly, then kill
//!   it, and remove the ring.
//!
//! The host talks JSON lines: the supervisor writes commands to its stdin (`{"cmd":"quit"}`,
//! `{"cmd":"scene",…}`), the host writes events to its stdout ([`HostEvent`]). The supervisor
//! keeps the last scene it was given ([`Supervisor::set_scene`]) and sends it again to every
//! restarted host, so a crash costs the program a few frames, not its scene. The monitor and reader threads run under
//! `catch_unwind`; nothing here panics.

use crate::ring::{self, RingReader};
use crate::scene::HostScene;
use crate::sources::{Device, DeviceKind, SourceState};
use crate::{BackendChoice, Result, StudioError, VideoSettings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Name of the host executable.
pub const HOST_EXE: &str = "cfa4-studio-host";

/// An event the host writes to its stdout, one JSON object per line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum HostEvent {
    /// The backend runs and the empty scene is on the program output.
    #[serde(rename_all = "camelCase")]
    Ready {
        /// `libobs` or `software`.
        backend: String,
        /// Backend version.
        version: String,
        /// Why `auto` did not use libobs.
        fallback_reason: Option<String>,
        /// The source types the backend can create (libobs: its registered input types).
        #[serde(default)]
        source_types: Vec<String>,
        /// Capture source types (S2) the libobs lacks, because a module did not load (libobs only).
        #[serde(default)]
        missing_sources: Vec<String>,
    },
    /// The host could not start or run its backend.
    Error {
        /// What went wrong.
        message: String,
    },
    /// The host shows the scene `revision` (S1).
    #[serde(rename_all = "camelCase")]
    SceneShown {
        /// The revision of the [`HostScene`].
        revision: u64,
        /// Its layers.
        layers: usize,
    },
    /// A capture source (S2) changed state: running, waiting for a permission, its device gone, or
    /// failed.
    SourceStatus {
        /// The project's source id.
        id: u64,
        state: SourceState,
        /// Why, for a person.
        #[serde(default)]
        message: String,
    },
    /// The level of a sound source, at most every 50 ms.
    #[serde(rename_all = "camelCase")]
    SourceLevel {
        /// The project's source id.
        id: u64,
        /// The loudest peak since the last report, in dB (at least -120).
        peak_db: f32,
        /// The loudest RMS since the last report, in dB.
        rms_db: f32,
    },
    /// The portal gave a screen source a new restore token (S2d). Never in the status or the logs.
    SourceToken {
        /// The project's source id.
        id: u64,
        token: String,
    },
    /// The answer to a [`HostCommand::Devices`].
    Devices {
        /// The request it answers.
        request: u64,
        kind: DeviceKind,
        #[serde(default)]
        devices: Vec<Device>,
        /// Why the list could not be made.
        #[serde(default)]
        error: Option<String>,
    },
    /// The host is ending at the supervisor's request.
    Stopped,
}

/// A command the supervisor writes to the host's stdin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum HostCommand {
    /// End cleanly.
    Quit,
    /// Show this scene on the program (S1). A scene that cannot be loaded is an `error` event
    /// and the shown scene stays.
    Scene {
        /// The scene.
        scene: HostScene,
    },
    /// List the capture devices of `kind` (S2): the host answers with a [`HostEvent::Devices`]
    /// carrying `request`.
    Devices {
        /// Chosen by the supervisor, echoed in the answer.
        request: u64,
        kind: DeviceKind,
    },
}

/// State of the supervised host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostState {
    /// Started, waiting for its `ready` event.
    Starting,
    /// Running; frames arrive in the ring.
    Running,
    /// Ended unexpectedly; restarting after the back-off.
    Restarting,
    /// Too many crashes (or the executable cannot start); no more restarts.
    Failed,
    /// Stopped at the caller's request.
    Stopped,
}

/// How a capture source of the shown scene is doing (S2): its state and, for a sound source,
/// its last level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    /// The project's source id.
    pub id: u64,
    pub state: SourceState,
    /// Why, for a person (empty when running).
    #[serde(default)]
    pub message: String,
    /// The last peak level in dB (sound sources; none before the first report).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_db: Option<f32>,
    /// The last RMS level in dB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rms_db: Option<f32>,
}

/// What the supervisor knows about the host (serialised for `live.studio.host.status`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    /// Current state.
    pub state: HostState,
    /// Process id of the running host.
    pub pid: Option<u32>,
    /// Host starts so far (1 after the first start).
    pub starts: u32,
    /// Unexpected ends so far.
    pub crashes: u32,
    /// How the last host ended (`exit status: 1`, `signal: 9 (SIGKILL)`…).
    pub last_exit: Option<String>,
    /// Backend the running host uses.
    pub backend: Option<String>,
    /// Its version.
    pub version: Option<String>,
    /// Why `auto` fell back to the software backend.
    pub fallback_reason: Option<String>,
    /// The source types the running host can create.
    #[serde(default)]
    pub source_types: Vec<String>,
    /// Capture source types (S2) the running host lacks (a module did not load).
    #[serde(default)]
    pub missing_sources: Vec<String>,
    /// The last error the host or the supervisor reported.
    pub error: Option<String>,
    /// The frame ring the host writes.
    pub ring: String,
    /// The video the host produces.
    pub video: VideoSettings,
    /// The revision of the scene the host shows (none: the empty scene).
    #[serde(default)]
    pub scene_revision: Option<u64>,
    /// The layers of that scene.
    #[serde(default)]
    pub scene_layers: usize,
    /// The capture sources of that scene (S2): state and level, in the order they were reported.
    #[serde(default)]
    pub sources: Vec<SourceInfo>,
}

/// How to start and supervise the host.
#[derive(Clone, Debug)]
pub struct HostOptions {
    /// The `cfa4-studio-host` executable.
    pub exe: PathBuf,
    /// Output video.
    pub video: VideoSettings,
    /// Backend to ask for.
    pub backend: BackendChoice,
    /// CFA4 libobs build (`CFA4_LIBOBS_DIR` of the host).
    pub libobs_dir: PathBuf,
    /// Directory of the frame ring.
    pub ring_dir: PathBuf,
    /// Crashes tolerated within one minute before giving up.
    pub max_restarts: u32,
    /// Extra host arguments (tests use `--test-abort-after-frames`).
    pub extra_args: Vec<String>,
}

impl HostOptions {
    /// Options with the defaults: host next to the current executable (or `CFA4_STUDIO_HOST`),
    /// `auto` backend, the default libobs directory and ring directory, 5 restarts a minute.
    pub fn new(video: VideoSettings) -> Self {
        Self {
            exe: default_exe(),
            video,
            backend: BackendChoice::Auto,
            libobs_dir: crate::libobs::default_dir(),
            ring_dir: ring::default_dir(),
            max_restarts: 5,
            extra_args: Vec::new(),
        }
    }
}

/// `CFA4_STUDIO_HOST`, else `cfa4-studio-host` next to the current executable (or in its parent
/// directory, for test binaries in `target/*/deps`).
pub fn default_exe() -> PathBuf {
    if let Some(p) = std::env::var_os("CFA4_STUDIO_HOST") {
        return PathBuf::from(p);
    }
    let here = std::env::current_exe().ok();
    let dir = here.as_deref().and_then(Path::parent);
    let candidates = [dir.map(|d| d.join(HOST_EXE)), dir.and_then(Path::parent).map(|d| d.join(HOST_EXE))];
    candidates.iter().flatten().find(|p| p.is_file()).cloned().unwrap_or_else(|| PathBuf::from(HOST_EXE))
}

struct Shared {
    status: Mutex<HostStatus>,
    /// The scene every (re)started host is given.
    scene: Mutex<Option<HostScene>>,
    /// The running host's stdin (commands go there).
    stdin: Mutex<Option<ChildStdin>>,
    stop: AtomicBool,
    wake: Condvar,
    wake_lock: Mutex<()>,
    /// Answers to device list requests, by request number (S2).
    devices: Mutex<HashMap<u64, std::result::Result<Vec<Device>, String>>>,
    devices_ready: Condvar,
    /// New portal restore tokens (source id, token) not yet taken by the engine.
    tokens: Mutex<Vec<(u64, String)>>,
    next_request: AtomicU64,
}

impl Shared {
    fn update(&self, f: impl FnOnce(&mut HostStatus)) {
        let mut s = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut s);
    }

    /// Sleeps up to `d`, waking early when a stop is requested. Returns whether to stop.
    fn sleep(&self, d: Duration) -> bool {
        let guard = self.wake_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = self.wake.wait_timeout_while(guard, d, |_| !self.stop.load(Ordering::SeqCst)).unwrap_or_else(PoisonError::into_inner);
        self.stop.load(Ordering::SeqCst)
    }
}

/// The supervised host process and its frame ring.
pub struct Supervisor {
    shared: Arc<Shared>,
    monitor: Option<JoinHandle<()>>,
    ring_path: PathBuf,
    reader: RingReader,
}

impl Supervisor {
    /// Creates the frame ring and starts the host under supervision.
    pub fn start(opts: HostOptions) -> Result<Self> {
        opts.video.validate()?;
        if !opts.exe.is_file() {
            return Err(StudioError::Host(format!(
                "{} not found (build it with `cargo build -p cfa4-studio-host`, or set CFA4_STUDIO_HOST)",
                opts.exe.display()
            )));
        }
        let ring_path = ring::create(&opts.ring_dir, &opts.video)?;
        let reader = match RingReader::open(&ring_path) {
            Ok(r) => r,
            Err(e) => {
                ring::remove(&ring_path);
                return Err(e.into());
            }
        };
        let shared = Arc::new(Shared {
            status: Mutex::new(HostStatus {
                state: HostState::Starting,
                pid: None,
                starts: 0,
                crashes: 0,
                last_exit: None,
                backend: None,
                version: None,
                fallback_reason: None,
                source_types: Vec::new(),
                missing_sources: Vec::new(),
                error: None,
                ring: ring_path.to_string_lossy().into_owned(),
                video: opts.video,
                scene_revision: None,
                scene_layers: 0,
                sources: Vec::new(),
            }),
            devices: Mutex::new(HashMap::new()),
            next_request: AtomicU64::new(1),
            scene: Mutex::new(None),
            stdin: Mutex::new(None),
            stop: AtomicBool::new(false),
            wake: Condvar::new(),
            wake_lock: Mutex::new(()),
            devices_ready: Condvar::new(),
            tokens: Mutex::new(Vec::new()),
        });
        let s2 = shared.clone();
        let rp = ring_path.clone();
        let monitor = std::thread::Builder::new()
            .name("cfa4-studio-supervisor".into())
            .spawn(move || {
                let s3 = s2.clone();
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| monitor(&s2, &opts, &rp))).is_err() {
                    s3.update(|st| {
                        st.state = HostState::Failed;
                        st.error = Some("the studio host supervisor failed unexpectedly".into());
                    });
                }
            })
            .map_err(|e| StudioError::Io("starting the studio host supervisor".into(), e))?;
        Ok(Self { shared, monitor: Some(monitor), ring_path, reader })
    }

    /// The current status.
    pub fn status(&self) -> HostStatus {
        self.shared.status.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The restore tokens the portal gave screen sources since the last call (S2d). The engine
    /// keeps them in the user's keyring; they are never in [`HostStatus`].
    pub fn take_tokens(&self) -> Vec<(u64, String)> {
        std::mem::take(&mut *self.shared.tokens.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The newest frame in the ring (`None`: none yet, or torn and dropped).
    pub fn latest_frame(&self) -> Result<Option<ring::RingFrame>> {
        Ok(self.reader.latest()?)
    }

    /// Shows `scene` on the program: sends it to the running host and keeps it for every host
    /// started after a crash. The host reports the revision it shows in the status
    /// (`sceneRevision`), or an error when the scene cannot be loaded.
    pub fn set_scene(&self, scene: HostScene) {
        *self.shared.scene.lock().unwrap_or_else(PoisonError::into_inner) = Some(scene.clone());
        let mut stdin = self.shared.stdin.lock().unwrap_or_else(PoisonError::into_inner);
        send(&mut stdin, &HostCommand::Scene { scene });
    }

    /// The capture devices of `kind` the running host's sound server offers (S2). Waits up to
    /// `timeout` for the host's answer.
    pub fn list_devices(&self, kind: DeviceKind, timeout: Duration) -> Result<Vec<Device>> {
        let request = self.shared.next_request.fetch_add(1, Ordering::Relaxed);
        {
            let mut stdin = self.shared.stdin.lock().unwrap_or_else(PoisonError::into_inner);
            if stdin.is_none() {
                return Err(StudioError::Host("the studio host is not running".into()));
            }
            send(&mut stdin, &HostCommand::Devices { request, kind });
        }
        let until = Instant::now() + timeout;
        let mut answers = self.shared.devices.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(answer) = answers.remove(&request) {
                return answer.map_err(StudioError::Backend);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(StudioError::Host(format!("the studio host did not list the devices in {} ms", timeout.as_millis())));
            }
            answers = self.shared.devices_ready.wait_timeout(answers, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Path of the frame ring.
    pub fn ring_path(&self) -> &Path {
        &self.ring_path
    }

    /// Waits up to `timeout` for the host to be running with at least one frame in the ring.
    pub fn wait_ready(&self, timeout: Duration) -> Result<HostStatus> {
        let until = Instant::now() + timeout;
        loop {
            let st = self.status();
            if st.state == HostState::Running && self.reader.latest_seq()? > 0 {
                return Ok(st);
            }
            if st.state == HostState::Failed {
                return Err(StudioError::Host(st.error.unwrap_or_else(|| "the studio host failed".into())));
            }
            if Instant::now() >= until {
                return Err(StudioError::Host(format!("the studio host did not become ready in {} ms", timeout.as_millis())));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Stops the host (quit request, then kill after 2 s) and removes the ring.
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
        if let Some(m) = self.monitor.take() {
            let _ = m.join();
        }
        ring::remove(&self.ring_path);
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn describe_exit(status: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    if let Some(code) = status.code() {
        return format!("exit status: {code}");
    }
    match status.signal() {
        Some(sig) => {
            let name = match sig {
                6 => " (SIGABRT)",
                9 => " (SIGKILL)",
                11 => " (SIGSEGV)",
                15 => " (SIGTERM)",
                _ => "",
            };
            format!("signal: {sig}{name}")
        }
        None => "ended".into(),
    }
}

fn spawn(opts: &HostOptions, ring: &Path, generation: u32) -> std::io::Result<Child> {
    let v = opts.video;
    let mut cmd = Command::new(&opts.exe);
    cmd.arg("--frames")
        .arg(ring)
        .args(["--width", &v.width.to_string(), "--height", &v.height.to_string()])
        .args(["--fps", &format!("{}/{}", v.fps_num, v.fps_den)])
        .args(["--backend", opts.backend.as_str()])
        .args(["--generation", &generation.to_string()])
        .arg("--libobs-dir")
        .arg(&opts.libobs_dir)
        .args(&opts.extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    cmd.spawn()
}

/// Reads the host's events and records them; ends with the host's stdout.
fn read_events(shared: Arc<Shared>, out: std::process::ChildStdout) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str::<HostEvent>(&line) {
                Ok(HostEvent::Ready { backend, version, fallback_reason, source_types, missing_sources }) => shared.update(|s| {
                    s.state = HostState::Running;
                    s.backend = Some(backend);
                    s.version = Some(version);
                    s.fallback_reason = fallback_reason;
                    s.source_types = source_types;
                    s.missing_sources = missing_sources;
                }),
                Ok(HostEvent::Error { message }) => {
                    log::warn!("cfa4-studio-host: {message}");
                    shared.update(|s| s.error = Some(message));
                }
                Ok(HostEvent::SceneShown { revision, layers }) => {
                    // the sources the shown scene no longer has are forgotten
                    let wanted = shared.scene.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|sc| sc.capture_ids());
                    shared.update(|s| {
                        s.scene_revision = Some(revision);
                        s.scene_layers = layers;
                        s.error = None;
                        if let Some(ids) = wanted {
                            s.sources.retain(|x| ids.contains(&x.id));
                        }
                    });
                }
                Ok(HostEvent::SourceStatus { id, state, message }) => shared.update(|s| {
                    source_entry(s, id, |x| {
                        x.state = state;
                        x.message = message;
                    });
                }),
                Ok(HostEvent::SourceToken { id, token }) => {
                    let mut t = shared.tokens.lock().unwrap_or_else(PoisonError::into_inner);
                    if token.len() <= crate::sources::MAX_TOKEN_BYTES && t.len() < 64 {
                        t.push((id, token));
                    }
                }
                Ok(HostEvent::SourceLevel { id, peak_db, rms_db }) => shared.update(|s| {
                    source_entry(s, id, |x| {
                        x.peak_db = Some(peak_db);
                        x.rms_db = Some(rms_db);
                    });
                }),
                Ok(HostEvent::Devices { request, devices, error, .. }) => {
                    let answer = match error {
                        Some(e) => Err(e),
                        None => Ok(devices),
                    };
                    let mut answers = shared.devices.lock().unwrap_or_else(PoisonError::into_inner);
                    // an answer nobody waits for any more must not pile up
                    if answers.len() < 64 {
                        answers.insert(request, answer);
                    }
                    shared.devices_ready.notify_all();
                }
                Ok(HostEvent::Stopped) => {}
                Err(_) => log::debug!("cfa4-studio-host (not an event): {line}"),
            }
        }
    }));
}

/// The entry of source `id` in the status (a new one is `ok` until the host says otherwise), changed by `f`.
/// At most one scene's worth of entries are kept.
fn source_entry(s: &mut HostStatus, id: u64, f: impl FnOnce(&mut SourceInfo)) {
    let i = match s.sources.iter().position(|x| x.id == id) {
        Some(i) => i,
        None if s.sources.len() < crate::sources::MAX_CAPTURES => {
            s.sources.push(SourceInfo { id, state: SourceState::Ok, message: String::new(), peak_db: None, rms_db: None });
            s.sources.len() - 1
        }
        None => return,
    };
    if let Some(x) = s.sources.get_mut(i) {
        f(x);
    }
}

/// Writes `cmd` to the host's stdin; a host that is gone (broken pipe) is left to the monitor.
fn send(stdin: &mut Option<ChildStdin>, cmd: &HostCommand) {
    if let Some(s) = stdin.as_mut()
        && let Ok(line) = serde_json::to_string(cmd)
        && (writeln!(s, "{line}").is_err() || s.flush().is_err())
    {
        *stdin = None;
    }
}

fn ask_quit(shared: &Shared) {
    // dropping stdin afterwards closes it: EOF is a quit request too
    let mut stdin = shared.stdin.lock().unwrap_or_else(PoisonError::into_inner);
    send(&mut stdin, &HostCommand::Quit);
    *stdin = None;
}

fn monitor(shared: &Arc<Shared>, opts: &HostOptions, ring: &Path) {
    let mut crash_times: Vec<Instant> = Vec::new();
    let mut backoff = Duration::from_millis(100);
    let mut generation: u32 = 0;
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            shared.update(|s| s.state = HostState::Stopped);
            return;
        }
        generation = generation.saturating_add(1);
        let mut child = match spawn(opts, ring, generation) {
            Ok(c) => c,
            Err(e) => {
                shared.update(|s| {
                    s.state = HostState::Failed;
                    s.error = Some(format!("cannot start {}: {e}", opts.exe.display()));
                });
                return;
            }
        };
        let started = Instant::now();
        shared.update(|s| {
            s.state = HostState::Starting;
            s.pid = Some(child.id());
            s.starts = generation;
            s.backend = None;
            s.version = None;
            s.source_types.clear();
            s.missing_sources.clear();
            s.scene_revision = None;
            s.scene_layers = 0;
            s.sources.clear();
        });
        {
            // the new host gets the scene at once (it reads it after starting its backend)
            let mut stdin = shared.stdin.lock().unwrap_or_else(PoisonError::into_inner);
            *stdin = child.stdin.take();
            if let Some(scene) = shared.scene.lock().unwrap_or_else(PoisonError::into_inner).clone() {
                send(&mut stdin, &HostCommand::Scene { scene });
            }
        }
        let reader = child.stdout.take().and_then(|out| {
            let s2 = shared.clone();
            std::thread::Builder::new().name("cfa4-studio-host-events".into()).spawn(move || read_events(s2, out)).ok()
        });
        // wait for the host to end or for a stop request
        let exit = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(e) => {
                    shared.update(|s| s.error = Some(format!("cannot watch the studio host: {e}")));
                    break None;
                }
            }
            if shared.sleep(Duration::from_millis(50)) {
                break None;
            }
        };
        let Some(status) = exit else {
            // stop requested (or the host cannot be watched): quit, then kill
            ask_quit(shared);
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut ended = false;
            while Instant::now() < deadline {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    ended = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            if !ended {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(r) = reader {
                let _ = r.join();
            }
            shared.update(|s| {
                s.state = HostState::Stopped;
                s.pid = None;
            });
            return;
        };
        *shared.stdin.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if let Some(r) = reader {
            let _ = r.join();
        }
        // ended without being asked: a crash
        let how = describe_exit(status);
        log::warn!("cfa4-studio-host ended unexpectedly ({how}); restarting");
        let now = Instant::now();
        crash_times.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
        crash_times.push(now);
        if started.elapsed() > Duration::from_secs(10) {
            backoff = Duration::from_millis(100);
        }
        let give_up = crash_times.len() > opts.max_restarts as usize;
        shared.update(|s| {
            s.crashes = s.crashes.saturating_add(1);
            s.last_exit = Some(how.clone());
            s.pid = None;
            if give_up {
                s.state = HostState::Failed;
                s.error = Some(format!("the studio host ended {} times within a minute (last: {how}); not restarting", crash_times.len()));
            } else {
                s.state = HostState::Restarting;
            }
        });
        if give_up {
            return;
        }
        if shared.sleep(backoff) {
            shared.update(|s| s.state = HostState::Stopped);
            return;
        }
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_and_commands_have_a_stable_wire_form() {
        let e = HostEvent::Ready {
            backend: "libobs".into(),
            version: "33.0.1".into(),
            fallback_reason: None,
            source_types: vec!["v4l2_input".into()],
            missing_sources: vec!["x".into()],
        };
        let s = serde_json::to_string(&e).expect("json");
        assert_eq!(s, r#"{"event":"ready","backend":"libobs","version":"33.0.1","fallbackReason":null,"sourceTypes":["v4l2_input"],"missingSources":["x"]}"#);
        assert_eq!(serde_json::from_str::<HostEvent>(&s).ok(), Some(e));
        // a Ready line from before S2 (no source lists) still reads
        let old = r#"{"event":"ready","backend":"libobs","version":"33.0.1","fallbackReason":null}"#;
        assert!(matches!(serde_json::from_str::<HostEvent>(old), Ok(HostEvent::Ready { source_types, .. }) if source_types.is_empty()));
        assert_eq!(serde_json::to_string(&HostCommand::Quit).ok().as_deref(), Some(r#"{"cmd":"quit"}"#));
        let shown = HostEvent::SceneShown { revision: 3, layers: 2 };
        assert_eq!(serde_json::to_string(&shown).ok().as_deref(), Some(r#"{"event":"sceneShown","revision":3,"layers":2}"#));
        let cmd = HostCommand::Scene { scene: HostScene { revision: 4, layers: vec![], audio: vec![] } };
        let line = serde_json::to_string(&cmd).expect("json");
        assert_eq!(line, r#"{"cmd":"scene","scene":{"revision":4,"layers":[]}}"#);
        assert_eq!(serde_json::from_str::<HostCommand>(&line).ok(), Some(cmd));
        assert!(serde_json::from_str::<HostEvent>(r#"{"event":"boom"}"#).is_err());
        // the capture source events and the device list (S2)
        let st = HostEvent::SourceStatus { id: 7, state: SourceState::Lost, message: "gone".into() };
        assert_eq!(serde_json::to_string(&st).ok().as_deref(), Some(r#"{"event":"sourceStatus","id":7,"state":"lost","message":"gone"}"#));
        let lvl = HostEvent::SourceLevel { id: 7, peak_db: -6.0, rms_db: -12.5 };
        let line = serde_json::to_string(&lvl).expect("json");
        assert_eq!(line, r#"{"event":"sourceLevel","id":7,"peakDb":-6.0,"rmsDb":-12.5}"#);
        assert_eq!(serde_json::from_str::<HostEvent>(&line).ok(), Some(lvl));
        let devs = HostEvent::Devices { request: 3, kind: DeviceKind::AudioInput, devices: vec![Device { id: "a".into(), name: "A".into() }], error: None };
        let line = serde_json::to_string(&devs).expect("json");
        assert_eq!(line, r#"{"event":"devices","request":3,"kind":"audioInput","devices":[{"id":"a","name":"A"}],"error":null}"#);
        assert_eq!(serde_json::from_str::<HostEvent>(&line).ok(), Some(devs));
        let ask = HostCommand::Devices { request: 3, kind: DeviceKind::AudioOutput };
        assert_eq!(serde_json::to_string(&ask).ok().as_deref(), Some(r#"{"cmd":"devices","request":3,"kind":"audioOutput"}"#));
        // a scene with sound sources
        let with_audio = HostScene {
            revision: 1,
            layers: vec![],
            audio: vec![crate::sources::AudioRef {
                id: 2,
                kind: crate::sources::AudioKind::Input,
                device: String::new(),
                mix: Default::default(),
                filters: Vec::new(),
            }],
        };
        let line = serde_json::to_string(&HostCommand::Scene { scene: with_audio.clone() }).expect("json");
        assert_eq!(line, r#"{"cmd":"scene","scene":{"revision":1,"layers":[],"audio":[{"id":2,"kind":"input","device":""}]}}"#);
        assert_eq!(serde_json::from_str::<HostCommand>(&line).ok(), Some(HostCommand::Scene { scene: with_audio }));
    }

    #[test]
    fn a_missing_executable_is_an_error() {
        let mut o = HostOptions::new(VideoSettings { width: 64, height: 36, ..Default::default() });
        o.exe = PathBuf::from("/nonexistent/cfa4-studio-host");
        assert!(matches!(Supervisor::start(o), Err(StudioError::Host(_))));
    }

    #[test]
    fn exits_are_described() {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(describe_exit(std::process::ExitStatus::from_raw(9)), "signal: 9 (SIGKILL)");
        assert_eq!(describe_exit(std::process::ExitStatus::from_raw(1 << 8)), "exit status: 1");
    }
}
