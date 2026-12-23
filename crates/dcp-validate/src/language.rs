//! DCP-29 (plan 19): `DCP.LANG.001`, the syntax of every `Language` value in a package.
//!
//! The values come from the readers that already exist: the reel assets of each composition
//! playlist and the subtitle documents the subtitle pass reads (`subtitles.rs`); nothing is read
//! twice. Only the *shape* of a tag is checked, against the well-formed language tag of RFC 5646
//! (BCP 47): primary language, optional script, region, variants, extensions and a private use
//! part, separated by `-`, case ignored. Whether a subtag is registered (IANA) is not checked,
//! and the grandfathered tags are not accepted. A missing value is the other rules' business
//! (a subtitle document without a `Language` is `DCP.RDD52.010`'s). The subtitle `Language`
//! element is an `xs:language` (ST 428-7:2014 section 5.7), which is looser than a language
//! tag, so a value that is a legal `xs:language` but not a language tag (`e`, `en_US` is not
//! even that) is a warning, not a failure.

use std::collections::BTreeMap;

use cfa4_dcp::Composition;

use crate::integrity::{asset_element, at};
use crate::rules::LANG_SYNTAX;
use crate::{Finding, Location, Status};

/// The most bytes of one value that are examined; a longer value is not a language tag anyway.
pub(crate) const MAX_VALUE: usize = 64;
/// The most distinct wrong values that get a finding of their own; the rest are counted.
const MAX_FINDINGS: usize = 200;

/// A `Language` value and where it was read.
pub(crate) struct Value {
    pub location: Location,
    pub value: String,
}

/// The `Language` values of the reel assets of the compositions.
pub(crate) fn from_compositions(cpls: &[(String, Composition)]) -> Vec<Value> {
    let mut out = Vec::new();
    for (cpl, c) in cpls {
        for (r, reel) in c.reels.iter().enumerate() {
            for a in &reel.assets {
                if let Some(value) = &a.language {
                    out.push(Value { location: at(cpl, asset_element(r, a), Some(a.pos), a.id), value: value.clone() });
                }
            }
        }
    }
    out
}

/// Why `tag` is not a well-formed language tag; `None` when it is.
pub(crate) fn problem(tag: &str) -> Option<String> {
    if tag.is_empty() {
        return Some("it is empty".into());
    }
    if tag.len() > MAX_VALUE {
        return Some(format!("it is longer than {MAX_VALUE} bytes"));
    }
    if let Some(c) = tag.chars().find(|c| !(c.is_ascii_alphanumeric() || *c == '-')) {
        return Some(match c {
            '_' => "it separates subtags with '_', a language tag uses '-'".to_string(),
            c if c.is_whitespace() => "it contains white space".to_string(),
            c => format!("it contains {c:?}, which a language tag cannot"),
        });
    }
    let subtags: Vec<&str> = tag.split('-').collect();
    if let Some(i) = subtags.iter().position(|s| s.is_empty()) {
        return Some(if i == 0 || i + 1 == subtags.len() { "it starts or ends with '-'".into() } else { "it has an empty subtag ('--')".into() });
    }
    if subtags.iter().any(|s| s.len() > 8) {
        return Some("a subtag is longer than 8 characters".into());
    }
    let alpha = |s: &str| s.bytes().all(|b| b.is_ascii_alphabetic());
    let digit = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let first = subtags[0];
    // a tag that is private use as a whole: x-...
    if first.eq_ignore_ascii_case("x") {
        return private_use(&subtags);
    }
    if !alpha(first) {
        return Some(format!("the first subtag '{first}' is not a language (letters only)"));
    }
    // RFC 5646 keeps 4 and 5 to 8 letters for future use; no language is registered with them,
    // so a word such as `english` is a mistake for `en`
    if !(2..=3).contains(&first.len()) {
        return Some(format!("the language subtag '{first}' is not a two or three letter language code (en, fr, ...)"));
    }
    let mut i = 1;
    // language extension subtags, only after a 2 or 3 letter language
    if first.len() <= 3 {
        let mut ext = 0;
        while ext < 3 && subtags.get(i).is_some_and(|s| s.len() == 3 && alpha(s)) {
            i += 1;
            ext += 1;
        }
    }
    if subtags.get(i).is_some_and(|s| s.len() == 4 && alpha(s)) {
        i += 1; // script
    }
    if subtags.get(i).is_some_and(|s| (s.len() == 2 && alpha(s)) || (s.len() == 3 && digit(s))) {
        i += 1; // region
    }
    while let Some(s) = subtags.get(i) {
        let variant = (5..=8).contains(&s.len()) || (s.len() == 4 && s.as_bytes()[0].is_ascii_digit());
        if !variant {
            break;
        }
        i += 1;
    }
    // extensions: a singleton (not x) and at least one subtag of 2 to 8 characters
    while let Some(s) = subtags.get(i) {
        if s.len() != 1 || s.eq_ignore_ascii_case("x") {
            break;
        }
        i += 1;
        let from = i;
        while subtags.get(i).is_some_and(|s| (2..=8).contains(&s.len())) {
            i += 1;
        }
        if i == from {
            return Some(format!("the extension '{s}' has no subtag after it"));
        }
    }
    if let Some(s) = subtags.get(i) {
        if s.eq_ignore_ascii_case("x") {
            return private_use(&subtags[i..]);
        }
        return Some(format!("the subtag '{s}' is not in a place a language tag allows"));
    }
    None
}

