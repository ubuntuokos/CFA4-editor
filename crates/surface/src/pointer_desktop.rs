//! The desktop's own pointer settings for the evdev path (CFA4-CONTROL-SURFACE-GESTURE-001 MG7
//! E5): left-handed mode and middle-button emulation as the desktop configured them.
//!
//! Plan: `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md` chapter 4 (c), 9.6
//! (decisions D11, 6/14, 6/15, 6/23). Only reading; the engine decides what the values mean
//! (manual setting, then the Learn calibration, then these).
//!
//! - **KDE** ([`kcminputrc_path`], [`kcminputrc_system_paths`], [`parse_kconfig`], [`merge_kconfig`],
//!   [`kde_lookup`]): `kcminputrc`, group `[Libinput][<vendor dec>][<product dec>][<name>]`, keys
//!   `LeftHanded` and `MiddleButtonEmulation`. A key missing there comes from
//!   `[Libinput][Defaults][Pointer]` (or `[Libinput][Defaults]` when it has no `Pointer` group), as
//!   KWin's `Connection::applyDeviceConfig` and `Device::defaultValue` do (kwin v6.6.7
//!   `connection.cpp` 701–716, `device.h` 361–367), then libinput's default: not left-handed
//!   (`evdev_left_handed_get_default`, libinput `src/evdev.c` 732), and middle emulation off when
//!   the node has `BTN_MIDDLE` (`evdev-fallback.c` 1884–1899). The user file follows 6/23
//!   ([`kcminputrc_path`]). Under it, KConfig also cascades `$XDG_CONFIG_DIRS/kcminputrc` (default
//!   `/etc/xdg`; in Flatpak `$HOST_XDG_CONFIG_DIRS` when set, else `$XDG_CONFIG_DIRS`, else
//!   `/etc/xdg` if that file is already visible — no new Flatpak permission). The user file wins
//!   per key, except a lower-layer `[$i]` (group, key, or file-level empty header) which KConfig
//!   treats as immutable (`kconfigini.cpp` 132–162, 198–205; `kconfigdata.cpp` 96–114;
//!   `kconfig.cpp` 987–1021, 1058–1082; KDE/kconfig `7667f34a`). Group names, keys and values use
//!   KConfig's escapes (`\\`, `\s`, `\t`, `\n`, `\r`, `\xNN`, and the `\\;` / `\\,`
//!   keep-as-is forms) as `printableToString` / `charFromHex` do (`kconfigini.cpp` 718–809). A
//!   missing, unreadable, too large or binary file is skipped ("unknown" when no layer remains).
//! - **GNOME** ([`GnomeProbe`], best effort, 6/15): `/usr/bin/gsettings get
//!   org.gnome.desktop.peripherals.mouse left-handed` outside Flatpak only, in a background
//!   thread with a time limit, at most every [`GNOME_REFRESH`]; in Flatpak "unknown" (no dconf
//!   permission, 6/23).
//! - [`middle_forced`]: the sysfs level of V-14 (6/14 level 1): a node with `BTN_LEFT` and
//!   `BTN_RIGHT` but no `BTN_MIDDLE` has libinput's middle emulation on, and it cannot be
//!   switched off. A set `BTN_MIDDLE` bit says nothing (libinput: set on mice even without the
//!   button).

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cfa4_surface_model::DeviceId;

use crate::pointer_scan::PointerNode;

/// The largest `kcminputrc` read (a real one is a few KiB).
pub const KCMINPUTRC_MAX_BYTES: u64 = 256 * 1024;
/// Entries kept from one file (R2.4).
const MAX_ENTRIES: usize = 16_384;
/// The GNOME tool (plan 4, 6/15).
pub const GSETTINGS: &str = "/usr/bin/gsettings";
/// How often `gsettings` is asked again while evdev devices are scanned.
pub const GNOME_REFRESH: Duration = Duration::from_secs(10);
/// How long one `gsettings` run may take.
pub const GNOME_TIMEOUT: Duration = Duration::from_secs(2);

const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;

/// The desktop the session runs, from `XDG_CURRENT_DESKTOP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Kde,
    Gnome,
    Other,
}

/// `XDG_CURRENT_DESKTOP` is a `:`-separated list; the first entry CFA4 knows decides.
pub fn desktop_from(xdg_current_desktop: Option<&str>) -> Desktop {
    for entry in xdg_current_desktop.unwrap_or("").split(':') {
        let entry = entry.trim();
        if entry.eq_ignore_ascii_case("KDE") {
            return Desktop::Kde;
        }
        if entry.eq_ignore_ascii_case("GNOME") || entry.to_ascii_uppercase().starts_with("GNOME-") {
            return Desktop::Gnome;
        }
    }
    Desktop::Other
}

/// The host's user-level `kcminputrc` (plan 9.6, decision 6/23): in Flatpak `$HOST_XDG_CONFIG_HOME`
/// when set, outside it `$XDG_CONFIG_HOME`, else `$HOME/.config`. Only absolute values count (the
/// XDG base directory rule); `None` without a usable `HOME`.
pub fn kcminputrc_path(in_flatpak: bool, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let absolute = |name: &str| env(name).filter(|v| v.starts_with('/')).map(PathBuf::from);
    let base = if in_flatpak { absolute("HOST_XDG_CONFIG_HOME") } else { absolute("XDG_CONFIG_HOME") };
    base.or_else(|| absolute("HOME").map(|home| home.join(".config"))).map(|dir| dir.join("kcminputrc"))
}

