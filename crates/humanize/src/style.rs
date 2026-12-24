// SPDX-License-Identifier: Apache-2.0 AND GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors
//
// The hint kinds (formulaic phrases, repeated sentence openings, long sentences) and the
// whitespace tidy-up are ported from `analyzeText` / `safeNormalize` of
// Final-Architecture-v3.0, commit d81b996304fd97a61ac4d5b359402d881b89d327,
// `apps/shared/humanizer/HumanizerSettingsService.cpp` (Apache-2.0); see docs/licensing.md §5.
// Changed here: articles are not counted as openings; the register hint is new.

//! Advisory style hints and whitespace tidy-up. Hints never block and say nothing about who or
//! what wrote a text.

use std::collections::BTreeMap;

use crate::{HumanizeError, check_size};

/// An average sentence longer than this many words gets a hint.
const LONG_SENTENCE_WORDS: usize = 28;
/// So many sentences with the same first word get a hint.
const REPEATS: usize = 3;

const PHRASES_HU: &[&str] = &["összességében", "fontos megjegyezni", "érdemes kiemelni", "továbbá", "mindemellett"];
const PHRASES_EN: &[&str] = &["in conclusion", "it is important to note", "it is worth noting", "delve", "tapestry", "leverage", "furthermore", "moreover"];
const ARTICLES: &[&str] = &["a", "az", "egy", "the", "an"];
/// Informal address (Hungarian pronouns only; verb endings are too ambiguous).
const INFORMAL: &[&str] = &["te", "téged", "neked", "tőled", "veled", "nálad", "rólad", "hozzád", "tiéd", "ti", "titeket", "nektek", "veletek"];
const FORMAL: &[&str] = &["ön", "önt", "önnek", "önnel", "öntől", "önök", "önöket", "önöknek", "önökkel"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hint {
    Phrase(String),
    RepeatedOpening {
        word: String,
        count: usize,
    },
    LongSentences {
        average_words: usize,
    },
    /// Both informal (tegező) and formal (magázó) address.
    MixedRegister,
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’' || c == '-')).filter(|w| !w.is_empty())
}

/// Hints for `text`; `lang` is a BCP 47 tag (`hu-HU`, `en-US`).
pub fn hints(text: &str, lang: &str) -> Result<Vec<Hint>, HumanizeError> {
    check_size(text, &[])?;
    let lower = text.to_lowercase();
    let hungarian = lang.to_ascii_lowercase().starts_with("hu");
    let phrases = if hungarian { PHRASES_HU } else { PHRASES_EN };
    let mut out: Vec<Hint> = phrases.iter().filter(|p| lower.contains(**p)).map(|p| Hint::Phrase((*p).to_string())).collect();

    let (mut sentences, mut total) = (0usize, 0usize);
    let mut openings: BTreeMap<String, usize> = BTreeMap::new();
    for sentence in lower.split(['.', '!', '?', '…', '\n']) {
        let count = words(sentence).count();
        if count == 0 {
            continue;
        }
        sentences += 1;
        total += count;
        if let Some(first) = words(sentence).find(|w| !ARTICLES.contains(w)) {
            *openings.entry(first.to_string()).or_insert(0) += 1;
        }
    }
    out.extend(openings.into_iter().filter(|o| o.1 >= REPEATS).map(|(word, count)| Hint::RepeatedOpening { word, count }));
    if let Some(average_words) = total.checked_div(sentences).filter(|a| *a > LONG_SENTENCE_WORDS) {
        out.push(Hint::LongSentences { average_words });
    }
    if hungarian && words(&lower).any(|w| INFORMAL.contains(&w)) && words(&lower).any(|w| FORMAL.contains(&w)) {
        out.push(Hint::MixedRegister);
    }
    Ok(out)
}

/// Tidy whitespace: Unix line ends, no trailing or double spaces, at most one empty line.
pub fn normalize(text: &str) -> Result<String, HumanizeError> {
    check_size(text, &[])?;
    let unix = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(unix.len());
    let mut empty = 0;
    for line in unix.split('\n') {
        let line = line.split([' ', '\t']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        empty = if line.is_empty() { empty + 1 } else { 0 };
        if empty <= 1 {
            out.push_str(&line);
            out.push('\n');
        }
    }
    Ok(out.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_name_what_to_look_at() {
        let h = hints("Továbbá a film jó. Film, film. A film hosszú. Film vége. Te láttad? Ön is?", "hu-HU").unwrap();
        assert!(h.contains(&Hint::Phrase("továbbá".into())));
        assert!(h.contains(&Hint::RepeatedOpening { word: "film".into(), count: 3 }));
        assert!(h.contains(&Hint::MixedRegister));
        let long = "word ".repeat(40);
        assert_eq!(hints(&long, "en-US").unwrap(), vec![Hint::LongSentences { average_words: 40 }]);
        assert!(hints("The cat sat. The dog ran. The end.", "en-US").unwrap().is_empty());
        assert!(hints("", "hu-HU").unwrap().is_empty());
    }

    #[test]
    fn normalize_keeps_markers() {
        assert_eq!(normalize("  Egy  [pause 1s]\t kettő \r\n\r\n\r\n\r\nhárom  ").unwrap(), "Egy [pause 1s] kettő\n\nhárom");
    }
}
