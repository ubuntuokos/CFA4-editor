//! Texture Compression Fabric backend contract (plan CFA4-TECH-INTEL-TSNC-001, phase P2).
//!
//! A backend (conventional KTX2/Basis/BCn/ASTC, NNTC, a TSNC reader, a later donor) is described by a
//! [`BackendDescriptor`] and driven through the [`CompressionBackend`] trait. This crate holds no IO,
//! makes no GPU call and starts no process: the orchestrator (P3) and the isolated workers do that.
//! What lives here is the contract and the one decision every caller shares, [`evaluate`]: given a
//! descriptor and what the device offers, which [`Status`] may the UI and the router show?
//!
//! The rule behind the status (plan §5, D9): a backend is `Supported` only on a GPU vendor where it
//! was verified on real hardware. On any other vendor it is at most `Experimental`, so a path nobody
//! tested is never advertised.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod backend;
mod status;

#[cfg(test)]
mod tests;

pub use backend::{BackendError, BackendErrorCode, CompressionBackend, DecodeRequest, EncodeOutcome, EncodeRequest, ValidationReport};
pub use status::{BackendDescriptor, DeviceCaps, Distribution, GpuVendor, LicenceInfo, Maturity, Status, evaluate};
