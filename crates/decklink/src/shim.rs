//! Types of the safe wrapper; [`Context`] itself lives in `ffi` (the only module with `unsafe`).
//!
//! The context is used from one thread at a time (`&mut self`), and the queue the driver
//! threads fill is guarded inside the shim, so the wrapper can move between threads (`Send`).

use crate::ffi;
pub use crate::ffi::Context;

/// The most devices a listing returns; a machine with more cards than this is not real input.
pub const MAX_DEVICES: usize = 64;
/// The most events one [`Context::poll_events`] call returns.
pub const MAX_EVENTS_PER_POLL: usize = 1024;

/// Why the shim could not give a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ShimError {
    /// The shim could not create its context (out of memory, exception).
    #[error("the DeckLink layer could not start")]
    Create,
    /// The shim was built against another ABI version than this crate.
    #[error("the DeckLink layer speaks ABI {shim}, this build expects {}", ffi::ABI_VERSION)]
    AbiMismatch { shim: u32 },
    /// A call failed with this shim status (`ffi::FAILED` and friends).
    #[error("the DeckLink layer failed (status {0})")]
    Call(i32),
}

/// What opening the vendor library gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Ready {
        api_version: String,
    },
    /// Not installed (or this build has no SDK); `message` says what to do.
    NotInstalled {
        message: String,
    },
    Failed {
        message: String,
    },
}

/// A device as the shim lists it, with text already decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRecord {
    pub persistent_id: String,
    pub display_name: String,
    pub model_name: String,
    pub flags: u32,
    pub input_connections: u32,
    pub output_connections: u32,
    pub max_audio_channels: u32,
    pub profile_id: u32,
}

/// An event from the driver side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventRecord {
    pub kind: u32,
    pub persistent_id: String,
    pub width: u32,
    pub height: u32,
    pub rate_num: u32,
    pub rate_den: u32,
    pub interlaced: bool,
    pub count: u64,
}

/// Text from a fixed C buffer: up to the first NUL, invalid UTF-8 replaced, control characters
/// removed (a device name is hostile input, it reaches logs and the UI).
pub fn text(buf: &[u8]) -> String {
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(buf.get(..end).unwrap_or(&[])).chars().filter(|c| !c.is_control()).collect()
}
