// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Stable adapter-registry errors. Every failure is a `Result`; nothing panics.
//! Codes follow `CFA4-ADAPTER-REGISTRY-001` 1.1 §3.4 (`ADAPTER_*`).

/// What can go wrong in the adapter registry.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdapterError {
    /// The descriptor text or fields do not match `cfa4.adapter/v1`.
    #[error("ADAPTER_SCHEMA_INVALID: {0}")]
    SchemaInvalid(String),
    /// `adapter_id` is already registered.
    #[error("ADAPTER_DUPLICATE_ID: {0}")]
    DuplicateId(String),
    /// Code or dependency licence is `incompatible` or `pending_review`.
    #[error("ADAPTER_LICENSE_BLOCKED: {0}")]
    LicenseBlocked(String),
    /// Platform is not Ubuntu 26.04 / `x86_64`.
    #[error("ADAPTER_PLATFORM_UNSUPPORTED: {0}")]
    PlatformUnsupported(String),
    /// A required library, worker binary or FFmpeg version is missing.
    #[error("ADAPTER_DEPENDENCY_MISSING: {0}")]
    DependencyMissing(String),
    /// `worker_protocol` is outside 1–5, or handshake found no common version.
    #[error("ADAPTER_PROTOCOL_UNSUPPORTED: {0}")]
    ProtocolUnsupported(String),
    /// A worker descriptor has no `sandbox_profile`.
    #[error("ADAPTER_SANDBOX_REQUIRED: {0}")]
    SandboxRequired(String),
    /// Worker handshake did not match the registered descriptor.
    #[error("ADAPTER_HANDSHAKE_MISMATCH: {0}")]
    HandshakeMismatch(String),
    /// Health check failed or the adapter is unhealthy.
    #[error("ADAPTER_UNHEALTHY: {0}")]
    Unhealthy(String),
    /// Unknown `adapter_id`.
    #[error("ADAPTER_NOT_FOUND: {0}")]
    NotFound(String),
    /// The requested lifecycle step is not allowed from the current state.
    #[error("ADAPTER_INVALID_TRANSITION: {from} -> {to}: {why}")]
    InvalidTransition { from: String, to: String, why: String },
    /// First enable of a worker-type adapter needs `crates/approval`.
    #[error("ADAPTER_APPROVAL_REQUIRED: {0}")]
    ApprovalRequired(String),
    /// Health or prepare was cancelled.
    #[error("ADAPTER_CANCELLED: {0}")]
    Cancelled(String),
    /// `adapter.enable` refused because of the current state.
    #[error("ADAPTER_ENABLE_REFUSED: {0}")]
    EnableRefused(String),
}

impl AdapterError {
    /// Stable English `ADAPTER_*` error code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::SchemaInvalid(_) => "ADAPTER_SCHEMA_INVALID",
            Self::DuplicateId(_) => "ADAPTER_DUPLICATE_ID",
            Self::LicenseBlocked(_) => "ADAPTER_LICENSE_BLOCKED",
            Self::PlatformUnsupported(_) => "ADAPTER_PLATFORM_UNSUPPORTED",
            Self::DependencyMissing(_) => "ADAPTER_DEPENDENCY_MISSING",
            Self::ProtocolUnsupported(_) => "ADAPTER_PROTOCOL_UNSUPPORTED",
            Self::SandboxRequired(_) => "ADAPTER_SANDBOX_REQUIRED",
            Self::HandshakeMismatch(_) => "ADAPTER_HANDSHAKE_MISMATCH",
            Self::Unhealthy(_) => "ADAPTER_UNHEALTHY",
            Self::NotFound(_) => "ADAPTER_NOT_FOUND",
            Self::InvalidTransition { .. } => "ADAPTER_INVALID_TRANSITION",
            Self::ApprovalRequired(_) => "ADAPTER_APPROVAL_REQUIRED",
            Self::Cancelled(_) => "ADAPTER_CANCELLED",
            Self::EnableRefused(_) => "ADAPTER_ENABLE_REFUSED",
        }
    }
}
