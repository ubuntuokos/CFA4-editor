// SPDX-License-Identifier: Apache-2.0 AND GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors
//
// The idea of comparing the protected sets of the original and the rewrite (numbers, URLs,
// quotes, citation markers) is ported from `compareText` / `extractMatches` of
// Final-Architecture-v3.0, commit d81b996304fd97a61ac4d5b359402d881b89d327,
// `apps/shared/humanizer/HumanizerSettingsService.cpp` (Apache-2.0); see docs/licensing.md §5.
// Changed here: signs, grouped digits, units, percent, Hungarian and guillemet quotes, names and
// glossary terms; newly added content is rejected too.

//! What a rewrite must not change.

use std::collections::{BTreeMap, BTreeSet};

use crate::{HumanizeError, check_size};

/// What kind of protected content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Number,
    Url,
    Quote,
    /// Anything in square brackets: citation marks, `[pause 1s]`, `[cue …]`.
    Marker,
    Name,
    Term,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Number => "number",
            Kind::Url => "url",
            Kind::Quote => "quote",
            Kind::Marker => "marker",
            Kind::Name => "name",
            Kind::Term => "term",
        }
    }
}

/// One protected piece of a text; `start..end` are byte offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
    /// The value that is compared (whitespace in it is normalised).
    pub value: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// In the original, not (often enough) in the rewrite.
    Missing,
    /// In the rewrite, not in the original.
    Added,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub change: Change,
    pub kind: Kind,
    pub value: String,
}

/// A rewrite that passed [`verify`]; only `verify` makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedRewrite {
    text: String,
}

impl VerifiedRewrite {
    pub fn text(&self) -> &str {
        &self.text
    }
}

const UNITS: &[&str] = &[
    "%", "‰", "°C", "°F", "°", "km/h", "m/s", "km", "cm", "mm", "m", "kg", "g", "ms", "s", "kHz", "Hz", "fps", "kbps", "Mbps", "GB", "MB", "kB", "TB", "Ft",
    "HUF", "EUR", "USD", "GBP", "€", "$", "£", "dB", "px",
];
const CURRENCY_PREFIX: &[char] = &['€', '$', '£'];
/// Capitalised words that are not names.
const NOT_NAMES: &[&str] = &["Ön", "Önök", "Önnek", "Önöknek", "Önnel", "Önökkel", "Önt", "Önöket", "I"];

struct Chars<'a> {
    text: &'a str,
    list: Vec<(usize, char)>,
}

impl<'a> Chars<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, list: text.char_indices().collect() }
    }
    fn at(&self, i: usize) -> Option<char> {
        self.list.get(i).map(|c| c.1)
    }
    fn byte(&self, i: usize) -> usize {
        self.list.get(i).map_or(self.text.len(), |c| c.0)
    }
    fn slice(&self, from: usize, to: usize) -> &'a str {
        self.text.get(self.byte(from)..self.byte(to)).unwrap_or("")
    }
    fn digit(&self, i: usize) -> bool {
        self.at(i).is_some_and(|c| c.is_ascii_digit())
    }
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn taken(spans: &[Span], start: usize, end: usize) -> bool {
    spans.iter().any(|s| start < s.end && s.start < end)
}

fn urls(text: &str, out: &mut Vec<Span>) {
    let mut offset = 0;
    for word in text.split_inclusive(char::is_whitespace) {
        let lower = word.to_ascii_lowercase();
        if let Some(at) = lower.find("http://").or_else(|| lower.find("https://")).or_else(|| lower.find("www.")) {
            let tail = word.get(at..).unwrap_or("").trim_end();
            let url = tail.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '"', '”', '’']);
            if !url.is_empty() {
                let start = offset + at;
                out.push(Span { kind: Kind::Url, start, end: start + url.len(), value: url.to_string() });
            }
        }
        offset += word.len();
    }
}

