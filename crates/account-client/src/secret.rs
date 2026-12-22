//! The secret store behind a trait (CFA4-ACCOUNT-001 §6, step A2.4). The real client of the secret
//! broker (Unix socket, `SO_PEERCRED`) comes when its protocol is in the repository; until then
//! everything works against this trait and an in-memory store for tests. There is no fallback:
//! without a store the answer is [`SecretError::NoSecretStore`] and the token is lost, never kept
//! anywhere else. A secret value never appears in `Debug` output or in an error text.

use crate::{ErrorCode, SecretRef};
use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use zeroize::Zeroizing;

/// The longest secret value accepted (a token or a client secret).
pub const MAX_SECRET_LEN: usize = 16 * 1024;

/// A secret value; the bytes are zeroed when it is dropped, and `Debug` shows nothing of it.
pub struct SecretValue(Zeroizing<Vec<u8>>);

impl SecretValue {
    /// `None` when the value is empty or longer than [`MAX_SECRET_LEN`].
    pub fn new(bytes: Vec<u8>) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_SECRET_LEN {
            return None;
        }
        Some(Self(Zeroizing::new(bytes)))
    }

    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl Clone for SecretValue {
    fn clone(&self) -> Self {
        Self(Zeroizing::new(self.0.to_vec()))
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(..)")
    }
}

/// Why a store call failed (no value, no name in the text).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretError {
    /// There is no usable secret store: the user installs one in the settings.
    NoSecretStore,
    /// The reference or the value is not valid.
    Invalid,
    /// The store refused the call.
    Refused,
}

impl SecretError {
    /// The event `error.code` this failure is reported as.
    pub fn code(self) -> ErrorCode {
        match self {
            Self::NoSecretStore => ErrorCode::NoSecretStore,
            Self::Invalid => ErrorCode::InvalidRequest,
            Self::Refused => ErrorCode::RefusedByPolicy,
        }
    }
}

/// One secret at a time, by reference.
pub trait SecretStore {
    fn put(&self, at: &SecretRef, value: &SecretValue) -> Result<(), SecretError>;
    /// `Ok(None)` when nothing is stored there.
    fn get(&self, at: &SecretRef) -> Result<Option<SecretValue>, SecretError>;
    fn delete(&self, at: &SecretRef) -> Result<(), SecretError>;
}

/// The store used when none is installed: every call answers [`SecretError::NoSecretStore`].
#[derive(Clone, Copy, Debug, Default)]
pub struct NoStore;

impl SecretStore for NoStore {
    fn put(&self, _: &SecretRef, _: &SecretValue) -> Result<(), SecretError> {
        Err(SecretError::NoSecretStore)
    }
    fn get(&self, _: &SecretRef) -> Result<Option<SecretValue>, SecretError> {
        Err(SecretError::NoSecretStore)
    }
    fn delete(&self, _: &SecretRef) -> Result<(), SecretError> {
        Err(SecretError::NoSecretStore)
    }
}

/// An in-memory store for tests and for the end-to-end test with a fake provider.
#[derive(Debug, Default)]
pub struct MemoryStore {
    items: Mutex<HashMap<String, SecretValue>>,
}

impl MemoryStore {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, SecretValue>> {
        // A poisoned lock is not fatal: the map itself is always in a valid state.
        self.items.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl SecretStore for MemoryStore {
    fn put(&self, at: &SecretRef, value: &SecretValue) -> Result<(), SecretError> {
        if !at.is_valid() {
            return Err(SecretError::Invalid);
        }
        self.map().insert(at.0.clone(), value.clone());
        Ok(())
    }
    fn get(&self, at: &SecretRef) -> Result<Option<SecretValue>, SecretError> {
        if !at.is_valid() {
            return Err(SecretError::Invalid);
        }
        Ok(self.map().get(&at.0).cloned())
    }
    fn delete(&self, at: &SecretRef) -> Result<(), SecretError> {
        if !at.is_valid() {
            return Err(SecretError::Invalid);
        }
        self.map().remove(&at.0);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
