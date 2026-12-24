//! Buffer transfer between two GPUs (CFA4-VRAMSHARE-001 WP-03). The base path is host staging
//! ([`HostStaging`]): read on the source device, write on the destination device, read back and
//! compare. It is vendor neutral, needs no FFI and no `unsafe`, and is the reference any direct
//! path is compared with. The layer does not place work and holds no capability model; a GPU is
//! identified by its PCI address.

mod device;
mod staging;
#[cfg(test)]
mod tests;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub use device::{DeviceIdent, TransferDevice, vulkan_adapters};
pub(crate) use staging::read_back;
pub use staging::{HostStaging, MAX_CHUNK_BYTES};

/// Why a transfer did not happen or cannot be trusted. After any error the destination range is
/// undefined and must not be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferError {
    /// Bad size, offset, buffer usage, or a buffer of another device.
    InvalidRequest(String),
    /// No adapter or device that can take part.
    NoAdapter(String),
    OutOfMemory(String),
    /// The device is gone; it stays excluded for the rest of the process.
    DeviceLost(String),
    Timeout,
    Cancelled,
    /// The destination does not hold what was sent; `offset` is the first differing byte of the
    /// destination buffer.
    Integrity {
        offset: u64,
    },
    Backend(String),
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest(why) => write!(f, "invalid transfer request: {why}"),
            Self::NoAdapter(why) => write!(f, "no usable GPU adapter: {why}"),
            Self::OutOfMemory(why) => write!(f, "out of memory: {why}"),
            Self::DeviceLost(why) => write!(f, "GPU device lost: {why}"),
            Self::Timeout => f.write_str("the transfer timed out"),
            Self::Cancelled => f.write_str("the transfer was cancelled"),
            Self::Integrity { offset } => write!(f, "the destination differs from the source at byte {offset}"),
            Self::Backend(why) => write!(f, "transfer backend error: {why}"),
        }
    }
}

impl std::error::Error for TransferError {}

/// Stopping rules of one transfer.
#[derive(Clone, Debug)]
pub struct Control {
    /// Set it from any thread to stop between two chunks or waits.
    pub cancel: Arc<AtomicBool>,
    /// Budget of the whole transfer.
    pub timeout: Duration,
}

impl Default for Control {
    fn default() -> Self {
        Self { cancel: Arc::new(AtomicBool::new(false)), timeout: Duration::from_secs(30) }
    }
}

impl Control {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// Copy `len` bytes from `src` (a buffer of the source device, `COPY_SRC`) to `dst` (a buffer of
/// the destination device, `COPY_SRC | COPY_DST`; it is read back). Offsets and length need no
/// alignment, but each range rounded out to 4 bytes must lie inside its buffer. Destination bytes
/// outside the range keep their value.
#[derive(Clone, Copy, Debug)]
pub struct TransferRequest<'a> {
    pub src: &'a wgpu::Buffer,
    pub src_offset: u64,
    pub dst: &'a wgpu::Buffer,
    pub dst_offset: u64,
    pub len: u64,
}

/// A completed, verified transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferReport {
    pub path: &'static str,
    pub bytes: u64,
    pub chunks: u64,
    pub elapsed: Duration,
    /// BLAKE3 of the transferred bytes, for logs; the verification itself compares the bytes.
    pub digest: [u8; 32],
}

/// One way of moving bytes between two GPUs.
pub trait GpuTransfer: Send + Sync {
    fn path(&self) -> &'static str;
    fn copy(&self, request: &TransferRequest<'_>, control: &Control) -> Result<TransferReport, TransferError>;
}
