//! `cfa4-cli plan revise | versions | diff`: the Plan Review methods that an agent or a script may call
//! (`cfa4_store::plan_api`). There is no approval here: approval and execution authorization are the user's
//! `human_only` commands in the app (ADR 0017).

use crate::args::Args;
use serde_json::{Value, json};

const USAGE: &str = "plan revise <plan.md> --based-on <versionId> --summary <text> [--agent-kind K] [--agent-id ID] [--session-id ID] [--task-id ID] | plan versions <planId> | plan diff <fromVersionId> <toVersionId>";

/// Turn the command line into a `plan.*` method and its parameters. Nothing is sent from here.
pub fn request(a: &Args) -> Result<(&'static str, Value), String> {
    match a.pos(1) {
        Some("revise") => {
            let file = a.pos(2).ok_or(USAGE)?;
            let content = std::fs::read_to_string(file).map_err(|e| format!("plan revise: cannot read {file}: {e}"))?;
            let based_on = a.opt("--based-on").ok_or("plan revise: --based-on <versionId> is required")?;
            let summary = a.opt("--summary").ok_or("plan revise: --summary <text> is required")?;
            let session = a.opt("--session-id").map_or_else(|| format!("cli-{}", std::process::id()), str::to_owned);
            Ok((
                "plan.revise",
                json!({
                    "content": content, "basedOnVersionId": based_on, "changeSummary": summary,
                    "agentKind": a.opt("--agent-kind").unwrap_or("cli"), "agentId": a.opt("--agent-id").unwrap_or("cfa4-cli"),
                    "sessionId": session, "taskId": a.opt("--task-id").unwrap_or(""),
                }),
            ))
        }
        Some("versions") => Ok(("plan.versions", json!({ "planId": a.pos(2).ok_or(USAGE)? }))),
        Some("diff") => Ok(("plan.diff", json!({ "fromVersionId": a.pos(2).ok_or(USAGE)?, "toVersionId": a.pos(3).ok_or(USAGE)? }))),
        _ => Err(USAGE.to_owned()),
    }
}
