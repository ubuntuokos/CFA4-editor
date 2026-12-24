//! F10-C25b: the spreadsheet's keywords in every finished CFA4 language (`lexicon.rs`).

use std::collections::HashMap;

use crate::lexicon::{COLUMN_ORDER, COLUMNS, LANGUAGES, PAGE_ORDER, PAGES, TRANSITION_ORDER, TRANSITIONS, compact};
use crate::sheet::Column;
use crate::style::{Styling, transition_id};

#[test]
fn every_table_has_every_finished_language_once_in_order() {
    let langs: Vec<&str> = LANGUAGES.to_vec();
    assert_eq!(COLUMNS.iter().map(|(l, _)| *l).collect::<Vec<_>>(), langs);
    assert_eq!(PAGES.iter().map(|(l, _)| *l).collect::<Vec<_>>(), langs);
    assert_eq!(TRANSITIONS.iter().map(|(l, _)| *l).collect::<Vec<_>>(), langs);
    let mut seen = langs.clone();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 32);
}

#[test]
fn every_language_names_every_column_page_style_and_transition() {
    for (lang, row) in COLUMNS.iter() {
        assert!(row.iter().all(|w| !w.is_empty()), "{lang}: a column without a word");
    }
    for (lang, row) in PAGES.iter() {
        assert!(row.iter().all(|w| !w.is_empty()), "{lang}: a page style without a word");
    }
    for (lang, row) in TRANSITIONS.iter() {
        assert!(row.iter().all(|w| !w.is_empty()), "{lang}: a transition without a word");
    }
}

#[test]
fn words_are_stored_compact() {
    let all = COLUMNS
        .iter()
        .flat_map(|(_, r)| r.iter())
        .chain(PAGES.iter().flat_map(|(_, r)| r.iter()))
        .chain(TRANSITIONS.iter().flat_map(|(_, r)| r.iter()))
        .flat_map(|w| w.iter());
    for w in all {
        assert!(!w.is_empty());
        assert_eq!(compact(w), *w, "not compact: {w}");
    }
}

/// One word means one thing within a table, across all languages.
#[test]
fn no_word_names_two_things() {
    let mut columns: HashMap<&str, Column> = HashMap::new();
    for (lang, row) in COLUMNS.iter() {
        for (c, words) in COLUMN_ORDER.iter().zip(row.iter()) {
            for w in words.iter() {
                let prev = columns.insert(w, *c);
                assert!(prev.is_none() || prev == Some(*c), "{lang}: `{w}` is {c:?} and {prev:?}");
            }
        }
    }
    let mut pages: HashMap<&str, &str> = HashMap::new();
    for (lang, row) in PAGES.iter() {
        for (p, words) in PAGE_ORDER.iter().zip(row.iter()) {
            for w in words.iter() {
                let prev = pages.insert(w, p);
                assert!(prev.is_none() || prev == Some(p), "{lang}: `{w}` is {p} and {prev:?}");
            }
        }
    }
    let mut transitions: HashMap<&str, Option<&str>> = HashMap::new();
    for (lang, row) in TRANSITIONS.iter() {
        for (t, words) in TRANSITION_ORDER.iter().zip(row.iter()) {
            for w in words.iter() {
                let prev = transitions.insert(w, *t);
                assert!(prev.is_none() || prev == Some(*t), "{lang}: `{w}` is {t:?} and {prev:?}");
            }
        }
    }
}

/// The reader recognises every word as its column: an older name (English, Hungarian, Voice,
/// Cinecred) never takes it first, and spacing and case do not matter.
#[test]
fn every_column_word_is_read_as_its_column() {
    for (lang, row) in COLUMNS.iter() {
        for (c, words) in COLUMN_ORDER.iter().zip(row.iter()) {
            for w in words.iter() {
                assert_eq!(Column::from_header(w), Some(*c), "{lang}: `{w}`");
                // (ß has no single upper-case letter: `FUSS` is another word)
                if w.to_uppercase().to_lowercase() == *w {
                    assert_eq!(Column::from_header(&format!("  {} ", w.to_uppercase())), Some(*c), "{lang}: `{w}` upper case");
                }
            }
        }
    }
    // spelled with spaces as a person would type it
    assert_eq!(Column::from_header("Stil der Seite"), None);
    assert_eq!(Column::from_header("Seiten Abstand"), Some(Column::PageGap));
    assert_eq!(Column::from_header("見出し"), Some(Column::Head));
    assert_eq!(Column::from_header("Nazwiska"), Some(Column::Body));
    // the Voice column and the English names are unchanged
    assert_eq!(Column::from_header("Stimme"), Some(Column::Voice));
    assert_eq!(Column::from_header("Head"), Some(Column::Head));
    assert_eq!(Column::from_header("no such column"), None);
}

#[test]
fn every_page_word_is_its_built_in_page_style() {
    let styling = Styling::default();
    for (lang, row) in PAGES.iter() {
        for (p, words) in PAGE_ORDER.iter().zip(row.iter()) {
            for w in words.iter() {
                let found = styling.page_style(w).map(|s| s.name);
                assert_eq!(found.as_deref(), Some(*p), "{lang}: `{w}`");
            }
        }
    }
    assert_eq!(styling.page_style("Bauchbinde").map(|s| s.name).as_deref(), Some("LowerThird"));
    assert_eq!(styling.page_style("Alsó sáv").map(|s| s.name).as_deref(), Some("LowerThird"));
    assert!(styling.page_style("nincs ilyen").is_none());
}

#[test]
fn every_transition_word_is_its_transition() {
    for (lang, row) in TRANSITIONS.iter() {
        for (t, words) in TRANSITION_ORDER.iter().zip(row.iter()) {
            for w in words.iter() {
                assert_eq!(transition_id(w).as_deref(), *t, "{lang}: `{w}`");
            }
        }
    }
    assert_eq!(transition_id("Fondu au noir").as_deref(), Some("dip_to_black"));
    assert_eq!(transition_id("Schnitt"), None);
    // an unknown name still passes through as an id
    assert_eq!(transition_id("page_curl").as_deref(), Some("page_curl"));
}

/// A whole sheet with German headers reads like the English one.
#[test]
fn a_german_sheet_reads_like_an_english_one() {
    let de = "Rolle,Namen,Fußzeile,Seitenstil\nRegie,Anna Kovács,,Bauchbinde\n";
    let en = "Head,Body,Tail,Page Style\nRegie,Anna Kovács,,LowerThird\n";
    let headers = |s: &str| s.lines().next().unwrap_or_default().split(',').map(Column::from_header).collect::<Vec<_>>();
    assert_eq!(headers(de), headers(en));
}