/// System-level `kcminputrc` paths in XDG preference order (first is higher priority), as
/// `QStandardPaths::locateAll(GenericConfigLocation, "kcminputrc")` lists them after the user file
/// (`kconfig.cpp` 996–1004). `$XDG_CONFIG_DIRS` is a colon-separated list of absolute directories;
/// when unset the default is `/etc/xdg`. In Flatpak `$HOST_XDG_CONFIG_DIRS` is preferred when set
/// (same pattern as 6/23's `HOST_XDG_CONFIG_HOME`); otherwise the sandbox's `$XDG_CONFIG_DIRS`, then
/// `/etc/xdg`. A path is only *used* when the file is readable — no new Flatpak permission is
/// requested. Duplicates are dropped, first occurrence kept.
pub fn kcminputrc_system_paths(in_flatpak: bool, env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let raw = if in_flatpak { env("HOST_XDG_CONFIG_DIRS").or_else(|| env("XDG_CONFIG_DIRS")) } else { env("XDG_CONFIG_DIRS") };
    let list = raw.unwrap_or_else(|| "/etc/xdg".into());
    let mut out = Vec::new();
    for dir in list.split(':') {
        if !dir.starts_with('/') {
            continue;
        }
        let path = PathBuf::from(dir).join("kcminputrc");
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// Absolute `kcminputrc` layers, lowest priority first (system dirs reversed, then the 6/23 user
/// file), ready for [`merge_kconfig`]. The user path is last even when it also appears in the
/// system list.
pub fn kcminputrc_layers(in_flatpak: bool, env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = kcminputrc_system_paths(in_flatpak, env).into_iter().rev().collect();
    if let Some(user) = kcminputrc_path(in_flatpak, env) {
        paths.retain(|p| p != &user);
        paths.push(user);
    }
    paths
}

/// One KConfig entry and whether a `[$i]` flag made it immutable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct KEntry {
    value: String,
    immutable: bool,
}

/// Entries of one group path, and whether `[Group][$i]` made the group immutable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct KGroup {
    entries: BTreeMap<String, KEntry>,
    immutable: bool,
}

/// A KConfig file: entries by group path (`["Libinput", "1133", "49271", "name"]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KConfig {
    groups: BTreeMap<Vec<String>, KGroup>,
    /// Set when the file contains a `[$i]` header with no group name (`kconfigini.cpp` 132–138,
    /// 295): later, higher-priority files must not be applied (`kconfig.cpp` 1017–1020, 1060–1062).
    file_immutable: bool,
}

impl KConfig {
    pub fn get(&self, group: &[&str], key: &str) -> Option<&str> {
        let path: Vec<String> = group.iter().map(|s| (*s).to_string()).collect();
        self.groups.get(&path).and_then(|g| g.entries.get(key)).map(|e| e.value.as_str())
    }

    /// KConfig's `hasGroup`: the group or one of its subgroups has an entry.
    pub fn has_group(&self, group: &[&str]) -> bool {
        self.groups.keys().any(|path| path.len() >= group.len() && path.iter().zip(group).all(|(a, b)| a == b))
    }
}

/// Overlays `higher` onto `lower` the way `KEntryMap::setEntry` does when KConfig reads the next
/// file (`kconfigdata.cpp` 96–114): an already immutable key or group is left unchanged; a
/// `[$i]` group or file in `higher` then locks the result against any file after this one.
pub fn merge_kconfig(mut lower: KConfig, higher: KConfig) -> KConfig {
    if lower.file_immutable {
        return lower;
    }
    for (path, group) in higher.groups {
        let dest = lower.groups.entry(path).or_default();
        if dest.immutable {
            continue;
        }
        for (key, entry) in group.entries {
            match dest.entries.get(&key) {
                Some(prev) if prev.immutable => {}
                _ => {
                    dest.entries.insert(key, entry);
                }
            }
        }
        if group.immutable {
            dest.immutable = true;
        }
    }
    lower.file_immutable = higher.file_immutable;
    lower
}

/// Reads the layers in order (lowest priority first) and merges them. Missing, unreadable, too
/// large or binary files are skipped. `None` when no layer could be read. A file-level `[$i]`
/// stops later (higher-priority) files, as `parseSystemConfigFiles` / `parseUserConfigFiles` do.
pub fn read_kconfig_layers(paths_low_to_high: &[PathBuf]) -> Option<KConfig> {
    let mut acc: Option<KConfig> = None;
    for path in paths_low_to_high {
        let Some(next) = read_kconfig(path) else { continue };
        acc = Some(match acc.take() {
            None => next,
            Some(lower) => merge_kconfig(lower, next),
        });
        if acc.as_ref().is_some_and(|cfg| cfg.file_immutable) {
            break;
        }
    }
    acc
}

