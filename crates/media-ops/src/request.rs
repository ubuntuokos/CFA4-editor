// SPDX-License-Identifier: GPL-3.0-or-later
//! The JSON request. Hostile input: bounded in size, unknown keys refused.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Reject;

pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
pub const MAX_READ_ROOTS: usize = 16;
pub const DEFAULT_TIMEOUT_SECONDS: u64 = 30 * 60;
pub const MAX_TIMEOUT_SECONDS: u64 = 6 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Request {
    pub operation: String,
    /// Absolute paths of existing files.
    #[serde(default)]
    pub inputs: Vec<String>,
    /// Absolute path of the new output file (directly in `workDir`).
    #[serde(default)]
    pub output: Option<String>,
    /// camelCase keys, see the catalog.
    #[serde(default)]
    pub params: Map<String, Value>,
    /// Directories the inputs may be in (the project's media folders).
    #[serde(default)]
    pub read_roots: Vec<String>,
    /// The only place the adapter writes to.
    pub work_dir: String,
    #[serde(default)]
    pub timeout_seconds: Option<u64>,
}

impl Request {
    /// Parse and bound-check a request.
    pub fn parse(json: &str) -> Result<Request, Reject> {
        if json.len() > MAX_REQUEST_BYTES {
            return Err(Reject::Limit(format!("the request is {} bytes, the limit is {MAX_REQUEST_BYTES}", json.len())));
        }
        let req: Request = serde_json::from_str(json).map_err(|e| {
            // A lone surrogate escape (`\udce9`) is how a file name that is not Unicode arrives from a UI that
            // escapes it (plan I18N-5, L8): the name is refused as a path, not as a broken request.
            if e.is_syntax() && e.to_string().contains("surrogate") {
                Reject::Path { what: "path", reason: "a file name that is not valid UTF-8 cannot be used; rename the file".into() }
            } else {
                Reject::Malformed(e.to_string())
            }
        })?;
        if req.read_roots.len() > MAX_READ_ROOTS {
            return Err(Reject::Limit(format!("{} readRoots, the limit is {MAX_READ_ROOTS}", req.read_roots.len())));
        }
        Ok(req)
    }

    /// The time limit: the default 30 minutes, at most 6 hours, never 0 (no unlimited runs).
    pub fn timeout(&self) -> Result<u64, Reject> {
        match self.timeout_seconds {
            None => Ok(DEFAULT_TIMEOUT_SECONDS),
            Some(t) if (1..=MAX_TIMEOUT_SECONDS).contains(&t) => Ok(t),
            Some(t) => Err(Reject::Limit(format!("timeoutSeconds {t} is outside 1..={MAX_TIMEOUT_SECONDS}"))),
        }
    }
}
