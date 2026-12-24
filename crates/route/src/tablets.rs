//! Pen tablets and pen displays, from what Linux shows in `/sys/class/input`
//! (CFA4-DIGITAL-DRAWING-001 §4, step D2, `docs/plans/CFA4-DIGITAL-DRAWING-001.md`).
//!
//! This module only finds the devices, for Settings ▸ Hardware & Devices ▸ Drawing Tablets
//! (`devices.tablets`). An input device counts as a pen tablet when it advertises a pen tool
//! (`BTN_TOOL_PEN`) together with absolute X and Y axes. For each one it reports the name, the
//! vendor and product ids, the bus type, the kernel driver bound to its parent device and what the
//! hardware **advertises** (pressure, tilt, eraser, stylus buttons, hover distance, touch). These
//! are the device's own claims, never measured values: measuring is the live pen test's job.
//!
//! It reads only small text files in `/sys`; the `/dev/input/event*` nodes are never opened. Every
//! read is bounded ([`MAX_TEXT_BYTES`], [`MAX_INPUT_ENTRIES`]) and a damaged or missing file leaves
//! that field empty with a note, never an error or a panic. The root directory is a parameter so
//! tests use a fake tree; production passes `/`.

use std::fs;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::parse_pci_id;

/// Largest `/sys` attribute read (bytes); a capability bitmap of a few hundred keys fits easily.
pub const MAX_TEXT_BYTES: u64 = 2048;
/// Most `/sys/class/input` entries looked at.
pub const MAX_INPUT_ENTRIES: usize = 1024;
/// Longest entry name considered.
const MAX_NAME_LEN: usize = 64;
/// Longest text kept from a name (characters).
const MAX_STRING_CHARS: usize = 128;
/// Most words of a capability bitmap read (64 words cover 4096 bits).
const MAX_BITMAP_WORDS: usize = 64;
/// How many parent directories are tried when looking for the bound driver.
const MAX_PARENT_HOPS: usize = 4;

const ABS_X: usize = 0x00;
const ABS_Y: usize = 0x01;
const ABS_DISTANCE: usize = 0x19;
const ABS_PRESSURE: usize = 0x18;
const ABS_TILT_X: usize = 0x1a;
const ABS_TILT_Y: usize = 0x1b;
const BTN_TOOL_PEN: usize = 0x140;
const BTN_TOOL_RUBBER: usize = 0x141;
const BTN_TOUCH: usize = 0x14a;
const BTN_STYLUS: usize = 0x14b;
const BTN_STYLUS2: usize = 0x14c;

/// What the hardware says it can do (advertised, not measured).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Advertised {
    pub pressure: bool,
    pub tilt: bool,
    pub eraser: bool,
    pub stylus_buttons: bool,
    pub distance: bool,
    pub touch: bool,
}

/// One pen tablet or pen display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tablet {
    /// The `/sys/class/input` entry (`input12`): stable while it stays plugged in.
    pub sysfs: String,
    pub name: Option<String>,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    /// Bus type as the kernel numbers it (3 = USB, 5 = Bluetooth, 24 = USB over `hid`); `None` if unknown.
    pub bus_type: Option<u16>,
    /// The kernel driver bound to the parent device (`wacom`, `hid-generic`, `usbhid`...); `None` if unknown.
    pub driver: Option<String>,
    pub advertised: Advertised,
}

/// The devices found and the problems met.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tablets {
    pub devices: Vec<Tablet>,
    pub notes: Vec<String>,
}

fn read_text(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_BYTES).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_string(path: &Path) -> Option<String> {
    let text = read_text(path)?;
    let clean: String = text.trim().chars().filter(|c| !c.is_control()).take(MAX_STRING_CHARS).collect();
    (!clean.is_empty()).then_some(clean)
}

fn read_hex(path: &Path) -> Option<u16> {
    read_text(path).as_deref().and_then(parse_pci_id)
}

/// A kernel capability bitmap: space-separated hex words, most significant first, 64 bits each.
#[derive(Debug, Default, PartialEq, Eq)]
struct Bitmap(Vec<u64>);

impl Bitmap {
    /// `None` when the text is empty or any word is not hex of at most 16 digits.
    fn parse(text: &str) -> Option<Bitmap> {
        let mut words = Vec::new();
        for w in text.split_whitespace() {
            if words.len() >= MAX_BITMAP_WORDS || w.len() > 16 {
                return None;
            }
            words.push(u64::from_str_radix(w, 16).ok()?);
        }
        (!words.is_empty()).then_some(Bitmap(words))
    }

    fn has(&self, bit: usize) -> bool {
        let n = self.0.len();
        let Some(index) = n.checked_sub(1 + bit / 64) else {
            return false;
        };
        self.0.get(index).is_some_and(|w| w & (1u64 << (bit % 64)) != 0)
    }
}

