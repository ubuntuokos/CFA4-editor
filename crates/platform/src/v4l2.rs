//! A camera's V4L2 API: identity, capture modes, and reading and writing controls
//! (CFA4-PRO-CAMERA-SYSTEM-001 P1, P2). No streaming.
//!
//! The kernel structures are read through byte buffers at the offsets of
//! `linux/videodev2.h` (checked by the tests), so the only `unsafe` code is the two ioctl calls
//! in [`Device`]. Everything a driver returns is treated as hostile: lists are bounded and
//! out-of-range offsets read as zero.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

use serde::Serialize;

/// Most controls listed for one camera.
pub const MAX_CONTROLS: usize = 512;
/// Most entries listed for one menu.
pub const MAX_MENU_ITEMS: u64 = 256;
/// Most pixel formats, frame sizes per format and frame rates per size.
const MAX_FORMATS: u32 = 32;
const MAX_SIZES: u32 = 128;
const MAX_RATES: u32 = 64;
/// Longest string control value read.
const MAX_STRING_BYTES: usize = 4096;

/// ioctl request numbers (`_IOR`/`_IOWR` of `linux/videodev2.h` on x86_64).
mod req {
    pub const QUERYCAP: u32 = 0x8068_5600;
    pub const ENUM_FMT: u32 = 0xc040_5602;
    pub const ENUM_FRAMESIZES: u32 = 0xc02c_564a;
    pub const ENUM_FRAMEINTERVALS: u32 = 0xc034_564b;
    pub const QUERY_EXT_CTRL: u32 = 0xc0e8_5667;
    pub const QUERYMENU: u32 = 0xc02c_5625;
    pub const G_EXT_CTRLS: u32 = 0xc020_5647;
    pub const S_EXT_CTRLS: u32 = 0xc020_5648;
}

const NEXT_CTRL: u32 = 0x8000_0000;
const NEXT_COMPOUND: u32 = 0x4000_0000;
const CAP_VIDEO_CAPTURE: u32 = 0x1;
const CAP_VIDEO_CAPTURE_MPLANE: u32 = 0x1000;
const CAP_DEVICE_CAPS: u32 = 0x8000_0000;
const BUF_CAPTURE: u32 = 1;
const BUF_CAPTURE_MPLANE: u32 = 9;
const SIZE_DISCRETE: u32 = 1;

/// What the parsing code needs from a camera; [`Device`] in the program, a fake in the tests.
pub trait Ioctl {
    /// Run `request` on a structure that holds no pointers.
    fn call(&self, request: u32, arg: &mut [u8]) -> io::Result<()>;
    /// The current value of control `id`; with `payload`, a buffer of that many bytes.
    fn value(&self, id: u32, payload: Option<usize>) -> io::Result<RawValue>;
    /// Write control `id`. The caller has checked type and range.
    fn set(&self, id: u32, value: &RawValue) -> io::Result<()>;
}

/// A control value as the driver returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawValue {
    Number(i64),
    Bytes(Vec<u8>),
}

/// An open camera node.
pub struct Device(File);

#[repr(C, packed)]
struct ExtControl {
    id: u32,
    size: u32,
    reserved: u32,
    /// The value, or the address of the payload buffer.
    value: i64,
}

#[repr(C)]
struct ExtControls {
    which: u32,
    count: u32,
    error_idx: u32,
    request_fd: i32,
    reserved: u32,
    controls: *mut ExtControl,
}

impl Device {
    /// Open a camera node without blocking and without claiming its stream.
    pub fn open(path: &Path) -> io::Result<Self> {
        OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path).map(Self)
    }
}

