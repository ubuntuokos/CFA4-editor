//! The C ABI of the shim (`shim/cfa4_decklink_shim.h`): `#[repr(C)]` mirrors and the extern
//! declarations. The only module of the crate that may contain `unsafe`; the safe wrapper is
//! [`crate::shim`].
#![allow(unsafe_code)]

use crate::shim::{DeviceRecord, EventRecord, Load, MAX_DEVICES, MAX_EVENTS_PER_POLL, ShimError, text};
use std::os::raw::c_int;
use std::ptr::NonNull;

/// Must equal `CFA4_DL_ABI_VERSION` of the header.
pub const ABI_VERSION: u32 = 1;
pub const ID_LEN: usize = 64;
pub const NAME_LEN: usize = 128;
pub const VERSION_LEN: usize = 32;
pub const MESSAGE_LEN: usize = 256;

pub const OK: i32 = 0;
pub const NOT_INSTALLED: i32 = 1;
pub const FAILED: i32 = 2;
pub const BAD_ARG: i32 = 3;
pub const NOT_FOUND: i32 = 4;
pub const BUSY: i32 = 5;

pub const CAN_CAPTURE: u32 = 1 << 0;
pub const CAN_PLAYBACK: u32 = 1 << 1;
pub const HAS_REFERENCE_INPUT: u32 = 1 << 2;
pub const INTERNAL_KEYING: u32 = 1 << 3;
pub const EXTERNAL_KEYING: u32 = 1 << 4;
pub const HDR_METADATA: u32 = 1 << 5;
pub const BUSY_CAPTURE: u32 = 1 << 6;
pub const BUSY_PLAYBACK: u32 = 1 << 7;

pub const CONN_SDI: u32 = 1 << 0;
pub const CONN_HDMI: u32 = 1 << 1;
pub const CONN_OPTICAL_SDI: u32 = 1 << 2;
pub const CONN_COMPONENT: u32 = 1 << 3;
pub const CONN_COMPOSITE: u32 = 1 << 4;
pub const CONN_SVIDEO: u32 = 1 << 5;

pub const EV_DEVICE_ADDED: u32 = 1;
pub const EV_DEVICE_REMOVED: u32 = 2;
pub const EV_SIGNAL_LOST: u32 = 3;
pub const EV_SIGNAL_RESTORED: u32 = 4;
pub const EV_FORMAT_CHANGED: u32 = 5;
pub const EV_FRAMES_DROPPED: u32 = 6;
pub const EV_DEVICE_BUSY: u32 = 7;

/// `cfa4_dl_info`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Info {
    pub abi_version: u32,
    pub status: i32,
    pub api_version: [u8; VERSION_LEN],
    pub message: [u8; MESSAGE_LEN],
}

/// `cfa4_dl_device`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Device {
    pub persistent_id: [u8; ID_LEN],
    pub display_name: [u8; NAME_LEN],
    pub model_name: [u8; NAME_LEN],
    pub flags: u32,
    pub input_connections: u32,
    pub output_connections: u32,
    pub max_audio_channels: u32,
    pub profile_id: u32,
    pub reserved: u32,
}

/// `cfa4_dl_event`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Event {
    pub kind: u32,
    pub width: u32,
    pub height: u32,
    pub rate_num: u32,
    pub rate_den: u32,
    pub interlaced: u32,
    pub count: u64,
    pub persistent_id: [u8; ID_LEN],
}

/// `cfa4_dl_ctx`: opaque.
#[repr(C)]
pub struct Ctx {
    _private: [u8; 0],
}

impl Info {
    pub const fn zeroed() -> Self {
        Self { abi_version: 0, status: 0, api_version: [0; VERSION_LEN], message: [0; MESSAGE_LEN] }
    }
}

impl Device {
    pub const fn zeroed() -> Self {
        Self {
            persistent_id: [0; ID_LEN],
            display_name: [0; NAME_LEN],
            model_name: [0; NAME_LEN],
            flags: 0,
            input_connections: 0,
            output_connections: 0,
            max_audio_channels: 0,
            profile_id: 0,
            reserved: 0,
        }
    }
}

