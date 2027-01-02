//! The token endpoint's answer (CFA4-ACCOUNT-001 §5.1 step 6) and the document kept in the secret
//! store. Nothing here touches the network. A token never appears in `Debug` output or an error.

use std::fmt;

use cfa4_account_client::ErrorCode;
use chrono::{DateTime, SecondsFormat};
use serde::{Deserialize, Serialize};

const MAX_TOKEN: usize = 8 * 1024;
const MAX_SCOPE: usize = 2048;
/// The longest lifetime taken from the provider (ten years).
const MAX_EXPIRES_IN: u64 = 315_360_000;

/// What is kept under the `secret_ref`: one JSON document.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_utc: Option<String>,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tokens")
            .field("access_token", &"<secret>")
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "<secret>"))
            .finish_non_exhaustive()
    }
}

impl Tokens {
    /// The scopes as a list.
    pub fn scopes(&self) -> Vec<String> {
        self.scope.as_deref().map(|s| s.split(' ').filter(|p| !p.is_empty()).map(str::to_string).collect()).unwrap_or_default()
    }

    /// The document for the secret store.
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self).ok()
    }

    /// Reads a stored document.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok().filter(|t: &Tokens| valid_token(&t.access_token))
    }
}

fn valid_token(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_TOKEN && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

#[derive(Deserialize)]
struct Raw {
    access_token: String,
    token_type: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    scope: Option<String>,
}

/// Reads a successful token answer at unix time `now` (seconds): JSON, `token_type` bearer,
/// a printable `access_token`, optional `refresh_token`, `expires_in` and `scope`.
pub fn parse_token_response(body: &[u8], now: u64) -> Result<Tokens, ErrorCode> {
    let raw: Raw = serde_json::from_slice(body).map_err(|_| ErrorCode::InvalidResponse)?;
    if !raw.token_type.eq_ignore_ascii_case("bearer") || !valid_token(&raw.access_token) {
        return Err(ErrorCode::InvalidResponse);
    }
    if raw.refresh_token.as_deref().is_some_and(|r| !valid_token(r)) {
        return Err(ErrorCode::InvalidResponse);
    }
    if raw.scope.as_deref().is_some_and(|s| s.len() > MAX_SCOPE || s.chars().any(|c| c.is_control())) {
        return Err(ErrorCode::InvalidResponse);
    }
    let expires_utc = raw.expires_in.map(|e| {
        let at = now.saturating_add(e.min(MAX_EXPIRES_IN));
        DateTime::from_timestamp(i64::try_from(at).unwrap_or(i64::MAX), 0).map(|d| d.to_rfc3339_opts(SecondsFormat::Secs, true)).unwrap_or_default()
    });
    Ok(Tokens { access_token: raw.access_token, refresh_token: raw.refresh_token, scope: raw.scope, expires_utc: expires_utc.filter(|s| !s.is_empty()) })
}

/// The `error` field of a failed token answer, when there is one.
pub fn error_field(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct E {
        error: String,
    }
    serde_json::from_slice::<E>(body).ok().map(|e| e.error).filter(|e| e.len() <= 64)
}