/// KConfig's `printableToString` / `charFromHex` (`kconfigini.cpp` 718–809, KDE/kconfig `7667f34a`).
/// Works on bytes, then interprets the result as UTF-8 (KConfig uses `QString::fromUtf8` for group
/// names). Known escapes: `\\`, `\s`, `\t`, `\n`, `\r`, `\xNN` (any byte, invalid hex → `x`,
/// a truncated `\x` → `x`). `\\;` and `\\,` are kept as-is (the `.desktop` forms at 779–790).
/// An unknown escape keeps the backslash and the following byte, and the rest of the string is
/// still decoded (KConfig warns and, for values, increments an error count but still stores the
/// line; we do not abort the file).
fn unescape(text: &str) -> String {
    let src = text.as_bytes();
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        if src[i] != b'\\' {
            out.push(src[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= src.len() {
            out.push(b'\\');
            break;
        }
        match src[i] {
            b's' => out.push(b' '),
            b't' => out.push(b'\t'),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b'\\' => out.push(b'\\'),
            b';' => {
                out.push(b'\\');
                out.push(b';');
            }
            b',' => {
                out.push(b'\\');
                out.push(b',');
            }
            b'x' => {
                if i + 2 < src.len() {
                    let hex = [src[i + 1], src[i + 2]];
                    i += 2;
                    match u8::from_str_radix(std::str::from_utf8(&hex).unwrap_or(""), 16) {
                        Ok(b) => out.push(b),
                        Err(_) => out.push(b'x'),
                    }
                } else {
                    out.push(b'x');
                    break;
                }
            }
            other => {
                out.push(b'\\');
                out.push(other);
            }
        }
        i += 1;
    }
    match String::from_utf8(out) {
        Ok(s) => s,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    }
}

/// A well-formed `[A][B]` header. A trailing `[$i]` (exactly `$i`, last bracket, as
/// `kconfigini.cpp` 132–140) is a flag, not a path component: with no group name it marks the
/// whole file immutable, otherwise the group.
struct Header {
    path: Vec<String>,
    group_immutable: bool,
    file_immutable: bool,
}

/// `[A][B][C]` → `["A", "B", "C"]`. `None` when the header is not well formed.
fn parse_header(line: &str) -> Option<Header> {
    let mut rest = line;
    let mut path = Vec::new();
    let mut group_immutable = false;
    let mut file_immutable = false;
    while !rest.is_empty() {
        let inner = rest.strip_prefix('[')?;
        let end = inner.find(']')?;
        let part = inner.get(..end)?;
        let after = inner.get(end + 1..)?.trim_end();
        let last = after.is_empty();
        if last && part == "$i" {
            if path.is_empty() {
                file_immutable = true;
            } else {
                group_immutable = true;
            }
        } else {
            path.push(unescape(part));
        }
        rest = after;
    }
    if path.is_empty() && !file_immutable {
        return None;
    }
    Some(Header { path, group_immutable, file_immutable })
}

/// Parses KConfig text like KConfig does for these files: `#` comments, `[A][B]` group
/// headers, `key=value` entries. Badly formed lines are skipped (KConfig warns and goes on);
/// after a bad header the entries are skipped until the next good one. Localised (`key[de]`)
/// and deleted (`key[$d]`) entries are skipped; a `[$i]` flag is kept as immutable (`kconfigini.cpp`
/// 198–205). Keys and values are unescaped (`printableToString`, 218, 242, 268).
pub fn parse_kconfig(text: &str) -> KConfig {
    let mut cfg = KConfig::default();
    let mut group: Option<Vec<String>> = Some(Vec::new());
    let mut group_immutable = false;
    let mut count = 0usize;
    for raw in text.lines() {
        let line = raw.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            match parse_header(line.trim_end()) {
                Some(header) => {
                    if header.file_immutable && header.path.is_empty() {
                        cfg.file_immutable = true;
                        group_immutable = true;
                        // a bare `[$i]` does not change the current group (KConfig would set
                        // fileOptionImmutable and leave currentGroup as the empty-name buffer).
                        continue;
                    }
                    if header.file_immutable {
                        cfg.file_immutable = true;
                    }
                    // Keys after `[Group][$i]` get EntryImmutable immediately (`kconfigini.cpp`
                    // 113, 138–139, 186–187). The group marker is still applied so a later file
                    // cannot add keys either (`immutableGroups`, 158–162, 290–293).
                    group_immutable = cfg.file_immutable || header.group_immutable;
                    if header.group_immutable {
                        cfg.groups.entry(header.path.clone()).or_default().immutable = true;
                    }
                    group = Some(header.path);
                }
                None => group = None,
            }
            continue;
        }
        let (Some(path), Some((key, value))) = (group.as_ref(), line.split_once('=')) else { continue };
        let key = key.trim_end();
        let (name, flags) = match key.find('[') {
            Some(i) => (key.get(..i).unwrap_or(""), key.get(i..).unwrap_or("")),
            None => (key, ""),
        };
        let flag_parts: Vec<&str> = flags.split('[').filter_map(|f| f.strip_suffix(']')).collect();
        let skip = flag_parts.iter().any(|f| !f.starts_with('$') || f.contains('d'));
        if name.is_empty() || skip || count >= MAX_ENTRIES {
            continue;
        }
        let immutable = group_immutable || flag_parts.iter().any(|f| f.starts_with('$') && f.contains('i'));
        count += 1;
        let dest = cfg.groups.entry(path.clone()).or_default();
        dest.entries.insert(unescape(name), KEntry { value: unescape(value.trim()), immutable });
    }
    if cfg.file_immutable {
        for group in cfg.groups.values_mut() {
            group.immutable = true;
            for entry in group.entries.values_mut() {
                entry.immutable = true;
            }
        }
    }
    cfg
}

/// KConfig's bool words; anything else is "not set" (the next level decides).
pub fn kconfig_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "on" | "yes" | "1" => Some(true),
        "false" | "off" | "no" | "0" => Some(false),
        _ => None,
    }
}

/// Where a desktop value came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    Unknown,
    /// The device's own `kcminputrc` group.
    KdeDevice,
    /// `[Libinput][Defaults]` (`[Pointer]`).
    KdeDefaults,
    /// `kcminputrc` read, the key set nowhere: libinput's default.
    LibinputDefault,
    /// `gsettings` (global, not per device).
    Gnome,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Unknown => "unknown",
            Origin::KdeDevice => "kde-device",
            Origin::KdeDefaults => "kde-defaults",
            Origin::LibinputDefault => "libinput-default",
            Origin::Gnome => "gnome",
        }
    }
}

/// One desktop value and its origin; `value: None` is "unknown".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DesktopSetting {
    pub value: Option<bool>,
    pub origin: Origin,
}

/// The desktop's settings for one pointer device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DesktopPointer {
    /// The system swaps the left and right button (libinput left-handed).
    pub left_handed: DesktopSetting,
    pub middle_emulation: DesktopSetting,
}

