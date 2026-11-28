//! Cameras and phones on USB that speak PTP or MTP (CFA4-SETTINGS-HW-006 R1), from what Linux shows
//! in `/sys/bus/usb/devices`.
//!
//! A still camera, video camera or phone plugged in by cable is not a mounted volume: it talks a
//! protocol. The rule, per USB device (not a hub):
//!
//! - **PTP** when one of its interfaces is of class `06` (Still Image; subclass and protocol `01`
//!   on almost every camera);
//! - **MTP** when an interface is named `MTP` (its class is `06` or `ff`, vendor specific). A phone
//!   in PTP mode is PTP.
//!
//! For each one it reads the vendor and product ids, the manufacturer, product and serial strings,
//! and the bus and device numbers, and checks whether the running user may read and write the
//! device node `/dev/bus/usb/BBB/DDD` (the distribution's udev rules, from libgphoto2 or libmtp,
//! grant this). The node is never opened: the check is `access(2)`.
//!
//! Like [`crate::probe`] it only reads small text files, every read is bounded, and every failure
//! is a note, never an error or a panic: a device with a missing or broken attribute is listed with
//! that field empty. The root directory is a parameter so tests use a fake tree; production passes
//! `/`. The access check is a parameter too ([`node_access`] in production).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Most devices listed (hostile `/sys` contents cannot grow the answer without bound).
pub const MAX_CAMERAS: usize = 32;
/// Most `/sys/bus/usb/devices` entries looked at.
pub const MAX_ENTRIES: usize = 1024;
/// Most notes kept, and their longest length in bytes.
pub const MAX_NOTES: usize = 32;
const MAX_NOTE_LEN: usize = 256;
/// Largest attribute read (bytes): the strings are a few dozen characters.
pub const MAX_ATTR_BYTES: u64 = 256;
/// Longest entry name considered (`3-1.4.2:1.0` and the like).
const MAX_NAME_LEN: usize = 64;
/// USB device class of a hub.
const HUB_CLASS: u8 = 0x09;
/// USB interface class of a still image device (PTP).
const STILL_IMAGE_CLASS: u8 = 0x06;
/// USB interface class "vendor specific" (most MTP phones).
const VENDOR_CLASS: u8 = 0xff;

/// How the device talks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Ptp,
    Mtp,
}

/// Whether the running user may read and write the device node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Yes,
    No,
    /// The node is missing or its number could not be read.
    Unknown,
}

/// One PTP or MTP device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbCamera {
    pub protocol: Protocol,
    /// `/sys/bus/usb/devices` name (`1-2`, `3-1.4`).
    pub port: String,
    /// 0 when it could not be read.
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: String,
    pub product: String,
    pub serial: String,
    /// 0 when it could not be read.
    pub bus: u16,
    pub device: u16,
    /// `/dev/bus/usb/BBB/DDD`, empty without a bus and device number.
    pub node: String,
    pub access: Access,
}

/// What [`probe`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbCameras {
    pub devices: Vec<UsbCamera>,
    /// What could not be read or was left out.
    pub notes: Vec<String>,
}

impl UsbCameras {
    fn note(&mut self, text: String) {
        if self.notes.len() < MAX_NOTES {
            let mut text = text;
            if text.len() > MAX_NOTE_LEN {
                let mut end = MAX_NOTE_LEN;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text.truncate(end);
            }
            self.notes.push(text);
        }
    }
}

fn read_attr(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_ATTR_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text: String = text.trim().chars().filter(|c| !c.is_control()).collect();
    Some(text)
}

fn read_hex(path: &Path) -> Option<u16> {
    let text = read_attr(path)?;
    (!text.is_empty() && text.len() <= 4).then(|| u16::from_str_radix(&text, 16).ok()).flatten()
}

fn read_class(path: &Path) -> Option<u8> {
    let text = read_attr(path)?;
    (!text.is_empty() && text.len() <= 2).then(|| u8::from_str_radix(&text, 16).ok()).flatten()
}

fn read_dec(path: &Path) -> Option<u16> {
    read_attr(path)?.parse().ok()
}