impl Event {
    pub const fn zeroed() -> Self {
        Self { kind: 0, width: 0, height: 0, rate_num: 0, rate_den: 0, interlaced: 0, count: 0, persistent_id: [0; ID_LEN] }
    }
}

unsafe extern "C" {
    pub fn cfa4_dl_create(out: *mut *mut Ctx, info: *mut Info) -> c_int;
    pub fn cfa4_dl_enumerate(ctx: *mut Ctx, out: *mut Device, capacity: u32, count: *mut u32) -> c_int;
    pub fn cfa4_dl_poll_event(ctx: *mut Ctx, ev: *mut Event) -> i32;
    pub fn cfa4_dl_take_lost_events(ctx: *mut Ctx) -> u64;
    pub fn cfa4_dl_destroy(ctx: *mut Ctx);
    pub fn cfa4_dl_abi_table(out: *mut u32, capacity: u32) -> u32;
}

/// The scripted backend (feature `fake`), as safe functions for tests. Its state is global to
/// the process: tests that use it must run one at a time.
#[cfg(feature = "fake")]
pub mod fake {
    use super::{Device, Event};

    unsafe extern "C" {
        fn cfa4_dl_fake_reset();
        fn cfa4_dl_fake_set_installed(installed: i32);
        fn cfa4_dl_fake_add_device(dev: *const Device);
        fn cfa4_dl_fake_push_event(ev: *const Event);
    }

    /// Forgets every scripted device and installs "Desktop Video" again.
    pub fn reset() {
        // SAFETY: no pointer is passed; the shim takes its own lock.
        unsafe { cfa4_dl_fake_reset() }
    }

    /// Pretends the vendor library is (not) installed for contexts opened from now on.
    pub fn set_installed(installed: bool) {
        // SAFETY: no pointer is passed; the shim takes its own lock.
        unsafe { cfa4_dl_fake_set_installed(i32::from(installed)) }
    }

    pub fn add_device(dev: &Device) {
        // SAFETY: `dev` is a live, initialised `Device`; the shim copies it before returning.
        unsafe { cfa4_dl_fake_add_device(dev) }
    }

    /// Queues an event on every open context.
    pub fn push_event(ev: &Event) {
        // SAFETY: `ev` is a live, initialised `Event`; the shim copies it before returning.
        unsafe { cfa4_dl_fake_push_event(ev) }
    }
}

/// One open shim context.
pub struct Context {
    ptr: NonNull<Ctx>,
    load: Load,
}

// SAFETY: the shim context owns its state behind its own mutexes (the event queue) and is only
// called through `&mut self` or `&self` methods that take the queue's lock; it holds no thread
// affinity (no thread-local, no COM apartment is entered by the calls made here).
unsafe impl Send for Context {}

impl Context {
    /// Loads the vendor library (at run time) and opens a context. A missing library is not an
    /// error: the context exists, [`Context::load`] says `NotInstalled`, and it lists no device.
    pub fn open() -> Result<Self, ShimError> {
        let mut ctx: *mut Ctx = std::ptr::null_mut();
        let mut info = Info::zeroed();
        // SAFETY: both pointers refer to live locals of the right type; the shim writes `info`
        // completely and either sets `ctx` or leaves it null.
        let status = unsafe { cfa4_dl_create(&mut ctx, &mut info) };
        let Some(ptr) = NonNull::new(ctx) else { return Err(ShimError::Create) };
        // from here on `Drop` releases the context, also on the early return below
        let mut this = Self { ptr, load: Load::Failed { message: String::new() } };
        if info.abi_version != ABI_VERSION {
            return Err(ShimError::AbiMismatch { shim: info.abi_version });
        }
        let message = text(&info.message);
        let load = match status {
            OK => Load::Ready { api_version: text(&info.api_version) },
            NOT_INSTALLED => Load::NotInstalled { message },
            _ => Load::Failed { message },
        };
        this.load = load;
        Ok(this)
    }

    /// What loading the vendor library gave.
    pub fn load(&self) -> &Load {
        &self.load
    }

