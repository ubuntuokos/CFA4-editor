//! Finding generic evdev pointer nodes in sysfs (CFA4-CONTROL-SURFACE-GESTURE-001, MG7 E2).
//!
//! The plan is `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md` 3.5 and 9.2
//! (decisions 6/4, 6/5, 6/18). Discovery reads only sysfs, which is world readable
//! (`drivers/input/input.c`, `INPUT_DEV_CAP_ATTR`, `S_IRUGO`); it **never opens a
//! `/dev/input/eventN` node** and keeps no event data (AC-16). Whether a node can be read is found
//! out when the user switches it on and the reader opens it (a later step).
//!
//! For every `/sys/class/input/eventN`, `eventN/device/` (the `inputM` device) gives `name`,
//! `phys`, `uniq`, `id/bustype|vendor|product|version`, `capabilities/ev|key|rel` and `properties`.
//! The udev database (`/run/udev/data`) is not read: its format is not a stable interface (6/4).
//!
//! - **Bitmaps** ([`parse_bitmap`]): the kernel prints the words highest first, `%lx`, separated
//!   by spaces, leading zero words left out, an empty mask as `0`. The right-most token is word 0;
//!   bit `j` of word `i` is code `i × usize::BITS + j`. A token that is not hex, or more tokens
//!   than the mask can have, makes the node "not readable": it is skipped with a note, never a
//!   panic.
//! - **Mouse candidate**: `EV_KEY` and `EV_REL`, `REL_X` and `REL_Y`, and at least one code in
//!   `0x110..=0x11f` (`BTN_MOUSE`…`BTN_JOYSTICK − 1`), a narrower mirror of udev's mouse test. A
//!   mouse that udev classes as a joystick stays a candidate.
//! - **Keyboard interface**: bits 1…31 of the key mask's word 0 all set (udev's `0xFFFFFFFE`
//!   test), or a node that is not a mouse candidate but has `EV_KEY`. Such a node is listed as
//!   [`PointerKind::KeyboardInterface`] (it needs its own permission, plan 3.2).
//! - **Buttons** (AC-13): every code set in the key mask, with no fixed count (8+ button and
//!   gamer mice, `BTN_TRIGGER_HAPPY*`).
//! - **Identity** ([`device_key`], plan 9.2): bus, vendor, product, the serial number (`uniq`) or
//!   the USB port from `phys`, the interface number from `phys`, and the role from the name's
//!   HID suffix; the event number is never part of it. Two nodes with the same id: the second one
//!   gets `#2` (R5). [`rematch_offer`] is the R3 offer for a device without a serial number in
//!   another port; nothing is taken over automatically. A `phys` that is not a USB path keeps the
//!   fallback even with a serial number (owner decision t146u, plan 9.2).
//! - **Listing**: a keyboard-like node is listed only when it is a mouse candidate itself or on the
//!   same USB device as a listed mouse (owner decision t146u, plan 3.5).

use cfa4_surface_model::{DeviceId, DeviceKey, KeyAnchor};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// `EV_KEY`, `EV_REL` (event type bits), `REL_X`, `REL_Y`.
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
/// `BTN_MOUSE` (`BTN_LEFT`) … `BTN_JOYSTICK − 1`.
const MOUSE_BUTTONS: std::ops::RangeInclusive<u16> = 0x110..=0x11f;
/// The highest key code (`KEY_MAX`).
const KEY_MAX: u16 = cfa4_surface_model::gesture::KEY_MAX;
/// Bits in one bitmap word: the reading process's `unsigned long`.
const WORD_BITS: u32 = usize::BITS;
/// Most words of the key mask: `BITS_TO_LONGS(KEY_MAX + 1)` (12 with 64-bit words).
pub const KEY_WORDS: usize = (KEY_MAX as usize + 1).div_ceil(WORD_BITS as usize);
/// Most bytes read from one sysfs attribute (they are a page at most).
const MAX_ATTR: u64 = 4096;
/// Most `eventN` entries looked at in one scan.
const MAX_NODES: usize = 1024;

