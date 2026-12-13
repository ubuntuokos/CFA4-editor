// SPDX-License-Identifier: GPL-3.0-or-later
//! The result of one skill run, mapped to CFA4's error model (plan "Hibakép", F2 step 1).
//!
//! The skill prints one JSON document on stdout: `status: completed` on success, `status: failed` and an
//! `error` object (`kind`, `message`, optional `reason`, `hint`) otherwise (contract `json_output`).
//! Its output is hostile input: bounded, and anything unreadable becomes an error result, never a panic.

use serde::Serialize;
use serde_json::Value;

/// The most stdout the adapter reads back (the skill's JSON is a few KB; a contact-sheet report more).
pub const MAX_STDOUT_BYTES: usize = 16 * 1024 * 1024;

/// CFA4's `error.kind` of a run that did not complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The skill refused or could not use the input or arguments.
    Failed,
    /// The tool ran, but its result failed the requested check; the result is still delivered.
    VerificationFailed,
    Timeout,
    Cancelled,
    /// FFmpeg or ffprobe is missing on the child's `PATH`.
    MissingTool,
    /// Unreadable, oversized or contradictory output of the skill, or an output that is missing.
    MalformedOutput,
    /// A source file changed during the run (AC-03): nothing is committed.
    SourceChanged,
    /// The memory budget was exceeded and the group was stopped.
    ResourceLimit,
}

/// How the process ended, as the runner saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    /// Ended by a signal.
    Signal,
    /// The runner stopped it: the time limit.
    TimedOut,
    /// The runner stopped it: the user cancelled.
    Cancelled,
    /// The runner stopped it: the process group used more memory than its budget.
    OverMemory,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// `true`: the output may be committed.
    pub completed: bool,
    pub kind: Option<Kind>,
    pub message: String,
    /// The skill's own `error.kind` and `reason`, kept for the log.
    pub skill_kind: Option<String>,
    pub skill_reason: Option<String>,
    /// The skill's JSON result (also on a verification failure, which carries its rows).
    pub result: Option<Value>,
}

fn fail(kind: Kind, message: impl Into<String>) -> Outcome {
    Outcome { completed: false, kind: Some(kind), message: message.into(), skill_kind: None, skill_reason: None, result: None }
}

/// Map the end of a run and its stdout to an [`Outcome`].
/// `bare_ok`: the operation (`probe`) prints its measurement as a bare JSON object without `status`.
pub fn classify(exit: Exit, stdout: &[u8], bare_ok: bool) -> Outcome {
    match exit {
        Exit::TimedOut => return fail(Kind::Timeout, "the time limit was reached and the process group was stopped"),
        Exit::Cancelled => return fail(Kind::Cancelled, "cancelled; the process group was stopped"),
        Exit::OverMemory => return fail(Kind::ResourceLimit, "the memory budget was exceeded and the process group was stopped"),
        Exit::Signal => return fail(Kind::Cancelled, "the process was ended by a signal"),
        Exit::Code(_) => {}
    }
    let Exit::Code(code) = exit else { return fail(Kind::MalformedOutput, "unreachable exit state") };
    if stdout.len() > MAX_STDOUT_BYTES {
        return fail(Kind::MalformedOutput, format!("the skill printed more than {MAX_STDOUT_BYTES} bytes"));
    }
    let doc: Option<Value> = serde_json::from_slice(stdout).ok();
    let status = doc.as_ref().and_then(|d| d.get("status")).and_then(Value::as_str);
    let error = doc.as_ref().and_then(|d| d.get("error"));
    let text = |v: Option<&Value>, key: &str| v.and_then(|e| e.get(key)).and_then(Value::as_str).map(|s| s.chars().take(2000).collect::<String>());

    match (code, status) {
        (0, Some("completed")) => Outcome { completed: true, kind: None, message: String::new(), skill_kind: None, skill_reason: None, result: doc },
        (0, None) if bare_ok && doc.as_ref().is_some_and(Value::is_object) => {
            Outcome { completed: true, kind: None, message: String::new(), skill_kind: None, skill_reason: None, result: doc }
        }
        (0, _) => fail(Kind::MalformedOutput, "exit 0, but no `status: completed` document on stdout"),
        (_, Some("failed")) | (_, Some("completed")) => {
            let skill_kind = text(error, "kind");
            let kind = match skill_kind.as_deref() {
                Some("verification") => Kind::VerificationFailed,
                Some("timeout") => Kind::Timeout,
                Some("interrupted") => Kind::Cancelled,
                Some("missing_tool") => Kind::MissingTool,
                Some("ffmpeg" | "input" | "output") => Kind::Failed,
                _ => Kind::Failed,
            };
            // `completed` next to a non-zero code is a contradiction: nothing is committed
            let message = text(error, "message").unwrap_or_else(|| format!("the skill failed with exit code {code}"));
            Outcome { completed: false, kind: Some(kind), message, skill_kind, skill_reason: text(error, "reason"), result: doc }
        }
        (_, _) => match code {
            124 => fail(Kind::Timeout, "the skill reported a timeout (exit 124)"),
            127 => fail(Kind::MissingTool, "ffmpeg or ffprobe is not on PATH (exit 127)"),
            130 | 143 => fail(Kind::Cancelled, format!("the skill was interrupted (exit {code})")),
            _ => fail(Kind::Failed, format!("the skill failed with exit code {code} and printed no readable error")),
        },
    }
}
