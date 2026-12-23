//! The seven `human_only` commands of the Plan Review Approval Gate (CFA4-DEV-PLANNOTATOR-001 F3, plan ch. 15;
//! ADR 0017, R5.12): `plan.approval.begin`, `plan.approve`, `plan.request_changes`, `plan.reject`,
//! `plan.approval.revoke`, `plan.execution.authorize`, `plan.execution.revoke`.
//!
//! They are registered like every command, but the shared entry point ([`Session::execute`]: the control
//! channel, MCP, the CLI and automation) refuses them with `HUMAN_ONLY_REFUSED` and records the attempt; only
//! the GUI's own user-gesture path ([`Session::execute_human`]) runs them. The engine does not know the
//! database: the rules and the transaction live behind a [`PlanBackend`] that `cfa4-cli serve` installs
//! (layering: the engine does not depend on the store). The engine adds who decides: the OS user (plan 15.7,
//! variant A: "OS user, not an authenticated person") and the GUI session id the GUI process announced.
//! **Nothing here starts a process, writes a file or opens a connection**: an approval is data.

use std::sync::Arc;

use serde_json::Value;

use crate::commands::{CommandSpec, always, bad};
use crate::{EngineError, Result, Session};

/// The seven command ids, in the order of the plan's table (15.1). The parity test holds this list equal to
/// the members of `commands::HUMAN_ONLY` that start with `plan.`.
pub const COMMANDS: [&str; 7] =
    ["plan.approval.begin", "plan.approve", "plan.request_changes", "plan.reject", "plan.approval.revoke", "plan.execution.authorize", "plan.execution.revoke"];

/// The most text a decision call may carry (a comment of 16 384 characters at four bytes, and the scope).
const MAX_PARAMS_BYTES: usize = 512 * 1024;

/// Who decides: read from the operating system, never from the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HumanContext {
    pub name: String,
    pub uid: u64,
    pub gui_session_id: String,
}

/// A refusal of the backend, with its stable code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendError {
    pub code: String,
    pub message: String,
}

/// What the commands call. `cfa4-cli serve` installs the store-backed one.
pub trait PlanBackend: Send + Sync {
    /// Run one of the seven commands for the person described by `human`.
    fn call(&self, command: &str, params: &Value, human: &HumanContext) -> std::result::Result<Value, BackendError>;
    /// A `human_only` Plan Review command was refused at a shared entry point: audit and inbox event (ADR 0017 A-4).
    fn refused(&self, command: &str, channel: &str) -> std::result::Result<(), BackendError>;
}

/// The Plan Review state of a session.
#[derive(Default, Clone)]
pub struct PlanReview {
    backend: Option<Arc<dyn PlanBackend>>,
    gui_session_id: Option<String>,
}

impl std::fmt::Debug for PlanReview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanReview").field("backend", &self.backend.is_some()).field("gui_session_id", &self.gui_session_id).finish()
    }
}

impl Session {
    /// Install the backend of the Plan Review commands (`cfa4-cli serve`, at start).
    pub fn set_plan_backend(&mut self, backend: Arc<dyn PlanBackend>) {
        self.plan_review.backend = Some(backend);
    }

    /// The id of the GUI process's session (a UUID the GUI generated at start). Without it no decision runs.
    pub fn set_gui_session_id(&mut self, id: impl Into<String>) {
        self.plan_review.gui_session_id = Some(id.into());
    }

    /// A `human_only` command was refused at an entry point (`channel`): tell the backend when it is one of
    /// the Plan Review's seven, so that an audit event and an inbox event are written (ADR 0017 A-4).
    ///
    /// The refusal itself is returned to the caller whatever happens here. A failure to record it (no
    /// database, a panic of the backend) is not discarded: it is a warning in the log next to the refusal.
    pub(crate) fn report_human_only_refused(&mut self, id: &str, channel: &str) {
        if !COMMANDS.contains(&id) {
            return;
        }
        let Some(b) = self.plan_review.backend.clone() else { return };
        let why = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.refused(id, channel))) {
            Ok(Ok(())) => return,
            Ok(Err(e)) => format!("{}: {}", e.code, e.message),
            Err(_) => "internal error in the Plan Review backend".to_owned(),
        };
        self.log.push(
            crate::panels::Level::Warning,
            id,
            format!("the refusal of `{id}` at `{channel}` could not be recorded in the audit chain and the inbox ({why})"),
        );
    }
}

