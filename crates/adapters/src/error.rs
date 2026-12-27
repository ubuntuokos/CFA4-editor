// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Stable adapter-registry errors. Every failure is a `Result`; nothing panics.

/// What can go wrong in the adapter registry.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdapterError {
    /// The descriptor text or fields do not match `cfa4.adapter/v1`.
    #[error("SchemaInvalid: {0}")]
    SchemaInvalid(String),
    /// `schema_version` is present but not `cfa4.adapter/v1`.
    #[error("UnsupportedSchemaVersion: {0}")]
    UnsupportedSchemaVersion(String),
    /// `adapter_id` is already registered.
    #[error("DuplicateAdapterId: {0}")]
    DuplicateAdapterId(String),
    /// `version` is not SemVer 2.0.0.
    #[error("InvalidSemVer: {0}")]
    InvalidSemVer(String),
    /// The descriptor lists no capability.
    #[error("EmptyCapabilities: {0}")]
    EmptyCapabilities(String),
    /// `license.gpl3_compat = Incompatible`; the adapter must never become `Enabled`.
    #[error("LicenseIncompatible: {0}")]
    LicenseIncompatible(String),
    /// `license.gpl3_compat = PendingReview`; the adapter must never become `Enabled`.
    #[error("LicensePendingReview: {0}")]
    LicensePendingReview(String),
    /// The requested lifecycle step is not allowed from the current state.
    #[error("InvalidStateTransition: {from} -> {to}: {why}")]
    InvalidStateTransition { from: String, to: String, why: String },
    /// Unknown `adapter_id`.
    #[error("NotFound: {0}")]
    NotFound(String),
    /// Worker handshake did not match the registered descriptor.
    #[error("HandshakeMismatch: {0}")]
    HandshakeMismatch(String),
    /// Health check failed or the adapter is unhealthy.
    #[error("Unhealthy: {0}")]
    Unhealthy(String),
}

impl AdapterError {
    /// Stable English error code (the variant name).
    pub fn code(&self) -> &'static str {
        match self {
            Self::SchemaInvalid(_) => "SchemaInvalid",
            Self::UnsupportedSchemaVersion(_) => "UnsupportedSchemaVersion",
            Self::DuplicateAdapterId(_) => "DuplicateAdapterId",
            Self::InvalidSemVer(_) => "InvalidSemVer",
            Self::EmptyCapabilities(_) => "EmptyCapabilities",
            Self::LicenseIncompatible(_) => "LicenseIncompatible",
            Self::LicensePendingReview(_) => "LicensePendingReview",
            Self::InvalidStateTransition { .. } => "InvalidStateTransition",
            Self::NotFound(_) => "NotFound",
            Self::HandshakeMismatch(_) => "HandshakeMismatch",
            Self::Unhealthy(_) => "Unhealthy",
        }
    }
}