/// Paired delimiters: every `open` pairs with the next of its `close` characters.
fn pairs(c: &Chars<'_>, out: &mut Vec<Span>, kind: Kind, delims: &[(char, &[char])], max: usize) {
    let mut i = 0;
    while let Some(ch) = c.at(i) {
        let found = delims
            .iter()
            .find(|d| d.0 == ch)
            .and_then(|(_, close)| (i + 1..c.list.len().min(i.saturating_add(max))).find(|&j| c.at(j).is_some_and(|x| close.contains(&x))));
        match found {
            Some(j) => {
                let value = squash(c.slice(i + 1, j));
                if !value.is_empty() {
                    out.push(Span { kind, start: c.byte(i), end: c.byte(j + 1), value });
                }
                i = j + 1;
            }
            None => i += 1,
        }
    }
}

/// Is `i` the start of a group of exactly three digits?
fn three_digits(c: &Chars<'_>, i: usize) -> bool {
    c.digit(i) && c.digit(i + 1) && c.digit(i + 2) && !c.digit(i + 3)
}

fn numbers(c: &Chars<'_>, out: &mut Vec<Span>) {
    let mut i = 0;
    let mut found = Vec::new();
    while i < c.list.len() {
        if !c.digit(i) {
            i += 1;
            continue;
        }
        let mut start = i;
        let mut value = String::new();
        // a sign that does not join two words or numbers
        if let Some(sign @ ('-' | '+' | '−')) = i.checked_sub(1).and_then(|p| c.at(p))
            && !i.checked_sub(2).and_then(|p| c.at(p)).is_some_and(char::is_alphanumeric)
        {
            start = i - 1;
            value.push(if sign == '+' { '+' } else { '-' });
        }
        if let Some(cur) = start.checked_sub(1).and_then(|p| c.at(p)).filter(|x| CURRENCY_PREFIX.contains(x)) {
            start -= 1;
            value.insert(0, cur);
        }
        let mut j = i;
        loop {
            while c.digit(j) {
                value.extend(c.at(j));
                j += 1;
            }
            match c.at(j) {
                Some(sep @ ('.' | ',' | ':' | '/' | '-' | '–')) if c.digit(j + 1) => {
                    value.push(if sep == '–' { '-' } else { sep });
                    j += 1;
                }
                // thousands grouped by a space: "1 000 000"
                Some(' ' | '\u{a0}' | '\u{202f}') if three_digits(c, j + 1) => j += 1,
                _ => break,
            }
        }
        // letters glued to the number ("4K", "30fps"), else a unit after one space ("5 km")
        let glued = (j..c.list.len()).find(|&k| !c.at(k).is_some_and(char::is_alphabetic)).unwrap_or(c.list.len());
        let after = if glued > j {
            value.push_str(c.slice(j, glued));
            glued
        } else {
            let from = if matches!(c.at(j), Some(' ' | '\u{a0}' | '\u{202f}')) { j + 1 } else { j };
            let unit = UNITS.iter().filter_map(|u| {
                let len = u.chars().count();
                let end = from + len;
                let whole = !(u.ends_with(char::is_alphabetic) && c.at(end).is_some_and(char::is_alphanumeric));
                (end <= c.list.len() && c.slice(from, end) == *u && whole).then_some((len, u))
            });
            match unit.max_by_key(|u| u.0) {
                Some((len, u)) => {
                    value.push_str(u);
                    from + len
                }
                None => j,
            }
        };
        found.push(Span { kind: Kind::Number, start: c.byte(start), end: c.byte(after), value });
        i = after.max(i + 1);
    }
    found.retain(|n| !taken(out, n.start, n.end));
    out.append(&mut found);
}

/// Words with their byte ranges; a word is a run of letters and digits.
fn words(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, ch) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (start, ch.is_alphanumeric()) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                out.extend(text.get(s..i).map(|w| (s, w)));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Capitalised words inside a sentence.
fn names(text: &str, out: &mut Vec<Span>) {
    let mut last_end = 0;
    let mut found = Vec::new();
    for (n, (start, word)) in words(text).into_iter().enumerate() {
        let between = text.get(last_end..start).unwrap_or("");
        last_end = start + word.len();
        let opens_sentence = n == 0 || between.contains(['.', '!', '?', '…', '\n', ':']);
        let mut chars = word.chars();
        let capitalised = chars.next().is_some_and(char::is_uppercase) && word.chars().count() > 1;
        if !opens_sentence && capitalised && !NOT_NAMES.contains(&word) && !taken(out, start, last_end) {
            found.push(Span { kind: Kind::Name, start, end: last_end, value: word.to_string() });
        }
    }
    out.append(&mut found);
}