/// The effective uid from the text of `/proc/self/status` (`Uid:` real, effective, saved, filesystem).
pub fn effective_uid(status: &str) -> Option<u64> {
    let line = status.lines().find(|l| l.starts_with("Uid:"))?;
    line.split_whitespace().nth(2)?.parse().ok()
}

/// The login name of `uid` from the text of `/etc/passwd`.
pub fn name_for_uid(passwd: &str, uid: u64) -> Option<String> {
    passwd.lines().find_map(|l| {
        let mut f = l.split(':');
        let name = f.next()?;
        let _password = f.next()?;
        let id: u64 = f.next()?.parse().ok()?;
        (id == uid && !name.is_empty()).then(|| name.to_owned())
    })
}

/// The OS user of this process (safe Rust, no new dependency): `(name, uid)`.
fn os_user() -> std::result::Result<(String, u64), String> {
    let status = std::fs::read_to_string("/proc/self/status").map_err(|e| format!("cannot read /proc/self/status: {e}"))?;
    let uid = effective_uid(&status).ok_or("cannot read the effective uid")?;
    let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| format!("cannot read /etc/passwd: {e}"))?;
    let name = name_for_uid(&passwd, uid).ok_or_else(|| format!("no user name for uid {uid}"))?;
    Ok((name, uid))
}

fn run(s: &mut Session, id: &'static str, p: &Value) -> Result<Value> {
    if !p.is_object() {
        return Err(bad(id, "the parameters must be an object"));
    }
    if p.to_string().len() > MAX_PARAMS_BYTES {
        return Err(bad(id, "the parameters are too large"));
    }
    let Some(backend) = s.plan_review.backend.clone() else {
        return Err(EngineError::Other(format!("PLAN_STORE_UNAVAILABLE: {id} needs the CFA4 database (no Plan Review backend is installed)")));
    };
    let Some(gui_session_id) = s.plan_review.gui_session_id.clone() else {
        return Err(EngineError::Other(format!("PLAN_NO_GUI_SESSION: {id} runs only from the GUI's own session (it announced no session id)")));
    };
    let (name, uid) = os_user().map_err(|e| EngineError::Other(format!("PLAN_NO_IDENTITY: {id}: {e}")))?;
    let human = HumanContext { name, uid, gui_session_id };
    // a panic in the backend becomes an error for the caller, like in `execute_unchecked`
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| backend.call(id, p, &human)))
        .unwrap_or_else(|_| Err(BackendError { code: "PLAN_INTERNAL".into(), message: "internal error in a Plan Review call; it did not complete".into() }));
    r.map_err(|e| EngineError::Other(format!("{}: {}", e.code, e.message)))
}

macro_rules! plan_command {
    ($id:literal, $label:literal, $params:literal) => {
        CommandSpec { id: $id, label: $label, menu: &[], shortcut: None, params: $params, enabled: always, run: |s, p| run(s, $id, p), journal: false }
    };
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        plan_command!(
            "plan.approval.begin",
            "Begin a Plan Decision",
            r#"{"versionId":str,"kind":"approve"|"request_changes"|"reject"|"revoke"|"authorize"|"revoke_execution"}"#
        ),
        plan_command!("plan.approve", "Approve Plan", r#"{"versionId":str,"challengeId":str,"token":str,"comment"?:str}"#),
        plan_command!("plan.request_changes", "Request Plan Changes", r#"{"versionId":str,"challengeId":str,"token":str,"comment":str}"#),
        plan_command!("plan.reject", "Reject Plan", r#"{"versionId":str,"challengeId":str,"token":str,"comment":str}"#),
        plan_command!("plan.approval.revoke", "Revoke Plan Approval", r#"{"versionId":str,"challengeId":str,"token":str,"comment":str}"#),
        plan_command!(
            "plan.execution.authorize",
            "Authorize Plan Execution",
            r#"{"versionId":str,"challengeId":str,"token":str,"allowedScope":[str],"expiresAtMs"?:int,"comment"?:str}"#
        ),
        plan_command!("plan.execution.revoke", "Revoke Execution Authorization", r#"{"versionId":str,"challengeId":str,"token":str,"comment":str}"#),
    ]
}

#[cfg(test)]
#[path = "plan_review_tests.rs"]
mod tests;
