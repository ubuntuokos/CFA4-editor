//! DeckLink binding (layer L5, CFA4-DECKLINK-001 F1b.1, F1b.2 and F1b.8, ADR 0019).
//!
//! - `shim/`: the C++ layer over the Blackmagic Desktop Video SDK. Only `extern "C"` functions and
//!   plain structs cross the boundary, the SDK's callbacks fill a bounded event queue, and the
//!   vendor library is loaded at run time (`dlopen`), never linked: a machine without Desktop
//!   Video reports [`Availability::NotInstalled`], it does not fail.
//! - [`ffi`]: the declarations and the only `unsafe` code, with ABI tests against the shim.
//! - [`shim`]: the safe wrapper ([`shim::Context`]).
//! - [`provider`]: [`DeckLinkProvider`], the [`cfa4_capture::DeviceProvider`] of the DeckLink.
//!
//! This code runs only in the `cfa4-io-host` process, never in the editor or the engine.
//! What is here and what is not: the device list, attributes, the active profile, the busy state
//! and the event pipeline (F1b.1, F1b.2, F1b.8) work without hardware against the scripted
//! backend (`fake` feature). Hot-plug discovery, mode support and the capture path (F1b.4 to F1b.7) need the
//! reference card and are not built yet: `open_input` answers `Unsupported`.

pub mod ffi;
pub mod provider;
pub mod shim;

pub use cfa4_capture::{Availability, DeviceProvider};
pub use provider::DeckLinkProvider;
