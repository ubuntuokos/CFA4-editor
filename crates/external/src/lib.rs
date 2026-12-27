//! CFA4 external video sources (CFA4-VIDEO-EXTERNAL-SOURCES-001; layer L2): the provider
//! descriptor schema with its validator (plan §4.5), the banned categories (plan §6), and the
//! descriptor-backed `FetchPlan` / `ExternalProvider` types (plan DP-4).
//!
//! This crate opens no connection and reads no file: a descriptor arrives as text, and the caller
//! (the engine) owns the reading and maps a validated [`FetchPlan`] to `cfa4-fetch-client`
//! requests and approval dialogs.
//!
//! The v1.0 package ships **no** video provider descriptor: one can only be added by an F2 legal
//! decision. The one built-in descriptor is the speech-model download (plan DP-10, [`speech`]).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod ban;
pub mod descriptor;
pub mod plan;
pub mod speech;

pub use ban::{BannedCategory, banned_category, banned_host};
pub use descriptor::{DescriptorError, ProviderDescriptor, TosStatus, validate_descriptor};
pub use plan::{
    DescriptorProvider, ExternalProvider, FetchKind, FetchPlan, MAX_OEMBED_BYTES, MAX_PLAN_FILES, MAX_PLAN_TEXT_BYTES, MAX_URL_BYTES, PlanError, PlanRequest,
    PlanTarget, PlannedFile, valid_file_name,
};
