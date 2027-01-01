//! The AgentHost protocol (CFA4-AI-JOBS-001 WP8): queries run, a writing command is a proposal
//! and never runs, human_only and unknown commands are refused, bad input is an error reply.

use crate::Session;
use crate::agent_host::{MAX_LINE_BYTES, Reply, Request, handle, serve};
use crate::ai_tools::{TOOL_DENIED, profile};
use serde_json::{Value, json};
use std::io::Cursor;

fn req(id: u64, tool: &str, input: Value) -> Request {
    Request { id, tool: tool.into(), input }
}

fn result(r: Reply) -> (u64, bool, Option<String>, Value) {
    match r {
        Reply::Result { id, result } => (id, result.ok, result.error, result.output),
        Reply::Proposal { .. } => panic!("expected a result"),
    }
}

#[test]
fn a_query_runs_on_the_host_session() {
    let mut s = Session::default();
    let (id, ok, err, out) = result(handle(&mut s, &req(7, "security.status", json!({}))));
    assert!((id, ok, err) == (7, true, None));
    assert!(out["support"]["seccomp"].is_boolean(), "{out}");
}

#[test]
fn a_writing_command_is_a_proposal_and_never_runs() {
    let mut s = Session::default();
    let r = handle(&mut s, &req(1, "file.openDemoProject", json!({})));
    assert_eq!(r, Reply::Proposal { id: 1, tool: "file.openDemoProject".into(), input: json!({}) });
    assert!(s.journal.is_empty() && s.history.undo.is_empty(), "nothing ran in the host");
}

#[test]
fn human_only_unknown_and_job_commands_are_refused() {
    let mut s = Session::default();
    for tool in ["ai.job.approve", "expr.approve", "no.such.command", "ai.job.submit", "ai.job.cancel"] {
        let (_, ok, err, _) = result(handle(&mut s, &req(2, tool, json!({}))));
        assert!(!ok, "{tool}");
        assert!(err.is_some_and(|e| e.starts_with(TOOL_DENIED)), "{tool}");
    }
    assert!(s.ai_jobs.is_empty() && s.journal.is_empty());
}

#[test]
fn the_wire_format_is_pinned() {
    let line = br#"{"id":3,"tool":"security.status","input":{}}"#;
    let request: Request = serde_json::from_slice(line).unwrap();
    assert_eq!(request, req(3, "security.status", json!({})));
    let proposal = serde_json::to_value(Reply::Proposal { id: 4, tool: "t".into(), input: json!({"a": 1}) }).unwrap();
    assert_eq!(proposal, json!({"reply": "proposal", "id": 4, "tool": "t", "input": {"a": 1}}));
    let refused =
        serde_json::to_value(Reply::Result { id: 5, result: cfa4_ai_jobs::ToolResult { ok: false, output: Value::Null, error: Some("x".into()) } }).unwrap();
    assert_eq!(refused, json!({"reply": "result", "id": 5, "result": {"ok": false, "output": null, "error": "x"}}));
    assert!(serde_json::from_slice::<Request>(br#"{"id":1,"tool":"a","input":{},"extra":1}"#).is_err(), "unknown fields are refused");
}

#[test]
fn serve_answers_one_line_per_request_and_survives_bad_lines() {
    let mut s = Session::default();
    let input = "{\"id\":1,\"tool\":\"security.status\",\"input\":{}}\n\nnot json\n{\"id\":2,\"tool\":\"file.openDemoProject\",\"input\":{}}\n";
    let mut out = Vec::new();
    serve(&mut s, Cursor::new(input), &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 3);
    assert_eq!((lines[0]["reply"].as_str(), lines[0]["id"].as_u64(), lines[0]["result"]["ok"].as_bool()), (Some("result"), Some(1), Some(true)));
    assert_eq!((lines[1]["id"].as_u64(), lines[1]["result"]["ok"].as_bool()), (Some(0), Some(false)));
    assert!(lines[1]["result"]["error"].as_str().is_some_and(|e| e.starts_with(TOOL_DENIED)));
    assert_eq!((lines[2]["reply"].as_str(), lines[2]["id"].as_u64()), (Some("proposal"), Some(2)));
    assert!(s.journal.is_empty());
}

#[test]
fn a_too_long_line_ends_the_host_with_an_error() {
    let mut s = Session::default();
    let long = vec![b'a'; MAX_LINE_BYTES + 10];
    let err = serve(&mut s, Cursor::new(long), Vec::new()).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn the_agent_host_profile_has_no_network_and_a_read_only_project() {
    let s = Session { path: Some("/work/film/film.fcproj".into()), ..Session::default() };
    let p = profile(&s);
    assert_eq!(p.kind, cfa4_sandbox::ProcessKind::AgentHost);
    assert_eq!(p.network, cfa4_sandbox::Network::None);
    assert!(p.exec.is_empty());
    assert!(p.read.contains(&std::path::PathBuf::from("/work/film")));
    assert!(!p.write.contains(&std::path::PathBuf::from("/work/film")), "the project is read-only");
}
