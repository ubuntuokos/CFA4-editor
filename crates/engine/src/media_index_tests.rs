//! Tests of [`crate::media_index`]: the `mi.*` commands over the in-memory index.

use std::sync::Arc;

use cfa4_mi::{MemoryIndex, Provenance, TimeAnchor};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::json;

use super::*;

fn session_with(index: &Arc<MemoryIndex>) -> Session {
    let mut s = Session::default();
    s.set_media_index(index.clone());
    s
}

fn anchor(from_s: i64, to_s: i64) -> TimeAnchor {
    TimeAnchor::new(Tick(from_s * TICKS_PER_SECOND), Tick(to_s * TICKS_PER_SECOND)).expect("anchor")
}

#[test]
fn without_an_index_the_commands_say_so_and_editing_goes_on() {
    let mut s = Session::default();
    for (id, params) in [("mi.status", json!({})), ("mi.index", json!({"path": "/m/a.mov"})), ("mi.search", json!({"text": "kutya"}))] {
        let err = s.execute(id, params).expect_err("no index").to_string();
        assert!(err.contains("not available"), "{id}: {err}");
    }
    assert!(s.execute("file.openDemoProject", json!({})).is_ok(), "the editor does not depend on the index");
}

#[test]
fn an_index_request_is_queued_and_its_text_is_found_with_exact_ticks() {
    let index = Arc::new(MemoryIndex::new());
    let mut s = session_with(&index);
    let st = s.execute("mi.index", json!({"path": "/m/a.mov", "priority": "idle"})).expect("index");
    assert_eq!(st["state"], "pending");
    assert_eq!(s.execute("mi.status", json!({})).expect("status")["assets"].as_array().map(Vec::len), Some(1));
    index.add_text("/m/a.mov", anchor(2, 5), "Kutya a parton", Provenance::AiGenerated).expect("text");
    let st = s.execute("mi.status", json!({"path": "/m/a.mov"})).expect("status");
    assert_eq!((st["assets"][0]["state"].as_str(), st["assets"][0]["textSegments"].as_u64()), (Some("indexed"), Some(1)));
    let found = s.execute("mi.search", json!({"text": "KUTYA parton"})).expect("search");
    let hit = &found["hits"][0];
    assert_eq!((hit["path"].as_str(), hit["provenance"].as_str()), (Some("/m/a.mov"), Some("AI_GENERATED")), "{found}");
    assert_eq!(hit["anchor"]["start"].as_i64(), Some(2 * TICKS_PER_SECOND), "time stays exact ticks, never float seconds: {hit}");
    assert!(s.execute("mi.search", json!({"text": "macska"})).expect("none")["hits"].as_array().is_some_and(Vec::is_empty));
}

#[test]
fn bad_parameters_are_errors_not_panics() {
    let index = Arc::new(MemoryIndex::new());
    let mut s = session_with(&index);
    assert!(s.execute("mi.index", json!({})).is_err(), "needs a path");
    assert!(s.execute("mi.index", json!({"path": "/m/a.mov", "priority": "now"})).is_err());
    assert!(s.execute("mi.index", json!({"path": ""})).is_err());
    assert!(s.execute("mi.search", json!({})).is_err(), "needs text");
    assert!(s.execute("mi.search", json!({"text": "  "})).is_err());
    assert!(s.execute("mi.search", json!({"text": "a", "limit": 0})).is_err());
    assert!(s.execute("mi.search", json!({"text": "a", "limit": 1_000_000})).is_err());
    assert!(s.journal.is_empty(), "the index commands are not project edits");
}

/// MI-N3 (CFA4-MEDIA-INTELLIGENCE-001 I.4): every `mi.*` command label is translated in the two
/// mandatory catalogs (a missing, empty or untranslated entry fails).
#[test]
fn every_mi_command_label_is_translated_into_hu_and_es() {
    let catalogs = [("hu", include_str!("../../../i18n/hu.tsv")), ("es", include_str!("../../../i18n/es.tsv"))];
    let labels: Vec<(&str, &str)> = crate::commands::command_specs().iter().filter(|c| c.id.starts_with("mi.")).map(|c| (c.id, c.label)).collect();
    assert!(labels.len() >= 3, "the mi.* commands are registered: {labels:?}");
    for (code, text) in catalogs {
        for (id, label) in &labels {
            let translated = text
                .lines()
                .filter(|l| !l.starts_with('#'))
                .filter_map(|l| {
                    let mut f = l.split('\t');
                    let (_context, source, target) = (f.next()?, f.next()?, f.next()?);
                    (source == *label).then_some(target)
                })
                .next();
            let target = translated.unwrap_or_else(|| panic!("{id}: `{label}` has no `{code}` translation"));
            assert!(!target.trim().is_empty() && target != *label, "{id}: the `{code}` translation of `{label}` is empty or the source");
        }
    }
}