/// The KWin lookup of one device (see the module comment). `has_middle`: the node reports
/// `BTN_MIDDLE` (without it the emulation is on whatever the file says, [`middle_forced`]).
pub fn kde_lookup(cfg: &KConfig, vendor: u16, product: u16, name: &str, has_middle: bool) -> DesktopPointer {
    let (vendor, product) = (vendor.to_string(), product.to_string());
    let device = ["Libinput", vendor.as_str(), product.as_str(), name];
    let pointer = ["Libinput", "Defaults", "Pointer"];
    let defaults: &[&str] = if cfg.has_group(&pointer) { &pointer } else { &["Libinput", "Defaults"] };
    let lookup = |key: &str, default: bool| {
        if let Some(v) = cfg.get(&device, key).and_then(kconfig_bool) {
            DesktopSetting { value: Some(v), origin: Origin::KdeDevice }
        } else if let Some(v) = cfg.get(defaults, key).and_then(kconfig_bool) {
            DesktopSetting { value: Some(v), origin: Origin::KdeDefaults }
        } else {
            DesktopSetting { value: Some(default), origin: Origin::LibinputDefault }
        }
    };
    DesktopPointer { left_handed: lookup("LeftHanded", false), middle_emulation: lookup("MiddleButtonEmulation", !has_middle) }
}

/// Reads a KConfig file: `None` when it is missing, unreadable, larger than
/// [`KCMINPUTRC_MAX_BYTES`], not UTF-8 or binary (a NUL byte).
pub fn read_kconfig(path: &Path) -> Option<KConfig> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(KCMINPUTRC_MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > KCMINPUTRC_MAX_BYTES || bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok().map(|text| parse_kconfig(&text))
}

/// The V-14 sysfs level (6/14 level 1): left and right but no middle button → libinput's middle
/// emulation is on and cannot be switched off.
pub fn middle_forced(buttons: &[u16]) -> bool {
    buttons.contains(&BTN_LEFT) && buttons.contains(&BTN_RIGHT) && !buttons.contains(&BTN_MIDDLE)
}