/// A device entry: `<bus>-<port>[.<port>…]` (a root hub is `usb<n>`, an interface has a `:`).
fn is_device_name(name: &str) -> bool {
    let Some((bus, ports)) = name.split_once('-') else { return false };
    !bus.is_empty()
        && bus.bytes().all(|b| b.is_ascii_digit())
        && !ports.is_empty()
        && ports.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// The protocol of a device from its interfaces (`<device>:<config>.<interface>` entries).
fn protocol(dir: &Path, port: &str, names: &[String]) -> Option<Protocol> {
    let prefix = format!("{port}:");
    let mut found = None;
    for name in names.iter().filter(|n| n.starts_with(&prefix)) {
        let iface = dir.join(name);
        let class = read_class(&iface.join("bInterfaceClass"));
        let label = read_attr(&iface.join("interface")).unwrap_or_default();
        if label.eq_ignore_ascii_case("MTP") && matches!(class, Some(STILL_IMAGE_CLASS | VENDOR_CLASS)) {
            return Some(Protocol::Mtp);
        }
        if class == Some(STILL_IMAGE_CLASS) {
            found = Some(Protocol::Ptp);
        }
    }
    found
}

/// The PTP and MTP devices under `root`/sys/bus/usb/devices, in port order. `access(node)` says
/// whether the user may read and write a device node (None: no such node).
pub fn probe(root: &Path, access: impl Fn(&Path) -> Option<bool>) -> UsbCameras {
    let mut out = UsbCameras::default();
    let dir = root.join("sys/bus/usb/devices");
    let rd = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return out,
        Err(err) => {
            out.note(format!("{}: {err}", dir.display()));
            return out;
        }
    };
    let mut names: Vec<String> = Vec::new();
    for entry in rd.take(MAX_ENTRIES).flatten() {
        if let Some(name) = entry.file_name().to_str()
            && name.len() <= MAX_NAME_LEN
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    for port in names.iter().filter(|n| is_device_name(n)) {
        let dev = dir.join(port);
        if read_class(&dev.join("bDeviceClass")) == Some(HUB_CLASS) {
            continue;
        }
        let Some(protocol) = protocol(&dir, port, &names) else { continue };
        if out.devices.len() >= MAX_CAMERAS {
            out.note(format!("more than {MAX_CAMERAS} PTP/MTP devices: the rest are left out"));
            break;
        }
        let found = camera(&mut out, &dev, port, protocol, root, &access);
        out.devices.push(found);
    }
    out
}

fn camera(out: &mut UsbCameras, dev: &Path, port: &str, protocol: Protocol, root: &Path, access: &impl Fn(&Path) -> Option<bool>) -> UsbCamera {
    let mut missing = Vec::new();
    let mut get = |attr: &'static str, read: fn(&Path) -> Option<u16>| {
        read(&dev.join(attr)).unwrap_or_else(|| {
            missing.push(attr);
            0
        })
    };
    let vendor_id = get("idVendor", read_hex);
    let product_id = get("idProduct", read_hex);
    let bus = get("busnum", read_dec);
    let device = get("devnum", read_dec);
    if !missing.is_empty() {
        out.note(format!("{port}: could not read {}", missing.join(", ")));
    }
    let node = if bus > 0 && device > 0 { format!("/dev/bus/usb/{bus:03}/{device:03}") } else { String::new() };
    let access = if node.is_empty() {
        Access::Unknown
    } else {
        let path: PathBuf = root.join(node.trim_start_matches('/'));
        match access(&path) {
            Some(true) => Access::Yes,
            Some(false) => Access::No,
            None => Access::Unknown,
        }
    };
    let text = |attr: &str| read_attr(&dev.join(attr)).unwrap_or_default();
    UsbCamera {
        protocol,
        port: port.to_string(),
        vendor_id,
        product_id,
        manufacturer: text("manufacturer"),
        product: text("product"),
        serial: text("serial"),
        bus,
        device,
        node,
        access,
    }
}