/// The name suffixes the HID layer gives the input devices of one interface
/// (`drivers/hid/hid-input.c`, plan 9.2), longest first.
const ROLE_SUFFIXES: &[&str] = &[
    "Wireless Radio Control",
    "System Multi Axis",
    "Consumer Control",
    "System Control",
    "Touchscreen",
    "Touchpad",
    "Keyboard",
    "Keypad",
    "Stylus",
    "Mouse",
    "Pen",
];

/// What a listed node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    /// A mouse candidate whose key mask is not a keyboard's.
    Mouse,
    /// Reports as a keyboard: needs its own permission, plan 3.2 (decision 6/2).
    KeyboardInterface,
}

/// One evdev node discovery lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerNode {
    /// `DeviceId::evdev` of [`Self::key`], with `#2`, `#3`, … for a repeated id (R5).
    pub device: DeviceId,
    pub key: DeviceKey,
    /// `/dev/input/eventN`, built from the name; not opened here.
    pub node: PathBuf,
    /// `eventN`.
    pub event: String,
    pub kind: PointerKind,
    /// Whether the node is a mouse candidate (a keyboard interface may be one too).
    pub mouse_candidate: bool,
    /// Every key code the node reports, ascending (AC-13).
    pub buttons: Vec<u16>,
    /// A second (or later) node with the same id: listed, never switched on by itself (R5).
    pub duplicate: bool,
    pub name: String,
    pub phys: String,
    pub uniq: String,
    pub version: u16,
}

/// What [`scan`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PointerScan {
    pub nodes: Vec<PointerNode>,
    /// `eventN: why` for nodes that could not be read or parsed (not an error).
    pub skipped: Vec<String>,
}

/// A device the user set up before, for [`rematch_offer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedDevice {
    pub device: DeviceId,
    pub key: DeviceKey,
    /// Whether a node with this id is plugged in now.
    pub connected: bool,
}

/// Parses a sysfs bitmap into words, word 0 first; `None` when it is not a valid mask of at most
/// `max_words` words.
pub fn parse_bitmap(text: &str, max_words: usize) -> Option<Vec<u64>> {
    let digits = usize::try_from(WORD_BITS / 4).ok()?;
    let tokens: Vec<&str> = text.split_ascii_whitespace().collect();
    if tokens.is_empty() || tokens.len() > max_words {
        return None;
    }
    let mut words = Vec::with_capacity(tokens.len());
    for t in tokens.iter().rev() {
        if t.len() > digits || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        words.push(u64::from_str_radix(t, 16).ok()?);
    }
    Some(words)
}

/// Whether `code` is set in `words`.
pub fn has_bit(words: &[u64], code: u16) -> bool {
    let word = usize::from(code) / WORD_BITS as usize;
    let bit = u32::from(code) % WORD_BITS;
    words.get(word).is_some_and(|w| w.checked_shr(bit).is_some_and(|v| v & 1 == 1))
}

/// Every code set in `words` up to `KEY_MAX`, ascending.
pub fn codes(words: &[u64]) -> Vec<u16> {
    (0..=KEY_MAX).filter(|c| has_bit(words, *c)).collect()
}

/// The role of a node from its name: the HID suffix (`mouse`, `consumer-control`, …), or the
/// whole name without accents and punctuation, lower case, words joined by `-` (plan 9.2).
pub fn role_from_name(name: &str) -> String {
    let trimmed = name.trim();
    for suffix in ROLE_SUFFIXES {
        let hit = trimmed == *suffix || trimmed.strip_suffix(suffix).is_some_and(|rest| rest.ends_with(' '));
        if hit {
            return suffix.to_ascii_lowercase().replace(' ', "-");
        }
    }
    let mut out = String::new();
    for c in trimmed.chars().flat_map(char::to_lowercase) {
        let c = fold_accent(c);
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if c.is_whitespace() && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "device".to_string() } else { out }
}

fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// The USB port and interface number of a `phys` of the form `usb-<port>/input<N>`.
fn usb_phys(phys: &str) -> Option<(&str, u32)> {
    let rest = phys.strip_prefix("usb-")?;
    let (port, ifn) = rest.rsplit_once("/input")?;
    if port.is_empty() || ifn.is_empty() || !ifn.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((port, ifn.parse().ok()?))
}

/// The identity of a node (plan 9.2, decision 6/18). A USB node (`phys` = `usb-…/input<N>`) is
/// keyed by its serial number when it has one, else by its port; any other node falls back to
/// its `phys` with interface 0.
pub fn device_key(bus: u16, vendor: u16, product: u16, name: &str, phys: &str, uniq: &str) -> DeviceKey {
    let role = role_from_name(name);
    let (anchor, interface) = match usb_phys(phys.trim()) {
        Some((port, ifn)) => {
            let serial = uniq.trim();
            (if serial.is_empty() { KeyAnchor::Port(port.to_string()) } else { KeyAnchor::Serial(serial.to_string()) }, ifn)
        }
        None => (KeyAnchor::Phys(phys.trim().to_string()), 0),
    };
    DeviceKey { bus, vendor, product, anchor, interface, role }
}

/// R3 of plan 9.2: a new node keyed by its port, whose id no saved device has, and exactly one
/// saved device without a serial number that is not plugged in and is the same model. The GUI may
/// offer "the same device in another port? [Take over]"; nothing is taken over here.
pub fn rematch_offer(new: &PointerNode, saved: &[SavedDevice]) -> Option<DeviceId> {
    if !matches!(new.key.anchor, KeyAnchor::Port(_)) || saved.iter().any(|s| s.device == new.device) {
        return None;
    }
    let mut hits = saved.iter().filter(|s| !s.connected && matches!(s.key.anchor, KeyAnchor::Port(_)) && s.key.same_model(&new.key));
    let first = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    Some(first.device.clone())
}

/// Lists the evdev pointer nodes of this machine.
pub fn scan() -> Result<PointerScan, String> {
    scan_in(Path::new("/sys/class/input"), Path::new("/dev/input"))
}

/// [`scan`] with the sysfs class directory and the device directory given. `dev_input` only
/// names the node paths; nothing in it is opened.
pub fn scan_in(sys_class_input: &Path, dev_input: &Path) -> Result<PointerScan, String> {
    let entries = std::fs::read_dir(sys_class_input)
        .map_err(|e| format!("evdev: {} cannot be read ({e}); the pointer device list is not available", sys_class_input.display()))?;
    let mut events: Vec<(u32, String)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n = name.strip_prefix("event")?;
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some((n.parse().ok()?, name))
        })
        .collect();
    events.sort();
    events.truncate(MAX_NODES);
    let mut out = PointerScan::default();
    let mut found = Vec::new();
    for (_, event) in events {
        match read_node(&sys_class_input.join(&event).join("device"), &event, dev_input) {
            Ok(Some(node)) => found.push(node),
            Ok(None) => {}
            Err(why) => out.skipped.push(format!("{event}: {why}")),
        }
    }
    // a keyboard-like node is listed only as a mouse candidate itself or next to one on the same
    // USB device (a gamer mouse's keyboard interface), never a plain keyboard of the machine
    // (owner decision t146u, plan 3.5)
    let mice: Vec<DeviceKey> = found.iter().filter(|n| n.kind == PointerKind::Mouse).map(|n| n.key.clone()).collect();
    found.retain(|n| n.mouse_candidate || mice.iter().any(|m| same_device(m, &n.key)));
    let mut seen: Vec<(DeviceId, u32)> = Vec::new();
    for mut node in found {
        if let Some((_, count)) = seen.iter_mut().find(|(id, _)| *id == node.device) {
            *count = count.saturating_add(1);
            node.device = DeviceId(format!("{}#{count}", node.device));
            node.duplicate = true;
        } else {
            seen.push((node.device.clone(), 1));
        }
        out.nodes.push(node);
    }
    Ok(out)
}