/// `gsettings get` output: `true` or `false`.
pub fn parse_gsettings_bool(out: &str) -> Option<bool> {
    match out.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// The GNOME `left-handed` key, asked in a background thread so the surface loop never waits.
pub struct GnomeProbe {
    program: PathBuf,
    timeout: Duration,
    refresh: Duration,
    last: Option<(Instant, Option<bool>)>,
    running: Option<mpsc::Receiver<Option<bool>>>,
}

impl GnomeProbe {
    pub fn new(program: PathBuf, timeout: Duration, refresh: Duration) -> Self {
        GnomeProbe { program, timeout, refresh, last: None, running: None }
    }

    /// The last answer (`None` until one came, or when it was unusable); starts a new run when
    /// the last one is older than the refresh time.
    pub fn poll(&mut self, now: Instant) -> Option<bool> {
        if let Some(rx) = &self.running {
            match rx.try_recv() {
                Ok(value) => {
                    self.last = Some((now, value));
                    self.running = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.last = Some((now, None));
                    self.running = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let stale = self.last.is_none_or(|(at, _)| now.saturating_duration_since(at) >= self.refresh);
        if stale && self.running.is_none() {
            let (tx, rx) = mpsc::channel();
            let (program, timeout) = (self.program.clone(), self.timeout);
            let started = std::thread::Builder::new().name("cfa4-gsettings".into()).spawn(move || {
                let value = std::panic::catch_unwind(|| run_gsettings(&program, timeout)).unwrap_or(None);
                let _ = tx.send(value);
            });
            match started {
                Ok(_) => self.running = Some(rx),
                Err(_) => self.last = Some((now, None)),
            }
        }
        self.last.and_then(|(_, value)| value)
    }
}

fn run_gsettings(program: &Path, timeout: Duration) -> Option<bool> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(program)
        .args(["get", "org.gnome.desktop.peripherals.mouse", "left-handed"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    let mut out = String::new();
    child.stdout.take()?.take(64).read_to_string(&mut out).ok()?;
    parse_gsettings_bool(&out)
}

/// What [`DesktopReader::read_all`] gives for one node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeDesktop {
    pub device: DeviceId,
    pub settings: DesktopPointer,
    /// [`middle_forced`] of the node's buttons.
    pub middle_forced: bool,
}

/// Reads the desktop settings of the scanned nodes (the KConfig layers once per call).
pub struct DesktopReader {
    desktop: Desktop,
    in_flatpak: bool,
    /// The 6/23 user file (highest priority).
    kcminputrc: Option<PathBuf>,
    /// `$XDG_CONFIG_DIRS` files in preference order (first is higher priority).
    kcminputrc_system: Vec<PathBuf>,
    gnome: GnomeProbe,
}

impl DesktopReader {
    pub fn new(desktop: Desktop, in_flatpak: bool, kcminputrc: Option<PathBuf>, gnome: GnomeProbe) -> Self {
        DesktopReader { desktop, in_flatpak, kcminputrc, kcminputrc_system: Vec::new(), gnome }
    }

    /// System-level `kcminputrc` paths in preference order (first is higher priority). Additive;
    /// the existing constructor still reads only the user file, so earlier tests stay as they are.
    pub fn with_system_paths(mut self, paths: Vec<PathBuf>) -> Self {
        self.kcminputrc_system = paths;
        self
    }

    /// From this process's environment; Flatpak when `root/.flatpak-info` exists (as
    /// `pointer_reader::global_access`).
    pub fn from_env(root: &Path) -> Self {
        let in_flatpak = root.join(".flatpak-info").exists();
        let env = |name: &str| std::env::var(name).ok();
        let desktop = desktop_from(env("XDG_CURRENT_DESKTOP").as_deref());
        DesktopReader::new(desktop, in_flatpak, kcminputrc_path(in_flatpak, &env), GnomeProbe::new(PathBuf::from(GSETTINGS), GNOME_TIMEOUT, GNOME_REFRESH))
            .with_system_paths(kcminputrc_system_paths(in_flatpak, &env))
    }

    pub fn desktop(&self) -> Desktop {
        self.desktop
    }

    pub fn read_all(&mut self, nodes: &[PointerNode], now: Instant) -> Vec<NodeDesktop> {
        let kde = match self.desktop {
            Desktop::Kde => {
                let mut paths: Vec<PathBuf> = self.kcminputrc_system.iter().rev().cloned().collect();
                if let Some(user) = &self.kcminputrc {
                    paths.retain(|p| p != user);
                    paths.push(user.clone());
                }
                read_kconfig_layers(&paths)
            }
            _ => None,
        };
        let gnome = match self.desktop {
            Desktop::Gnome if !self.in_flatpak => DesktopSetting { value: self.gnome.poll(now), origin: Origin::Gnome },
            _ => DesktopSetting::default(),
        };
        nodes
            .iter()
            .map(|node| {
                let has_middle = node.buttons.contains(&BTN_MIDDLE);
                let settings = match (&kde, self.desktop) {
                    (Some(cfg), _) => kde_lookup(cfg, node.key.vendor, node.key.product, &node.name, has_middle),
                    (None, Desktop::Gnome) => DesktopPointer { left_handed: gnome, middle_emulation: DesktopSetting::default() },
                    _ => DesktopPointer::default(),
                };
                // an unanswered GNOME probe is "unknown", not "gnome"
                let settings = DesktopPointer {
                    left_handed: if settings.left_handed.value.is_some() { settings.left_handed } else { DesktopSetting::default() },
                    ..settings
                };
                NodeDesktop { device: node.device.clone(), settings, middle_forced: middle_forced(&node.buttons) }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_string())
    }

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-pointer-desktop-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(std::fs::create_dir_all(&d).is_ok());
        d
    }

    /// Plan 9.6 tests (E5): the three paths of 6/23.
    #[test]
    fn kcminputrc_path_follows_decision_6_23() {
        let flatpak = env_of(&[("HOST_XDG_CONFIG_HOME", "/home/u/.cfg"), ("XDG_CONFIG_HOME", "/home/u/.var/app/x/config"), ("HOME", "/home/u")]);
        assert_eq!(kcminputrc_path(true, &flatpak), Some(PathBuf::from("/home/u/.cfg/kcminputrc")), "Flatpak: the host's dir");
        let flatpak_unset = env_of(&[("XDG_CONFIG_HOME", "/home/u/.var/app/x/config"), ("HOME", "/home/u")]);
        assert_eq!(kcminputrc_path(true, &flatpak_unset), Some(PathBuf::from("/home/u/.config/kcminputrc")), "never the sandbox's own XDG_CONFIG_HOME");
        let host = env_of(&[("XDG_CONFIG_HOME", "/home/u/.xdg"), ("HOST_XDG_CONFIG_HOME", "/elsewhere"), ("HOME", "/home/u")]);
        assert_eq!(kcminputrc_path(false, &host), Some(PathBuf::from("/home/u/.xdg/kcminputrc")), "outside Flatpak: XDG_CONFIG_HOME");
        let plain = env_of(&[("XDG_CONFIG_HOME", "relative/dir"), ("HOME", "/home/u")]);
        assert_eq!(kcminputrc_path(false, &plain), Some(PathBuf::from("/home/u/.config/kcminputrc")), "a relative value is ignored");
        assert_eq!(kcminputrc_path(false, &env_of(&[])), None, "no HOME: nothing to read");
    }

    #[test]
    fn kcminputrc_system_paths_follow_xdg_config_dirs() {
        let host = env_of(&[("XDG_CONFIG_DIRS", "/etc/xdg:/usr/share/xdg"), ("XDG_CONFIG_HOME", "/home/u/.xdg"), ("HOME", "/home/u")]);
        assert_eq!(kcminputrc_system_paths(false, &host), vec![PathBuf::from("/etc/xdg/kcminputrc"), PathBuf::from("/usr/share/xdg/kcminputrc")]);
        assert_eq!(
            kcminputrc_layers(false, &host),
            vec![PathBuf::from("/usr/share/xdg/kcminputrc"), PathBuf::from("/etc/xdg/kcminputrc"), PathBuf::from("/home/u/.xdg/kcminputrc")],
            "lowest system dir first, user last"
        );
        let unset = env_of(&[("HOME", "/home/u")]);
        assert_eq!(kcminputrc_system_paths(false, &unset), vec![PathBuf::from("/etc/xdg/kcminputrc")], "default /etc/xdg");
        let relative = env_of(&[("XDG_CONFIG_DIRS", "relative:/etc/xdg:relative")]);
        assert_eq!(kcminputrc_system_paths(false, &relative), vec![PathBuf::from("/etc/xdg/kcminputrc")], "relative entries dropped");
        let flatpak_host = env_of(&[("HOST_XDG_CONFIG_DIRS", "/host/etc/xdg:/host/opt/xdg"), ("XDG_CONFIG_DIRS", "/sandbox/etc/xdg"), ("HOME", "/home/u")]);
        assert_eq!(
            kcminputrc_system_paths(true, &flatpak_host),
            vec![PathBuf::from("/host/etc/xdg/kcminputrc"), PathBuf::from("/host/opt/xdg/kcminputrc")],
            "Flatpak: HOST_XDG_CONFIG_DIRS wins"
        );
        let flatpak_sandbox = env_of(&[("XDG_CONFIG_DIRS", "/sandbox/etc/xdg"), ("HOME", "/home/u")]);
        assert_eq!(kcminputrc_system_paths(true, &flatpak_sandbox), vec![PathBuf::from("/sandbox/etc/xdg/kcminputrc")]);
        let flatpak_default = env_of(&[("HOME", "/home/u")]);
        assert_eq!(
            kcminputrc_system_paths(true, &flatpak_default),
            vec![PathBuf::from("/etc/xdg/kcminputrc")],
            "Flatpak with no DIRS set: /etc/xdg only if later visible"
        );
    }

    #[test]
    fn the_desktop_comes_from_xdg_current_desktop() {
        assert_eq!(desktop_from(Some("KDE")), Desktop::Kde);
        assert_eq!(desktop_from(Some("ubuntu:GNOME")), Desktop::Gnome);
        assert_eq!(desktop_from(Some("GNOME-Classic:GNOME")), Desktop::Gnome);
        assert_eq!(desktop_from(Some("X-Cinnamon")), Desktop::Other);
        assert_eq!(desktop_from(None), Desktop::Other);
    }

    const RC: &str = "\
# comment
[Libinput][Defaults][Pointer]
MiddleButtonEmulation=true

[Libinput][1133][49271][Logitech G502 HERO Gaming Mouse]
LeftHanded=true
PointerAcceleration=0.000

[Libinput][5426][143][Razer Naga\\x5dPro]
LeftHanded=false
MiddleButtonEmulation[$i]=false
LeftHanded[de]=true
";

    /// Plan 4 (c): the device group, then `[Libinput][Defaults][Pointer]`, then libinput's default.
    #[test]
    fn kde_lookup_reads_the_device_group_then_the_defaults() {
        let cfg = parse_kconfig(RC);
        let g502 = kde_lookup(&cfg, 0x046d, 0xc077, "Logitech G502 HERO Gaming Mouse", true);
        assert_eq!(g502.left_handed, DesktopSetting { value: Some(true), origin: Origin::KdeDevice }, "vendor and product in decimal");
        assert_eq!(g502.middle_emulation, DesktopSetting { value: Some(true), origin: Origin::KdeDefaults });
        let naga = kde_lookup(&cfg, 0x1532, 0x008f, "Razer Naga]Pro", true);
        assert_eq!(naga.left_handed, DesktopSetting { value: Some(false), origin: Origin::KdeDevice }, "a localised entry is skipped; \\x5d is ]");
        assert_eq!(naga.middle_emulation, DesktopSetting { value: Some(false), origin: Origin::KdeDevice }, "[$i] is a flag");
        let other = kde_lookup(&parse_kconfig("[Libinput][Defaults]\nLeftHanded=yes\n"), 1, 2, "x", true);
        assert_eq!(other.left_handed, DesktopSetting { value: Some(true), origin: Origin::KdeDefaults }, "no Pointer group: Defaults");
        let empty = kde_lookup(&parse_kconfig(""), 1, 2, "x", false);
        assert_eq!(empty.left_handed, DesktopSetting { value: Some(false), origin: Origin::LibinputDefault });
        assert_eq!(empty.middle_emulation.value, Some(true), "no BTN_MIDDLE: libinput emulates");
    }

    /// KConfig `printableToString` / `charFromHex` (`kconfigini.cpp` 718–809): group names, keys
    /// and values all go through the same decoder, so a device name with `]` or a space matches.
    #[test]
    fn kconfig_escapes_in_group_names_keys_and_values() {
        assert_eq!(unescape(r"Razer Naga\x5dPro"), "Razer Naga]Pro");
        assert_eq!(unescape(r"Foo\sBar"), "Foo Bar");
        assert_eq!(unescape(r"a\tb\nc\rd\\e"), "a\tb\nc\rd\\e");
        assert_eq!(unescape(r"keep\;and\,please"), r"keep\;and\,please");
        assert_eq!(unescape(r"\x"), "x", "truncated \\x becomes x");
        assert_eq!(unescape(r"\xZZ"), "x", "invalid hex becomes x");
        assert_eq!(unescape("end\\"), "end\\");
        // \xC3\xA9 is UTF-8 é; a lone non-UTF-8 byte is replaced (fromUtf8).
        assert_eq!(unescape(r"caf\xC3\xA9"), "café");
        let cfg = parse_kconfig("[Libinput][1][2][Foo\\sBar]\nLeft\\x48anded=true\nMiddleButtonEmulation=off\\n\n");
        assert_eq!(cfg.get(&["Libinput", "1", "2", "Foo Bar"], "LeftHanded"), Some("true"), "key \\x48 is H; group \\s is a space");
        assert_eq!(cfg.get(&["Libinput", "1", "2", "Foo Bar"], "MiddleButtonEmulation"), Some("off\n"));
        assert_eq!(kde_lookup(&cfg, 1, 2, "Foo Bar", true).left_handed, DesktopSetting { value: Some(true), origin: Origin::KdeDevice });
    }

    /// KConfig cascade (`kconfig.cpp` 987–1021, 1058–1082; `kconfigdata.cpp` 96–114): the user
    /// file wins per key; a lower-layer `[$i]` (key, group, or file) is not overridden.
    #[test]
    fn kcminputrc_layers_give_the_user_file_precedence_except_immutable() {
        let d = dir("layers");
        let sys_lo = d.join("lo");
        let sys_hi = d.join("hi");
        let user = d.join("user");
        assert!(std::fs::create_dir_all(&sys_lo).is_ok() && std::fs::create_dir_all(&sys_hi).is_ok() && std::fs::create_dir_all(&user).is_ok());
        // lowest: Defaults and a locked key / locked group / ordinary device
        assert!(
            std::fs::write(
                sys_lo.join("kcminputrc"),
                "[Libinput][Defaults][Pointer]
LeftHanded=true
MiddleButtonEmulation=true

[Libinput][1][2][LockedKey]
LeftHanded[$i]=true

[Libinput][1][2][LockedGroup][$i]
LeftHanded=true

[Libinput][1][2][Ordinary]
LeftHanded=true
MiddleButtonEmulation=true
",
            )
            .is_ok()
        );
        // mid-priority system dir: would change Ordinary's middle emulation and Defaults
        assert!(
            std::fs::write(
                sys_hi.join("kcminputrc"),
                "[Libinput][Defaults][Pointer]
LeftHanded=false

[Libinput][1][2][Ordinary]
MiddleButtonEmulation=false
",
            )
            .is_ok()
        );
        // user: wins on Ordinary.LeftHanded; must not win on LockedKey / LockedGroup
        assert!(
            std::fs::write(
                user.join("kcminputrc"),
                "[Libinput][1][2][Ordinary]
LeftHanded=false

[Libinput][1][2][LockedKey]
LeftHanded=false

[Libinput][1][2][LockedGroup]
LeftHanded=false
MiddleButtonEmulation=false
",
            )
            .is_ok()
        );
        let cfg = read_kconfig_layers(&[sys_lo.join("kcminputrc"), sys_hi.join("kcminputrc"), user.join("kcminputrc")]).expect("layers");
        let ordinary = kde_lookup(&cfg, 1, 2, "Ordinary", true);
        assert_eq!(ordinary.left_handed, DesktopSetting { value: Some(false), origin: Origin::KdeDevice }, "user wins per key");
        assert_eq!(ordinary.middle_emulation, DesktopSetting { value: Some(false), origin: Origin::KdeDevice }, "higher system dir wins over lower");
        let locked_key = kde_lookup(&cfg, 1, 2, "LockedKey", true);
        assert_eq!(locked_key.left_handed, DesktopSetting { value: Some(true), origin: Origin::KdeDevice }, "[$i] key is not overridden");
        let locked_group = kde_lookup(&cfg, 1, 2, "LockedGroup", true);
        assert_eq!(locked_group.left_handed, DesktopSetting { value: Some(true), origin: Origin::KdeDevice }, "[$i] group is not overridden");
        assert_eq!(
            locked_group.middle_emulation,
            DesktopSetting { value: Some(true), origin: Origin::KdeDefaults },
            "no new key in an immutable group; Defaults from higher system"
        );
        // missing user file: the system layers still apply
        let sys_only = read_kconfig_layers(&[sys_lo.join("kcminputrc"), sys_hi.join("kcminputrc"), user.join("missing")]).expect("system only");
        assert_eq!(kde_lookup(&sys_only, 1, 2, "Ordinary", true).left_handed.value, Some(true));
        // file-level [$i] on the lowest layer: later files must not apply (`kconfig.cpp` 1018–1020)
        assert!(std::fs::write(sys_lo.join("file-i"), "[$i]\n[Libinput][1][2][Ordinary]\nLeftHanded=true\n").is_ok());
        let locked_file = read_kconfig_layers(&[sys_lo.join("file-i"), sys_hi.join("kcminputrc"), user.join("kcminputrc")]).expect("file [$i]");
        assert_eq!(kde_lookup(&locked_file, 1, 2, "Ordinary", true).left_handed.value, Some(true), "file-level [$i] stops later layers");
        assert_eq!(kde_lookup(&locked_file, 1, 2, "Ordinary", true).middle_emulation.origin, Origin::LibinputDefault);
        // the reader uses the same cascade
        let gnome = || GnomeProbe::new(d.join("none"), Duration::from_millis(100), GNOME_REFRESH);
        let mut reader = DesktopReader::new(Desktop::Kde, false, Some(user.join("kcminputrc")), gnome())
            .with_system_paths(vec![sys_hi.join("kcminputrc"), sys_lo.join("kcminputrc")]);
        let mut ordinary_node = node("a", "Ordinary", &[0x110, 0x111, 0x112]);
        ordinary_node.key = crate::pointer_scan::device_key(3, 1, 2, "Ordinary", &ordinary_node.phys, "");
        let got = reader.read_all(&[ordinary_node], Instant::now());
        assert_eq!(got.first().map(|n| n.settings.left_handed.value), Some(Some(false)));
        assert_eq!(got.first().map(|n| n.settings.middle_emulation.value), Some(Some(false)));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Plan 9.6 tests (E5): a badly formed file. Bad lines are skipped; after a bad header its
    /// entries are not taken; a bad bool is "not set".
    #[test]
    fn a_badly_formed_kcminputrc_is_skipped_line_by_line() {
        let text =
            "garbage line\n=novalue\n[Libinput][1][2][x\nLeftHanded=true\n[Libinput][1][2][y]\nLeftHanded=maybe\n[]\n[Libinput][1][2][z]\nLeftHanded = on \n";
        let cfg = parse_kconfig(text);
        assert_eq!(cfg.get(&["Libinput", "1", "2", "x"], "LeftHanded"), None);
        assert_eq!(kde_lookup(&cfg, 1, 2, "y", true).left_handed.origin, Origin::LibinputDefault, "maybe is not a bool");
        assert_eq!(kde_lookup(&cfg, 1, 2, "z", true).left_handed, DesktopSetting { value: Some(true), origin: Origin::KdeDevice });
        assert!(cfg.has_group(&["Libinput", "1"]));
        assert!(!cfg.has_group(&["Libinput", "9"]));
    }

    /// Plan 9.6 tests (E5): missing, binary and too large files are "unknown".
    #[test]
    fn missing_binary_or_huge_files_are_unknown() {
        let d = dir("files");
        assert_eq!(read_kconfig(&d.join("kcminputrc")), None, "missing");
        assert!(std::fs::write(d.join("bin"), b"[Libinput]\0\x01").is_ok());
        assert_eq!(read_kconfig(&d.join("bin")), None, "binary");
        assert!(std::fs::write(d.join("latin1"), b"[Libinput]\nName=\xe9\n").is_ok());
        assert_eq!(read_kconfig(&d.join("latin1")), None, "not UTF-8");
        let huge = "#".repeat(usize::try_from(KCMINPUTRC_MAX_BYTES).unwrap_or(0) + 1);
        assert!(std::fs::write(d.join("huge"), huge).is_ok());
        assert_eq!(read_kconfig(&d.join("huge")), None, "too large");
        assert!(std::fs::write(d.join("ok"), RC).is_ok());
        assert!(read_kconfig(&d.join("ok")).is_some());
        assert_eq!(read_kconfig(&d), None, "a directory");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn middle_is_forced_only_without_btn_middle() {
        assert!(middle_forced(&[0x110, 0x111]));
        assert!(!middle_forced(&[0x110, 0x111, 0x112]));
        assert!(!middle_forced(&[0x110]));
    }

    #[test]
    fn gsettings_output_is_a_bool_or_unknown() {
        assert_eq!(parse_gsettings_bool("true\n"), Some(true));
        assert_eq!(parse_gsettings_bool("false"), Some(false));
        assert_eq!(parse_gsettings_bool("No such schema"), None);
    }

    fn script(d: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = d.join(name);
        assert!(std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).is_ok());
        assert!(std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).is_ok());
        p
    }

    fn poll_until(probe: &mut GnomeProbe, want: Option<bool>) -> Option<bool> {
        let start = Instant::now();
        let mut got = probe.poll(Instant::now());
        while got != want && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
            got = probe.poll(Instant::now());
        }
        got
    }

    /// 6/15: best effort in the background; a hanging tool is killed and gives "unknown".
    #[test]
    fn the_gnome_probe_runs_in_the_background_with_a_limit() {
        let d = dir("gsettings");
        let yes = script(&d, "yes", "echo true");
        let mut probe = GnomeProbe::new(yes, Duration::from_secs(2), Duration::from_secs(60));
        assert_eq!(poll_until(&mut probe, Some(true)), Some(true));
        let hang = script(&d, "hang", "sleep 5; echo true");
        let mut slow = GnomeProbe::new(hang, Duration::from_millis(100), Duration::from_secs(60));
        let start = Instant::now();
        assert_eq!(slow.poll(Instant::now()), None, "never waits");
        assert!(start.elapsed() < Duration::from_millis(100));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(slow.poll(Instant::now()), None, "killed after the limit");
        assert!(slow.running.is_none() && slow.last.is_some());
        let mut missing = GnomeProbe::new(d.join("none"), Duration::from_secs(1), Duration::from_secs(60));
        let _ = missing.poll(Instant::now());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(missing.poll(Instant::now()), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn node(id: &str, name: &str, buttons: &[u16]) -> PointerNode {
        use crate::pointer_scan::PointerKind;
        PointerNode {
            device: DeviceId(id.into()),
            key: crate::pointer_scan::device_key(3, 0x046d, 0xc077, name, "usb-0000:00:14.0-1/input0", ""),
            node: PathBuf::from("/dev/input/event5"),
            event: "event5".into(),
            kind: PointerKind::Mouse,
            mouse_candidate: true,
            buttons: buttons.to_vec(),
            duplicate: false,
            name: name.into(),
            phys: "usb-0000:00:14.0-1/input0".into(),
            uniq: String::new(),
            version: 0x111,
        }
    }

    /// Plan 9.6 tests (E5): the reader on a fake config dir; KDE reads the file, Flatpak GNOME
    /// is "unknown", another desktop is "unknown"; the sysfs level is given in every case.
    #[test]
    fn the_reader_gives_per_node_settings() {
        let d = dir("reader");
        assert!(std::fs::write(d.join("kcminputrc"), RC).is_ok());
        let nodes = [node("a", "Logitech G502 HERO Gaming Mouse", &[0x110, 0x111, 0x112]), node("b", "Two Button", &[0x110, 0x111])];
        let gnome = || GnomeProbe::new(d.join("none"), Duration::from_millis(100), GNOME_REFRESH);
        let mut kde = DesktopReader::new(Desktop::Kde, false, Some(d.join("kcminputrc")), gnome());
        let got = kde.read_all(&nodes, Instant::now());
        assert_eq!(got.len(), 2);
        assert_eq!(got.first().map(|n| n.settings.left_handed.value), Some(Some(true)));
        assert_eq!(got.get(1).map(|n| (n.middle_forced, n.settings.left_handed.origin)), Some((true, Origin::LibinputDefault)));
        let mut kde_missing = DesktopReader::new(Desktop::Kde, true, Some(d.join("nope")), gnome());
        assert!(kde_missing.read_all(&nodes, Instant::now()).iter().all(|n| n.settings == DesktopPointer::default()));
        let mut flatpak_gnome = DesktopReader::new(Desktop::Gnome, true, None, gnome());
        assert!(flatpak_gnome.read_all(&nodes, Instant::now()).iter().all(|n| n.settings == DesktopPointer::default()));
        let mut other = DesktopReader::new(Desktop::Other, false, Some(d.join("kcminputrc")), gnome());
        let got = other.read_all(&nodes, Instant::now());
        assert!(got.iter().all(|n| n.settings == DesktopPointer::default()), "kcminputrc is read on KDE only");
        assert_eq!(got.iter().map(|n| n.middle_forced).collect::<Vec<_>>(), vec![false, true]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
