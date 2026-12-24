// SPDX-License-Identifier: GPL-3.0-or-later
use thiserror::Error;

/// Why a request was refused. Nothing has run when one of these is returned (CLI exit code 2).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Reject {
    /// Not JSON, too big, wrong shape or an unknown key.
    #[error("malformed request: {0}")]
    Malformed(String),
    /// The operation is not on the allow-list.
    #[error("operation `{0}` is not allowed")]
    UnknownOperation(String),
    /// A parameter key the operation does not accept.
    #[error("{op}: parameter `{key}` is not allowed")]
    UnknownParam { op: &'static str, key: String },
    /// A parameter value of the wrong type or outside its range.
    #[error("{op}: parameter `{key}`: {reason}")]
    BadParam { op: &'static str, key: String, reason: String },
    /// A path that breaks the path rules.
    #[error("{what}: {reason}")]
    Path { what: &'static str, reason: String },
    /// A limit (count, size, time) was exceeded or a required part is missing.
    #[error("{0}")]
    Limit(String),
}

impl Reject {
    /// A stable `error.kind` for the JSON result.
    pub fn kind(&self) -> &'static str {
        match self {
            Reject::Malformed(_) => "malformed_request",
            Reject::UnknownOperation(_) => "unknown_operation",
            Reject::UnknownParam { .. } => "unknown_param",
            Reject::BadParam { .. } => "bad_param",
            Reject::Path { .. } => "path_rejected",
            Reject::Limit(_) => "limit",
        }
    }

    /// The operation and the parameter key the refusal is about, where it names them (for the Qt6 panel's texts).
    pub fn subject(&self) -> (Option<&str>, Option<&str>) {
        match self {
            Reject::UnknownOperation(op) => (Some(op.as_str()), None),
            Reject::UnknownParam { op, key } | Reject::BadParam { op, key, .. } => (Some(op), Some(key.as_str())),
            _ => (None, None),
        }
    }
}
