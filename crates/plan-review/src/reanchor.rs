//! Re-anchoring (PLR-F2, WP2; plan 3.3): what happens to an annotation when a new plan version appears.
//!
//! The result is deterministic and **never a guess**: only one exact, context-confirmed hit in the same
//! section is carried over by itself. Everything doubtful is `needs_reanchor` with a short candidate
//! list that the user confirms. Fuzzy (similar-text) matching is never used to pick a place.

use serde::{Deserialize, Serialize};
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class, is_nfc};

use crate::anchor::{Anchor, nfc, section_text};
use crate::blocks::BlockModel;
use crate::limits::ANCHOR_CONTEXT_SCALARS;

/// At most this many candidates are listed.
pub const MAX_CANDIDATES: usize = 5;
/// More exact hits than this in one search count as ambiguous without listing them all.
const MAX_HITS: usize = 1_000;

/// One place the annotation could move to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// Section of the hit.
    pub section_key: String,
    /// Start, in scalars of the section canonical text of the new version.
    pub start: usize,
    /// End (exclusive).
    pub end: usize,
    /// Number of context scalars that agree (prefix and suffix together, 0..=64).
    pub context_score: usize,
}

/// The result for one annotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Reanchored {
    /// One exact hit with the same context, in the same section: moved automatically.
    Carried {
        /// The place in the new version.
        to: Candidate,
    },
    /// Doubtful: the user must confirm one of the candidates (possibly none fits).
    NeedsReanchor {
        /// Best first, at most [`MAX_CANDIDATES`].
        candidates: Vec<Candidate>,
    },
    /// The quote is not in the new version.
    Orphaned,
}

/// NFC text of a section plus, for every NFC scalar boundary that maps back to an original boundary,
/// the original scalar offset. `None` map = identical (text already NFC).
struct Normalised {
    text: Vec<char>,
    /// `(nfc_offset, original_offset)` at chunk boundaries; `None` if the text was already NFC.
    map: Option<Vec<(usize, usize)>>,
    /// `false` if the chunk-wise form disagreed with the whole-text form: no offsets can be trusted.
    mappable: bool,
}

fn normalise(orig: &str) -> Normalised {
    if is_nfc(orig) {
        return Normalised { text: orig.chars().collect(), map: None, mappable: true };
    }
    let whole: Vec<char> = orig.nfc().collect();
    // Chunks start at every starter (combining class 0); each chunk is normalised on its own.
    let chars: Vec<char> = orig.chars().collect();
    let mut map = vec![(0usize, 0usize)];
    let mut rebuilt: Vec<char> = Vec::with_capacity(whole.len());
    let mut chunk_start = 0usize;
    for i in 1..=chars.len() {
        if i == chars.len() || canonical_combining_class(chars[i]) == 0 {
            let chunk: String = chars[chunk_start..i].iter().collect();
            rebuilt.extend(chunk.nfc());
            map.push((rebuilt.len(), i));
            chunk_start = i;
        }
    }
    let mappable = rebuilt == whole;
    Normalised { text: whole, map: Some(map), mappable }
}

impl Normalised {
    /// Original offset for an NFC offset, if it lies on a chunk boundary.
    fn to_original(&self, nfc_off: usize) -> Option<usize> {
        match &self.map {
            None => Some(nfc_off),
            Some(m) if self.mappable => m.iter().find(|(n, _)| *n == nfc_off).map(|(_, o)| *o),
            Some(_) => None,
        }
    }
}

/// Every start of `needle` in `hay` (overlapping hits included), at most `MAX_HITS + 1` of them.
fn find_all(hay: &[char], needle: &[char]) -> Vec<usize> {
    let mut out = Vec::new();
    if needle.is_empty() || needle.len() > hay.len() {
        return out;
    }
    let first = needle[0];
    for i in 0..=(hay.len() - needle.len()) {
        if hay[i] == first && hay[i..i + needle.len()] == *needle {
            out.push(i);
            if out.len() > MAX_HITS {
                break;
            }
        }
    }
    out
}

/// Scalars that agree reading outwards from the match: the prefix backwards, the suffix forwards.
fn context_score(text: &[char], start: usize, end: usize, prefix: &[char], suffix: &[char]) -> (usize, bool) {
    let before = &text[start.saturating_sub(ANCHOR_CONTEXT_SCALARS)..start];
    let after = &text[end..text.len().min(end + ANCHOR_CONTEXT_SCALARS)];
    let back = before.iter().rev().zip(prefix.iter().rev()).take_while(|(a, b)| a == b).count();
    let fwd = after.iter().zip(suffix.iter()).take_while(|(a, b)| a == b).count();
    // An old context shortened by a section edge only has to be the tail/head of the new surroundings.
    let full = before.ends_with(prefix) && after.starts_with(suffix);
    (back + fwd, full)
}

