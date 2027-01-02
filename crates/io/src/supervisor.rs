use crate::{IoError, Result};
use cfa4_capture::protocol::{self, Command, Event, Line};
use cfa4_capture::{Availability, DeviceEvent, DeviceId, DeviceInfo, ProviderKind};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command as Process, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Name of the host executable.
pub const HOST_EXE: &str = "cfa4-io-host";

/// The most events kept for the caller; the oldest go first.
const MAX_QUEUED_EVENTS: usize = 1024;
/// The most unclaimed device answers kept.
const MAX_ANSWERS: usize = 64;

/// Which provider the host runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderChoice {
    DeckLink,
    /// The deterministic test device of `cfa4-capture`.
    Mock,
}

impl ProviderChoice {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderChoice::DeckLink => "decklink",
            ProviderChoice::Mock => "mock",
        }
    }
}

/// State of the supervised host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostState {
    /// Started, waiting for its `ready` line.
    Starting,
    Running,
    /// Ended unexpectedly; restarting after the back-off.
    Restarting,
    /// Too many crashes, a host of another protocol version, or the executable cannot start: no more restarts.
    Failed,
    /// Stopped at the caller's request.
    Stopped,
}

/// What the supervisor knows about the host (serialised for `io.providers`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    pub state: HostState,
    pub pid: Option<u32>,
    /// Host starts so far (1 after the first start).
    pub starts: u32,
    /// Unexpected ends so far.
    pub crashes: u32,
    /// How the last host ended (`exit status: 1`, `signal: 11 (SIGSEGV)`…).
    pub last_exit: Option<String>,
    pub provider: Option<ProviderKind>,
    /// Whether the vendor software is there (the host's `ready` line).
    pub availability: Option<Availability>,
    pub protocol_version: Option<u32>,
    pub error: Option<String>,
}

/// What the engine is told beyond the device events.
#[derive(Clone, Debug, PartialEq)]
pub enum IoEvent {
    /// A device event of the host (hot-plug, signal, format, drops, busy), or one the supervisor
    /// made from a host crash and restart.
    Device(DeviceEvent),
    /// The host ended unexpectedly; `restarting` says whether it is started again.
    HostCrashed { exit: String, restarting: bool },
    /// A host is running and has said `ready` (`starts` counts from 1).
    HostReady { starts: u32 },
}

/// How to start and supervise the host.
#[derive(Clone, Debug)]
pub struct HostOptions {
    /// The `cfa4-io-host` executable.
    pub exe: PathBuf,
    pub provider: ProviderChoice,
    /// Crashes tolerated within one minute before giving up.
    pub max_restarts: u32,
    /// Extra host arguments (tests use `--test-abort-after-ms`).
    pub extra_args: Vec<String>,
}

impl HostOptions {
    /// The defaults: host next to the current executable (or `CFA4_IO_HOST`), 5 restarts a minute.
    pub fn new(provider: ProviderChoice) -> Self {
        Self { exe: default_exe(), provider, max_restarts: 5, extra_args: Vec::new() }
    }
}

/// `CFA4_IO_HOST`, else `cfa4-io-host` next to the current executable (or in its parent directory,
/// for test binaries in `target/*/deps`).
pub fn default_exe() -> PathBuf {
    if let Some(p) = std::env::var_os("CFA4_IO_HOST") {
        return PathBuf::from(p);
    }
    let here = std::env::current_exe().ok();
    let dir = here.as_deref().and_then(Path::parent);
    let candidates = [dir.map(|d| d.join(HOST_EXE)), dir.and_then(Path::parent).map(|d| d.join(HOST_EXE))];
    candidates.iter().flatten().find(|p| p.is_file()).cloned().unwrap_or_else(|| PathBuf::from(HOST_EXE))
}

struct Shared {
    status: Mutex<HostStatus>,
    /// The devices the host last listed (to report them lost and found again).
    known: Mutex<Vec<DeviceId>>,
    /// The number of the internal device request that follows a restart (0: none).
    resync: AtomicU64,
    events: Mutex<VecDeque<IoEvent>>,
    /// The running host's stdin.
    stdin: Mutex<Option<ChildStdin>>,
    /// A reason to give up at once (protocol mismatch).
    fatal: Mutex<Option<String>>,
    stop: AtomicBool,
    wake: Condvar,
    wake_lock: Mutex<()>,
    /// Answers to device list requests, by request number.
    answers: Mutex<std::collections::HashMap<u64, Vec<DeviceInfo>>>,
    answered: Condvar,
    next_request: AtomicU64,
}

