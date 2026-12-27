//! Versioned media-host messages. One JSON object per line; pictures travel in a frame ring.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Wire protocol version. Bump on incompatible changes; the host refuses any other version.
pub const PROTOCOL: u32 = 1;

/// Program file name.
pub const PROGRAM: &str = "cfa4-media-host";

/// Environment variable naming the program (tests, development builds).
pub const PROGRAM_ENV: &str = "CFA4_MEDIA_HOST";

/// Longest accepted JSON line (bytes).
pub const MAX_LINE: usize = 1 << 20;

/// Longest media path the host will open.
pub const MAX_PATH: usize = 4096;

/// A request from the engine to the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// Protocol version; must equal [`PROTOCOL`].
    pub v: u32,
    /// Correlation id, copied into the reply.
    pub id: u64,
    /// `hello`, `open`, `frame`, `audio`, `ping`, `close`, or `crash` (tests only).
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring: Option<String>,
    /// Media time in ticks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
}

/// A reply from the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub v: u32,
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Planar f32 audio, one array per channel (bounded by the request).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<Vec<Vec<f32>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
}

impl Request {
    pub fn new(id: u64, op: &str) -> Self {
        Self { v: PROTOCOL, id, op: op.to_string(), path: None, ring: None, time: None, start: None, frames: None, sample_rate: None }
    }

    /// Checks version, op and path bounds. Hostile input is an error, never a panic.
    pub fn validate(&self) -> Result<(), String> {
        if self.v != PROTOCOL {
            return Err(format!("media-host protocol {} is not {PROTOCOL}", self.v));
        }
        match self.op.as_str() {
            "hello" | "ping" | "close" | "crash" | "open" | "frame" | "audio" => {}
            other => return Err(format!("unknown media-host op {other:?}")),
        }
        if let Some(p) = &self.path {
            check_path(p)?;
        }
        if let Some(r) = &self.ring {
            check_path(r)?;
        }
        if self.op == "open" && self.path.as_deref().unwrap_or("").is_empty() {
            return Err("open needs a path".into());
        }
        if let Some(frames) = self.frames
            && frames > 1_920_000
        {
            return Err("audio request is too large".into());
        }
        Ok(())
    }
}

impl Reply {
    pub fn ok(id: u64) -> Self {
        Self {
            v: PROTOCOL,
            id,
            ok: true,
            error: None,
            protocol: None,
            host: None,
            info: None,
            seq: None,
            width: None,
            height: None,
            audio: None,
            sample_rate: None,
        }
    }

    pub fn err(id: u64, error: impl Into<String>) -> Self {
        let mut r = Self::ok(id);
        r.ok = false;
        r.error = Some(error.into());
        r
    }
}

/// Absolute path, no `..`, bounded length.
pub fn check_path(p: &str) -> Result<PathBuf, String> {
    if p.is_empty() || p.len() > MAX_PATH {
        return Err("path is empty or too long".into());
    }
    if p.as_bytes().contains(&0) {
        return Err("path contains a NUL byte".into());
    }
    let path = Path::new(p);
    if !path.is_absolute() {
        return Err(format!("path is not absolute: {p}"));
    }
    if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(format!("path contains '..': {p}"));
    }
    Ok(path.to_path_buf())
}

/// Parse one JSON line into a request.
pub fn parse_request(line: &[u8]) -> Result<Request, String> {
    if line.len() > MAX_LINE {
        return Err("request line is too long".into());
    }
    let req: Request = serde_json::from_slice(line).map_err(|e| format!("unreadable request: {e}"))?;
    req.validate()?;
    Ok(req)
}

/// Parse one JSON line into a reply.
pub fn parse_reply(line: &[u8]) -> Result<Reply, String> {
    if line.len() > MAX_LINE {
        return Err("reply line is too long".into());
    }
    serde_json::from_slice(line).map_err(|e| format!("unreadable reply: {e}"))
}