/// The same physical USB device: same ids and the same serial number or port.
fn same_device(a: &DeviceKey, b: &DeviceKey) -> bool {
    (a.bus, a.vendor, a.product) == (b.bus, b.vendor, b.product) && a.anchor == b.anchor && !matches!(a.anchor, KeyAnchor::Phys(_))
}

/// One node: `Ok(None)` when it is neither a mouse candidate nor keyboard-like.
fn read_node(dir: &Path, event: &str, dev_input: &Path) -> Result<Option<PointerNode>, String> {
    let ev = parse_bitmap(&attr(dir, "capabilities/ev")?, 1).ok_or("capabilities/ev cannot be parsed")?;
    let key = parse_bitmap(&attr(dir, "capabilities/key")?, KEY_WORDS).ok_or("capabilities/key cannot be parsed")?;
    let rel = parse_bitmap(&attr(dir, "capabilities/rel")?, 1).ok_or("capabilities/rel cannot be parsed")?;
    parse_bitmap(&attr(dir, "properties")?, 1).ok_or("properties cannot be parsed")?;
    let has_key = has_bit(&ev, EV_KEY);
    let mouse_candidate = has_key && has_bit(&ev, EV_REL) && has_bit(&rel, REL_X) && has_bit(&rel, REL_Y) && MOUSE_BUTTONS.clone().any(|c| has_bit(&key, c));
    let keyboard_bits = key.first().is_some_and(|w| w & 0xFFFF_FFFE == 0xFFFF_FFFE);
    let kind = if mouse_candidate && !keyboard_bits {
        PointerKind::Mouse
    } else if keyboard_bits || has_key {
        PointerKind::KeyboardInterface
    } else {
        return Ok(None);
    };
    let id = |f: &str| -> Result<u16, String> {
        let text = attr(dir, f)?;
        u16::from_str_radix(text.trim(), 16).map_err(|_| format!("{f} cannot be parsed"))
    };
    let (bus, vendor, product, version) = (id("id/bustype")?, id("id/vendor")?, id("id/product")?, id("id/version")?);
    let name = attr(dir, "name").unwrap_or_default().trim().to_string();
    let phys = attr(dir, "phys").unwrap_or_default().trim().to_string();
    let uniq = attr(dir, "uniq").unwrap_or_default().trim().to_string();
    let key_id = device_key(bus, vendor, product, &name, &phys, &uniq);
    Ok(Some(PointerNode {
        device: DeviceId::evdev(&key_id),
        key: key_id,
        node: dev_input.join(event),
        event: event.to_string(),
        kind,
        mouse_candidate,
        buttons: codes(&key),
        duplicate: false,
        name,
        phys,
        uniq,
        version,
    }))
}

