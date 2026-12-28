//! The `cfa4-secret/1` messages (CFA4-ACCOUNT-001 §6.2–6.3, step A2.4a): one request or reply is
//! one UTF-8 JSON line of at most [`MAX_LINE`] bytes. No operating-system call here: the socket and
//! the file-descriptor passing are the adapter's job (A2.4b). The secret value is never part of a
//! message (it travels on a passed file descriptor), and neither a reference nor a value appears in
//! an error.

use crate::secret::SecretError;
use crate::{ErrorCode, SecretRef};
use serde::{Deserialize, Serialize};

/// The protocol version this code speaks.
pub const PROTOCOL_VERSION: u32 = 1;
/// The longest message line accepted, in bytes (without the closing newline).
pub const MAX_LINE: usize = 16 * 1024;
/// The most `list` items accepted in a reply.
pub const MAX_ITEMS: usize = 256;
/// The prefix every `put`, `get` and `delete` reference has.
pub const REF_PREFIX: &str = "accounts/";

/// Who is calling (the second part of the broker's caller check; the first is `SO_PEERCRED`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Client {
    #[serde(rename = "cfa4-account")]
    Account,
    #[serde(rename = "cfa4-fetch")]
    Fetch,
}

/// `new`: a new or by-hand replaced token (the broker asks for its own confirmation); `refresh`: the
/// automatic replacement of an existing token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PutMode {
    New,
    Refresh,
}

/// A request line. Unknown fields and unknown operations are refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Hello { v: u32, client: Client },
    Status { v: u32 },
    Put { v: u32, r#ref: SecretRef, mode: PutMode },
    Get { v: u32, r#ref: SecretRef },
    Delete { v: u32, r#ref: SecretRef },
    List { v: u32 },
}

/// The operation a reply answers (the caller knows it: one request at a time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Hello,
    Status,
    Put,
    Get,
    Delete,
    List,
}

/// The closed list of failure codes (`code` of a failed reply).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrokerCode {
    NoSecretStore,
    Locked,
    NotFound,
    Denied,
    Invalid,
    TooLarge,
    Busy,
    Timeout,
    UnsupportedVersion,
}

impl BrokerCode {
    /// How the account client reports it (`not_found` is not an error for `get`, see [`Reply`]).
    pub fn secret_error(self) -> SecretError {
        match self {
            Self::NoSecretStore | Self::Locked => SecretError::NoSecretStore,
            Self::Invalid | Self::TooLarge | Self::UnsupportedVersion => SecretError::Invalid,
            Self::NotFound | Self::Denied | Self::Busy | Self::Timeout => SecretError::Refused,
        }
    }

    /// The event `error.code` it is shown as.
    pub fn event_code(self) -> ErrorCode {
        self.secret_error().code()
    }
}

/// The state of the secret store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreState {
    Absent,
    Locked,
    Open,
}

/// The state of one account in `list`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Connected,
    Expired,
}

/// One `list` item: metadata only, never a value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub r#ref: SecretRef,
    pub state: ItemState,
    /// Unix time in seconds of the last `get`, if any.
    pub last_used: Option<u64>,
}

/// A successful reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// `put`, `delete`, and `get` (the secret is on the passed file descriptor).
    Done,
    Hello {
        max_version: u32,
    },
    Status(StoreState),
    List(Vec<Item>),
}

/// Why a line could not be used. The text never holds a reference, a value or the line itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineError {
    TooLong,
    NotJson,
    Unsupported,
    Invalid,
}

impl LineError {
    pub fn code(self) -> BrokerCode {
        match self {
            Self::TooLong => BrokerCode::TooLarge,
            Self::Unsupported => BrokerCode::UnsupportedVersion,
            Self::NotJson | Self::Invalid => BrokerCode::Invalid,
        }
    }
}

fn parse<T: for<'a> Deserialize<'a>>(line: &[u8]) -> Result<T, LineError> {
    if line.len() > MAX_LINE {
        return Err(LineError::TooLong);
    }
    if line.contains(&b'\n') {
        return Err(LineError::Invalid);
    }
    serde_json::from_slice(line).map_err(|_| LineError::NotJson)
}

fn version_ok(v: u32) -> Result<(), LineError> {
    if v == PROTOCOL_VERSION { Ok(()) } else { Err(LineError::Unsupported) }
}

