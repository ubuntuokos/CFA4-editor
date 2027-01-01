//! The approval of one external request (CFA4-VIDEO-EXTERNAL-SOURCES-001 §5.3, step F3.5).
//!
//! A request that would leave the machine waits here as an [`ApprovalInfo`] (everything the window
//! shows) until a person decides. `external.approval.list` shows the queue and is read-only.
//! `external.approval.decide` is a `human_only` command (R5.12, ADR 0026; the owner approved the new
//! member on 2026-12-18): the shared entry point refuses it, so the control channel, MCP and the CLI
//! cannot approve. The decision is written to the request log (`approved` or `cancelled`). An
//! approval is a single-use grant for exactly that request id: [`Session::take_approval`] consumes
//! it, and there is no "always" option. Nothing here makes a connection.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::external_log::{Decision, ExternalLog, LogEntry, Purpose};
use crate::{EngineError, Result, Session};

/// The most requests waiting for a decision.
pub const MAX_PENDING: usize = 16;
/// The most single-use grants kept (the oldest is dropped).
pub const MAX_GRANTS: usize = 16;
const MAX_TEXT: usize = 500;
/// The codes `leaves_machine` may hold.
pub const LEAVES: [&str; 3] = ["url", "ip", "user_agent"];

/// Where the result goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// Only project metadata.
    MetadataOnly,
    /// A file in the folder the user chose.
    File { path: String },
}

/// What the approval window shows (plan §5.3). All text is plain; the window shows it as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalInfo {
    /// The id the decision and the log line refer to.
    pub request_id: String,
    /// The provider id (`<kind>:<name>`).
    pub provider: String,
    pub provider_name: String,
    pub purpose: Purpose,
    /// The exact address that is called.
    pub url: String,
    pub host: String,
    /// What leaves the machine, as codes from [`LEAVES`] (`url`: the called address with the
    /// encoded video address, `ip`: the machine's IP address, `user_agent`: the program name). The
    /// window turns each code into a translated sentence; the engine sends no prose.
    pub leaves_machine: Vec<String>,
    /// The upper limit of the answer (oEmbed) or the download.
    pub max_bytes: u64,
    /// The `Content-Length` found by a size probe, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence_note: Option<String>,
    pub tos_source: String,
    pub tos_date: String,
    pub target: Target,
}

fn plain(s: &str) -> bool {
    s.len() <= MAX_TEXT && !s.chars().any(char::is_control)
}

impl ApprovalInfo {
    /// Checks the request before it is shown: ids and texts bounded and free of control
    /// characters, the address `https` without user information, the provider id well formed.
    pub fn validate(&self) -> std::result::Result<(), String> {
        let texts = [&self.request_id, &self.provider, &self.provider_name, &self.url, &self.host, &self.tos_source, &self.tos_date];
        if self.request_id.is_empty() || self.request_id.len() > 64 {
            return Err("request_id must be 1 to 64 characters".into());
        }
        if !cfa4_external::descriptor::valid_id(&self.provider) {
            return Err("provider is not a valid id".into());
        }
        if texts.iter().any(|t| !plain(t)) || self.licence_note.as_deref().is_some_and(|t| !plain(t)) {
            return Err("a text is too long or holds a control character".into());
        }
        let Some(rest) = self.url.strip_prefix("https://") else {
            return Err("url must be https".into());
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.contains('@') || self.host.is_empty() {
            return Err("url must not carry user information and host must be set".into());
        }
        if self.leaves_machine.len() > LEAVES.len() || self.leaves_machine.iter().any(|t| !LEAVES.contains(&t.as_str())) {
            return Err("leaves_machine holds only the codes url, ip and user_agent".into());
        }
        if let Target::File { path } = &self.target
            && !plain(path)
        {
            return Err("target path is not plain text".into());
        }
        Ok(())
    }
}

/// The waiting requests and the single-use grants (session memory only; never saved).
#[derive(Default)]
pub struct Approvals {
    pending: Vec<ApprovalInfo>,
    granted: Vec<String>,
}

impl Approvals {
    pub fn pending(&self) -> &[ApprovalInfo] {
        &self.pending
    }