impl Ioctl for Device {
    #[allow(unsafe_code)]
    fn call(&self, request: u32, arg: &mut [u8]) -> io::Result<()> {
        // the size of the structure is part of the request number
        if arg.len() != ((request >> 16) & 0x3fff) as usize {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        // SAFETY: the descriptor is open for the life of `self`; the buffer has exactly the size
        // encoded in `request`, so the kernel reads and writes only inside it, and none of the
        // structures passed here contains a pointer.
        let r = unsafe { libc::ioctl(self.0.as_raw_fd(), libc::Ioctl::from(request), arg.as_mut_ptr()) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    fn value(&self, id: u32, payload: Option<usize>) -> io::Result<RawValue> {
        let mut buf = vec![0u8; payload.unwrap_or(0).min(MAX_STRING_BYTES)];
        let value = self.ext_control(req::G_EXT_CTRLS, id, 0, &mut buf)?;
        Ok(if buf.is_empty() { RawValue::Number(value) } else { RawValue::Bytes(buf) })
    }

    fn set(&self, id: u32, value: &RawValue) -> io::Result<()> {
        let (number, mut buf) = match value {
            RawValue::Number(n) => (*n, Vec::new()),
            // a string control wants the terminating zero
            RawValue::Bytes(bytes) => (0, bytes.iter().copied().take(MAX_STRING_BYTES - 1).chain([0]).collect()),
        };
        self.ext_control(req::S_EXT_CTRLS, id, number, &mut buf).map(|_| ())
    }
}

impl Device {
    /// `VIDIOC_G_EXT_CTRLS` or `VIDIOC_S_EXT_CTRLS` for one control. With a non-empty `payload`
    /// the value is in that buffer, otherwise in `number`; returns the number afterwards.
    #[allow(unsafe_code)]
    fn ext_control(&self, request: u32, id: u32, number: i64, payload: &mut [u8]) -> io::Result<i64> {
        let mut control = ExtControl { id, size: payload.len() as u32, reserved: 0, value: number };
        if !payload.is_empty() {
            control.value = payload.as_mut_ptr().expose_provenance() as i64;
        }
        let mut controls = ExtControls { which: 0, count: 1, error_idx: 0, request_fd: 0, reserved: 0, controls: &mut control };
        // SAFETY: `controls` points at one `control`, whose payload address (when its size is not
        // zero) is `payload`, of exactly that size; all three outlive the call.
        let r = unsafe { libc::ioctl(self.0.as_raw_fd(), libc::Ioctl::from(request), &mut controls as *mut ExtControls) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(control.value) }
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).and_then(|s| s.try_into().ok()).map_or(0, u32::from_ne_bytes)
}

fn i64_at(b: &[u8], at: usize) -> i64 {
    b.get(at..at + 8).and_then(|s| s.try_into().ok()).map_or(0, i64::from_ne_bytes)
}

fn put(b: &mut [u8], at: usize, v: u32) {
    if let Some(s) = b.get_mut(at..at + 4) {
        s.copy_from_slice(&v.to_ne_bytes());
    }
}

fn text(b: &[u8]) -> String {
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(b.get(..end).unwrap_or_default()).trim().to_string()
}

fn text_at(b: &[u8], at: usize, len: usize) -> String {
    text(b.get(at..at + len).unwrap_or_default())
}

/// Who a camera node is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub driver: String,
    pub card: String,
    pub bus: String,
    /// The node captures video (not metadata or output).
    pub capture: bool,
    #[serde(skip)]
    multiplanar: bool,
}

pub fn info(dev: &impl Ioctl) -> io::Result<Info> {
    let mut b = [0u8; 104];
    dev.call(req::QUERYCAP, &mut b)?;
    let all = u32_at(&b, 84);
    let caps = if all & CAP_DEVICE_CAPS != 0 { u32_at(&b, 88) } else { all };
    Ok(Info {
        driver: text_at(&b, 0, 16),
        card: text_at(&b, 16, 32),
        bus: text_at(&b, 48, 32),
        capture: caps & (CAP_VIDEO_CAPTURE | CAP_VIDEO_CAPTURE_MPLANE) != 0,
        multiplanar: caps & CAP_VIDEO_CAPTURE == 0 && caps & CAP_VIDEO_CAPTURE_MPLANE != 0,
    })
}

/// Frames per second as a fraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}

/// One frame size, or the largest size of a stepwise range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    /// The driver accepts any size in a range up to this one.
    pub range: bool,
    /// Discrete frame rates; for a range of intervals, the fastest and the slowest.
    pub fps: Vec<Rate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Format {
    pub pixel_format: String,
    pub description: String,
    pub sizes: Vec<Size>,
}

/// An enumeration step: `false` at the end of the list (EINVAL).
fn step(dev: &impl Ioctl, request: u32, b: &mut [u8]) -> io::Result<bool> {
    match dev.call(request, b) {
        Ok(()) => Ok(true),
        Err(e) if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOTTY)) => Ok(false),
        Err(e) => Err(e),
    }
}

