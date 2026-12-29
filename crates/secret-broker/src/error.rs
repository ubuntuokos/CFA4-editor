//! Error types and wire error codes for the CFA4 Secret Broker.
//!
//! No error variant or Display implementation ever embeds secret material.

use serde::{Deserialize, Serialize};

/// Machine-readable wire error code returned by the Secret Broker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Vault is unavailable, uninitialized, or inaccessible (D-5: no fallback).
    NoSecretStore,
    /// Vault exists on disk and is currently locked.
    VaultLocked,
    /// Wrong passphrase, tampered ciphertext, or damaged vault header.
    WrongPassphrase,
    /// Caller failed SO_PEERCRED UID check, exe SHA-256 allowlist, or role check.
    PermissionDenied,
    /// Broker-side write authorization (polkit / passphrase confirmation) denied the change.
    AuthorizationDenied,
    /// Malformed request, unknown field, invalid key name, or missing required FD.
    InvalidRequest,
    /// Requested secret key does not exist in the vault.
    NotFound,
    /// Secret key already exists when creation-only semantics were required.
    AlreadyExists,
    /// Unexpected internal or I/O error (never contains secret values).
    InternalError,
}

/// Errors produced by the Secret Broker library and client.
#[derive(Debug, thiserror::Error)]
pub enum BrokerError {
    #[error("secret store unavailable: {0}")]
    NoSecretStore(String),
    #[error("vault is locked")]
    VaultLocked,
    #[error("wrong passphrase or damaged vault")]
    WrongPassphrase,
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("authorization denied: {0}")]
    AuthorizationDenied(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("secret not found: {0}")]
    NotFound(String),
    #[error("secret already exists: {0}")]
    AlreadyExists(String),
    #[error("internal error: {0}")]
    Internal(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl BrokerError {
    /// Map this error to a stable wire ErrorCode.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::NoSecretStore(_) => ErrorCode::NoSecretStore,
            Self::VaultLocked => ErrorCode::VaultLocked,
            Self::WrongPassphrase => ErrorCode::WrongPassphrase,
            Self::PermissionDenied(_) => ErrorCode::PermissionDenied,
            Self::AuthorizationDenied(_) => ErrorCode::AuthorizationDenied,
            Self::InvalidRequest(_) => ErrorCode::InvalidRequest,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::AlreadyExists(_) => ErrorCode::AlreadyExists,
            Self::Internal(_) | Self::Io(_) => ErrorCode::InternalError,
        }
    }

    /// Construct a BrokerError from a wire ErrorCode and message.
    #[must_use]
    pub fn from_wire(code: ErrorCode, message: String) -> Self {
        match code {
            ErrorCode::NoSecretStore => Self::NoSecretStore(message),
            ErrorCode::VaultLocked => Self::VaultLocked,
            ErrorCode::WrongPassphrase => Self::WrongPassphrase,
            ErrorCode::PermissionDenied => Self::PermissionDenied(message),
            ErrorCode::AuthorizationDenied => Self::AuthorizationDenied(message),
            ErrorCode::InvalidRequest => Self::InvalidRequest(message),
            ErrorCode::NotFound => Self::NotFound(message),
            ErrorCode::AlreadyExists => Self::AlreadyExists(message),
            ErrorCode::InternalError => Self::Internal(message),
        }
    }
}

pub type Result<T> = std::result::Result<T, BrokerError>;