    fn enqueue(&mut self, info: ApprovalInfo) -> std::result::Result<(), String> {
        info.validate()?;
        if self.pending.len() >= MAX_PENDING {
            return Err(format!("at most {MAX_PENDING} requests can wait for a decision"));
        }
        if self.pending.iter().any(|p| p.request_id == info.request_id) || self.granted.contains(&info.request_id) {
            return Err("this request id is already known".into());
        }
        self.pending.push(info);
        Ok(())
    }

    fn decide(&mut self, request_id: &str, approve: bool) -> Option<ApprovalInfo> {
        let at = self.pending.iter().position(|p| p.request_id == request_id)?;
        let info = self.pending.remove(at);
        if approve {
            if self.granted.len() >= MAX_GRANTS {
                self.granted.remove(0);
            }
            self.granted.push(info.request_id.clone());
        }
        Some(info)
    }

    fn take(&mut self, request_id: &str) -> bool {
        match self.granted.iter().position(|g| g == request_id) {
            Some(at) => {
                self.granted.remove(at);
                true
            }
            None => false,
        }
    }
}

impl Session {
    /// A request asks for a decision (called by the code that plans an external request). Refused
    /// when the request is malformed, the queue is full or the id is known.
    pub fn enqueue_approval(&mut self, info: ApprovalInfo) -> std::result::Result<(), String> {
        self.external_approvals.enqueue(info)
    }

    /// Consumes the approval of `request_id`: `true` once, then `false`.
    pub fn take_approval(&mut self, request_id: &str) -> bool {
        self.external_approvals.take(request_id)
    }
}

fn log_of(s: &Session) -> Option<ExternalLog> {
    s.external_log_path.clone().or_else(ExternalLog::default_path).map(ExternalLog::new)
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        c("external.approval.list", "External Requests Waiting", "{}", list),
        c("external.approval.decide", "Decide External Request", r#"{"requestId":str,"decision":"approve"|"cancel"}"#, decide),
    ]
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({"pending": s.external_approvals.pending()}))
}

fn decide(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "external.approval.decide";
    let id = str_p(p, "requestId").ok_or_else(|| bad(C, "need `requestId`"))?;
    let approve = match str_p(p, "decision") {
        Some("approve") => true,
        Some("cancel") => false,
        _ => return Err(bad(C, "`decision` is `approve` or `cancel`")),
    };
    let info = s
        .external_approvals
        .pending()
        .iter()
        .find(|i| i.request_id == id)
        .cloned()
        .ok_or_else(|| EngineError::Other(format!("{C}: no request {id} is waiting")))?;
    let entry = LogEntry {
        ts_utc: String::new(),
        request_id: info.request_id.clone(),
        provider: info.provider.clone(),
        purpose: info.purpose,
        host: info.host.clone(),
        url: info.url.clone(),
        decision: if approve { Decision::Approved } else { Decision::Cancelled },
        status: None,
        bytes: None,
        sha256: None,
        error: None,
    };
    let logged = log_of(s).map(|log| log.append(&entry));
    // a request that cannot be logged is not approved (§5.7); a cancel is safe either way
    if approve && !matches!(logged, Some(Ok(()))) {
        let why = match logged {
            Some(Err(e)) => e,
            _ => "there is no state directory for the request log".to_string(),
        };
        return Err(EngineError::Other(format!("{C}: the approval could not be logged, so the request stays waiting ({why})")));
    }
    s.external_approvals.decide(id, approve);
    Ok(json!({"requestId": info.request_id, "decision": if approve { "approve" } else { "cancel" }, "logged": matches!(logged, Some(Ok(())))}))
}

#[cfg(test)]
mod tests;