fn private_use(subtags: &[&str]) -> Option<String> {
    if subtags.len() < 2 { Some("the private use part 'x' has no subtag after it".into()) } else { None }
}

/// `DCP.LANG.001` over every value: one warning for each distinct wrong value, with how many
/// places carry it. Returns the findings and the note of a pass.
pub(crate) fn check(values: Vec<Value>) -> (Vec<Finding>, String) {
    let total = values.len();
    let mut wrong: BTreeMap<String, (Location, usize, String)> = BTreeMap::new();
    let mut counted = 0usize;
    for v in values {
        let Some(reason) = problem(&v.value) else { continue };
        let shown = shorten(&v.value);
        counted += 1;
        if let Some(e) = wrong.get_mut(&shown) {
            e.1 += 1;
        } else if wrong.len() < MAX_FINDINGS {
            wrong.insert(shown, (v.location, 1, reason));
        }
    }
    let mut out: Vec<Finding> = wrong
        .into_iter()
        .map(|(value, (location, n, reason))| {
            let more = if n > 1 { format!(" ({n} places)") } else { String::new() };
            Finding::new(LANG_SYNTAX, Status::Warning, format!("the language '{value}' is not a well-formed language tag: {reason}{more}"))
                .at(location)
                .evidence(format!("Language '{value}'; the syntax of RFC 5646 is checked, not the IANA registry"))
        })
        .collect();
    let listed: usize = out.len();
    if counted > 0 && listed == MAX_FINDINGS {
        out.push(Finding::new(
            LANG_SYNTAX,
            Status::Warning,
            format!("{counted} language values are not well-formed; the first {MAX_FINDINGS} different ones are listed"),
        ));
    }
    (out, format!("{total} language values are well-formed language tags"))
}

/// The value as it is shown: at most [`MAX_VALUE`] bytes (on a character boundary), then `…`.
fn shorten(v: &str) -> String {
    if v.len() <= MAX_VALUE {
        return v.to_string();
    }
    let mut end = MAX_VALUE;
    while !v.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &v[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_formed_tags_pass() {
        for t in ["en", "en-US", "pt-BR", "zh-Hant", "de-CH-1996", "x-private", "EN-us", "es-419", "zh-yue-HK", "sl-rozaj-biske", "en-a-bbb-x-a-ccc"] {
            assert_eq!(problem(t), None, "{t}");
        }
    }

    #[test]
    fn wrong_tags_are_named() {
        for t in ["english", "en_US", "e", "", "en--US", "123", "en US", " en", "en-", "-en", "en-a", "en-x", "x", "en-US-", "i", "abcdefghi", "en-toolongsub1"]
        {
            let p = problem(t);
            assert!(p.is_some(), "{t:?} should be rejected");
        }
        assert!(problem(&"a".repeat(65)).is_some());
    }

    #[test]
    fn findings_are_warnings_with_a_count_and_a_bounded_value() {
        let at = |n: usize| Value { location: Location { file: Some(format!("cpl{n}.xml")), ..Location::default() }, value: "en_US".into() };
        let long = Value { location: Location::default(), value: "é".repeat(100) };
        let (f, note) = check(vec![at(1), at(2), Value { location: Location::default(), value: "en".into() }, long]);
        assert_eq!(f.len(), 2);
        assert!(f.iter().all(|x| x.rule == LANG_SYNTAX && x.status == Status::Warning));
        assert!(f.iter().any(|x| x.message.contains("(2 places)") && x.location.file.as_deref() == Some("cpl1.xml")));
        assert!(f.iter().all(|x| x.message.len() < 300));
        assert!(note.starts_with("4 language values"));
    }

    #[test]
    fn many_different_wrong_values_are_bounded() {
        let values = (0..1000).map(|i| Value { location: Location::default(), value: format!("bad_{i}") }).collect();
        let (f, _) = check(values);
        assert_eq!(f.len(), MAX_FINDINGS + 1);
    }
}