    /// The devices the driver lists (empty when the library is missing).
    pub fn devices(&mut self) -> Result<Vec<DeviceRecord>, ShimError> {
        let mut buf = vec![Device::zeroed(); 16];
        loop {
            let mut count: u32 = 0;
            // SAFETY: `buf` has `buf.len()` initialised elements, which is the capacity passed;
            // `count` is a live local.
            let status = unsafe { cfa4_dl_enumerate(self.ptr.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, &mut count) };
            if status != OK {
                return Err(ShimError::Call(status));
            }
            let n = count as usize;
            if n > buf.len() && buf.len() < MAX_DEVICES {
                buf.resize(MAX_DEVICES, Device::zeroed());
                continue;
            }
            return Ok(buf
                .iter()
                .take(n.min(buf.len()))
                .map(|d| DeviceRecord {
                    persistent_id: text(&d.persistent_id),
                    display_name: text(&d.display_name),
                    model_name: text(&d.model_name),
                    flags: d.flags,
                    input_connections: d.input_connections,
                    output_connections: d.output_connections,
                    max_audio_channels: d.max_audio_channels,
                    profile_id: d.profile_id,
                })
                .collect());
        }
    }

    /// Takes the events the driver side queued (at most [`MAX_EVENTS_PER_POLL`]) and the number
    /// of events the bounded queue had to drop since the last call.
    pub fn poll_events(&mut self) -> (Vec<EventRecord>, u64) {
        let mut out = Vec::new();
        let mut ev = Event::zeroed();
        while out.len() < MAX_EVENTS_PER_POLL {
            // SAFETY: `ev` is a live local of the mirrored type; the shim fills it when it returns 1.
            let got = unsafe { cfa4_dl_poll_event(self.ptr.as_ptr(), &mut ev) };
            if got != 1 {
                break;
            }
            out.push(EventRecord {
                kind: ev.kind,
                persistent_id: text(&ev.persistent_id),
                width: ev.width,
                height: ev.height,
                rate_num: ev.rate_num,
                rate_den: ev.rate_den,
                interlaced: ev.interlaced != 0,
                count: ev.count,
            });
        }
        // SAFETY: the context pointer is valid until `Drop`.
        let lost = unsafe { cfa4_dl_take_lost_events(self.ptr.as_ptr()) };
        (out, lost)
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: `ptr` came from `cfa4_dl_create`, is destroyed exactly once here, and no
        // other copy of it exists.
        unsafe { cfa4_dl_destroy(self.ptr.as_ptr()) }
    }
}

/// The ABI table as the C++ side computes it (`cfa4_dl_abi_table`), for the ABI test.
pub fn abi_table() -> Vec<u32> {
    let mut out = vec![0u32; 64];
    // SAFETY: `out` holds 64 writable u32 and the shim writes at most `capacity` of them.
    let n = unsafe { cfa4_dl_abi_table(out.as_mut_ptr(), 64) };
    out.truncate(n as usize);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// The Rust mirrors must match what the C++ compiler laid out: sizes and every field offset
    /// the table names, in the table's order (shim.cpp, cfa4_dl_abi_table).
    #[test]
    fn the_rust_structs_match_the_c_layout() {
        let t = abi_table();
        let want = [
            ABI_VERSION as usize,
            size_of::<Info>(),
            offset_of!(Info, status),
            offset_of!(Info, api_version),
            offset_of!(Info, message),
            size_of::<Device>(),
            offset_of!(Device, display_name),
            offset_of!(Device, model_name),
            offset_of!(Device, flags),
            offset_of!(Device, input_connections),
            offset_of!(Device, output_connections),
            offset_of!(Device, max_audio_channels),
            offset_of!(Device, profile_id),
            size_of::<Event>(),
            offset_of!(Event, width),
            offset_of!(Event, count),
            offset_of!(Event, persistent_id),
        ];
        assert_eq!(t.len(), want.len(), "the table and the mirror list differ in length");
        for (i, (c, rust)) in t.iter().zip(want).enumerate() {
            assert_eq!(*c as usize, rust, "ABI table entry {i}");
        }
    }
}
