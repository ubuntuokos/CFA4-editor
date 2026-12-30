//! The AgentHost protocol and loop (CFA4-AI-JOBS-001 WP8, D5, owner decision 2026-12-23): the
//! tool calls of an AI job run in a separate, confined process, and **only queries run there**.
//!
//! `cfa4-cli agent-host` loads the project (read-only, no auto-save), confines its own process
//! with the `AgentHost` profile ([`confine`]; no network, no program start, the project
//! read-only) and then answers one JSON line per request ([`serve`]). A query runs on the
//! host's own copy of the project. A writing command (`spec.journal`) is **not run**: the host
//! answers with a [`Reply::Proposal`], so a write can never happen inside the confinement. A
//! `human_only` or unknown command is refused ([`TOOL_DENIED`](crate::ai_tools::TOOL_DENIED)).
//!
//! The client is in the AI repository (`cfa4-agent-host`); the two sides share only these JSON
//! lines, so the wire format below is pinned by the tests. Every line is hostile input: bounded
//! ([`MAX_LINE_BYTES`]), parsed with unknown fields refused, and a bad line is an error reply,
//! never a panic or a lost host.

use std::io::{self, BufRead, Write};

use cfa4_ai_jobs::ToolResult;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Session;
use crate::ai_tools::{TOOL_DENIED, is_human_only, is_writing, run};

/// The longest request or reply line (hostile input bound).
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

/// One tool call sent to the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    /// The request number; the reply carries it back.
    pub id: u64,
    /// The engine command id.
    pub tool: String,
    /// The model's input for it.
    pub input: Value,
}

/// What the host answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "camelCase")]
pub enum Reply {
    /// A query ran (or the call was refused): the result.
    #[serde(rename_all = "camelCase")]
    Result { id: u64, result: ToolResult },
    /// The command writes; the host did not run it. The engine applies it after the approval.
    #[serde(rename_all = "camelCase")]
    Proposal { id: u64, tool: String, input: Value },
}

/// Handles one request on the host's session: a query runs, a writing command becomes a proposal.
pub fn handle(session: &mut Session, request: &Request) -> Reply {
    let id = request.id;
    if !is_human_only(&request.tool) && is_writing(&request.tool) == Some(true) {
        return Reply::Proposal { id, tool: request.tool.clone(), input: request.input.clone() };
    }
    // a query, or a call `run` refuses (human_only, unknown): never a writing command
    Reply::Result { id, result: run(session, &request.tool, &request.input, false) }
}

/// Reads one line of at most [`MAX_LINE_BYTES`]; `None` at the end of the input.
fn read_line(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let (done, used) = {
            let buf = input.fill_buf()?;
            if buf.is_empty() {
                return Ok(if line.is_empty() { None } else { Some(line) });
            }
            match buf.iter().position(|b| *b == b'\n') {
                Some(i) => {
                    line.extend_from_slice(buf.get(..i).unwrap_or_default());
                    (true, i + 1)
                }
                None => {
                    line.extend_from_slice(buf);
                    (false, buf.len())
                }
            }
        };
        input.consume(used);
        if line.len() > MAX_LINE_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
        }
        if done {
            return Ok(Some(line));
        }
    }
}

/// Confines this process with the `AgentHost` profile of `session` (strict: without every
/// protection it needs, the host does not start). Call once, early, before any untrusted input.
pub fn confine(session: &Session) -> Result<cfa4_sandbox::Enforcement, cfa4_sandbox::SandboxError> {
    cfa4_sandbox::apply(&crate::ai_tools::profile(session), cfa4_sandbox::Mode::Strict)
}

/// Serves requests until the input ends: one JSON line in, one JSON line out. A line that is too
/// long ends the host with an error; a line that is not a request gets a refused result (id 0).
pub fn serve(session: &mut Session, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    while let Some(line) = read_line(&mut input)? {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let reply = match serde_json::from_slice::<Request>(&line) {
            Ok(request) => handle(session, &request),
            Err(e) => Reply::Result { id: 0, result: ToolResult { ok: false, output: Value::Null, error: Some(format!("{TOOL_DENIED}: bad request: {e}")) } },
        };
        let mut text = serde_json::to_vec(&reply).map_err(io::Error::other)?;
        text.push(b'\n');
        output.write_all(&text)?;
        output.flush()?;
    }
    Ok(())
}