/// An interval (seconds per frame) as a frame rate; `None` when it has a zero part.
fn rate(num: u32, den: u32) -> Option<Rate> {
    (num != 0 && den != 0).then_some(Rate { num: den, den: num })
}

fn rates(dev: &impl Ioctl, format: u32, width: u32, height: u32) -> io::Result<Vec<Rate>> {
    let mut out = Vec::new();
    for index in 0..MAX_RATES {
        let mut b = [0u8; 52];
        for (at, v) in [(0, index), (4, format), (8, width), (12, height)] {
            put(&mut b, at, v);
        }
        if !step(dev, req::ENUM_FRAMEINTERVALS, &mut b)? {
            break;
        }
        if u32_at(&b, 16) != SIZE_DISCRETE {
            out.extend([rate(u32_at(&b, 20), u32_at(&b, 24)), rate(u32_at(&b, 28), u32_at(&b, 32))].into_iter().flatten());
            break;
        }
        out.extend(rate(u32_at(&b, 20), u32_at(&b, 24)));
    }
    Ok(out)
}

pub fn formats(dev: &impl Ioctl) -> io::Result<Vec<Format>> {
    let kind = if info(dev)?.multiplanar { BUF_CAPTURE_MPLANE } else { BUF_CAPTURE };
    let mut out = Vec::new();
    for index in 0..MAX_FORMATS {
        let mut b = [0u8; 64];
        put(&mut b, 0, index);
        put(&mut b, 4, kind);
        if !step(dev, req::ENUM_FMT, &mut b)? {
            break;
        }
        let code = u32_at(&b, 44);
        let mut sizes = Vec::new();
        for n in 0..MAX_SIZES {
            let mut s = [0u8; 44];
            put(&mut s, 0, n);
            put(&mut s, 4, code);
            if !step(dev, req::ENUM_FRAMESIZES, &mut s)? {
                break;
            }
            let range = u32_at(&s, 8) != SIZE_DISCRETE;
            let (width, height) = if range { (u32_at(&s, 16), u32_at(&s, 28)) } else { (u32_at(&s, 12), u32_at(&s, 16)) };
            sizes.push(Size { width, height, range, fps: rates(dev, code, width, height)? });
            if range {
                break;
            }
        }
        out.push(Format { pixel_format: text(&code.to_le_bytes()), description: text_at(&b, 12, 32), sizes });
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Integer,
    Boolean,
    Menu,
    Button,
    Integer64,
    String,
    Bitmask,
    IntegerMenu,
    /// A compound or unknown type: named, never read or written.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MenuItem {
    pub index: u32,
    /// The entry's name, or the number of an integer menu entry.
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Value {
    Number(i64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub id: u32,
    pub name: String,
    pub kind: Kind,
    pub min: i64,
    pub max: i64,
    pub step: u64,
    pub default: i64,
    pub disabled: bool,
    pub grabbed: bool,
    pub read_only: bool,
    /// Set by another control (an automatic mode).
    pub inactive: bool,
    pub write_only: bool,
    pub volatile: bool,
    /// `None` when the control has no readable value.
    pub value: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub menu: Vec<MenuItem>,
}

fn menu(dev: &impl Ioctl, id: u32, min: i64, max: i64, numbers: bool) -> io::Result<Vec<MenuItem>> {
    let first = u64::try_from(min).unwrap_or(0);
    let last = u64::try_from(max).unwrap_or(0).min(first.saturating_add(MAX_MENU_ITEMS - 1));
    let mut out = Vec::new();
    for index in first..=last {
        let Ok(index) = u32::try_from(index) else { break };
        let mut b = [0u8; 44];
        put(&mut b, 0, id);
        put(&mut b, 4, index);
        // EINVAL marks a hole in the menu
        if step(dev, req::QUERYMENU, &mut b)? {
            let label = if numbers { i64_at(&b, 8).to_string() } else { text_at(&b, 8, 32) };
            out.push(MenuItem { index, label });
        }
    }
    Ok(out)
}

/// Every control of the camera with its current value, in the driver's order.
pub fn controls(dev: &impl Ioctl) -> io::Result<Vec<Control>> {
    let mut out: Vec<Control> = Vec::new();
    let mut after = 0u32;
    // control classes take a turn too, so the loop bound is larger than the list
    for _ in 0..MAX_CONTROLS * 2 {
        let mut b = [0u8; 232];
        put(&mut b, 0, after | NEXT_CTRL | NEXT_COMPOUND);
        if !step(dev, req::QUERY_EXT_CTRL, &mut b)? {
            break;
        }
        let (id, kind, flags) = (u32_at(&b, 0), u32_at(&b, 4), u32_at(&b, 72));
        // a driver that does not advance would repeat one control for ever
        if id <= after {
            break;
        }
        after = id;
        let kind = match kind {
            1 => Kind::Integer,
            2 => Kind::Boolean,
            3 => Kind::Menu,
            4 => Kind::Button,
            5 => Kind::Integer64,
            6 => continue, // a class heading
            7 => Kind::String,
            8 => Kind::Bitmask,
            9 => Kind::IntegerMenu,
            _ => Kind::Other,
        };
        let (min, max) = (i64_at(&b, 40), i64_at(&b, 48));
        let (disabled, write_only) = (flags & 0x1 != 0, flags & 0x40 != 0);
        let value = if disabled || write_only || matches!(kind, Kind::Button | Kind::Other) {
            None
        } else {
            let payload = (kind == Kind::String).then(|| (u32_at(&b, 76) as usize).clamp(1, MAX_STRING_BYTES));
            // one unreadable control must not hide the others
            dev.value(id, payload).ok().map(|v| match (v, kind) {
                (RawValue::Bytes(bytes), _) => Value::Text(text(&bytes)),
                (RawValue::Number(n), Kind::Integer64) => Value::Number(n),
                // 32-bit controls use the low half of the union
                (RawValue::Number(n), Kind::Bitmask) => Value::Number(i64::from(n as u32)),
                (RawValue::Number(n), _) => Value::Number(i64::from(n as i32)),
            })
        };
        let menu = match kind {
            Kind::Menu | Kind::IntegerMenu if !disabled => menu(dev, id, min, max, kind == Kind::IntegerMenu)?,
            _ => Vec::new(),
        };
        out.push(Control {
            id,
            name: text_at(&b, 8, 32),
            kind,
            min,
            max,
            step: i64_at(&b, 56) as u64,
            default: i64_at(&b, 64),
            disabled,
            grabbed: flags & 0x2 != 0,
            read_only: flags & 0x4 != 0,
            inactive: flags & 0x10 != 0,
            write_only,
            volatile: flags & 0x80 != 0,
            value,
            menu,
        });
        if out.len() >= MAX_CONTROLS {
            break;
        }
    }
    Ok(out)
}

/// The USB identity of a node, as far as sysfs names one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbIdentity {
    pub vendor_id: String,
    pub product_id: String,
    pub manufacturer: String,
    pub serial: String,
}

/// `node` is the kernel name (`video0`); `root` is `/` outside the tests. `None` for a camera
/// that is not on USB.
pub fn usb_identity(root: &Path, node: &str) -> Option<UsbIdentity> {
    // `device` is the USB interface; the ids are on its parent, the USB device
    let interface = std::fs::canonicalize(root.join("sys/class/video4linux").join(node).join("device")).ok()?;
    let usb = interface.parent()?;
    let read = |name: &str| std::fs::read_to_string(usb.join(name)).ok().map(|s| s.trim().to_string()).unwrap_or_default();
    let (vendor_id, product_id) = (read("idVendor"), read("idProduct"));
    (!vendor_id.is_empty()).then(|| UsbIdentity { vendor_id, product_id, manufacturer: read("manufacturer"), serial: read("serial") })
}

#[cfg(test)]
#[path = "v4l2_tests.rs"]
mod tests;
