//! Core domain types for the CFA4 Secret Broker.
//!
//! Secret bytes are wrapped in SecretBytes (zeroized on drop, redacted in Debug).
//! Metadata and audit structures never carry secret values.

use std::fmt;

use std::time::SystemTime;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::error::{BrokerError, Result};

/// Maximum length of a secret key name (matches cfa4-account-client MAX_SECRET_REF_LEN).
pub const MAX_KEY_LEN: usize = 128;
/// Maximum byte length of a single secret value (64 KiB).
pub const MAX_SECRET_BYTES: usize = 64 * 1024;
/// Maximum byte length of a passphrase (4 KiB).
pub const MAX_PASSPHRASE_BYTES: usize = 4 * 1024;
/// Maximum length of an optional provider identifier.
pub const MAX_PROVIDER_LEN: usize = 128;
/// Maximum length of an optional human-readable label.
pub const MAX_LABEL_LEN: usize = 256;
/// Maximum JSON request line size (64 KiB).
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Maximum JSON response line size (512 KiB — enough for metadata and audit lists).
pub const MAX_RESPONSE_BYTES: usize = 512 * 1024;
/// Default in-memory audit log ring capacity.
pub const DEFAULT_AUDIT_CAPACITY: usize = 1024;

/// Current UTC timestamp formatted as RFC 3339 via chrono.
#[must_use]
pub fn now_rfc3339() -> String {
    DateTime::<Utc>::from(SystemTime::now()).to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// A validated secret key name (never a secret value).
///
/// Format matches cfa4-account-client SecretRef: 1..=128 ASCII characters from
/// a-z, 0-9, :, ., _, -, /, with no empty, . or .. path segments.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretKey(String);

impl SecretKey {
    /// Validate and construct a SecretKey.
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let s = raw.into();
        if Self::is_valid_str(&s) { Ok(Self(s)) } else { Err(BrokerError::InvalidRequest("invalid secret key name".into())) }
    }

    /// Check whether a raw string satisfies the key name grammar.
    #[must_use]
    pub fn is_valid_str(s: &str) -> bool {
        !s.is_empty()
            && s.len() <= MAX_KEY_LEN
            && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b':' | b'.' | b'_' | b'-' | b'/'))
            && s.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
    }

    /// The name of the key of one AI provider endpoint (CFA4-AG-UI-INTEGRATION-001 F6). The
    /// destination is part of the name, so a key stored for one address is not found after the
    /// endpoint was pointed elsewhere.
    pub fn for_ai_provider(endpoint_id: &str, destination: &str) -> Result<Self> {
        let digest = Sha256::new().chain_update(endpoint_id.as_bytes()).chain_update([0]).chain_update(destination.as_bytes()).finalize();
        Self::new(format!("ai-provider/{}", digest.iter().take(16).map(|b| format!("{b:02x}")).collect::<String>()))
    }

    /// Validate an already-deserialized SecretKey.
    pub fn validate(&self) -> Result<()> {
        if Self::is_valid_str(&self.0) { Ok(()) } else { Err(BrokerError::InvalidRequest("invalid secret key name".into())) }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SecretKey").field(&self.0).finish()
    }
}

impl fmt::Display for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Zeroizing wrapper around raw secret bytes.
///
/// Debug always prints <secret>, and the backing allocation is zeroized on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretBytes(Zeroizing<Vec<u8>>);

impl SecretBytes {
    /// Construct validated secret bytes (non-empty and at most MAX_SECRET_BYTES).
    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        let wrapped = Zeroizing::new(bytes);
        if wrapped.is_empty() {
            return Err(BrokerError::InvalidRequest("secret value must not be empty".into()));
        }
        if wrapped.len() > MAX_SECRET_BYTES {
            return Err(BrokerError::InvalidRequest(format!("secret value exceeds {MAX_SECRET_BYTES} bytes")));
        }
        Ok(Self(wrapped))
    }

    /// Construct validated passphrase bytes (non-empty and at most MAX_PASSPHRASE_BYTES).
    pub fn new_passphrase(bytes: Vec<u8>) -> Result<Self> {
        let wrapped = Zeroizing::new(bytes);
        if wrapped.is_empty() {
            return Err(BrokerError::InvalidRequest("passphrase must not be empty".into()));
        }
        if wrapped.len() > MAX_PASSPHRASE_BYTES {
            return Err(BrokerError::InvalidRequest(format!("passphrase exceeds {MAX_PASSPHRASE_BYTES} bytes")));
        }
        Ok(Self(wrapped))
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<secret>")
    }
}

/// Non-secret metadata describing a stored secret entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretMeta {
    pub key: SecretKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub version: u64,
    pub created_at: String,
    pub updated_at: String,
}

/// Validate optional metadata fields (provider and label).
pub fn validate_meta_fields(provider: Option<&str>, label: Option<&str>) -> Result<()> {
    if let Some(p) = provider
        && (p.is_empty() || p.len() > MAX_PROVIDER_LEN || p.chars().any(|c| c.is_control()))
    {
        return Err(BrokerError::InvalidRequest("invalid provider metadata".into()));
    }
    if let Some(l) = label
        && (l.is_empty() || l.len() > MAX_LABEL_LEN || l.chars().any(|c| c.is_control()))
    {
        return Err(BrokerError::InvalidRequest("invalid label metadata".into()));
    }
    Ok(())
}

/// Privilege tier assigned to a connected Unix-socket peer (D-SB1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientRole {
    /// GUI / engine metadata-only client: may call only status, list_meta, audit_log.
    Metadata,
    /// Allowlisted helper binary verified by SO_PEERCRED UID + /proc/<pid>/exe SHA-256.
    Helper,
}

/// Kernel-verified identity of a connected Unix-socket peer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerIdentity {
    pub pid: u32,
    pub uid: u32,
    pub gid: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe_sha256: Option<String>,
}

/// Audited broker operation kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOp {
    Init,
    Status,
    ListMeta,
    AuditLog,
    Unlock,
    Lock,
    AutoLock,
    Lease,
    Put,
    Rotate,
    Delete,
}

/// Outcome recorded in an audit log entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutcome {
    Ok,
    Denied,
    AuthDenied,
    Locked,
    NotFound,
    Error,
}

/// Value-less structured audit record (D-SB2). Never contains any secret bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditEntry {
    pub timestamp: String,
    pub op: AuditOp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_uid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_exe_sha256: Option<String>,
    pub outcome: AuditOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}