impl Shared {
    fn update(&self, f: impl FnOnce(&mut HostStatus)) {
        f(&mut self.status.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn push(&self, e: IoEvent) {
        let mut q = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        if q.len() >= MAX_QUEUED_EVENTS {
            q.pop_front();
        }
        q.push_back(e);
    }

    /// Sleeps up to `d`, waking early when a stop is requested. Returns whether to stop.
    fn sleep(&self, d: Duration) -> bool {
        let guard = self.wake_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = self.wake.wait_timeout_while(guard, d, |_| !self.stop.load(Ordering::SeqCst)).unwrap_or_else(PoisonError::into_inner);
        self.stop.load(Ordering::SeqCst)
    }

    fn send(&self, cmd: &Command) -> bool {
        let mut stdin = self.stdin.lock().unwrap_or_else(PoisonError::into_inner);
        send(&mut stdin, cmd)
    }
}

/// Writes `cmd` to the host's stdin; a host that is gone (broken pipe) is left to the monitor.
fn send(stdin: &mut Option<ChildStdin>, cmd: &Command) -> bool {
    let Some(s) = stdin.as_mut() else { return false };
    let Ok(line) = protocol::encode_line(cmd) else { return false };
    if s.write_all(line.as_bytes()).is_err() || s.flush().is_err() {
        *stdin = None;
        return false;
    }
    true
}

/// The supervised host process.
pub struct Supervisor {
    shared: Arc<Shared>,
    monitor: Option<JoinHandle<()>>,
}

impl Supervisor {
    /// Starts the host under supervision.
    pub fn start(opts: HostOptions) -> Result<Self> {
        if !opts.exe.is_file() {
            return Err(IoError::HostMissing(opts.exe.display().to_string()));
        }
        let shared = Arc::new(Shared {
            status: Mutex::new(HostStatus {
                state: HostState::Starting,
                pid: None,
                starts: 0,
                crashes: 0,
                last_exit: None,
                provider: None,
                availability: None,
                protocol_version: None,
                error: None,
            }),
            known: Mutex::new(Vec::new()),
            resync: AtomicU64::new(0),
            events: Mutex::new(VecDeque::new()),
            stdin: Mutex::new(None),
            fatal: Mutex::new(None),
            stop: AtomicBool::new(false),
            wake: Condvar::new(),
            wake_lock: Mutex::new(()),
            answers: Mutex::new(std::collections::HashMap::new()),
            answered: Condvar::new(),
            // request numbers from 1; the restart's internal request uses the top half
            next_request: AtomicU64::new(1),
        });
        let s2 = shared.clone();
        let monitor = std::thread::Builder::new()
            .name("cfa4-io-supervisor".into())
            .spawn(move || {
                let s3 = s2.clone();
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| monitor(&s2, &opts))).is_err() {
                    s3.update(|st| {
                        st.state = HostState::Failed;
                        st.error = Some("the I/O host supervisor failed unexpectedly".into());
                    });
                }
            })
            .map_err(|e| IoError::Io("starting the I/O host supervisor", e))?;
        Ok(Self { shared, monitor: Some(monitor) })
    }