/// Decide what becomes of `old` in the new version `new`.
pub fn reanchor(old: &Anchor, new: &BlockModel) -> Reanchored {
    let needle: Vec<char> = nfc(&old.exact).chars().collect();
    let prefix: Vec<char> = nfc(&old.prefix).chars().collect();
    let suffix: Vec<char> = nfc(&old.suffix).chars().collect();

    let same_key = new.sections.iter().find(|s| s.key == old.section_key);
    let scope: Vec<&crate::blocks::Section> = match same_key {
        Some(s) => vec![s],
        None => new.sections.iter().collect(),
    };

    // (candidate, context fully equal)
    let mut hits: Vec<(Candidate, bool)> = Vec::new();
    let mut overflow = false;
    for sec in scope {
        let norm = normalise(&section_text(sec));
        let found = find_all(&norm.text, &needle);
        if found.len() > MAX_HITS {
            overflow = true;
        }
        for s in found.into_iter().take(MAX_HITS) {
            let e = s + needle.len();
            let (score, full) = context_score(&norm.text, s, e, &prefix, &suffix);
            if let (Some(os), Some(oe)) = (norm.to_original(s), norm.to_original(e)) {
                hits.push((Candidate { section_key: sec.key.clone(), start: os, end: oe, context_score: score }, full));
            } else {
                // A hit inside a composed cluster cannot be shown at an exact place: never automatic.
                overflow = true;
            }
        }
    }

    if hits.is_empty() && !overflow {
        return Reanchored::Orphaned;
    }
    if hits.len() == 1 && !overflow && same_key.is_some() && hits[0].1 {
        return Reanchored::Carried { to: hits.remove(0).0 };
    }
    hits.sort_by(|a, b| b.0.context_score.cmp(&a.0.context_score).then_with(|| a.0.section_key.cmp(&b.0.section_key)).then_with(|| a.0.start.cmp(&b.0.start)));
    let candidates: Vec<Candidate> = hits.into_iter().take(MAX_CANDIDATES).map(|(c, _)| c).collect();
    Reanchored::NeedsReanchor { candidates }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchor::make_anchor;
    use crate::blocks::parse_blocks;

    fn anchor_in(src: &str, sec: usize, quote: &str) -> Anchor {
        let m = parse_blocks(src);
        let s = &m.sections[sec];
        let text = section_text(s);
        let b = text.find(quote).unwrap();
        let start = text[..b].chars().count();
        make_anchor(s, start, start + quote.chars().count()).unwrap()
    }

    #[test]
    fn unchanged_text_is_carried_with_new_offsets() {
        let a = anchor_in("# A\n\nHello brave new world.\n", 0, "brave");
        let new = parse_blocks("# A\n\nHello brave new world.\n\n# B\n\nmore\n");
        match reanchor(&a, &new) {
            Reanchored::Carried { to } => assert_eq!((to.start, to.end), (6, 11)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn shifted_text_with_same_context_is_carried() {
        let a = anchor_in("# A\n\nHello brave new world.\n", 0, "brave");
        let new = parse_blocks("# A\n\nIntro line.\n\nHello brave new world.\n");
        match reanchor(&a, &new) {
            Reanchored::Carried { to } => assert_eq!(to.start, 6 + "Intro line.\n".len()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn changed_context_needs_reanchor() {
        let a = anchor_in("# A\n\nHello brave new world.\n", 0, "brave");
        let new = parse_blocks("# A\n\nGoodbye brave old world.\n");
        match reanchor(&a, &new) {
            Reanchored::NeedsReanchor { candidates } => assert_eq!(candidates.len(), 1),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn repeated_quote_is_ambiguous_never_automatic() {
        let a = anchor_in("# A\n\nfoo bar. Then foo bar. End.\n", 0, "foo bar");
        let new = parse_blocks("# A\n\nfoo bar. Then foo bar. End.\n");
        match reanchor(&a, &new) {
            Reanchored::NeedsReanchor { candidates } => {
                assert_eq!(candidates.len(), 2);
                assert!(candidates[0].context_score >= candidates[1].context_score);
            }
            // The first occurrence has a unique context, so it must NOT be the only hit here.
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn renamed_section_is_not_carried_automatically() {
        let a = anchor_in("# Old\n\nHello brave new world.\n", 0, "brave");
        let new = parse_blocks("# Renamed\n\nHello brave new world.\n");
        match reanchor(&a, &new) {
            Reanchored::NeedsReanchor { candidates } => {
                assert_eq!(candidates[0].section_key, "renamed");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn missing_quote_is_orphaned() {
        let a = anchor_in("# A\n\nHello brave new world.\n", 0, "brave");
        assert_eq!(reanchor(&a, &parse_blocks("# A\n\nHello world.\n")), Reanchored::Orphaned);
        assert_eq!(reanchor(&a, &parse_blocks("")), Reanchored::Orphaned);
    }

    #[test]
    fn decomposed_and_composed_accents_match_and_offsets_are_original() {
        let a = anchor_in("# A\n\nVan egy cafe\u{301} itt.\n", 0, "cafe\u{301}");
        let new = parse_blocks("# A\n\nVan egy caf\u{e9} itt.\n");
        match reanchor(&a, &new) {
            Reanchored::Carried { to } => assert_eq!((to.start, to.end), (8, 12)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn deterministic() {
        let a = anchor_in("# A\n\nfoo bar. Then foo bar. End.\n", 0, "foo bar");
        let new = parse_blocks("# A\n\nfoo bar. Then foo bar. End.\n");
        assert_eq!(reanchor(&a, &new), reanchor(&a, &new));
    }

    #[test]
    fn many_hits_do_not_blow_up() {
        let a = anchor_in("# A\n\nx\n", 0, "x");
        let new = parse_blocks(&format!("# A\n\n{}\n", "x".repeat(50_000)));
        assert!(matches!(reanchor(&a, &new), Reanchored::NeedsReanchor { .. }));
    }
}
