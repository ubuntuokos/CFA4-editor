//! `cfa4-account` (CFA4-ACCOUNT-001 1.2). This step (A2.4b, A2.4c) holds only the secret store:
//! [`BrokerStore`], the [`SecretStore`] of `cfa4-account-client` over the real Secret Broker
//! (`cfa4-secret-broker`, its `BrokerClient`). The main program (A2.5) follows in its own change.
//!
//! The store keeps no secret and has no fallback: when the broker is missing, locked or refuses, the
//! call fails with the matching [`SecretError`] (plan 6.3). Only references under `accounts/` are
//! served: the broker does not enforce that prefix, so this store does.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod flow;
pub mod http;
pub mod token;

use std::path::PathBuf;

use cfa4_account_client::SecretRef;
use cfa4_account_client::secret::{SecretError, SecretStore, SecretValue};
use cfa4_secret_broker::client::BrokerClient;
use cfa4_secret_broker::error::{BrokerError, ErrorCode};
use cfa4_secret_broker::types::{SecretBytes, SecretKey};

/// Only references below this prefix belong to `cfa4-account`.
pub const REF_PREFIX: &str = "accounts/";

/// The environment variable that overrides the broker socket path (development and tests).
pub const SOCKET_ENV: &str = "CFA4_SECRET_SOCKET";

/// A [`SecretStore`] over the Secret Broker's Unix socket.
pub struct BrokerStore {
    client: BrokerClient,
}

impl BrokerStore {
    /// A store that talks to the broker listening on `socket`.
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self { client: BrokerClient::new(socket.into()) }
    }

    /// A store for the socket named by [`SOCKET_ENV`]; `None` when it is not set (no store).
    pub fn from_env() -> Option<Self> {
        std::env::var_os(SOCKET_ENV).filter(|v| !v.is_empty()).map(Self::new)
    }

    fn key(at: &SecretRef) -> Result<SecretKey, SecretError> {
        if !at.is_valid() || !at.0.starts_with(REF_PREFIX) {
            return Err(SecretError::Invalid);
        }
        SecretKey::new(at.0.clone()).map_err(|_| SecretError::Invalid)
    }
}

/// The broker's error as ours (plan 6.3). No text of the broker error is kept.
fn map(e: &BrokerError) -> SecretError {
    // No broker to talk to (not installed, not running): there is no secret store.
    if matches!(e, BrokerError::Io(_)) {
        return SecretError::NoSecretStore;
    }
    match e.code() {
        ErrorCode::NoSecretStore | ErrorCode::VaultLocked => SecretError::NoSecretStore,
        ErrorCode::InvalidRequest => SecretError::Invalid,
        ErrorCode::WrongPassphrase
        | ErrorCode::PermissionDenied
        | ErrorCode::AuthorizationDenied
        | ErrorCode::AlreadyExists
        | ErrorCode::NotFound
        | ErrorCode::InternalError => SecretError::Refused,
    }
}

impl SecretStore for BrokerStore {
    fn put(&self, at: &SecretRef, value: &SecretValue) -> Result<(), SecretError> {
        let key = Self::key(at)?;
        let bytes = SecretBytes::new(value.expose().to_vec()).map_err(|e| map(&e))?;
        // An existing reference is rotated, a new one is created.
        match self.client.rotate(key.clone(), &bytes, None) {
            Ok(_) => Ok(()),
            Err(e) if e.code() == ErrorCode::NotFound => self.client.put(key, &bytes, None, None, None).map(|_| ()).map_err(|e| map(&e)),
            Err(e) => Err(map(&e)),
        }
    }

    fn get(&self, at: &SecretRef) -> Result<Option<SecretValue>, SecretError> {
        let key = Self::key(at)?;
        match self.client.lease(key) {
            Ok((_, bytes)) => Ok(Some(SecretValue::new(bytes.as_bytes().to_vec()).ok_or(SecretError::Refused)?)),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(map(&e)),
        }
    }

    fn delete(&self, at: &SecretRef) -> Result<(), SecretError> {
        let key = Self::key(at)?;
        match self.client.delete(key, None) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(()),
            Err(e) => Err(map(&e)),
        }
    }
}

#[cfg(test)]
mod tests;
