//! The engine side of the AI job tool calls (CFA4-AI-JOBS-001 WP8, D-B, D5): one engine command
//! per tool call, and the `AgentHost` sandbox profile the host process runs in.
//!
//! The AgentHost process (`cfa4-cli agent-host`, [`crate::agent_host`]) runs **only queries**.
//! A `human_only` command and an unknown command are refused here; a writing command is never
//! run in the host (the host answers with a proposal, the engine applies it after the person's
//! approval). [`run`] keeps the same rule for the `approved` flag, so a caller that has the
//! person's approval is the only one that can pass `true`.
//!
//! This is the editor's own binding. The AI repository has its own copy next to the
//! `cfa4-ai-jobs` loop; the two meet only on the JSON-line protocol ([`crate::agent_host`]) and
//! on the stable refusal code [`TOOL_DENIED`].

use cfa4_ai_jobs::ToolResult;
use cfa4_ai_jobs::step::MAX_ERROR_CHARS;
use serde_json::Value;

use crate::Session;
use crate::commands;
use crate::security;

/// The stable code of a refused tool call (`AiJobsError::ToolDenied`).
pub const TOOL_DENIED: &str = "AIJOB_TOOL_DENIED";

/// Commands an agent may never call from the host although they are not `human_only`: they
/// change what AI jobs exist, and the host has no job queue of its own to change.
const HOST_NEVER: &[&str] = &["ai.job.submit", "ai.job.cancel"];

/// Whether `tool` is a `human_only` command (ADR-0026, R5.12; the registry's own list).
pub fn is_human_only(tool: &str) -> bool {
    commands::is_human_only(tool)
}

/// The sandbox profile an AI job's tool calls run in (D5): the `AgentHost` kind.
pub fn profile(s: &Session) -> cfa4_sandbox::Profile {
    cfa4_sandbox::Profile::for_process(cfa4_sandbox::ProcessKind::AgentHost, &security::context(s))
}

fn denied(reason: impl std::fmt::Display) -> ToolResult {
    ToolResult { ok: false, output: Value::Null, error: Some(format!("{TOOL_DENIED}: {reason}")) }
}

fn truncated(text: String) -> String {
    if text.chars().count() <= MAX_ERROR_CHARS {
        return text;
    }
    text.chars().take(MAX_ERROR_CHARS).collect()
}

/// Whether `tool` is a writing command: it is recorded in the command journal (`spec.journal`).
/// `None` for an unknown tool.
pub fn is_writing(tool: &str) -> Option<bool> {
    commands::find(tool).map(|spec| spec.journal)
}

/// Runs one engine command for an AI job and returns its result as a [`ToolResult`].
///
/// A `human_only` command is refused, and so is an unknown tool. A writing command (`journal`)
/// is refused unless `approved` is true. A failed command is `ok: false` with its error text,
/// cut to `MAX_ERROR_CHARS`; it is not an error of the run.
pub fn run(s: &mut Session, tool: &str, input: &Value, approved: bool) -> ToolResult {
    if is_human_only(tool) {
        return denied(format_args!("`{tool}` is a human_only command; an agent cannot call it"));
    }
    if HOST_NEVER.contains(&tool) {
        return denied(format_args!("`{tool}` is not a tool call of an AI job"));
    }
    let Some(writing) = is_writing(tool) else {
        return denied(format_args!("unknown tool `{tool}`"));
    };
    if writing && !approved {
        return denied(format_args!("`{tool}` is a writing command and needs approval"));
    }
    match s.execute(tool, input.clone()) {
        Ok(output) => ToolResult { ok: true, output, error: None },
        Err(e) => ToolResult { ok: false, output: Value::Null, error: Some(truncated(e.to_string())) },
    }
}
