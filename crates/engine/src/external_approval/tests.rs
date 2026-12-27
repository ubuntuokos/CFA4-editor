use super::*;
use serde_json::json;

fn info(id: &str) -> ApprovalInfo {
    ApprovalInfo {
        request_id: id.into(),
        provider: "oembed:example".into(),
        provider_name: "Example".into(),
        purpose: Purpose::Oembed,
        host: "example.org".into(),
        url: "https://example.org/oembed?url=https%3A%2F%2Fexample.org%2Fv%2F1".into(),
        leaves_machine: vec!["url".into(), "ip".into(), "user_agent".into()],
        max_bytes: 1 << 20,
        content_length: None,
        licence_note: Some("see the provider".into()),
        tos_source: "https://example.org/terms".into(),
        tos_date: "2026-12-01".into(),
        target: Target::MetadataOnly,
    }
}

fn decide_human(s: &mut Session, p: Value) -> Result<Value> {
    let ch = s.issue_human_challenge("external.approval.decide", &p)?;
    s.execute_human("external.approval.decide", p, &ch.challenge)
}

fn session(name: &str) -> (Session, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!("cfa4-approval-{name}-{}", std::process::id())).join("log").join("external-requests.log");
    let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    let s = Session { external_log_path: Some(path.clone()), ..Session::default() };
    (s, path)
}

#[test]
fn the_shared_entry_point_refuses_the_decision_and_the_gui_path_runs_it() {
    let (mut s, _) = session("refuse");
    s.enqueue_approval(info("r1")).unwrap();
    let err = s.execute("external.approval.decide", json!({"requestId": "r1", "decision": "approve"})).unwrap_err();
    assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
    // refused: still waiting, no grant
    assert_eq!(s.execute("external.approval.list", json!({})).unwrap()["pending"].as_array().unwrap().len(), 1);
    assert!(!s.take_approval("r1"));
    let list = s.execute("command.list", json!({})).unwrap();
    assert!(list.as_array().unwrap().iter().any(|c| c["id"] == "external.approval.decide" && c["humanOnly"] == true));
}

#[test]
fn an_approval_is_logged_and_single_use() {
    let (mut s, path) = session("approve");
    s.enqueue_approval(info("r1")).unwrap();
    let r = decide_human(&mut s, json!({"requestId": "r1", "decision": "approve"})).unwrap();
    assert_eq!(r["logged"], true);
    assert!(s.external_approvals.pending().is_empty());
    assert!(s.take_approval("r1"));
    assert!(!s.take_approval("r1"), "an approval is used once");
    let entries = ExternalLog::new(path).read_last(10);
    assert_eq!(entries.len(), 1);
    assert_eq!((entries[0].request_id.as_str(), entries[0].decision), ("r1", Decision::Approved));
}

#[test]
fn a_cancel_is_logged_and_grants_nothing() {
    let (mut s, path) = session("cancel");
    s.enqueue_approval(info("r2")).unwrap();
    decide_human(&mut s, json!({"requestId": "r2", "decision": "cancel"})).unwrap();
    assert!(!s.take_approval("r2"));
    assert_eq!(ExternalLog::new(path).read_last(10)[0].decision, Decision::Cancelled);
}

#[test]
fn an_approval_that_cannot_be_logged_does_not_stand() {
    // the log directory is below a file, so the log cannot be written
    let file = std::env::temp_dir().join(format!("cfa4-approval-nolog-{}", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    let mut s = Session { external_log_path: Some(file.join("sub").join("external-requests.log")), ..Session::default() };
    s.enqueue_approval(info("r3")).unwrap();
    assert!(decide_human(&mut s, json!({"requestId": "r3", "decision": "approve"})).is_err());
    assert_eq!(s.external_approvals.pending().len(), 1, "it stays waiting");
    assert!(!s.take_approval("r3"));
}

#[test]
fn bad_decisions_are_errors() {
    let (mut s, _) = session("bad");
    s.enqueue_approval(info("r1")).unwrap();
    for p in [
        json!({}),
        json!({"requestId": "r1"}),
        json!({"requestId": "r1", "decision": "always"}),
        json!({"requestId": "nope", "decision": "approve"}),
        json!({"decision": "approve"}),
    ] {
        assert!(decide_human(&mut s, p.clone()).is_err(), "{p}");
    }
    assert_eq!(s.external_approvals.pending().len(), 1);
}

#[test]
fn the_queue_is_bounded_and_ids_are_unique() {
    let (mut s, _) = session("bound");
    for i in 0..MAX_PENDING {
        s.enqueue_approval(info(&format!("r{i}"))).unwrap();
    }
    assert!(s.enqueue_approval(info("extra")).is_err());
    assert!(s.enqueue_approval(info("r0")).is_err());
    decide_human(&mut s, json!({"requestId": "r0", "decision": "approve"})).unwrap();
    assert!(s.enqueue_approval(info("r0")).is_err(), "a granted id is not reused");
    s.enqueue_approval(info("extra")).unwrap();
}

#[test]
fn a_malformed_request_is_not_queued() {
    let mut s = Session::default();
    let mut bad = [info("a"), info("b"), info("c"), info("d"), info("e"), info("f")];
    bad[0].url = "http://example.org/x".into();
    bad[1].url = "https://user:pw@example.org/x".into();
    bad[2].provider = "not an id".into();
    bad[3].provider_name = "line\nbreak".into();
    bad[4].request_id = String::new();
    bad[5].leaves_machine = vec!["the called address".into()];
    for b in bad {
        assert!(s.enqueue_approval(b).is_err());
    }
    assert!(s.external_approvals.pending().is_empty());
}