fn ref_ok(r: &SecretRef) -> Result<(), LineError> {
    if r.is_valid() && r.0.starts_with(REF_PREFIX) { Ok(()) } else { Err(LineError::Invalid) }
}

/// Reads one request line (without the closing newline). The reference rules apply here, so the
/// broker and a test double both refuse a bad reference before doing anything.
pub fn decode_request(line: &[u8]) -> Result<Request, LineError> {
    let req: Request = parse(line)?;
    match &req {
        Request::Hello { v, .. } | Request::Status { v } | Request::List { v } => version_ok(*v)?,
        Request::Put { v, r#ref, .. } | Request::Get { v, r#ref } | Request::Delete { v, r#ref } => {
            version_ok(*v)?;
            ref_ok(r#ref)?;
        }
    }
    Ok(req)
}

/// A request as one line, with the closing newline. A bad reference or version is refused here too.
pub fn encode_request(req: &Request) -> Result<Vec<u8>, LineError> {
    match req {
        Request::Hello { v, .. } | Request::Status { v } | Request::List { v } => version_ok(*v)?,
        Request::Put { v, r#ref, .. } | Request::Get { v, r#ref } | Request::Delete { v, r#ref } => {
            version_ok(*v)?;
            ref_ok(r#ref)?;
        }
    }
    line(&serde_json::to_value(req).map_err(|_| LineError::Invalid)?)
}

fn line(value: &serde_json::Value) -> Result<Vec<u8>, LineError> {
    let mut out = serde_json::to_vec(value).map_err(|_| LineError::Invalid)?;
    if out.len() > MAX_LINE {
        return Err(LineError::TooLong);
    }
    out.push(b'\n');
    Ok(out)
}

/// A reply as one line, with the closing newline. A failed reply carries only the code.
pub fn encode_reply(reply: &Result<Reply, BrokerCode>) -> Result<Vec<u8>, LineError> {
    let value = match reply {
        Err(code) => serde_json::json!({"v": PROTOCOL_VERSION, "ok": false, "code": code}),
        Ok(Reply::Done) => serde_json::json!({"v": PROTOCOL_VERSION, "ok": true}),
        Ok(Reply::Hello { max_version }) => {
            serde_json::json!({"v": PROTOCOL_VERSION, "ok": true, "max_version": max_version})
        }
        Ok(Reply::Status(state)) => serde_json::json!({"v": PROTOCOL_VERSION, "ok": true, "state": state}),
        Ok(Reply::List(items)) => {
            if items.len() > MAX_ITEMS {
                return Err(LineError::TooLong);
            }
            serde_json::json!({"v": PROTOCOL_VERSION, "ok": true, "items": items})
        }
    };
    line(&value)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    v: u32,
    ok: bool,
    code: Option<BrokerCode>,
    max_version: Option<u32>,
    state: Option<StoreState>,
    items: Option<Vec<Item>>,
}

/// Reads one reply line for the operation `op`. A failed reply gives its code; a reply that does
/// not fit the operation is `invalid`.
pub fn decode_reply(line: &[u8], op: Op) -> Result<Reply, BrokerCode> {
    let w: Wire = parse(line).map_err(LineError::code)?;
    if w.v != PROTOCOL_VERSION {
        return Err(BrokerCode::UnsupportedVersion);
    }
    if !w.ok {
        let only_code = w.max_version.is_none() && w.state.is_none() && w.items.is_none();
        return Err(match w.code {
            Some(code) if only_code => code,
            _ => BrokerCode::Invalid,
        });
    }
    if w.code.is_some() {
        return Err(BrokerCode::Invalid);
    }
    if w.items.as_ref().is_some_and(|i| i.len() > MAX_ITEMS) {
        return Err(BrokerCode::TooLarge);
    }
    match (op, w.max_version, w.state, w.items) {
        (Op::Put | Op::Get | Op::Delete, None, None, None) => Ok(Reply::Done),
        (Op::Hello, Some(max_version), None, None) => Ok(Reply::Hello { max_version }),
        (Op::Status, None, Some(state), None) => Ok(Reply::Status(state)),
        (Op::List, None, None, Some(items)) => {
            if items.iter().all(|i| i.r#ref.is_valid() && i.r#ref.0.starts_with(REF_PREFIX)) {
                Ok(Reply::List(items))
            } else {
                Err(BrokerCode::Invalid)
            }
        }
        _ => Err(BrokerCode::Invalid),
    }
}

#[cfg(test)]
mod tests;
