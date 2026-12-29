//! Secret Broker client integration for `cfa4-fetch` (CFA4-ACCOUNT-001 §6, D-SB1, D-5).
//!
//! Leases a single secret over `SCM_RIGHTS` sealed `memfd` from `cfa4-secret-broker`, holds the
//! formatted HTTP header value inside a `Zeroizing<String>` buffer (redacted in `Debug`), and
//! enforces D-5: when the broker is unavailable or locked, fails deterministically with
//! `NoSecretStore` / `VaultLocked` and never falls back to another secret store.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::fmt;
use std::path::Path;

use cfa4_fetch_client::AuthLease;
use cfa4_secret_broker::{BrokerClient, BrokerError, ErrorCode, SecretKey, default_socket_path};
use zeroize::Zeroizing;

/// Machine-readable wire code string matching `cfa4_secret_broker::ErrorCode` serde representation.
#[must_use]
pub fn error_code_str(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::NoSecretStore => "no_secret_store",
        ErrorCode::VaultLocked => "vault_locked",
        ErrorCode::WrongPassphrase => "wrong_passphrase",
        ErrorCode::PermissionDenied => "permission_denied",
        ErrorCode::AuthorizationDenied => "authorization_denied",
        ErrorCode::InvalidRequest => "invalid_request",
        ErrorCode::NotFound => "not_found",
        ErrorCode::AlreadyExists => "already_exists",
        ErrorCode::InternalError => "internal_error",
    }
}

/// Structured, value-less error returned when leasing a secret fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokerLeaseError {
    pub code: ErrorCode,
    pub message: String,
}

impl BrokerLeaseError {
    #[must_use]
    pub fn wire_code(&self) -> &'static str {
        error_code_str(self.code)
    }

    fn from_broker(err: &BrokerError) -> Self {
        Self { code: err.code(), message: err.to_string() }
    }
}

impl fmt::Display for BrokerLeaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.wire_code(), self.message)
    }
}

/// A leased HTTP authentication header whose value is zeroized on drop and redacted in `Debug`.
pub struct LeasedAuthHeader {
    header: String,
    value: Zeroizing<String>,
}

impl LeasedAuthHeader {
    #[must_use]
    pub fn header_name(&self) -> &str {
        &self.header
    }

    #[must_use]
    pub fn header_value(&self) -> &str {
        &self.value
    }
}

impl fmt::Debug for LeasedAuthHeader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LeasedAuthHeader").field("header", &self.header).field("value", &"<redacted>").finish()
    }
}

/// Lease a single secret from `cfa4-secret-broker` via `SCM_RIGHTS` sealed `memfd` and format it
/// as a zeroizing HTTP header.
///
/// Enforces D-5: if the broker socket is unconfigured, missing, refused, or locked, returns
/// `ErrorCode::NoSecretStore` / `ErrorCode::VaultLocked` with no fallback.
pub fn lease_auth_header(auth: &AuthLease, socket_override: Option<&Path>) -> Result<LeasedAuthHeader, BrokerLeaseError> {
    auth.validate().map_err(|msg| BrokerLeaseError { code: ErrorCode::InvalidRequest, message: msg })?;
    let key = SecretKey::new(&auth.secret_key).map_err(|e| BrokerLeaseError::from_broker(&e))?;
    let sock = match socket_override {
        Some(p) => p.to_path_buf(),
        None => default_socket_path().ok_or_else(|| BrokerLeaseError {
            code: ErrorCode::NoSecretStore,
            message: "secret broker socket unavailable (D-5: no fallback secret store)".into(),
        })?,
    };
    let client = BrokerClient::new(sock);
    let (_meta, secret_bytes) = client.lease(key).map_err(|e| BrokerLeaseError::from_broker(&e))?;

    // Validate header value safety without ever embedding secret bytes in an error message.
    let raw = secret_bytes.as_bytes();
    if raw.iter().any(|&b| b < 0x20 || b == 0x7f) {
        return Err(BrokerLeaseError {
            code: ErrorCode::InvalidRequest,
            message: "leased secret contains control characters forbidden in HTTP headers".into(),
        });
    }
    let secret_str = std::str::from_utf8(raw)
        .map_err(|_| BrokerLeaseError { code: ErrorCode::InvalidRequest, message: "leased secret is not valid UTF-8 for HTTP header use".into() })?;

    let prefix = auth.prefix.as_deref().unwrap_or("");
    let mut combined = Zeroizing::new(String::with_capacity(prefix.len().saturating_add(secret_str.len())));
    combined.push_str(prefix);
    combined.push_str(secret_str);
    // Drop the raw SecretBytes copy promptly (zeroized on drop).
    drop(secret_bytes);

    Ok(LeasedAuthHeader { header: auth.header.clone(), value: combined })
}

/// Extract the lowercase ASCII host from a URL string for same-host credential scoping.
#[must_use]
pub fn url_host(url: &str) -> Option<String> {
    url.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(str::to_ascii_lowercase))
}

/// Execute a `GET` or `HEAD` request, attaching `auth` ONLY when the request targets the same
/// host as `initial_host` (never forwarding credentials across cross-host redirects).
pub fn call_with_auth(
    agent: &ureq::Agent,
    head: bool,
    url: &str,
    initial_host: Option<&str>,
    auth: Option<&LeasedAuthHeader>,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let same_host = match (initial_host, url_host(url)) {
        (Some(init), Some(cur)) => init.eq_ignore_ascii_case(&cur),
        _ => false,
    };
    if head {
        let mut req = agent.head(url);
        if same_host && let Some(a) = auth {
            req = req.header(a.header_name(), a.header_value());
        }
        req.call()
    } else {
        let mut req = agent.get(url);
        if same_host && let Some(a) = auth {
            req = req.header(a.header_name(), a.header_value());
        }
        req.call()
    }
}
