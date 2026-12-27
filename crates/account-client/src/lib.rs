//! The engine's side of the account sign-in (CFA4-ACCOUNT-001, phase A2.1): the types the engine and
//! the `cfa4-account` program share, and the check both sides make. No network code, no secrets.
//!
//! `cfa4-account` signs the user in to their own provider account by the official way (OAuth 2.0
//! authorization code with PKCE, or the device code flow), keeps the token in the secret store and
//! refreshes or revokes it. A [`Request`] names the provider, the endpoints, the hosts they may use,
//! the user's own `client_id` and where the token lives ([`SecretRef`]); it never holds a token, a
//! password, a cookie or a client secret. [`Request::validate`] refuses everything else, and the
//! program does not trust the caller: it runs the same check on what it reads.
//!
//! Every endpoint is checked with [`cfa4_fetch_client::policy::HostPolicy`] against
//! [`Request::allowed_hosts`] (`https`, port 443, no user information, a plain domain name that is
//! exactly in the list), so a provider descriptor cannot point the sign-in at another host.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use cfa4_fetch_client::policy::HostPolicy;
use serde::{Deserialize, Serialize};

/// The largest request the program reads (bytes of JSON).
pub const MAX_REQUEST: u64 = 1 << 20;

/// Most scopes one request asks for.
pub const MAX_SCOPES: usize = 16;

/// Longest scope, client id and secret reference (characters).
pub const MAX_SCOPE_LEN: usize = 128;
pub const MAX_CLIENT_ID_LEN: usize = 256;
pub const MAX_SECRET_REF_LEN: usize = 128;

/// The default and the longest time a sign-in may wait for the user (seconds).
pub const DEFAULT_TIMEOUT_S: u32 = 120;
pub const MAX_TIMEOUT_S: u32 = 900;

/// Exit codes of `cfa4-account` (plan §4).
pub mod exit {
    pub const OK: u8 = 0;
    pub const FAILED: u8 = 1;
    pub const BAD_REQUEST: u8 = 2;
    pub const NOT_CONFINED: u8 = 3;
    pub const CANCELLED: u8 = 4;
}

/// What the program does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Login,
    Refresh,
    Revoke,
}

/// How a sign-in proves the user's consent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Authorization code with PKCE (RFC 7636) over a loopback redirect.
    Oauth2Pkce,
    /// The device authorization grant (RFC 8628).
    DeviceCode,
}

/// A place in the secret store (a name, never a value): 1 to [`MAX_SECRET_REF_LEN`] characters of
/// `a-z`, `0-9`, `:`, `.`, `_`, `-` and `/`, not starting or ending with `/`, no empty or `..`
/// part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretRef(pub String);

impl SecretRef {
    pub fn is_valid(&self) -> bool {
        let s = self.0.as_str();
        !s.is_empty()
            && s.len() <= MAX_SECRET_REF_LEN
            && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b':' | b'.' | b'_' | b'-' | b'/'))
            && s.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
    }
}

/// The addresses of the provider's sign-in endpoints (the provider descriptor's `[auth]` table).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoints {
    pub authorize_url: Option<String>,
    pub device_authorization_url: Option<String>,
    pub token_url: Option<String>,
    pub revoke_url: Option<String>,
}

/// One request to `cfa4-account`, a single JSON document on its standard input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub op: Op,
    /// The provider descriptor's id (`oembed:pelda`).
    pub provider: String,
    /// Needed for a login.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<Method>,
    pub endpoints: Endpoints,
    /// The hosts the descriptor allows: every endpoint is checked against them.
    pub allowed_hosts: Vec<String>,
    /// The user's own application's id (not a secret). Needed for a login or a refresh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Where the provider's client secret is kept, when the user's own application has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret_ref: Option<SecretRef>,
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Where the token is kept.
    pub secret_ref: SecretRef,
    /// How long the program may wait, in seconds ([`DEFAULT_TIMEOUT_S`] when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_s: Option<u32>,
}

/// The closed list of failure kinds (`error.code`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Denied,
    Timeout,
    StateMismatch,
    ProviderError,
    NoSecretStore,
    RefusedByPolicy,
    InvalidResponse,
    InvalidRequest,
    Cancelled,
    NotConfined,
}

/// One line `cfa4-account` writes to its standard output. Nothing here is secret: no token, code,
/// verifier or `state`, and no response body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The GUI opens this address in the system browser (it checks the host again).
    OpenUrl {
        url: String,
    },
    /// The user enters `user_code` at `verification_uri` (device code).
    DeviceCode {
        user_code: String,
        verification_uri: String,
        expires_in: u64,
    },
    Waiting,
    Progress {
        step: String,
    },
    /// Signed in, refreshed or revoked.
    Done {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account_label: Option<String>,
        #[serde(default)]
        scopes: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_utc: Option<String>,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

impl Event {
    /// The event as one line of JSON (without the newline).
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| r#"{"event":"error","code":"invalid_response","message":"unencodable event"}"#.to_string())
    }
}

