// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! CFA4 Adapter Registry core, layer L1 (`CFA4-ADAPTER-REGISTRY-001` 1.1, AR-1 / AR-2).
//!
//! This crate owns the `cfa4.adapter/v1` descriptor schema, the validator, the built-in TOML
//! descriptors, the lifecycle state machine, the GPL-3 **code and dependency** licence gate and
//! the canonical audit hashes. It registers **render and media backends**. AI runtimes live in
//! `ai.runtime_provider`; model and AI-worker manifests live in `cfa4-ai-model-registry`. An
//! `ai_worker` row here is a read-only derived descriptor, not a second source of truth.
//!
//! It has **no database**, no network and no UI. Persistence belongs to `crates/store`
//! (AR-5); route binding belongs to AR-3.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod audit;
pub mod builtin;
pub mod descriptor;
pub mod error;
pub mod lifecycle;
pub mod registry;
mod semver;

pub use audit::{AdapterAuditEvent, hash_event, make_event};
pub use builtin::{BUILTIN_FILES, builtin_descriptors, builtin_toml};
pub use descriptor::{
    AccelNeed, AdapterDescriptor, AdapterKind, CapabilitySpec, Entrypoint, LicenseInfo, LicenseStatus, ParamValue, Platform, Provenance, ResourceProfile,
    SCHEMA_VERSION, parse_descriptor_toml, validate_descriptor,
};
pub use error::AdapterError;
pub use lifecycle::{AdapterState, check_transition, license_allows_enable, transition_allowed};
pub use registry::{AdapterRecord, AdapterRegistry, InMemoryRegistry};
pub use semver::is_semver;
