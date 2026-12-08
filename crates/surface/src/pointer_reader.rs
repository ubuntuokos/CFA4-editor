//! Reading one generic evdev pointer node (CFA4-CONTROL-SURFACE-GESTURE-001, MG7 E3).
//!
//! The plan is `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md` 3.2, 3.5 and 9.1
//! (decisions D2, 6/2, 6/17; ADR 0012). A [`PointerReader`] is started only for a node the user
//! switched on (V-10, AC-16): nothing here starts by itself.
//!
//! - **Open**: `std::fs::File` read-only, no ioctl and no grab (GDR-23): the desktop keeps getting
//!   the events. `PermissionDenied` is the [`AccessState::NoPermission`] state with guidance, not
//!   an error loop.
//! - **Thread**: `poll` with a 100 ms tick (the stop flag), `read`, then [`ReadClocks::now`] and
//!   the [`PointerDecoder`]; the whole loop runs under `catch_unwind` (R2.5). The button changes go
//!   to a bounded queue of their own message kind, [`PointerButton`] (decision 6/7): never the
//!   parent's lane, and no raw bytes (D9).
//! - **Code gate** ([`CodeFilter`]): a keyboard-like node passes only learned codes (plan 3.2);
//!   during Learn the caller opens the gate with [`CodeFilter::All`]. A release always passes for
//!   a press that passed, so a gate change cannot leave a button stuck.
//! - **Unplug or stop**: every held button that was passed on is released (AC-14).
//! - [`global_access`] gives the global states of plan 9.1 (`FlatpakNoInput`, `NoSysfs`), and
//!   [`watch_dev_input`] the inotify watch of `/dev/input` for hot-plug (plan 3.5); the
//!   two-second rescan stays the safety net.

use crate::hid_in::INPUT_EVENT_SIZE;
use crate::hid_watch::DevWatch;
use crate::pointer_in::{DecodeStats, PointerDecoder, PointerEvent, ReadClocks};
use crate::pointer_scan::PointerKind;
use cfa4_surface_model::{ControlId, DeviceId, MonoNs, SurfaceInput};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

/// Records read at most per `read()`.
const RECORDS_PER_READ: usize = 64;

/// Presses waiting at most (R2.4); a release of a passed press is always kept.
pub const QUEUE_PRESSES: usize = 256;

/// One evdev button change: the lane message kind of plan 3.6 (`Pointer { device, code, down,
/// at }`, decision 6/7). It goes to the gesture engine's own function, not to `rt.handle`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerButton {
    pub device: DeviceId,
    pub code: u16,
    pub down: bool,
    /// Absolute `CLOCK_MONOTONIC` time (plan 3.4, 9.5).
    pub at: MonoNs,
    /// The kernel-to-read lag, when the estimate is valid (9.5, S2).
    pub read_lag_ns: Option<u64>,
}

/// Which codes of a node are passed on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeFilter {
    /// Every code (a mouse node, or any node during Learn).
    All,
    /// Only these codes (a keyboard-like node: its learned buttons).
    Only(BTreeSet<u16>),
}

impl CodeFilter {
    /// The gate of a node outside Learn: a mouse passes every code, a keyboard-like node only
    /// its learned ones (plan 3.2, decision 6/2).
    pub fn for_kind(kind: PointerKind, learned: &BTreeSet<u16>) -> Self {
        match kind {
            PointerKind::Mouse => CodeFilter::All,
            PointerKind::KeyboardInterface => CodeFilter::Only(learned.clone()),
        }
    }

    fn passes(&self, code: u16) -> bool {
        match self {
            CodeFilter::All => true,
            CodeFilter::Only(set) => set.contains(&code),
        }
    }
}

/// Whether evdev pointers can be used, globally or for one node (plan 9.1, decision 6/17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessState {
    Ok,
    /// Running in Flatpak without `--device=input`: `/dev/input` is not there.
    FlatpakNoInput,
    /// The node cannot be opened: the udev rule (uaccess) is missing for it.
    NoPermission,
    /// `/sys/class/input` cannot be read: no device list.
    NoSysfs,
}