/// Whether the running user may read and write `path` (`access(2)` with `R_OK | W_OK`; the node is
/// not opened). None when the node does not exist.
pub fn node_access(path: &Path) -> Option<bool> {
    use rustix::fs::{Access as Mode, access};

    if !path.exists() {
        return None;
    }
    Some(access(path, Mode::READ_OK | Mode::WRITE_OK).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("cfa4-usbcam-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("sys/bus/usb/devices")).unwrap();
            Tree(root)
        }

        fn entry(&self, name: &str, attrs: &[(&str, &str)]) {
            let dir = self.0.join("sys/bus/usb/devices").join(name);
            fs::create_dir_all(&dir).unwrap();
            for (k, v) in attrs {
                fs::write(dir.join(k), format!("{v}\n")).unwrap();
            }
        }

        fn device(&self, port: &str, ids: (&str, &str), names: (&str, &str, &str), num: (&str, &str)) {
            self.entry(
                port,
                &[
                    ("idVendor", ids.0),
                    ("idProduct", ids.1),
                    ("manufacturer", names.0),
                    ("product", names.1),
                    ("serial", names.2),
                    ("busnum", num.0),
                    ("devnum", num.1),
                    ("bDeviceClass", "00"),
                ],
            );
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_ptp_cameras_and_mtp_phones_only() {
        let t = Tree::new("mixed");
        // a PTP camera
        t.device("1-2", ("04a9", "32b4"), ("Canon Inc.", "Canon Digital Camera", "ABC123"), ("1", "7"));
        t.entry("1-2:1.0", &[("bInterfaceClass", "06"), ("bInterfaceSubClass", "01"), ("bInterfaceProtocol", "01")]);
        // an MTP phone (vendor-specific class, named MTP) with a second ADB interface
        t.device("3-1.4", ("18d1", "4ee1"), ("Google", "Pixel 8", "XYZ"), ("3", "12"));
        t.entry("3-1.4:1.0", &[("bInterfaceClass", "ff"), ("interface", "MTP")]);
        t.entry("3-1.4:1.1", &[("bInterfaceClass", "ff"), ("interface", "ADB Interface")]);
        // a phone in PTP mode
        t.device("2-1", ("05ac", "12a8"), ("Apple Inc.", "iPhone", "000"), ("2", "3"));
        t.entry("2-1:1.0", &[("bInterfaceClass", "06"), ("interface", "PTP")]);
        // a USB stick, a hub, a root hub: not cameras
        t.device("1-3", ("0781", "5583"), ("SanDisk", "Ultra Fit", "1"), ("1", "8"));
        t.entry("1-3:1.0", &[("bInterfaceClass", "08")]);
        t.entry("1-1", &[("bDeviceClass", "09"), ("busnum", "1"), ("devnum", "2")]);
        t.entry("1-1:1.0", &[("bInterfaceClass", "06")]);
        t.entry("usb1", &[("bDeviceClass", "09")]);
        // the node exists only for the camera, and only it is writable
        let found = probe(&t.0, |p| match p.to_str().unwrap_or("") {
            s if s.ends_with("dev/bus/usb/001/007") => Some(true),
            s if s.ends_with("dev/bus/usb/003/012") => Some(false),
            _ => None,
        });
        assert!(found.notes.is_empty(), "{:?}", found.notes);
        let got: Vec<_> = found.devices.iter().map(|d| (d.port.as_str(), d.protocol, d.access)).collect();
        assert_eq!(got, vec![("1-2", Protocol::Ptp, Access::Yes), ("2-1", Protocol::Ptp, Access::Unknown), ("3-1.4", Protocol::Mtp, Access::No)]);
        let cam = &found.devices[0];
        assert_eq!((cam.vendor_id, cam.product_id, cam.bus, cam.device), (0x04a9, 0x32b4, 1, 7));
        assert_eq!((cam.manufacturer.as_str(), cam.product.as_str(), cam.serial.as_str()), ("Canon Inc.", "Canon Digital Camera", "ABC123"));
        assert_eq!(cam.node, "/dev/bus/usb/001/007");
        let json = serde_json::to_value(&found.devices[2]).unwrap();
        assert_eq!(json["protocol"], "mtp");
        assert_eq!(json["access"], "no");
        assert_eq!(json["vendorId"], 0x18d1);
    }

    #[test]
    fn a_broken_entry_is_listed_with_empty_fields_and_a_note() {
        let t = Tree::new("broken");
        t.entry("1-5", &[("idVendor", "zzzz"), ("product", "Nikon DSC")]);
        t.entry("1-5:1.0", &[("bInterfaceClass", "06")]);
        let found = probe(&t.0, |_| Some(true));
        assert_eq!(found.devices.len(), 1);
        let d = &found.devices[0];
        assert_eq!((d.vendor_id, d.bus, d.device, d.node.as_str(), d.access), (0, 0, 0, "", Access::Unknown));
        assert_eq!(d.product, "Nikon DSC");
        assert_eq!(found.notes, vec!["1-5: could not read idVendor, idProduct, busnum, devnum".to_string()]);
    }

    #[test]
    fn no_usb_tree_is_no_devices_and_a_long_tree_is_bounded() {
        let empty = std::env::temp_dir().join(format!("cfa4-usbcam-none-{}", std::process::id()));
        assert_eq!(probe(&empty, |_| None), UsbCameras::default());

        let t = Tree::new("many");
        for i in 0..(MAX_CAMERAS + 3) {
            let port = format!("1-{}", i + 1);
            t.device(&port, ("04a9", "0001"), ("Canon", "Camera", ""), ("1", &(i + 2).to_string()));
            t.entry(&format!("{port}:1.0"), &[("bInterfaceClass", "06")]);
        }
        let found = probe(&t.0, |_| Some(true));
        assert_eq!(found.devices.len(), MAX_CAMERAS);
        assert_eq!(found.notes.len(), 1);
    }

    #[test]
    fn device_names_and_attributes() {
        assert!(is_device_name("1-2") && is_device_name("3-1.4.2") && is_device_name("10-12"));
        assert!(!is_device_name("usb1") && !is_device_name("1-2:1.0") && !is_device_name("1-") && !is_device_name("-2") && !is_device_name("1-2."));
        let t = Tree::new("attr");
        t.entry("x", &[("long", &"é".repeat(400)), ("ctl", "Can\u{7}on")]);
        let dir = t.0.join("sys/bus/usb/devices/x");
        assert!(read_attr(&dir.join("long")).is_some_and(|s| s.len() <= MAX_ATTR_BYTES as usize));
        assert_eq!(read_attr(&dir.join("ctl")).as_deref(), Some("Canon"));
        // a node that does not exist has no access answer
        assert_eq!(node_access(&t.0.join("dev/bus/usb/001/001")), None);
        assert_eq!(node_access(&dir.join("ctl")), Some(true));
    }
}
