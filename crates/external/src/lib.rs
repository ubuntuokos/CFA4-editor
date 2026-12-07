//! CFA4 external video sources (CFA4-VIDEO-EXTERNAL-SOURCES-001, phase F1): the provider descriptor
//! schema with its validator (plan §4.5), and the banned categories (plan §6).
//!
//! This crate opens no connection and reads no file: a descriptor arrives as text, and the caller
//! (the engine, later) owns the reading. The `ExternalProvider` and `LocalImporter` traits and the
//! fetch-plan types are not here yet; they belong to phase F3 (F1 plan, N-1).
//!
//! The v1.0 package ships **no** provider descriptor: one can only be added by an F2 legal decision.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod ban;
pub mod descriptor;

pub use ban::{BannedCategory, banned_category, banned_host};
pub use descriptor::{DescriptorError, ProviderDescriptor, TosStatus, validate_descriptor};
