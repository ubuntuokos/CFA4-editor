//! USB cameras and phones that speak PTP or MTP, from what Linux shows in `/sys/bus/usb/devices`
//! (CFA4-SETTINGS-HW-006 R1, `docs/plans/CFA4-SETTINGS-HW-006.md`).
//!
//! A camera or phone on a USB cable is not a volume: it speaks a protocol. This module only finds
//! them, for Settings ▸ Hardware & Devices ▸ Cameras & Card Readers (`devices.usbCameras`):
//!
//! - **PTP** (Picture Transfer Protocol): a device with an interface of class `06` (Still Image),
//!   unless that interface is named `MTP`;
//! - **MTP** (Media Transfer Protocol): a device with an interface named `MTP` (class `06` or `ff`).
//!
//! Hubs and every other device are left out. For each one it reports the vendor and product ids,
//! the manufacturer, product and serial strings, the bus and device numbers and whether the user
//! may use `/dev/bus/usb/BBB/DDD` (read and write, `access(2)`): the node is never opened. It reads
//! only small text files; every read is bounded ([`MAX_TEXT_BYTES`], [`MAX_USB_ENTRIES`]) and a
//! damaged or missing file leaves that field empty with a note, never an error or a panic. The root
//! directory is a parameter so tests use a fake tree; production passes `/`.

use std::fs;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::parse_pci_id;

/// Largest `/sys` attribute read (bytes); a USB string descriptor holds at most 126 characters.
pub const MAX_TEXT_BYTES: u64 = 512;
/// Most `/sys/bus/usb/devices` entries looked at (devices and their interfaces together).
pub const MAX_USB_ENTRIES: usize = 1024;
/// Longest entry name considered (`3-10.4.4.4.4:1.0` is 16).
const MAX_NAME_LEN: usize = 64;
/// Longest text kept from a string descriptor (characters).
const MAX_STRING_CHARS: usize = 128;

/// The protocol a device speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UsbProtocol {
    /// Picture Transfer Protocol (most stills and video cameras; phones in "PTP" mode).
    Ptp,
    /// Media Transfer Protocol (phones, some cameras).
    Mtp,
}

/// One PTP/MTP device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbCamera {
    /// The `/sys/bus/usb/devices` entry (`1-4`, `3-2.1`): stable while it stays plugged in.
    pub sysfs: String,
    pub protocol: UsbProtocol,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub bus: Option<u16>,
    pub device: Option<u16>,
    /// Whether the user may read and write `/dev/bus/usb/BBB/DDD`; `None` when the node is not
    /// known (no bus or device number) or does not exist.
    pub accessible: Option<bool>,
}

/// The devices found and the problems met.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbCameras {
    pub devices: Vec<UsbCamera>,
    pub notes: Vec<String>,
}

fn read_text(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_BYTES).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A string descriptor as shown: trimmed, control characters dropped, bounded; empty is `None`.
fn read_string(path: &Path) -> Option<String> {
    let text = read_text(path)?;
    let clean: String = text.trim().chars().filter(|c| !c.is_control()).take(MAX_STRING_CHARS).collect();
    (!clean.is_empty()).then_some(clean)
}

fn read_hex(path: &Path) -> Option<u16> {
    read_text(path).as_deref().and_then(parse_pci_id)
}

fn read_dec(path: &Path) -> Option<u16> {
    read_text(path)?.trim().parse().ok()
}

/// What the device's interfaces say: PTP, MTP or neither.
fn protocol(interfaces: &[(Option<u16>, Option<String>)]) -> Option<UsbProtocol> {
    let mtp = interfaces
        .iter()
        .any(|(class, name)| name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case("mtp")) && matches!(class, Some(0x06) | Some(0xff) | None));
    if mtp {
        return Some(UsbProtocol::Mtp);
    }
    interfaces.iter().any(|(class, _)| *class == Some(0x06)).then_some(UsbProtocol::Ptp)
}

/// Whether the user may read and write the device node (`access(2)`, R_OK | W_OK).
pub fn may_use(node: &Path) -> Option<bool> {
    if !node.exists() {
        return None;
    }
    Some(rustix::fs::access(node, rustix::fs::Access::READ_OK | rustix::fs::Access::WRITE_OK).is_ok())
}

/// The PTP/MTP devices under `root` (`/` on a real system).
pub fn usb_cameras(root: &Path) -> UsbCameras {
    usb_cameras_with(root, may_use)
}