/// The protected pieces of `text`, in text order. `terms` are glossary entries to keep verbatim.
pub fn extract_protected(text: &str, terms: &[String]) -> Result<Vec<Span>, HumanizeError> {
    check_size(text, terms)?;
    let c = Chars::new(text);
    let mut out = Vec::new();
    urls(text, &mut out);
    pairs(&c, &mut out, Kind::Marker, &[('[', &[']'])], 120);
    pairs(&c, &mut out, Kind::Quote, &[('"', &['"']), ('“', &['”']), ('„', &['”', '“', '"']), ('«', &['»']), ('»', &['«'])], 2000);
    numbers(&c, &mut out);
    for term in terms.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        out.extend(text.match_indices(term).map(|(start, m)| Span { kind: Kind::Term, start, end: start + m.len(), value: term.to_string() }));
    }
    names(text, &mut out);
    out.sort_by_key(|s| (s.start, s.end, s.kind));
    out.dedup();
    Ok(out)
}

fn counts(spans: &[Span], kind: Kind) -> BTreeMap<&str, usize> {
    let mut m = BTreeMap::new();
    for s in spans.iter().filter(|s| s.kind == kind) {
        *m.entry(s.value.as_str()).or_insert(0) += 1;
    }
    m
}

/// Check that `candidate` keeps everything protected in `source` and adds nothing of that kind.
pub fn verify(source: &str, candidate: &str, terms: &[String]) -> Result<VerifiedRewrite, HumanizeError> {
    let before = extract_protected(source, terms)?;
    let after = extract_protected(candidate, terms)?;
    let mut bad = Vec::new();
    for kind in [Kind::Number, Kind::Url, Kind::Quote, Kind::Marker, Kind::Term] {
        let (old, new) = (counts(&before, kind), counts(&after, kind));
        for (value, n) in &old {
            if new.get(value).copied().unwrap_or(0) < *n {
                bad.push(Violation { change: Change::Missing, kind, value: (*value).to_string() });
            }
        }
        for (value, n) in &new {
            if old.get(value).copied().unwrap_or(0) < *n {
                bad.push(Violation { change: Change::Added, kind, value: (*value).to_string() });
            }
        }
    }
    // Names may take a suffix ("Budapest" → "Budapesten") and may move to a sentence start.
    let candidate_words: BTreeSet<&str> = words(candidate).into_iter().map(|w| w.1).collect();
    for name in counts(&before, Kind::Name).into_keys() {
        if !candidate_words.range(name..).next().is_some_and(|w| w.starts_with(name)) {
            bad.push(Violation { change: Change::Missing, kind: Kind::Name, value: name.to_string() });
        }
    }
    let source_words: BTreeSet<String> = words(source).into_iter().map(|w| w.1.to_lowercase()).collect();
    for name in counts(&after, Kind::Name).into_keys() {
        let lower = name.to_lowercase();
        // known if a source word is the name or its stem ("Budapesten" from "Budapest")
        let known = lower
            .char_indices()
            .map(|(i, ch)| i + ch.len_utf8())
            .filter_map(|end| lower.get(..end))
            .any(|stem| stem.chars().count() >= 3 && source_words.contains(stem))
            || source_words.contains(&lower);
        if !known {
            bad.push(Violation { change: Change::Added, kind: Kind::Name, value: name.to_string() });
        }
    }
    if bad.is_empty() { Ok(VerifiedRewrite { text: candidate.to_string() }) } else { Err(HumanizeError::Violations(bad)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bad(a: &str, b: &str) -> Vec<Violation> {
        match verify(a, b, &[]) {
            Err(HumanizeError::Violations(v)) => v,
            other => panic!("expected violations for {a:?} → {b:?}, got {other:?}"),
        }
    }

    #[test]
    fn every_adversarial_change_is_rejected() {
        for (a, b) in [
            ("A kereslet 50% volt.", "A kereslet 50 volt."),
            ("Kint -3.5 fok van.", "Kint 3.5 fok van."),
            ("Ára 1 000 000 Ft.", "Ára 1 000 Ft."),
            ("Azt mondta: „soha többé” neki.", "Azt mondta: „talán” neki."),
            ("Az út 5 km hosszú.", "Az út 5 m hosszú."),
            ("Lásd https://cfa4.example/a?x=1.", "Lásd az oldalt."),
            ("Kezdés 12:30-kor.", "Kezdés 30:12-kor."),
            ("Jó napot.", "Jó napot, 2026-ban."),
            ("Egy [pause 1s] kettő.", "Egy kettő."),
            ("Lásd [3].", "Lásd [4]."),
            ("Tegnap Péter itt volt.", "Tegnap itt volt."),
            ("Tegnap itt volt.", "Tegnap Péter itt volt."),
            ("It costs $5 now.", "It costs €5 now."),
            ("4K felvétel.", "8K felvétel."),
        ] {
            assert!(!bad(a, b).is_empty(), "{a:?} → {b:?}");
        }
    }

    #[test]
    fn harmless_rewrites_pass() {
        for (a, b) in [
            ("A film 2026-ban készült, 1 000 példányban.", "1\u{a0}000 példányban készült a film 2026-ban."),
            ("Tegnap Budapest ünnepelt.", "Ünnepelt tegnap Budapesten a város."),
            ("Azt írta: „igen, ma” nekem.", "Nekem azt írta: “igen,  ma”."),
            ("Kérem, figyeljen Ön is.", "Figyeljen, kérem."),
            ("Az ára 5 € és 10%.", "10% és 5 € az ára."),
        ] {
            assert_eq!(verify(a, b, &[]).map(|v| v.text().to_string()), Ok(b.to_string()), "{a:?}");
        }
    }

    #[test]
    fn glossary_terms_and_limits() {
        let terms = vec!["vágóasztal".to_string()];
        assert!(verify("A vágóasztal kész.", "Az asztal kész.", &terms).is_err());
        assert!(verify("A vágóasztal kész.", "Kész a vágóasztal.", &terms).is_ok());
        assert_eq!(verify(&"a".repeat(crate::MAX_TEXT_BYTES + 1), "a", &[]), Err(HumanizeError::TooLarge));
        assert_eq!(extract_protected("a", &vec![String::new(); crate::MAX_TERMS + 1]), Err(HumanizeError::BadTerms));
    }

    #[test]
    fn hostile_input_does_not_panic() {
        // every prefix of a text full of edge cases, and a few degenerate ones
        let nasty = "„» « [ ] \" -1 +2 $ € 1 000 000 % www. http:// 12:3–4 ‰ °C é😀 [pause";
        for (i, _) in nasty.char_indices() {
            let _ = extract_protected(nasty.get(..i).unwrap_or(""), &["é".to_string()]);
        }
        for text in ["[[[[[[", "\"\"\"", "----5", "9", "€", "1,", ".5"] {
            let _ = verify(text, nasty, &[]);
        }
    }

    /// Fuzz (T-02): random mixes of the pieces the extractor treats specially. Nothing panics,
    /// every span's text comes from the input, and a text always passes against itself.
    #[test]
    fn random_input_is_extracted_and_passes_against_itself() {
        const PIECES: &[&str] = &[
            "1", "000", "50", "%", "-", "+", ".", ",", ":", " ", " ", "\n", "€", "$", "°C", "km", "„", "”", "»", "«", "\"", "[", "]", "(", ")", "www.",
            "http://", "@", "Anna", "Ő", "é", "😀", "és", "–", "…", "\u{a0}", "\u{202f}",
        ];
        // a fixed xorshift sequence, so a failure can be reproduced
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % n.max(1) as u64).unwrap_or(0)
        };
        for _ in 0..3000 {
            let text: String = (0..next(40)).filter_map(|_| PIECES.get(next(PIECES.len())).copied()).collect();
            let found = extract_protected(&text, &["Anna".to_string()]);
            assert!(found.is_ok(), "{text:?}");
            assert!(verify(&text, &text, &[]).is_ok(), "{text:?} does not pass against itself");
        }
    }
}