impl AccessState {
    /// The state's stable name (the GUI picks its text from it).
    pub fn as_str(self) -> &'static str {
        match self {
            AccessState::Ok => "ok",
            AccessState::FlatpakNoInput => "flatpakNoInput",
            AccessState::NoPermission => "noPermission",
            AccessState::NoSysfs => "noSysfs",
        }
    }
}

/// The global state under `root` (`/` on a real system): `FlatpakNoInput` when `/.flatpak-info`
/// exists and `/dev/input` is not a directory, `NoSysfs` when `/sys/class/input` cannot be read.
/// The content of `/.flatpak-info` is not parsed (plan 9.1).
pub fn global_access(root: &Path) -> AccessState {
    if root.join(".flatpak-info").exists() && !root.join("dev/input").is_dir() {
        AccessState::FlatpakNoInput
    } else if std::fs::read_dir(root.join("sys/class/input")).is_err() {
        AccessState::NoSysfs
    } else {
        AccessState::Ok
    }
}

/// An inotify watch of `dev_input` (`/dev/input`) for nodes appearing and disappearing; an error
/// when the directory is not there or inotify is not available (the two-second rescan still runs).
pub fn watch_dev_input(dev_input: &Path) -> Result<DevWatch, String> {
    DevWatch::open(dev_input)
}

/// Why a node could not be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// `PermissionDenied`: [`AccessState::NoPermission`], with the guidance text.
    NoPermission(String),
    /// Any other open failure (the node is gone, not a node).
    Open(String),
    /// The reading thread could not be started.
    Thread(String),
}

impl StartError {
    /// The access state the error means, if any.
    pub fn access(&self) -> Option<AccessState> {
        matches!(self, StartError::NoPermission(_)).then_some(AccessState::NoPermission)
    }
}

/// What a reader saw, for the Button Test and the validation report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReaderStats {
    pub decode: DecodeStats,
    /// Presses held back by the code gate.
    pub gated: u64,
    /// The last valid kernel-to-read lag (plan 9.5, S2), in nanoseconds.
    pub last_read_lag_ns: Option<u64>,
    /// Presses dropped because the queue was full.
    pub overflow: u64,
}

struct Shared {
    filter: Mutex<CodeFilter>,
    stats: Mutex<ReaderStats>,
    queue: Mutex<VecDeque<PointerButton>>,
}

impl Shared {
    fn new(filter: CodeFilter) -> Self {
        Self { filter: Mutex::new(filter), stats: Mutex::new(ReaderStats::default()), queue: Mutex::new(VecDeque::new()) }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The reading thread of one evdev pointer node and its lane.
pub struct PointerReader {
    stop: Arc<AtomicBool>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl PointerReader {
    /// Opens `node` read-only and starts reading it with the gate `filter`.
    pub fn start(device: DeviceId, node: &Path, filter: CodeFilter) -> Result<Self, StartError> {
        let file = File::open(node).map_err(|e| {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                StartError::NoPermission(format!("{device}: no permission to read {}: install CFA4's udev rule (uaccess) and plug it in again", node.display()))
            } else {
                StartError::Open(format!("{device}: cannot open {}: {e}", node.display()))
            }
        })?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared::new(filter));
        let thread = std::thread::Builder::new()
            .name("cfa4-surface-pointer".into())
            .spawn({
                let (stop, shared) = (stop.clone(), shared.clone());
                move || {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(file, &device, &stop, &shared)));
                }
            })
            .map_err(|e| StartError::Thread(format!("evdev: cannot start the reading thread ({e})")))?;
        Ok(Self { stop, shared, thread: Some(thread) })
    }

    /// Changes the code gate (Learn opens it, its end closes it to the learned codes).
    pub fn set_filter(&self, filter: CodeFilter) {
        *lock(&self.shared.filter) = filter;
    }

    /// Waiting button changes, oldest first.
    pub fn drain(&self) -> Vec<PointerButton> {
        lock(&self.shared.queue).drain(..).collect()
    }

    /// What the reader saw so far.
    pub fn stats(&self) -> ReaderStats {
        *lock(&self.shared.stats)
    }

    /// Whether the node is still read (the thread ends when it is unplugged).
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for PointerReader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Passes the decoded events through the gate into the queue. `passed` holds the codes whose
/// press went out, so their release always follows.
fn forward(events: Vec<PointerEvent>, device: &DeviceId, shared: &Shared, passed: &mut BTreeSet<u16>) {
    for e in events {
        let SurfaceInput::Button { control: ControlId::Evdev { code, .. }, pressed } = &e.input else { continue };
        let (code, down) = (*code, *pressed);
        let mut queue = lock(&shared.queue);
        if down {
            if !lock(&shared.filter).passes(code) {
                let mut stats = lock(&shared.stats);
                stats.gated = stats.gated.saturating_add(1);
                continue;
            }
            if queue.iter().filter(|b| b.down).count() >= QUEUE_PRESSES {
                let mut stats = lock(&shared.stats);
                stats.overflow = stats.overflow.saturating_add(1);
                continue;
            }
            passed.insert(code);
        } else if !passed.remove(&code) {
            continue;
        }
        if e.read_lag_ns.is_some() {
            lock(&shared.stats).last_read_lag_ns = e.read_lag_ns;
        }
        queue.push_back(PointerButton { device: device.clone(), code, down, at: e.at, read_lag_ns: e.read_lag_ns });
    }
}

