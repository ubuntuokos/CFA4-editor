//! `human_only` commands (ADR 0017, R5.11): the shared entry point refuses them.

use super::*;
use serde_json::json;

#[test]
fn the_shared_entry_point_refuses_a_human_only_command() {
    let mut s = Session::default();
    let err = s.execute(crate::commands::TEST_HUMAN_ONLY, json!({})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
}

#[test]
fn the_gui_path_does_not_refuse_it_here() {
    // the made-up id is not registered, so the gui path gets as far as the registry lookup
    let mut s = Session::default();
    let err = s.execute_human(crate::commands::TEST_HUMAN_ONLY, json!({})).unwrap_err();
    assert!(matches!(err, EngineError::UnknownCommand(_)), "{err}");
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
