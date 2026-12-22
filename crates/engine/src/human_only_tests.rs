//! `human_only` commands (ADR 0017, R5.12): shared entry refusal, single-use request-bound
//! challenges and hash-chained audit records.

use super::*;
use serde_json::json;
use std::time::Duration;

#[test]
fn the_shared_entry_point_refuses_a_human_only_command_and_audits_it() {
    let mut s = Session::default();
    let err = s.execute(crate::commands::TEST_HUMAN_ONLY, json!({"requestId": "req-1"})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");

    let entries = s.human_audit_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].command, crate::commands::TEST_HUMAN_ONLY);
    assert_eq!(entries[0].channel, "shared");
    assert_eq!(entries[0].outcome, "refused");
    assert!(s.human_audit_valid());
    // Inbox/user alert emitted
    assert!(s.events.iter().any(|e| matches!(e, Event::Toast { message, error: true } if message.contains("HUMAN_ONLY_REFUSED"))));
}

#[test]
fn the_gui_path_requires_a_valid_challenge_and_reaches_the_registry_with_one() {
    let mut s = Session::default();
    // missing challenge is refused and audited
    let err = s.execute_human(crate::commands::TEST_HUMAN_ONLY, json!({}), "").unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    assert_eq!(s.human_audit_entries().len(), 1);
    assert_eq!(s.human_audit_entries()[0].outcome, "refused");

    // with a valid challenge, the made-up id gets past the gate as far as the registry lookup
    let ch = s.issue_human_challenge(crate::commands::TEST_HUMAN_ONLY, &json!({})).unwrap();
    let err = s.execute_human(crate::commands::TEST_HUMAN_ONLY, json!({}), &ch.challenge).unwrap_err();
    assert!(matches!(err, EngineError::UnknownCommand(_)), "{err}");
    assert_eq!(s.human_audit_entries().len(), 2);
    assert_eq!(s.human_audit_entries()[1].outcome, "accepted");
    assert!(s.human_audit_valid());
}

#[test]
fn challenge_is_single_use_request_bound_and_expires() {
    let mut s = Session::default();
    // 1. Single-use: reusing a consumed challenge fails
    let params = json!({"requestId": "r42", "decision": "approve"});
    let ch = s.issue_human_challenge("external.approval.decide", &params).unwrap();
    assert_eq!(ch.request_id.as_deref(), Some("r42"));
    // first call consumes challenge (fails only because no pending r42, not HUMAN_ONLY_REFUSED)
    let first = s.execute_human("external.approval.decide", params.clone(), &ch.challenge).unwrap_err();
    assert!(!matches!(first, EngineError::HumanOnlyRefused(_)), "{first}");
    // second call with same challenge MUST fail with HUMAN_ONLY_REFUSED
    let second = s.execute_human("external.approval.decide", params.clone(), &ch.challenge).unwrap_err();
    assert!(matches!(second, EngineError::HumanOnlyRefused(_)), "{second}");

    // 2. Request hash binding: changing params or requestId invalidates the challenge
    let ch2 = s.issue_human_challenge("external.approval.decide", &params).unwrap();
    let tampered = json!({"requestId": "r42", "decision": "cancel"});
    let err = s.execute_human("external.approval.decide", tampered, &ch2.challenge).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    // and the tampered attempt consumed the token so even original params now fail
    let replay = s.execute_human("external.approval.decide", params.clone(), &ch2.challenge).unwrap_err();
    assert!(matches!(replay, EngineError::HumanOnlyRefused(_)), "{replay}");

    // 3. Canonical JSON invariance: reordered object keys still match
    let ch3 = s.issue_human_challenge("external.approval.decide", &json!({"a": 1, "b": 2})).unwrap();
    let res3 = s.execute_human("external.approval.decide", json!({"b": 2, "a": 1}), &ch3.challenge).unwrap_err();
    assert!(!matches!(res3, EngineError::HumanOnlyRefused(_)), "{res3}");

    // 4. Expiry: zero-TTL challenge expires immediately
    let ch_exp = s.issue_human_challenge_with_ttl("external.approval.decide", &params, Duration::ZERO).unwrap();
    std::thread::sleep(Duration::from_millis(2));
    let expired = s.execute_human("external.approval.decide", params, &ch_exp.challenge).unwrap_err();
    assert!(matches!(expired, EngineError::HumanOnlyRefused(_)), "{expired}");

    // 5. Non-human-only commands cannot issue challenges or run on execute_human
    assert!(s.issue_human_challenge("command.list", &json!({})).is_err());
    assert!(s.execute_human("command.list", json!({}), "anything").is_err());

    // Hash chain holds across all audit entries
    assert!(s.human_audit_entries().len() >= 6);
    assert!(s.human_audit_valid());
}

#[test]
fn every_human_only_id_is_registered_and_listed() {
    let mut s = Session::default();
    let list = s.execute("command.list", json!({})).unwrap();
    let list = list.as_array().unwrap();
    for id in crate::commands::HUMAN_ONLY {
        let entry = list.iter().find(|c| c["id"] == *id).unwrap_or_else(|| panic!("{id} is not registered"));
        assert_eq!(entry["humanOnly"], true, "{id}");
    }
    // nothing else claims to be human-only
    assert!(list.iter().filter(|c| c["humanOnly"] == true).count() == crate::commands::HUMAN_ONLY.len());
}