fn run(mut file: File, device: &DeviceId, stop: &AtomicBool, shared: &Shared) {
    let mut decoder = PointerDecoder::new();
    let mut passed = BTreeSet::new();
    let mut buf = [0u8; INPUT_EVENT_SIZE * RECORDS_PER_READ];
    let tick = Timespec { tv_sec: 0, tv_nsec: 100_000_000 };
    let finish = |decoder: &mut PointerDecoder, passed: &mut BTreeSet<u16>| {
        forward(decoder.release_all(ReadClocks::now()), device, shared, passed);
        lock(&shared.stats).decode = decoder.stats();
    };
    loop {
        if stop.load(Ordering::Relaxed) {
            return finish(&mut decoder, &mut passed);
        }
        let mut fds = [PollFd::new(&file, PollFlags::IN)];
        match poll(&mut fds, Some(&tick)) {
            Ok(0) => continue,
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(_) => return finish(&mut decoder, &mut passed),
        }
        if fds[0].revents().intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL) {
            return finish(&mut decoder, &mut passed); // unplugged
        }
        let n = match file.read(&mut buf) {
            Ok(0) | Err(_) => return finish(&mut decoder, &mut passed),
            Ok(n) => n.min(buf.len()),
        };
        let clocks = ReadClocks::now();
        let events = decoder.decode(buf.get(..n).unwrap_or_default(), clocks);
        forward(events, device, shared, &mut passed);
        lock(&shared.stats).decode = decoder.stats();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    const BTN_LEFT: u16 = 0x110;
    const BTN_SIDE: u16 = 0x113;
    const KEY_A: u16 = 0x1e;
    const KEY_B: u16 = 0x30;

    fn rec(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let now = ReadClocks::now();
        let sec = i64::try_from(now.realtime_ns / 1_000_000_000).unwrap_or(0);
        let usec = i64::try_from((now.realtime_ns % 1_000_000_000) / 1_000).unwrap_or(0);
        let mut v = Vec::new();
        v.extend_from_slice(&sec.to_ne_bytes());
        v.extend_from_slice(&usec.to_ne_bytes());
        v.extend_from_slice(&kind.to_ne_bytes());
        v.extend_from_slice(&code.to_ne_bytes());
        v.extend_from_slice(&value.to_ne_bytes());
        v
    }

    fn key(code: u16, value: i32) -> Vec<u8> {
        rec(1, code, value)
    }

    fn syn() -> Vec<u8> {
        rec(0, 0, 0)
    }

    fn file_with(tag: &str, parts: &[Vec<u8>]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("cfa4-pointer-reader-{tag}-{}", std::process::id()));
        assert!(std::fs::write(&path, parts.concat()).is_ok());
        path
    }

    /// A regular file stands in for the node: its end ends the reader like an unplug.
    fn read_all(path: &Path, filter: CodeFilter) -> (Vec<PointerButton>, ReaderStats) {
        let r = match PointerReader::start(DeviceId("evdev:test".into()), path, filter) {
            Ok(r) => r,
            Err(e) => panic!("{e:?}"),
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while r.running() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!r.running(), "the end of the file ends the reader");
        (r.drain(), r.stats())
    }

    fn buttons(q: &[PointerButton]) -> Vec<(u16, bool)> {
        q.iter().map(|b| (b.code, b.down)).collect()
    }

    /// AC-14: a button still down when the node goes away is released; `raw` is empty (D9, AC-16).
    #[test]
    fn ac14_unplug_releases_held_buttons_and_raw_stays_empty() {
        let path = file_with("unplug", &[key(BTN_LEFT, 1), syn(), key(BTN_LEFT, 0), syn(), key(BTN_SIDE, 1), syn()]);
        let (q, stats) = read_all(&path, CodeFilter::All);
        assert_eq!(buttons(&q), vec![(BTN_LEFT, true), (BTN_LEFT, false), (BTN_SIDE, true), (BTN_SIDE, false)]);
        assert!(q.iter().all(|b| b.device.0 == "evdev:test"), "the message has no raw bytes at all (D9)");
        assert!(q[..3].iter().all(|b| b.read_lag_ns.is_some()), "read records carry their lag");
        assert_eq!(q[3].read_lag_ns, None, "the unplug release has no record, so no lag");
        assert_eq!(stats.decode.records, 6);
        assert!(stats.last_read_lag_ns.is_some(), "records stamped now give a valid lag");
        let _ = std::fs::remove_file(&path);
    }

    /// Plan 3.2: a keyboard-like node passes only learned codes; the rest never reach the lane.
    #[test]
    fn a_keyboard_like_node_passes_only_learned_codes() {
        let path = file_with("gate", &[key(KEY_A, 1), syn(), key(KEY_A, 0), syn(), key(KEY_B, 1), syn(), key(KEY_B, 0), syn()]);
        let learned: BTreeSet<u16> = [KEY_B].into();
        let (q, stats) = read_all(&path, CodeFilter::for_kind(PointerKind::KeyboardInterface, &learned));
        assert_eq!(buttons(&q), vec![(KEY_B, true), (KEY_B, false)]);
        assert_eq!(stats.gated, 1);
        let (q, _) = read_all(&path, CodeFilter::for_kind(PointerKind::Mouse, &learned));
        assert_eq!(q.len(), 4, "a mouse node (or Learn) passes every code");
        let _ = std::fs::remove_file(&path);
    }

    /// A release follows a passed press even after the gate closed, so no button sticks.
    #[test]
    fn a_closed_gate_still_releases_a_passed_press() {
        let shared = Shared::new(CodeFilter::All);
        let mut passed = BTreeSet::new();
        let device = DeviceId("evdev:test".into());
        let mut d = PointerDecoder::new();
        let clocks = ReadClocks::now();
        forward(d.decode(&[key(KEY_A, 1), syn()].concat(), clocks), &device, &shared, &mut passed);
        *lock(&shared.filter) = CodeFilter::Only(BTreeSet::new());
        forward(d.decode(&[key(KEY_A, 0), syn(), key(KEY_B, 1), syn()].concat(), clocks), &device, &shared, &mut passed);
        forward(d.release_all(clocks), &device, &shared, &mut passed);
        let out: Vec<PointerButton> = lock(&shared.queue).drain(..).collect();
        assert_eq!(buttons(&out), vec![(KEY_A, true), (KEY_A, false)], "KEY_B is gated, and so is its release");
        assert!(passed.is_empty());
    }

    /// R2.4: at most QUEUE_PRESSES presses wait; their releases still pass.
    #[test]
    fn the_queue_is_bounded_and_keeps_releases() {
        let shared = Shared::new(CodeFilter::All);
        let mut passed = BTreeSet::new();
        let device = DeviceId("evdev:test".into());
        let mut d = PointerDecoder::new();
        let clocks = ReadClocks::now();
        for round in 0..QUEUE_PRESSES + 10 {
            let code = 0x100 + u16::try_from(round % 0x100).unwrap_or(0);
            forward(d.decode(&[key(code, 1), syn(), key(code, 0), syn()].concat(), clocks), &device, &shared, &mut passed);
        }
        let out: Vec<PointerButton> = lock(&shared.queue).drain(..).collect();
        assert_eq!(out.iter().filter(|b| b.down).count(), QUEUE_PRESSES);
        assert_eq!(out.iter().filter(|b| !b.down).count(), QUEUE_PRESSES, "every passed press is released");
        assert_eq!(lock(&shared.stats).overflow, 10);
        assert!(passed.is_empty());
    }

    #[test]
    fn a_missing_node_is_an_open_error() {
        let e = PointerReader::start(DeviceId("evdev:x".into()), Path::new("/nonexistent/cfa4/event0"), CodeFilter::All).err();
        assert!(matches!(&e, Some(StartError::Open(m)) if m.contains("cannot open")), "{e:?}");
        assert_eq!(e.and_then(|e| e.access()), None);
    }

    /// AC-16 / plan 9.1: no permission is a state with guidance, not a loop. (Root can open the
    /// file anyway; then the case is not reachable and only the mapping is checked.)
    #[test]
    fn no_permission_is_a_state() {
        use std::os::unix::fs::PermissionsExt;
        let path = file_with("perm", &[syn()]);
        assert!(std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).is_ok());
        match PointerReader::start(DeviceId("evdev:x".into()), &path, CodeFilter::All) {
            Err(e) => {
                assert_eq!(e.access(), Some(AccessState::NoPermission), "{e:?}");
                assert!(matches!(&e, StartError::NoPermission(m) if m.contains("udev rule")));
            }
            Ok(_) => eprintln!("running as root: the file opens despite mode 000"),
        }
        assert_eq!(StartError::NoPermission(String::new()).access(), Some(AccessState::NoPermission));
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        let _ = std::fs::remove_file(&path);
    }

    /// Plan 9.1 (decision 6/17): the global states from fake roots.
    #[test]
    fn global_access_states() {
        let root = std::env::temp_dir().join(format!("cfa4-pointer-access-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(std::fs::create_dir_all(&root).is_ok());
        assert_eq!(global_access(&root), AccessState::NoSysfs);
        assert!(std::fs::create_dir_all(root.join("sys/class/input")).is_ok());
        assert_eq!(global_access(&root), AccessState::Ok, "outside Flatpak a missing /dev/input is not FlatpakNoInput");
        assert!(std::fs::write(root.join(".flatpak-info"), "[Application]\n").is_ok());
        assert_eq!(global_access(&root), AccessState::FlatpakNoInput);
        assert!(std::fs::create_dir_all(root.join("dev/input")).is_ok());
        assert_eq!(global_access(&root), AccessState::Ok, "--device=input given");
        for (s, name) in [
            (AccessState::Ok, "ok"),
            (AccessState::FlatpakNoInput, "flatpakNoInput"),
            (AccessState::NoPermission, "noPermission"),
            (AccessState::NoSysfs, "noSysfs"),
        ] {
            assert_eq!(s.as_str(), name);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Plan 3.5: hot-plug in /dev/input is noticed; a missing /dev/input is an error (rescan stays).
    #[test]
    fn dev_input_watch_sees_new_nodes() {
        assert!(watch_dev_input(Path::new("/nonexistent/cfa4/dev/input")).is_err());
        let dir = std::env::temp_dir().join(format!("cfa4-pointer-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let Ok(w) = watch_dev_input(&dir) else { panic!("watch") };
        assert!(!w.changed());
        assert!(std::fs::write(dir.join("event7"), b"").is_ok());
        assert!(w.changed());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
