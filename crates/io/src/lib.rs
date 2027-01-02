//! The supervisor of the `cfa4-io-host` process (CFA4-DECKLINK-001 F1b.3, ADR 0019).
//!
//! The vendor library of the capture card is closed C++ code; a fault in it must not take the
//! editor with it (docs/rules/never-crash.md §0). So it runs in its own process, which the engine
//! starts through [`Supervisor`], in the manner of the live studio's supervisor (`cfa4-obs`):
//!
//! - the host speaks the JSON-line protocol of [`cfa4_capture::protocol`] on its standard
//!   streams; its first line is `ready` with its protocol version and whether the vendor
//!   software is there; a host of another protocol version is refused, not restarted;
//! - a monitor thread waits for the host; when it ends without being asked to, the crash is
//!   recorded, the devices it had listed are reported `SignalLost`, and the host is restarted
//!   after a short back-off (100 ms, doubling, at most 5 s); when it is back the supervisor
//!   lists the devices again and reports `SignalRestored` (still there) or `Removed` (gone);
//! - more than [`HostOptions::max_restarts`] crashes within a minute stop the restarts
//!   ([`HostState::Failed`], with the reason), so a host that cannot run does not spin;
//! - [`Supervisor::stop`] (and drop) ask the host to quit, wait briefly, then kill it.
//!
//! A recording runs in the engine's process, so a crashed host ends it at the last whole frame
//! (plan 5.4, item 6); this crate does not touch the frame ring (F1b.5).
//! Every thread runs under `catch_unwind` and nothing here panics.

mod supervisor;

pub use supervisor::{HOST_EXE, HostOptions, HostState, HostStatus, IoEvent, ProviderChoice, Supervisor, default_exe};

/// Why a call failed.
#[derive(Debug, thiserror::Error)]
pub enum IoError {
    #[error("{0} not found (build it with `cargo build -p cfa4-io-host`, or set CFA4_IO_HOST)")]
    HostMissing(String),
    #[error("{0}: {1}")]
    Io(&'static str, std::io::Error),
    #[error("the I/O host is not running")]
    NotRunning,
    #[error("the I/O host did not answer in {0} ms")]
    Timeout(u128),
    #[error("the I/O host failed: {0}")]
    Host(String),
}

pub type Result<T> = std::result::Result<T, IoError>;