    pub fn status(&self) -> HostStatus {
        self.shared.status.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The events since the last call, oldest first.
    pub fn take_events(&self) -> Vec<IoEvent> {
        self.shared.events.lock().unwrap_or_else(PoisonError::into_inner).drain(..).collect()
    }

    /// The devices the running host lists. Waits up to `timeout` for the answer.
    pub fn devices(&self, timeout: Duration) -> Result<Vec<DeviceInfo>> {
        // the top bit is reserved for the restart's own request
        let request = self.shared.next_request.fetch_add(1, Ordering::Relaxed) & !(1 << 63);
        if !self.shared.send(&Command::Devices { request }) {
            return Err(IoError::NotRunning);
        }
        let until = Instant::now() + timeout;
        let mut answers = self.shared.answers.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(list) = answers.remove(&request) {
                return Ok(list);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(IoError::Timeout(timeout.as_millis()));
            }
            answers = self.shared.answered.wait_timeout(answers, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Waits up to `timeout` for a running host that has said `ready`.
    pub fn wait_ready(&self, timeout: Duration) -> Result<HostStatus> {
        let until = Instant::now() + timeout;
        loop {
            let st = self.status();
            match st.state {
                HostState::Running => return Ok(st),
                HostState::Failed => return Err(IoError::Host(st.error.unwrap_or_else(|| "the I/O host failed".into()))),
                HostState::Stopped => return Err(IoError::NotRunning),
                _ => {}
            }
            if Instant::now() >= until {
                return Err(IoError::Timeout(timeout.as_millis()));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Stops the host (quit request, then kill after 2 s).
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
        if let Some(m) = self.monitor.take() {
            let _ = m.join();
        }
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

fn spawn(opts: &HostOptions, generation: u32) -> std::io::Result<Child> {
    let mut cmd = Process::new(&opts.exe);
    cmd.args(["--provider", opts.provider.as_str()])
        .args(["--generation", &generation.to_string()])
        .args(&opts.extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    cmd.spawn()
}

/// What a device answer after a restart means for the devices known before the crash.
fn resync_events(before: &[DeviceId], now: &[DeviceInfo]) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    for id in before {
        if now.iter().any(|d| &d.id == id) {
            out.push(DeviceEvent::SignalRestored(id.clone()));
        } else {
            out.push(DeviceEvent::Removed(id.clone()));
        }
    }
    for d in now {
        if !before.contains(&d.id) {
            out.push(DeviceEvent::Added(d.id.clone()));
        }
    }
    out
}

/// Reads the host's lines and records what they say; ends with the host's stdout.
fn read_events(shared: Arc<Shared>, out: std::process::ChildStdout) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut reader = BufReader::new(out);
        loop {
            let line = match protocol::read_line(&mut reader) {
                Ok(Some(Line::Text(t))) => t,
                Ok(Some(Line::TooLong(n))) => {
                    log::warn!("cfa4-io-host: a line of {n} bytes was thrown away");
                    continue;
                }
                Ok(None) | Err(_) => break,
            };
            if line.is_empty() {
                continue;
            }
            match protocol::decode_line::<Event>(&line) {
                Ok(e) => handle_event(&shared, e),
                Err(protocol::ProtocolError::Unknown(what)) => log::debug!("cfa4-io-host: ignored {what}"),
                Err(e) => log::debug!("cfa4-io-host (not an event: {e}): {line}"),
            }
        }
    }));
}

fn handle_event(shared: &Shared, event: Event) {
    match event {
        Event::Ready { protocol_version, provider, availability } => {
            if let Err(e) = protocol::check_version(protocol_version) {
                *shared.fatal.lock().unwrap_or_else(PoisonError::into_inner) = Some(e.to_string());
                return;
            }
            let (starts, restarted) = {
                let mut s = shared.status.lock().unwrap_or_else(PoisonError::into_inner);
                s.state = HostState::Running;
                s.provider = Some(provider);
                s.availability = Some(availability);
                s.protocol_version = Some(protocol_version);
                s.error = None;
                (s.starts, s.crashes > 0)
            };
            shared.push(IoEvent::HostReady { starts });
            if restarted {
                // which devices are there again? asked with the reserved request number
                let request = (1u64 << 63) | u64::from(starts);
                shared.resync.store(request, Ordering::SeqCst);
                shared.send(&Command::Devices { request });
            }
        }
        Event::Devices { request, devices } => {
            if request != 0 && shared.resync.compare_exchange(request, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                let before = std::mem::take(&mut *shared.known.lock().unwrap_or_else(PoisonError::into_inner));
                for e in resync_events(&before, &devices) {
                    shared.push(IoEvent::Device(e));
                }
                *shared.known.lock().unwrap_or_else(PoisonError::into_inner) = devices.iter().map(|d| d.id.clone()).collect();
                return;
            }
            *shared.known.lock().unwrap_or_else(PoisonError::into_inner) = devices.iter().map(|d| d.id.clone()).collect();
            let mut answers = shared.answers.lock().unwrap_or_else(PoisonError::into_inner);
            // an answer nobody waits for any more must not pile up
            if answers.len() < MAX_ANSWERS {
                answers.insert(request, devices);
            }
            shared.answered.notify_all();
        }
        Event::Device { change } => {
            {
                let mut known = shared.known.lock().unwrap_or_else(PoisonError::into_inner);
                match &change {
                    DeviceEvent::Added(id) if !known.contains(id) && known.len() < 256 => known.push(id.clone()),
                    DeviceEvent::Removed(id) => known.retain(|k| k != id),
                    _ => {}
                }
            }
            shared.push(IoEvent::Device(change));
        }
        Event::Error { code, message, .. } => {
            log::warn!("cfa4-io-host: {code:?}: {message}");
            shared.update(|s| s.error = Some(message));
        }
        Event::InputOpened { .. } | Event::Stats { .. } | Event::Pong { .. } | Event::Stopped => {}
    }
}

fn ask_quit(shared: &Shared) {
    // dropping stdin afterwards closes it: EOF is a quit request too
    let mut stdin = shared.stdin.lock().unwrap_or_else(PoisonError::into_inner);
    send(&mut stdin, &Command::Quit);
    *stdin = None;
}

fn quit_then_kill(shared: &Shared, child: &mut Child) {
    ask_quit(shared);
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn monitor(shared: &Arc<Shared>, opts: &HostOptions) {
    let mut crash_times: Vec<Instant> = Vec::new();
    let mut backoff = Duration::from_millis(100);
    let mut generation: u32 = 0;
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            shared.update(|s| s.state = HostState::Stopped);
            return;
        }
        generation = generation.saturating_add(1);
        let mut child = match spawn(opts, generation) {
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
            s.provider = None;
            s.availability = None;
            s.protocol_version = None;
        });
        {
            let mut stdin = shared.stdin.lock().unwrap_or_else(PoisonError::into_inner);
            *stdin = child.stdin.take();
            send(&mut stdin, &Command::Hello { protocol_version: protocol::PROTOCOL_VERSION });
        }
        let reader = child.stdout.take().and_then(|out| {
            let s2 = shared.clone();
            std::thread::Builder::new().name("cfa4-io-host-events".into()).spawn(move || read_events(s2, out)).ok()
        });
        // wait for the host to end, for a stop request or for a reason to give up
        let exit = loop {
            if let Some(reason) = shared.fatal.lock().unwrap_or_else(PoisonError::into_inner).clone() {
                quit_then_kill(shared, &mut child);
                if let Some(r) = reader {
                    let _ = r.join();
                }
                shared.update(|s| {
                    s.state = HostState::Failed;
                    s.pid = None;
                    s.error = Some(reason);
                });
                return;
            }
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(e) => {
                    shared.update(|s| s.error = Some(format!("cannot watch the I/O host: {e}")));
                    break None;
                }
            }
            if shared.sleep(Duration::from_millis(20)) {
                break None;
            }
        };
        let Some(status) = exit else {
            quit_then_kill(shared, &mut child);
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
        // a host that told us to give up (protocol mismatch) may also have ended by itself
        if let Some(reason) = shared.fatal.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            shared.update(|s| {
                s.state = HostState::Failed;
                s.pid = None;
                s.error = Some(reason);
            });
            return;
        }
        // ended without being asked: a crash
        let how = describe_exit(status);
        log::warn!("cfa4-io-host ended unexpectedly ({how}); restarting");
        let now = Instant::now();
        crash_times.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
        crash_times.push(now);
        if started.elapsed() > Duration::from_secs(10) {
            backoff = Duration::from_millis(100);
        }
        let give_up = crash_times.len() > opts.max_restarts as usize;
        // the devices the host had are out of reach until it is back
        for id in shared.known.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            shared.push(IoEvent::Device(DeviceEvent::SignalLost(id.clone())));
        }
        shared.push(IoEvent::HostCrashed { exit: how.clone(), restarting: !give_up });
        shared.update(|s| {
            s.crashes = s.crashes.saturating_add(1);
            s.last_exit = Some(how.clone());
            s.pid = None;
            if give_up {
                s.state = HostState::Failed;
                s.error = Some(format!("the I/O host ended {} times within a minute (last: {how}); not restarting", crash_times.len()));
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
mod tests;
