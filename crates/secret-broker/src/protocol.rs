//! Wire protocol for the CFA4 Secret Broker Unix-socket interface.
//!
//! Strict serde(deny_unknown_fields) on every type guarantees that no secret value or
//! unexpected field can ever be smuggled inside JSON payloads.

use serde::{Deserialize, Serialize};

use crate::error::ErrorCode;
use crate::types::{AuditEntry, ClientRole, SecretKey, SecretMeta};

/// Client-to-broker JSON request (secret values and passphrases travel only via SCM_RIGHTS FDs).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Metadata-only: query lock state, vault availability, secret count, and caller role.
    Status,
    /// Metadata-only: list non-secret metadata for all stored keys.
    ListMeta,
    /// Metadata-only: fetch recent value-less audit log records.
    AuditLog {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    /// Helper-only: unlock the vault using a passphrase passed via 1 SCM_RIGHTS FD.
    Unlock,
    /// Metadata or Helper: lock the vault immediately and zeroize decrypted memory.
    Lock,
    /// Helper-only: lease a single secret via 1 SCM_RIGHTS sealed memfd in the response.
    Lease { key: SecretKey },
    /// Helper-only + Authorizer: store/replace a secret (secret via FD #0, optional confirm passphrase via FD #1).
    Put {
        key: SecretKey,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// Helper-only + Authorizer: rotate an existing secret (new secret via FD #0, optional confirm passphrase via FD #1).
    Rotate { key: SecretKey },
    /// Helper-only + Authorizer: delete an existing secret (optional confirm passphrase via FD #0).
    Delete { key: SecretKey },
}

/// Non-secret status summary returned by the Status operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrokerStatus {
    pub locked: bool,
    pub vault_exists: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_count: Option<usize>,
    pub idle_timeout_secs: u64,
    pub role: ClientRole,
}

/// Successful payload inside Response::Ok (never contains secret bytes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResponseData {
    Status {
        status: BrokerStatus,
    },
    MetaList {
        items: Vec<SecretMeta>,
    },
    AuditLog {
        entries: Vec<AuditEntry>,
    },
    Unlocked,
    Locked,
    /// Metadata for the leased secret; the secret bytes themselves arrive in SCM_RIGHTS FD #0.
    Leased {
        meta: SecretMeta,
    },
    Stored {
        meta: SecretMeta,
    },
    Deleted {
        key: SecretKey,
    },
}

/// Broker-to-client JSON response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Ok { data: ResponseData },
    Err { code: ErrorCode, message: String },
}