fn read_bitmap(path: &Path) -> Option<Bitmap> {
    read_text(path).as_deref().and_then(Bitmap::parse)
}

/// The driver bound to the device or one of its few nearest parents (the `driver` symlink's name).
fn bound_driver(entry: &Path) -> Option<String> {
    let mut dir = entry.join("device");
    for _ in 0..MAX_PARENT_HOPS {
        if let Ok(target) = fs::read_link(dir.join("driver"))
            && let Some(name) = target.file_name().and_then(|n| n.to_str())
            && !name.is_empty()
            && name.len() <= MAX_NAME_LEN
        {
            return Some(name.to_string());
        }
        dir = dir.join("..");
    }
    None
}

/// The pen tablets under `root` (`/` on a real system).
pub fn tablets(root: &Path) -> Tablets {
    let mut out = Tablets::default();
    let dir = root.join("sys/class/input");
    let rd = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return out,
        Err(err) => {
            out.notes.push(format!("{}: {err}", dir.display()));
            return out;
        }
    };
    let mut names: Vec<String> = Vec::new();
    for entry in rd.flatten() {
        if names.len() >= MAX_INPUT_ENTRIES {
            out.notes.push(format!("{}: more than {MAX_INPUT_ENTRIES} entries, the rest skipped", dir.display()));
            break;
        }
        if let Some(name) = entry.file_name().to_str()
            && name.len() <= MAX_NAME_LEN
            && name.strip_prefix("input").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            names.push(name.to_string());
        }
    }
    names.sort_by_key(|n| (n.len(), n.clone()));
    for name in names {
        let entry = dir.join(&name);
        let (Some(keys), Some(abs)) = (read_bitmap(&entry.join("capabilities/key")), read_bitmap(&entry.join("capabilities/abs"))) else {
            continue;
        };
        if !(keys.has(BTN_TOOL_PEN) && abs.has(ABS_X) && abs.has(ABS_Y)) {
            continue;
        }
        let vendor_id = read_hex(&entry.join("id/vendor"));
        let product_id = read_hex(&entry.join("id/product"));
        let bus_type = read_hex(&entry.join("id/bustype"));
        let missing: Vec<&str> = [("vendor", vendor_id.is_none()), ("product", product_id.is_none())].into_iter().filter_map(|(k, m)| m.then_some(k)).collect();
        if !missing.is_empty() {
            out.notes.push(format!("{name}: {} unreadable", missing.join(", ")));
        }
        out.devices.push(Tablet {
            sysfs: name.clone(),
            name: read_string(&entry.join("name")),
            vendor_id,
            product_id,
            bus_type,
            driver: bound_driver(&entry),
            advertised: Advertised {
                pressure: abs.has(ABS_PRESSURE),
                tilt: abs.has(ABS_TILT_X) && abs.has(ABS_TILT_Y),
                eraser: keys.has(BTN_TOOL_RUBBER),
                stylus_buttons: keys.has(BTN_STYLUS) || keys.has(BTN_STYLUS2),
                distance: abs.has(ABS_DISTANCE),
                touch: keys.has(BTN_TOUCH),
            },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A synthetic `/sys/class/input` tree, removed on drop.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let dir = std::env::temp_dir().join(format!("cfa4-route-tablets-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Tree(dir)
        }

        /// An input entry with the given capability bits and attributes.
        fn input(&self, entry: &str, keys: &[usize], abs: &[usize], attrs: &[(&str, &str)]) {
            let d = self.0.join("sys/class/input").join(entry);
            fs::create_dir_all(d.join("capabilities")).unwrap();
            fs::create_dir_all(d.join("id")).unwrap();
            fs::write(d.join("capabilities/key"), bitmap(keys)).unwrap();
            fs::write(d.join("capabilities/abs"), bitmap(abs)).unwrap();
            for (k, v) in attrs {
                fs::write(d.join(k), format!("{v}\n")).unwrap();
            }
        }

        /// A parent device with a bound driver, as `<entry>/device`.
        fn driver(&self, entry: &str, driver: &str) {
            let d = self.0.join("sys/class/input").join(entry).join("device");
            fs::create_dir_all(&d).unwrap();
            let target = self.0.join("sys/bus/usb/drivers").join(driver);
            fs::create_dir_all(&target).unwrap();
            std::os::unix::fs::symlink(&target, d.join("driver")).unwrap();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The kernel's text for a bitmap: 64-bit hex words, most significant first.
    fn bitmap(bits: &[usize]) -> String {
        let top = bits.iter().copied().max().unwrap_or(0) / 64;
        let mut words = vec![0u64; top + 1];
        for b in bits {
            words[b / 64] |= 1u64 << (b % 64);
        }
        let text: Vec<String> = words.iter().rev().map(|w| format!("{w:x}")).collect();
        format!("{}\n", text.join(" "))
    }

    const PEN_KEYS: &[usize] = &[BTN_TOOL_PEN, BTN_TOOL_RUBBER, BTN_TOUCH, BTN_STYLUS, BTN_STYLUS2];
    const PEN_ABS: &[usize] = &[ABS_X, ABS_Y, ABS_PRESSURE, ABS_DISTANCE, ABS_TILT_X, ABS_TILT_Y];

    #[test]
    fn bitmap_words_are_read_most_significant_first() {
        let b = Bitmap::parse("1 0").unwrap();
        assert!(b.has(64) && !b.has(0));
        let b = Bitmap::parse(bitmap(&[0x140, 0x14b]).trim()).unwrap();
        assert!(b.has(0x140) && b.has(0x14b) && !b.has(0x141));
        assert!(!b.has(10_000));
    }

    #[test]
    fn hostile_bitmaps_are_refused() {
        assert_eq!(Bitmap::parse(""), None);
        assert_eq!(Bitmap::parse("zz"), None);
        assert_eq!(Bitmap::parse("123456789abcdef01"), None);
        assert_eq!(Bitmap::parse(&"0 ".repeat(MAX_BITMAP_WORDS + 1)), None);
    }

    #[test]
    fn no_input_tree_is_nothing() {
        assert_eq!(tablets(Path::new("/nonexistent/cfa4")), Tablets::default());
    }

    #[test]
    fn a_tablet_among_other_input_devices() {
        let t = Tree::new("mix");
        // a pen tablet with every advertised feature and its driver
        t.input("input12", PEN_KEYS, PEN_ABS, &[("name", "Wacom Intuos S Pen"), ("id/vendor", "056a"), ("id/product", "0374"), ("id/bustype", "0003")]);
        t.driver("input12", "wacom");
        // a mouse and a keyboard are not tablets; a touchscreen has no pen tool
        t.input("input3", &[0x110, 0x111], &[], &[("name", "Mouse")]);
        t.input("input4", &[30, 31], &[], &[("name", "Keyboard")]);
        t.input("input5", &[BTN_TOUCH], &[ABS_X, ABS_Y], &[("name", "Touchscreen")]);
        // a basic pen without pressure or tilt
        t.input("input20", &[BTN_TOOL_PEN, BTN_TOUCH], &[ABS_X, ABS_Y], &[("name", "Basic pen"), ("id/vendor", "256c"), ("id/product", "006d")]);
        let c = tablets(&t.0);
        assert_eq!(c.devices.iter().map(|d| d.sysfs.as_str()).collect::<Vec<_>>(), vec!["input12", "input20"]);
        let w = &c.devices[0];
        assert_eq!((w.name.as_deref(), w.vendor_id, w.product_id, w.bus_type), (Some("Wacom Intuos S Pen"), Some(0x056a), Some(0x0374), Some(3)));
        assert_eq!(w.driver.as_deref(), Some("wacom"));
        assert_eq!(w.advertised, Advertised { pressure: true, tilt: true, eraser: true, stylus_buttons: true, distance: true, touch: true });
        let b = &c.devices[1];
        assert_eq!(b.driver, None);
        assert_eq!(b.advertised, Advertised { touch: true, ..Advertised::default() });
        assert_eq!(c.notes, Vec::<String>::new());
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(json["devices"][0]["vendorId"], 0x056a);
        assert_eq!(json["devices"][0]["advertised"]["stylusButtons"], true);
    }

    #[test]
    fn a_damaged_entry_is_noted_not_fatal() {
        let t = Tree::new("damaged");
        t.input("input7", PEN_KEYS, PEN_ABS, &[("name", "Pen\u{7}\t"), ("id/vendor", "zzzz")]);
        // a broken bitmap hides the device; entries not named inputN are ignored
        t.input("input8", PEN_KEYS, PEN_ABS, &[]);
        fs::write(t.0.join("sys/class/input/input8/capabilities/key"), "not hex").unwrap();
        t.input("event7", PEN_KEYS, PEN_ABS, &[]);
        let c = tablets(&t.0);
        assert_eq!(c.devices.len(), 1);
        assert_eq!(c.devices[0].name.as_deref(), Some("Pen"));
        assert_eq!(c.devices[0].vendor_id, None);
        assert_eq!(c.notes, vec!["input7: vendor, product unreadable".to_string()]);
    }

    #[test]
    fn a_long_name_is_bounded() {
        let t = Tree::new("long");
        t.input("input1", PEN_KEYS, PEN_ABS, &[("name", &"x".repeat(1500))]);
        assert_eq!(tablets(&t.0).devices[0].name.as_deref().map(str::len), Some(MAX_STRING_CHARS));
    }
}