impl Request {
    /// The wait in seconds.
    pub fn timeout(&self) -> u32 {
        self.timeout_s.unwrap_or(DEFAULT_TIMEOUT_S)
    }

    /// The checks the engine makes before it starts the program and the program makes again: a bad
    /// request starts no process and opens no connection.
    pub fn validate(&self) -> Result<(), String> {
        if !cfa4_external::descriptor::valid_id(&self.provider) {
            return Err(format!("`provider`: {:?} is not a provider id", self.provider));
        }
        if !self.secret_ref.is_valid() {
            return Err("`secret_ref` is not a plain secret name".into());
        }
        if self.client_secret_ref.as_ref().is_some_and(|r| !r.is_valid()) {
            return Err("`client_secret_ref` is not a plain secret name".into());
        }
        if self.client_secret_ref.as_ref() == Some(&self.secret_ref) {
            return Err("`client_secret_ref` and `secret_ref` name the same secret".into());
        }
        if let Some(t) = self.timeout_s
            && !(1..=MAX_TIMEOUT_S).contains(&t)
        {
            return Err(format!("`timeout_s` must be 1 to {MAX_TIMEOUT_S}"));
        }
        if self.scopes.len() > MAX_SCOPES {
            return Err(format!("{} scopes (at most {MAX_SCOPES})", self.scopes.len()));
        }
        for (i, s) in self.scopes.iter().enumerate() {
            if !valid_scope(s) {
                return Err(format!("`scopes[{i}]` is not a scope name"));
            }
            if self.scopes[..i].contains(s) {
                return Err(format!("scope {s:?} named twice"));
            }
        }
        if let Some(id) = &self.client_id
            && !valid_client_id(id)
        {
            return Err("`client_id` is empty, too long or has a space or control character".into());
        }
        let policy = HostPolicy::new(&self.allowed_hosts).map_err(|e| format!("allowed_hosts: {e}"))?;
        let check = |name: &str, url: &Option<String>| -> Result<(), String> {
            match url {
                Some(u) => policy.check_url(u).map(|_| ()).map_err(|e| format!("`endpoints.{name}`: {e}")),
                None => Ok(()),
            }
        };
        check("authorize_url", &self.endpoints.authorize_url)?;
        check("device_authorization_url", &self.endpoints.device_authorization_url)?;
        check("token_url", &self.endpoints.token_url)?;
        check("revoke_url", &self.endpoints.revoke_url)?;
        let need = |what: &str, present: bool| if present { Ok(()) } else { Err(format!("{what} is needed for this request")) };
        let e = &self.endpoints;
        match self.op {
            Op::Login => {
                need("`client_id`", self.client_id.is_some())?;
                need("`token_url`", e.token_url.is_some())?;
                match self.method {
                    Some(Method::Oauth2Pkce) => {
                        need("`endpoints.authorize_url`", e.authorize_url.is_some())?;
                        if e.device_authorization_url.is_some() {
                            return Err("`endpoints.device_authorization_url` does not belong to oauth2_pkce".into());
                        }
                    }
                    Some(Method::DeviceCode) => {
                        need("`endpoints.device_authorization_url`", e.device_authorization_url.is_some())?;
                        if e.authorize_url.is_some() {
                            return Err("`endpoints.authorize_url` does not belong to device_code".into());
                        }
                    }
                    None => return Err("`method` is needed for a login".into()),
                }
            }
            Op::Refresh => {
                need("`client_id`", self.client_id.is_some())?;
                need("`token_url`", e.token_url.is_some())?;
                if self.method.is_some() {
                    return Err("`method` belongs to a login only".into());
                }
            }
            Op::Revoke => {
                if self.method.is_some() {
                    return Err("`method` belongs to a login only".into());
                }
            }
        }
        Ok(())
    }
}

/// A scope token (RFC 6749 §3.3): printable ASCII without a space, `"` or `\`.
fn valid_scope(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_SCOPE_LEN && s.bytes().all(|b| (0x21..=0x7e).contains(&b) && b != b'"' && b != b'\\')
}

/// A client id: printable ASCII without a space.
fn valid_client_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_CLIENT_ID_LEN && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

pub mod broker;
pub mod device;
pub mod pkce;
pub mod secret;

#[cfg(test)]
mod tests;
