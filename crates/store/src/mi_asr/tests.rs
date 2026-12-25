use cfa4_mi::asr::{AsrWord, Limits, group_words};
use cfa4_mi::{ContentHash, HashAlg, Provenance};
use cfa4_time::Tick;

use super::*;
use crate::testdb::setup;

fn t(s: f64) -> Tick {
    Tick((s * 254_016_000_000.0) as i64)
}

fn word(text: &str, a: f64, b: f64, lang: &str) -> AsrWord {
    AsrWord { text: text.into(), start: t(a), end: t(b), speaker: Some(0), language: Some(lang.into()) }
}

#[test]
fn every_recogniser_line_is_ai_generated_and_keeps_its_language() {
    let lines = group_words(&[word("szia", 0.0, 0.4, "hu"), word("hello", 0.5, 0.9, "en")], "hu", &Limits::default()).expect("lines");
    let out = transcript_lines(&lines);
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|l| l.provenance == Provenance::AiGenerated));
    assert_eq!(out.iter().map(|l| l.lang.as_deref()).collect::<Vec<_>>(), [Some("hu"), Some("en")]);
}

#[tokio::test]
async fn recognised_speech_is_searchable_by_language_and_stays_machine_made() {
    let Some((_db, store)) = setup().await else { return };
    let id = "0190d000-0000-7000-8000-0000000000a1";
    let hash = ContentHash { alg: HashAlg::Sha256Sampled1, digest: [9; 32] };
    store.mi().register_asset(id, Some(&hash), Some("/m/mixed.mov"), None).await.expect("asset");
    let g = store.mi().begin_generation(id).await.expect("generation");
    let words = [word("Árvíztűrő", 0.0, 0.6, "hu"), word("tükörfúrógép", 0.6, 1.2, "hu"), word("good", 1.5, 1.8, "en"), word("morning", 1.8, 2.2, "en")];
    let lines = group_words(&words, "hu", &Limits::default()).expect("lines");
    assert_eq!(import_asr(&store, id, g, &lines).await.expect("import"), 2);
    let text = MiText::new(store.clone());
    assert!(text.search("arvizturo", 10, None).await.expect("building").is_empty(), "a building generation is not searched");
    assert!(store.mi().activate_generation(id, g).await.expect("activate"));
    let hu = text.search("tükörfúrógép", 10, None).await.expect("hu");
    assert_eq!(hu.len(), 1);
    assert_eq!((hu[0].lang.as_deref(), hu[0].provenance), (Some("hu"), Provenance::AiGenerated));
    let en = text.search("good morning", 10, None).await.expect("en");
    assert_eq!((en.len(), en[0].lang.as_deref()), (1, Some("en")));
    // the empty import is a no-op, not an error
    let none = group_words(&[], "hu", &Limits::default()).expect("none");
    assert_eq!(import_asr(&store, id, g, &none).await.expect("empty"), 0);
}