/// As [`usb_cameras`], with the access check given (tests run as any user, root included).
pub fn usb_cameras_with(root: &Path, access: impl Fn(&Path) -> Option<bool>) -> UsbCameras {
    let mut out = UsbCameras::default();
    let dir = root.join("sys/bus/usb/devices");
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
        if names.len() >= MAX_USB_ENTRIES {
            out.notes.push(format!("{}: more than {MAX_USB_ENTRIES} entries, the rest skipped", dir.display()));
            break;
        }
        if let Some(name) = entry.file_name().to_str()
            && !name.is_empty()
            && name.len() <= MAX_NAME_LEN
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    for name in names.iter().filter(|n| !n.contains(':') && !n.starts_with("usb")) {
        let dev = dir.join(name);
        let prefix = format!("{name}:");
        let interfaces: Vec<(Option<u16>, Option<String>)> = names
            .iter()
            .filter(|n| n.starts_with(&prefix))
            .map(|n| {
                let i = dir.join(n);
                (read_hex(&i.join("bInterfaceClass")), read_string(&i.join("interface")))
            })
            .collect();
        // a hub (class 09) is never a camera, whatever its interfaces say
        if read_hex(&dev.join("bDeviceClass")) == Some(0x09) {
            continue;
        }
        let Some(protocol) = protocol(&interfaces) else {
            continue;
        };
        let vendor_id = read_hex(&dev.join("idVendor"));
        let product_id = read_hex(&dev.join("idProduct"));
        let bus = read_dec(&dev.join("busnum"));
        let device = read_dec(&dev.join("devnum"));
        let missing: Vec<&str> =
            [("idVendor", vendor_id.is_none()), ("idProduct", product_id.is_none()), ("busnum", bus.is_none()), ("devnum", device.is_none())]
                .into_iter()
                .filter_map(|(k, m)| m.then_some(k))
                .collect();
        if !missing.is_empty() {
            out.notes.push(format!("{name}: {} unreadable", missing.join(", ")));
        }
        let accessible = match (bus, device) {
            (Some(b), Some(d)) => access(&root.join(format!("dev/bus/usb/{b:03}/{d:03}"))),
            _ => None,
        };
        out.devices.push(UsbCamera {
            sysfs: name.clone(),
            protocol,
            vendor_id,
            product_id,
            manufacturer: read_string(&dev.join("manufacturer")),
            product: read_string(&dev.join("product")),
            serial: read_string(&dev.join("serial")),
            bus,
            device,
            accessible,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A synthetic `/sys/bus/usb/devices` and `/dev/bus/usb` tree, removed on drop.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let dir = std::env::temp_dir().join(format!("cfa4-route-usb-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Tree(dir)
        }

        fn attrs(&self, entry: &str, attrs: &[(&str, &str)]) {
            let d = self.0.join("sys/bus/usb/devices").join(entry);
            fs::create_dir_all(&d).unwrap();
            for (k, v) in attrs {
                fs::write(d.join(k), format!("{v}\n")).unwrap();
            }
        }

        fn device(&self, entry: &str, vid: &str, pid: &str, bus: u16, dev: u16, strings: &[(&str, &str)]) {
            let mut a = vec![("idVendor", vid), ("idProduct", pid), ("bDeviceClass", "00")];
            let (b, d) = (bus.to_string(), dev.to_string());
            a.push(("busnum", &b));
            a.push(("devnum", &d));
            a.extend_from_slice(strings);
            self.attrs(entry, &a);
            let node = self.0.join(format!("dev/bus/usb/{bus:03}"));
            fs::create_dir_all(&node).unwrap();
            fs::write(node.join(format!("{dev:03}")), "").unwrap();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn summary(c: &UsbCameras) -> Vec<(&str, UsbProtocol, Option<&str>, Option<bool>)> {
        c.devices.iter().map(|d| (d.sysfs.as_str(), d.protocol, d.product.as_deref(), d.accessible)).collect()
    }

    #[test]
    fn no_usb_tree_is_nothing() {
        assert_eq!(usb_cameras(Path::new("/nonexistent/cfa4")), UsbCameras::default());
    }

    #[test]
    fn cameras_phones_and_the_rest() {
        let t = Tree::new("mix");
        // root hub and an external hub: never cameras
        t.attrs("usb1", &[("bDeviceClass", "09")]);
        t.device("1-1", "05e3", "0610", 1, 2, &[]);
        t.attrs("1-1", &[("bDeviceClass", "09")]);
        t.attrs("1-1:1.0", &[("bInterfaceClass", "09")]);
        // a stills camera in PTP mode
        t.device("1-2", "04a9", "32f4", 1, 5, &[("manufacturer", "Canon Inc."), ("product", "Canon Digital Camera"), ("serial", "ABC123")]);
        t.attrs("1-2:1.0", &[("bInterfaceClass", "06"), ("bInterfaceSubClass", "01"), ("bInterfaceProtocol", "01")]);
        // an MTP phone: vendor-specific interface named MTP, plus ADB
        t.device("1-3", "18d1", "4ee2", 1, 7, &[("manufacturer", "Google"), ("product", "Pixel 8")]);
        t.attrs("1-3:1.0", &[("bInterfaceClass", "ff"), ("interface", "MTP")]);
        t.attrs("1-3:1.1", &[("bInterfaceClass", "ff"), ("interface", "ADB Interface")]);
        // a phone in PTP mode
        t.device("2-1", "04e8", "6860", 2, 3, &[("product", "SAMSUNG_Android")]);
        t.attrs("2-1:1.0", &[("bInterfaceClass", "06"), ("interface", "PTP")]);
        // an MTP device with a class-06 interface named MTP: MTP, not PTP
        t.device("2-2", "054c", "0994", 2, 4, &[("product", "ILCE-7M4")]);
        t.attrs("2-2:1.0", &[("bInterfaceClass", "06"), ("interface", "MTP")]);
        // a USB stick: mass storage, not counted
        t.device("2-3", "0781", "5581", 2, 6, &[("product", "Ultra")]);
        t.attrs("2-3:1.0", &[("bInterfaceClass", "08")]);
        let c = usb_cameras_with(&t.0, may_use);
        assert_eq!(
            summary(&c),
            vec![
                ("1-2", UsbProtocol::Ptp, Some("Canon Digital Camera"), Some(true)),
                ("1-3", UsbProtocol::Mtp, Some("Pixel 8"), Some(true)),
                ("2-1", UsbProtocol::Ptp, Some("SAMSUNG_Android"), Some(true)),
                ("2-2", UsbProtocol::Mtp, Some("ILCE-7M4"), Some(true)),
            ]
        );
        let canon = &c.devices[0];
        assert_eq!((canon.vendor_id, canon.product_id, canon.bus, canon.device), (Some(0x04a9), Some(0x32f4), Some(1), Some(5)));
        assert_eq!((canon.manufacturer.as_deref(), canon.serial.as_deref()), (Some("Canon Inc."), Some("ABC123")));
        assert!(c.notes.is_empty(), "{:?}", c.notes);
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(json["devices"][0]["protocol"], "ptp");
        assert_eq!(json["devices"][0]["vendorId"], 0x04a9);
        assert_eq!(json["devices"][1]["accessible"], true);
    }

    #[test]
    fn a_device_without_access_and_a_damaged_entry() {
        let t = Tree::new("access");
        t.device("3-1", "04b0", "0442", 3, 9, &[("product", "NIKON DSC Z 6")]);
        t.attrs("3-1:1.0", &[("bInterfaceClass", "06")]);
        // damaged: unreadable ids, no bus number, strings with control characters
        t.attrs("3-2", &[("idVendor", "zzzz"), ("devnum", "4"), ("product", "Cam\u{7}era\t")]);
        t.attrs("3-2:1.0", &[("bInterfaceClass", "06")]);
        let denied = t.0.join("dev/bus/usb/003/009");
        let c = usb_cameras_with(&t.0, |p| Some(p != denied));
        assert_eq!(summary(&c), vec![("3-1", UsbProtocol::Ptp, Some("NIKON DSC Z 6"), Some(false)), ("3-2", UsbProtocol::Ptp, Some("Camera"), None)]);
        assert_eq!(c.devices[1].vendor_id, None);
        assert_eq!(c.notes, vec!["3-2: idVendor, idProduct, busnum unreadable".to_string()]);
        // the node does not exist: not known
        fs::remove_file(&denied).unwrap();
        assert_eq!(usb_cameras(&t.0).devices[0].accessible, None);
    }

    #[test]
    fn a_long_descriptor_is_bounded() {
        let t = Tree::new("long");
        let long = "x".repeat(4000);
        t.device("4-1", "04a9", "0001", 4, 1, &[("product", &long)]);
        t.attrs("4-1:1.0", &[("bInterfaceClass", "06")]);
        let c = usb_cameras(&t.0);
        assert_eq!(c.devices[0].product.as_deref().map(str::len), Some(MAX_STRING_CHARS));
    }
}
