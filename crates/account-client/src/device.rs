//! The device-code state machine (RFC 8628, CFA4-ACCOUNT-001 §5.2), without network or clock: the
//! caller passes the current time in whole seconds, so the logic is tested without waiting.
//! `device_code` never appears in `Debug` output or in an error text.

use crate::ErrorCode;
use serde::Deserialize;
use std::fmt;

/// The interval used when the provider gives none (RFC 8628 §3.2).
pub const DEFAULT_INTERVAL: u64 = 5;
/// `slow_down` adds this many seconds (RFC 8628 §3.5).
pub const SLOW_DOWN_STEP: u64 = 5;
/// The longest poll interval kept, whatever the provider asks.
pub const MAX_INTERVAL: u64 = 300;
/// The longest device authorization response read.
pub const MAX_RESPONSE: usize = 64 * 1024;
const MAX_FIELD: usize = 2048;

/// The provider's answer to the device authorization request, validated.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceCode {
    device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

impl DeviceCode {
    /// The secret code of the polling requests.
    pub fn device_code(&self) -> &str {
        &self.device_code
    }
}

impl fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceCode")
            .field("device_code", &"<secret>")
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("expires_in", &self.expires_in)
            .field("interval", &self.interval)
            .finish()
    }
}

#[derive(Deserialize)]
struct RawDevice {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default)]
    interval: Option<u64>,
}

fn printable(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_FIELD && s.chars().all(|c| !c.is_control())
}

/// Reads the device authorization response: JSON of at most [`MAX_RESPONSE`] bytes with
/// `device_code`, `user_code`, an `https` `verification_uri` and `expires_in` (1 second to 1 day).
pub fn parse_device_response(body: &[u8]) -> Result<DeviceCode, ErrorCode> {
    if body.len() > MAX_RESPONSE {
        return Err(ErrorCode::InvalidResponse);
    }
    let raw: RawDevice = serde_json::from_slice(body).map_err(|_| ErrorCode::InvalidResponse)?;
    let ok = printable(&raw.device_code)
        && printable(&raw.user_code)
        && printable(&raw.verification_uri)
        && raw.verification_uri.starts_with("https://")
        && (1..=86_400).contains(&raw.expires_in);
    if !ok {
        return Err(ErrorCode::InvalidResponse);
    }
    let interval = raw.interval.filter(|i| *i > 0).unwrap_or(DEFAULT_INTERVAL).min(MAX_INTERVAL);
    Ok(DeviceCode { device_code: raw.device_code, user_code: raw.user_code, verification_uri: raw.verification_uri, expires_in: raw.expires_in, interval })
}

/// What one polling request answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A token came back (the caller has validated and stored it).
    Token,
    Pending,
    SlowDown,
    Denied,
    Expired,
    /// Any other error code or an unreadable answer.
    Failed,
}

/// Maps the `error` field of a token endpoint answer (RFC 8628 §3.5).
pub fn answer_from_error(error: &str) -> Answer {
    match error {
        "authorization_pending" => Answer::Pending,
        "slow_down" => Answer::SlowDown,
        "access_denied" => Answer::Denied,
        "expired_token" => Answer::Expired,
        _ => Answer::Failed,
    }
}

/// What to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Poll again at this time (seconds, the clock the caller uses).
    PollAt(u64),
    /// Signed in.
    Done,
    /// Stop with this error.
    Stop(ErrorCode),
}

/// The state of one device-code flow.
#[derive(Clone, Debug)]
pub struct DeviceFlow {
    interval: u64,
    deadline: u64,
    next_poll: u64,
}

impl DeviceFlow {
    /// Starts at `now`; the flow ends at the earlier of the code's lifetime and `timeout_s`. The
    /// first poll is one interval away.
    pub fn new(now: u64, code: &DeviceCode, timeout_s: u64) -> Self {
        let span = code.expires_in.min(timeout_s);
        DeviceFlow { interval: code.interval, deadline: now.saturating_add(span), next_poll: now.saturating_add(code.interval) }
    }

    /// The current wait between polls.
    pub fn interval(&self) -> u64 {
        self.interval
    }

    /// When the next poll is due.
    pub fn next_poll(&self) -> u64 {
        self.next_poll
    }

    /// The first step: when to poll first (or the timeout when even that is too late).
    pub fn first(&self) -> Next {
        self.schedule(self.next_poll)
    }

    fn schedule(&self, at: u64) -> Next {
        if at >= self.deadline { Next::Stop(ErrorCode::Timeout) } else { Next::PollAt(at) }
    }

    /// Feeds the answer of the poll made at `now`.
    pub fn on_answer(&mut self, now: u64, answer: Answer) -> Next {
        match answer {
            Answer::Token => Next::Done,
            Answer::Denied => Next::Stop(ErrorCode::Denied),
            Answer::Expired => Next::Stop(ErrorCode::Timeout),
            Answer::Failed => Next::Stop(ErrorCode::ProviderError),
            Answer::Pending | Answer::SlowDown => {
                if answer == Answer::SlowDown {
                    self.interval = self.interval.saturating_add(SLOW_DOWN_STEP).min(MAX_INTERVAL);
                }
                self.next_poll = now.saturating_add(self.interval);
                self.schedule(self.next_poll)
            }
        }
    }
}

#[cfg(test)]
mod tests;