/// A sysfs attribute, at most [`MAX_ATTR`] bytes, as text.
fn attr(dir: &Path, name: &str) -> Result<String, String> {
    let file = File::open(dir.join(name)).map_err(|e| format!("{name} cannot be read ({e})"))?;
    let mut bytes = Vec::new();
    file.take(MAX_ATTR).read_to_end(&mut bytes).map_err(|e| format!("{name} cannot be read ({e})"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One fake `inputM` device under `class/input/eventN/device`.
    struct Fake<'a> {
        name: &'a str,
        phys: &'a str,
        uniq: &'a str,
        bus: &'a str,
        vendor: &'a str,
        product: &'a str,
        ev: &'a str,
        key: &'a str,
        rel: &'a str,
    }

    /// A gamer mouse's mouse node: SYN KEY REL MSC, X Y WHEEL, BTN_LEFT…BTN_TASK and BTN_TRIGGER_HAPPY1…4.
    const MOUSE_KEY: &str = "f 0 0 0 0 0 0 ff0000 0 0 0 0";

    fn mouse<'a>(phys: &'a str, uniq: &'a str) -> Fake<'a> {
        Fake { name: "Razer Naga Pro", phys, uniq, bus: "0003", vendor: "1532", product: "008f", ev: "17", key: MOUSE_KEY, rel: "103" }
    }

    fn keyboard_if<'a>(phys: &'a str, uniq: &'a str) -> Fake<'a> {
        Fake {
            name: "Razer Naga Pro Keyboard",
            phys,
            uniq,
            bus: "0003",
            vendor: "1532",
            product: "008f",
            ev: "120013",
            key: "1000000000007 ff9f207ac14057ff febeffdfffefffff fffffffffffffffe",
            rel: "0",
        }
    }

    fn consumer<'a>(phys: &'a str, uniq: &'a str) -> Fake<'a> {
        Fake {
            name: "Razer Naga Pro Consumer Control",
            phys,
            uniq,
            bus: "0003",
            vendor: "1532",
            product: "008f",
            ev: "1f",
            key: "3f000303ff 0 0 483ffff17aff32d bfd4444600000000 1 130c730b17c000 267bfad9415fed 9e168000004400 10000000",
            rel: "1040",
        }
    }

    fn tree(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cfa4-pointer-scan-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        dir
    }

    fn add(root: &Path, event: &str, f: &Fake<'_>) {
        let d = root.join(event).join("device");
        assert!(std::fs::create_dir_all(d.join("id")).is_ok());
        assert!(std::fs::create_dir_all(d.join("capabilities")).is_ok());
        for (file, text) in [
            ("name", f.name),
            ("phys", f.phys),
            ("uniq", f.uniq),
            ("id/bustype", f.bus),
            ("id/vendor", f.vendor),
            ("id/product", f.product),
            ("id/version", "0111"),
            ("capabilities/ev", f.ev),
            ("capabilities/key", f.key),
            ("capabilities/rel", f.rel),
            ("properties", "0"),
        ] {
            assert!(std::fs::write(d.join(file), format!("{text}\n")).is_ok());
        }
    }

    fn scan_tree(root: &Path) -> PointerScan {
        match scan_in(root, Path::new("/nonexistent/cfa4/dev/input")) {
            Ok(s) => s,
            Err(e) => panic!("{e}"),
        }
    }

    const PHYS0: &str = "usb-0000:00:14.0-2.1/input0";
    const PHYS1: &str = "usb-0000:00:14.0-2.1/input1";

    #[test]
    fn bitmaps_read_right_to_left() {
        assert_eq!(parse_bitmap("0", 1), Some(vec![0]));
        let key = parse_bitmap(MOUSE_KEY, KEY_WORDS).unwrap_or_default();
        assert_eq!(key.len(), 12);
        for c in 0x110..=0x117 {
            assert!(has_bit(&key, c), "{c:#x}");
        }
        assert!(!has_bit(&key, 0x118));
        assert!(has_bit(&key, 0x2c0) && has_bit(&key, 0x2c3) && !has_bit(&key, 0x2c4));
        assert!(!has_bit(&key, 0x5000), "past the mask is not set, not a panic");
        assert_eq!(codes(&key).len(), 12);
        assert_eq!(KEY_WORDS, 12);
    }

    #[test]
    fn bad_bitmaps_are_none() {
        for bad in ["", "   ", "xyz", "0x10", "-1", "1 2", "11111111111111111", "ff\u{0}"] {
            assert_eq!(parse_bitmap(bad, 1), None, "{bad:?}");
        }
        assert_eq!(parse_bitmap(&["1"; 13].join(" "), KEY_WORDS), None, "13 words is more than KEY_MAX allows");
        assert!(parse_bitmap(&["1"; 12].join(" "), KEY_WORDS).is_some());
    }

    #[test]
    fn roles_come_from_the_hid_suffix_or_the_cleaned_name() {
        assert_eq!(role_from_name("Logitech USB Receiver Consumer Control"), "consumer-control");
        assert_eq!(role_from_name("Razer Naga Pro Keyboard"), "keyboard");
        assert_eq!(role_from_name("Razer Naga Pro Mouse"), "mouse");
        assert_eq!(role_from_name("Mouse"), "mouse");
        assert_eq!(role_from_name("Razer Naga Pro"), "razer-naga-pro");
        assert_eq!(role_from_name("  Árvíztűrő   Egér! (2.4 GHz) "), "arvizturo-eger-24-ghz");
        assert_eq!(role_from_name("MiniMouse"), "minimouse", "a suffix needs its space");
        assert_eq!(role_from_name(""), "device");
        assert_eq!(role_from_name("★☆"), "device");
    }

    #[test]
    fn keys_follow_plan_9_2() {
        let k = device_key(3, 0x1532, 0x8f, "Razer Naga Pro", "usb-0000:00:14.0-2.1/input1", "");
        assert_eq!(DeviceId::evdev(&k).0, "evdev:0003:1532:008f:p:0000:00:14.0-2.1:i1:razer-naga-pro");
        let s = device_key(3, 0x1532, 0x8f, "Razer Naga Pro", "usb-0000:00:14.0-2.1/input0", "SN123");
        assert_eq!(DeviceId::evdev(&s).0, "evdev:0003:1532:008f:s:SN123:i0:razer-naga-pro");
        // not a USB phys: the fallback, interface 0, even with a serial number
        let bt = device_key(5, 0x46d, 0xb01a, "MX Master 3 Mouse", "aa:bb:cc:dd:ee:ff", "11:22:33:44:55:66");
        assert_eq!(DeviceId::evdev(&bt).0, "evdev:0005:046d:b01a:x:aa:bb:cc:dd:ee:ff:i0:mouse");
        for bad in ["", "usb-", "usb-/input0", "usb-1-2/input", "usb-1-2/inputX", "usb-1-2", "/input3"] {
            let k = device_key(3, 1, 2, "m", bad, "");
            assert!(matches!(k.anchor, KeyAnchor::Phys(_)), "{bad:?}");
            assert_eq!(k.interface, 0);
        }
    }

    /// Plan 9.2 test 1 and AC-13: a gamer mouse with three nodes on one phys gives three ids, the
    /// mouse lists every button it reports, the keyboard interface is marked.
    #[test]
    fn a_gamer_mouse_gives_three_ids_and_its_buttons() {
        let root = tree("gamer");
        add(&root, "event5", &mouse(PHYS0, ""));
        add(&root, "event6", &keyboard_if(PHYS1, ""));
        add(&root, "event7", &consumer(PHYS1, ""));
        let s = scan_tree(&root);
        assert!(s.skipped.is_empty(), "{:?}", s.skipped);
        assert_eq!(s.nodes.len(), 3);
        let ids: Vec<&str> = s.nodes.iter().map(|n| n.device.0.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "evdev:0003:1532:008f:p:0000:00:14.0-2.1:i0:razer-naga-pro",
                "evdev:0003:1532:008f:p:0000:00:14.0-2.1:i1:keyboard",
                "evdev:0003:1532:008f:p:0000:00:14.0-2.1:i1:consumer-control",
            ]
        );
        assert_eq!(s.nodes[0].kind, PointerKind::Mouse);
        assert_eq!(s.nodes[1].kind, PointerKind::KeyboardInterface);
        assert_eq!(s.nodes[2].kind, PointerKind::KeyboardInterface);
        let mut want: Vec<u16> = (0x110..=0x117).collect();
        want.extend(0x2c0..=0x2c3);
        assert_eq!(s.nodes[0].buttons, want, "8 mouse buttons and 4 BTN_TRIGGER_HAPPY codes, no fixed count");
        assert!(s.nodes[1].buttons.len() > 100, "the keyboard interface's codes are listed too");
        assert_eq!(s.nodes[0].node, Path::new("/nonexistent/cfa4/dev/input/event5"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Plan 9.2: the same port, a new event number, and another port with a serial number keep the id.
    #[test]
    fn the_id_survives_rescans_renumbering_and_serial_moves() {
        let a = tree("same-a");
        add(&a, "event5", &mouse(PHYS0, ""));
        let first = scan_tree(&a).nodes;
        assert_eq!(scan_tree(&a).nodes, first, "a rescan gives the same list");
        let b = tree("same-b");
        add(&b, "event9", &mouse(PHYS0, ""));
        let renumbered = scan_tree(&b).nodes;
        assert_eq!(renumbered[0].device, first[0].device, "event5 → event9 keeps the id");
        assert_eq!(renumbered[0].event, "event9");
        let c = tree("serial-1");
        add(&c, "event5", &mouse(PHYS0, "SN-42"));
        let d = tree("serial-2");
        add(&d, "event3", &mouse("usb-0000:00:14.0-4/input0", "SN-42"));
        assert_eq!(scan_tree(&c).nodes[0].device, scan_tree(&d).nodes[0].device, "R2: a serial number survives another port");
        for r in [a, b, c, d] {
            let _ = std::fs::remove_dir_all(&r);
        }
    }

    /// R3 and R4: without a serial number another port is a new id; the offer needs exactly one
    /// saved, unplugged device of the same model and is never automatic.
    #[test]
    fn another_port_without_serial_is_a_new_device_with_an_offer() {
        let a = tree("r3-a");
        add(&a, "event5", &mouse(PHYS0, ""));
        let old = scan_tree(&a).nodes.remove(0);
        let b = tree("r3-b");
        add(&b, "event5", &mouse("usb-0000:00:14.0-4/input0", ""));
        let new = scan_tree(&b).nodes.remove(0);
        assert_ne!(new.device, old.device);
        let saved = |connected| SavedDevice { device: old.device.clone(), key: old.key.clone(), connected };
        assert_eq!(rematch_offer(&new, &[saved(false)]), Some(old.device.clone()));
        assert_eq!(rematch_offer(&new, &[saved(true)]), None, "the old one is plugged in: R4, two mice");
        let mut other = saved(false);
        other.device = DeviceId("evdev:other".into());
        assert_eq!(rematch_offer(&new, &[saved(false), other]), None, "two candidates: no offer");
        assert_eq!(rematch_offer(&old, &[saved(false)]), None, "the same id is R1, not an offer");
        let mut serial = new.clone();
        serial.key.anchor = KeyAnchor::Serial("SN".into());
        assert_eq!(rematch_offer(&serial, &[saved(false)]), None, "a serial-numbered node is R2, not R3");
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    /// AC-11 (synthetic): two different mice are two devices with their own ids.
    #[test]
    fn ac11_two_mice_are_two_devices() {
        let root = tree("two");
        add(&root, "event5", &mouse(PHYS0, ""));
        let mut other = mouse("usb-0000:00:14.0-3/input0", "");
        other.name = "Logitech G502 HERO Gaming Mouse";
        other.vendor = "046d";
        other.product = "c08b";
        add(&root, "event8", &other);
        let s = scan_tree(&root);
        assert_eq!(s.nodes.len(), 2);
        assert_ne!(s.nodes[0].device, s.nodes[1].device);
        assert_eq!(s.nodes[1].device.0, "evdev:0003:046d:c08b:p:0000:00:14.0-3:i0:mouse");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// R5: two nodes with the same id; the second one gets `#2` and is marked.
    #[test]
    fn a_repeated_id_gets_a_suffix() {
        let root = tree("dup");
        add(&root, "event5", &mouse(PHYS0, "SAME"));
        add(&root, "event6", &mouse("usb-0000:00:14.0-5/input0", "SAME"));
        let s = scan_tree(&root);
        assert_eq!(s.nodes.len(), 2);
        assert!(!s.nodes[0].duplicate && s.nodes[1].duplicate);
        assert_eq!(s.nodes[1].device.0, format!("{}#2", s.nodes[0].device));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// AC-16 and V-10: a plain keyboard, a power button or a touchpad of the machine is not listed;
    /// discovery does not open any node (the device directory does not even exist here).
    #[test]
    fn ac16_only_pointer_nodes_are_listed_and_nothing_is_opened() {
        let root = tree("privacy");
        let mut kb = keyboard_if("usb-0000:00:14.0-7/input0", "");
        kb.name = "Cherry USB Keyboard";
        kb.vendor = "046a";
        add(&root, "event2", &kb);
        add(
            &root,
            "event0",
            &Fake {
                name: "Power Button",
                phys: "PNP0C0C/button/input0",
                uniq: "",
                bus: "0019",
                vendor: "0000",
                product: "0001",
                ev: "3",
                key: "10000000000000 0",
                rel: "0",
            },
        );
        add(
            &root,
            "event4",
            &Fake {
                name: "SYNA Touchpad",
                phys: "i2c-SYNA/input0",
                uniq: "",
                bus: "0018",
                vendor: "06cb",
                product: "ce44",
                ev: "b",
                key: "e520 10000 0 0 0 0",
                rel: "0",
            },
        );
        let s = scan_tree(&root);
        assert!(s.nodes.is_empty(), "{:?}", s.nodes);
        add(&root, "event5", &mouse(PHYS0, ""));
        let s = scan_tree(&root);
        assert_eq!(s.nodes.len(), 1, "a mouse does not make another device's keyboard listed");
        assert!(!Path::new("/nonexistent/cfa4/dev/input").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A gamer mouse that udev classes as a joystick (BTN_JOYSTICK codes too) stays a candidate.
    #[test]
    fn a_joystick_like_mouse_stays_a_candidate() {
        let root = tree("joy");
        let mut m = mouse(PHYS0, "");
        m.key = "ffff00ff0000 0 0 0 0";
        add(&root, "event5", &m);
        let s = scan_tree(&root);
        assert_eq!(s.nodes.len(), 1);
        assert_eq!(s.nodes[0].kind, PointerKind::Mouse);
        assert!(s.nodes[0].buttons.contains(&0x120) && s.nodes[0].buttons.contains(&0x12f));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Hostile and broken trees: bad masks and ids are skipped with a note, a huge name is cut,
    /// odd entries are ignored, nothing panics.
    #[test]
    fn broken_nodes_are_skipped_not_errors() {
        let root = tree("broken");
        let mut bad_key = mouse(PHYS0, "");
        bad_key.key = "zz 0";
        add(&root, "event1", &bad_key);
        let mut long_key = mouse(PHYS0, "");
        let thirteen = ["1"; 13].join(" ");
        long_key.key = &thirteen;
        add(&root, "event2", &long_key);
        let mut bad_vendor = mouse(PHYS0, "");
        bad_vendor.vendor = "12345";
        add(&root, "event3", &bad_vendor);
        let huge = "N".repeat(100_000);
        let mut huge_name = mouse("", "");
        huge_name.name = &huge;
        add(&root, "event4", &huge_name);
        assert!(std::fs::create_dir_all(root.join("event5")).is_ok(), "no device directory");
        assert!(std::fs::create_dir_all(root.join("eventX")).is_ok());
        assert!(std::fs::create_dir_all(root.join("mouse0")).is_ok());
        assert!(std::fs::create_dir_all(root.join("input7")).is_ok());
        let s = scan_tree(&root);
        assert_eq!(s.skipped.len(), 4, "{:?}", s.skipped);
        assert!(s.skipped.iter().any(|w| w.starts_with("event1: capabilities/key")));
        assert!(s.skipped.iter().any(|w| w.starts_with("event2: capabilities/key")));
        assert!(s.skipped.iter().any(|w| w.starts_with("event3: id/vendor")));
        assert!(s.skipped.iter().any(|w| w.starts_with("event5: ")));
        assert_eq!(s.nodes.len(), 1);
        let n = &s.nodes[0];
        assert!(n.name.len() <= MAX_ATTR as usize);
        assert!(matches!(n.key.anchor, KeyAnchor::Phys(ref p) if p.is_empty()), "an empty phys is the fallback");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_sysfs_is_an_error_not_a_panic() {
        let e = scan_in(Path::new("/nonexistent/cfa4/sys/class/input"), Path::new("/dev/input")).err().unwrap_or_default();
        assert!(e.contains("not available"), "{e}");
    }

    /// The real machine: whatever is there, the scan does not fail on a readable sysfs.
    #[test]
    fn the_real_scan_does_not_panic() {
        if Path::new("/sys/class/input").is_dir() {
            assert!(scan().is_ok());
        }
    }
}
