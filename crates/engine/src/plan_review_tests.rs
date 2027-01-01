//! The Plan Review `human_only` commands (PLR-T21 engine part, the `human_only` parity test, plan 15.8).

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::commands::{HUMAN_ONLY, command_specs};

#[derive(Default)]
struct Spy {
    calls: Mutex<Vec<(String, Value, HumanContext)>>,
    refused: Mutex<Vec<(String, String)>>,
    fail: bool,
}

impl PlanBackend for Spy {
    fn call(&self, command: &str, params: &Value, human: &HumanContext) -> std::result::Result<Value, BackendError> {
        self.calls.lock().expect("lock").push((command.into(), params.clone(), human.clone()));
        if self.fail { Err(BackendError { code: "PLAN_CHALLENGE_USED".into(), message: "used".into() }) } else { Ok(json!({"ok": true})) }
    }
    fn refused(&self, command: &str, channel: &str) -> std::result::Result<(), BackendError> {
        self.refused.lock().expect("lock").push((command.into(), channel.into()));
        if self.fail { Err(BackendError { code: "PLAN_STORE_UNAVAILABLE".into(), message: "no database".into() }) } else { Ok(()) }
    }
}

fn session(spy: &Arc<Spy>) -> Session {
    let mut s = Session::default();
    s.set_plan_backend(spy.clone());
    s.set_gui_session_id("0190b000-0000-7000-8000-000000000900");
    s
}

#[test]
fn the_seven_commands_are_human_only_and_registered() {
    // parity: the Plan Review table and the human-only list say the same, both ways
    let listed: Vec<&str> = HUMAN_ONLY.iter().copied().filter(|id| id.starts_with("plan.")).collect();
    let mut a = listed.clone();
    a.sort_unstable();
    let mut b = COMMANDS.to_vec();
    b.sort_unstable();
    assert_eq!(a, b, "HUMAN_ONLY and the Plan Review table differ");
    for id in COMMANDS {
        let spec = command_specs().iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id} is not registered"));
        assert!(!spec.journal && spec.menu.is_empty() && spec.shortcut.is_none(), "{id}: a decision has no menu, shortcut or journal entry");
        assert!(crate::commands::is_human_only(id), "{id}");
    }
    // every registered `plan.*` command is one of the seven: a new one must be added to both lists
    for spec in command_specs().iter().filter(|c| c.id.starts_with("plan.")) {
        assert!(COMMANDS.contains(&spec.id), "{} is a plan.* command outside the table", spec.id);
    }
}

#[test]
fn the_shared_entry_point_refuses_every_one_and_reports_the_attempt() {
    let spy = Arc::new(Spy::default());
    let mut s = session(&spy);
    for id in COMMANDS {
        let err = s.execute(id, json!({"versionId": "x"})).expect_err(id);
        assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{id}: {err}");
        assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
    }
    assert!(spy.calls.lock().expect("lock").is_empty(), "a refused call must not reach the backend");
    let refused = spy.refused.lock().expect("lock").clone();
    assert_eq!(refused.len(), COMMANDS.len());
    assert!(refused.iter().all(|(_, channel)| channel == "engine.execute"));
    // the other projects' human-only commands are not ours to record
    let _ = s.execute("expr.approve", json!({"id": "x"}));
    assert_eq!(spy.refused.lock().expect("lock").len(), COMMANDS.len());
}

#[test]
fn a_refusal_that_cannot_be_recorded_is_still_a_refusal_and_is_logged() {
    let spy = Arc::new(Spy { fail: true, ..Spy::default() });
    let mut s = session(&spy);
    let err = s.execute("plan.approve", json!({})).expect_err("refused");
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    let logged = s.log.entries.iter().any(|e| e.message.contains("could not be recorded") && e.message.contains("PLAN_STORE_UNAVAILABLE"));
    assert!(logged, "the failed recording must be visible in the log");
}

#[test]
fn the_gui_path_runs_the_command_with_the_os_user_and_the_gui_session() {
    let Ok((name, uid)) = os_user() else {
        eprintln!("this machine has no passwd entry for the test user; skipped");
        return;
    };
    let spy = Arc::new(Spy::default());
    let mut s = session(&spy);
    let r = s.execute_human("plan.approve", json!({"versionId": "v", "challengeId": "c", "token": "t"})).expect("runs");
    assert_eq!(r, json!({"ok": true}));
    let calls = spy.calls.lock().expect("lock").clone();
    assert_eq!(calls.len(), 1);
    let (id, params, human) = &calls[0];
    assert_eq!((id.as_str(), params["versionId"].as_str()), ("plan.approve", Some("v")));
    assert_eq!(human.gui_session_id, "0190b000-0000-7000-8000-000000000900");
    assert_eq!((human.name.as_str(), human.uid), (name.as_str(), uid));
    // the identity is the process's, not a parameter: a caller-supplied name changes nothing
    s.execute_human("plan.approve", json!({"versionId": "v", "decidedBy": "someone else", "uid": 0})).expect("runs");
    let calls = spy.calls.lock().expect("lock").clone();
    assert_eq!(calls[1].2, calls[0].2);
}

#[test]
fn a_backend_refusal_keeps_its_code_and_a_missing_backend_or_session_is_an_error() {
    if os_user().is_ok() {
        let spy = Arc::new(Spy { fail: true, ..Spy::default() });
        let mut s = session(&spy);
        let err = s.execute_human("plan.approve", json!({})).expect_err("refused");
        assert!(err.to_string().contains("PLAN_CHALLENGE_USED: used"), "{err}");
    }
    // no backend
    let mut none = Session::default();
    none.set_gui_session_id("g");
    let err = none.execute_human("plan.approve", json!({})).expect_err("no backend");
    assert!(err.to_string().contains("PLAN_STORE_UNAVAILABLE"), "{err}");
    // no GUI session: the engine never decides on its own
    let mut headless = Session::default();
    headless.set_plan_backend(Arc::new(Spy::default()));
    let err = headless.execute_human("plan.approve", json!({})).expect_err("no gui");
    assert!(err.to_string().contains("PLAN_NO_GUI_SESSION"), "{err}");
    // parameters that are not an object, or huge
    let mut s = session(&Arc::new(Spy::default()));
    assert!(s.execute_human("plan.reject", json!("x")).is_err());
    assert!(s.execute_human("plan.reject", json!({"comment": "x".repeat(MAX_PARAMS_BYTES)})).is_err());
}

#[test]
fn the_effective_uid_and_the_user_name_are_read_from_the_system_text() {
    let status = "Name:\tcfa4\nUid:\t1000\t1001\t1000\t1001\nGid:\t1000\t1000\t1000\t1000\n";
    assert_eq!(effective_uid(status), Some(1001));
    assert_eq!(effective_uid("Name:\tx\n"), None);
    assert_eq!(effective_uid("Uid:\t1000\n"), None);
    assert_eq!(effective_uid("Uid:\tx\ty\tz\n"), None);
    let passwd = "root:x:0:0:root:/root:/bin/bash\nistvan:x:1001:1001:I:/home/istvan:/bin/bash\nbroken\n::5:5\n";
    assert_eq!(name_for_uid(passwd, 1001).as_deref(), Some("istvan"));
    assert_eq!(name_for_uid(passwd, 0).as_deref(), Some("root"));
    assert_eq!(name_for_uid(passwd, 5), None);
    assert_eq!(name_for_uid(passwd, 77), None);
}
