//! Anchors (PLR-F2 WP1; plan `docs/plans/CFA4-DEV-PLANNOTATOR-001-F2-RESZLETTERV.md` §3.1–3.2).
//!
//! An anchor ties a note to a span of one section's canonical text. All offsets count Unicode
//! **scalar values** (not bytes, not UTF-16), so Rust and Qt mean the same place. The stored
//! `exact` text is the original; comparison and the hash use the NFC form, so the same text typed
//! with composed or decomposed accents gives the same anchor.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

use crate::blocks::Section;
use crate::limits::{ANCHOR_CONTEXT_SCALARS, MAX_ANCHOR_SELECTION_SCALARS};

/// Why an anchor could not be made.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AnchorError {
    /// Empty selection (`start == end`, or start after end).
    #[error("ANCHOR_EMPTY: the selection is empty")]
    Empty,
    /// The selection is longer than the limit.
    #[error("ANCHOR_TOO_LONG: the selection has {0} scalar values")]
    TooLong(usize),
    /// The range reaches past the section text.
    #[error("ANCHOR_OUT_OF_RANGE: the range is outside the section text")]
    OutOfRange,
}

impl AnchorError {
    /// Stable error code for the JSON methods.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Empty => "ANCHOR_EMPTY",
            Self::TooLong(_) => "ANCHOR_TOO_LONG",
            Self::OutOfRange => "ANCHOR_OUT_OF_RANGE",
        }
    }
}

/// A stored anchor. Immutable once made; a new version gets a new link row, never an edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    /// Key of the section the anchor is in.
    pub section_key: String,
    /// The selected text, original (not normalised).
    pub exact: String,
    /// Up to 32 scalar values before the selection (original text).
    pub prefix: String,
    /// Up to 32 scalar values after the selection (original text).
    pub suffix: String,
    /// Lower-case hex SHA-256 of the NFC form of `exact`.
    pub text_hash: String,
    /// Start offset in scalar values within [`section_text`].
    pub start: usize,
    /// End offset (exclusive) in scalar values.
    pub end: usize,
}

/// NFC-normalised copy, used for every comparison.
pub fn nfc(s: &str) -> String {
    s.nfc().collect()
}

/// Canonical text of a section: the block texts joined with `\n`.
pub fn section_text(section: &Section) -> String {
    let mut out = String::new();
    for (i, b) in section.blocks.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&b.text);
    }
    out
}

/// Hash of the NFC form of a text.
pub fn text_hash(s: &str) -> String {
    let digest = Sha256::digest(nfc(s).as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Make an anchor for `start..end` (scalar offsets) of the section's canonical text.
pub fn make_anchor(section: &Section, start: usize, end: usize) -> Result<Anchor, AnchorError> {
    let chars: Vec<char> = section_text(section).chars().collect();
    if start >= end {
        return Err(AnchorError::Empty);
    }
    if end > chars.len() {
        return Err(AnchorError::OutOfRange);
    }
    let len = end - start;
    if len > MAX_ANCHOR_SELECTION_SCALARS {
        return Err(AnchorError::TooLong(len));
    }
    let exact: String = chars[start..end].iter().collect();
    let pre_start = start.saturating_sub(ANCHOR_CONTEXT_SCALARS);
    let post_end = end.saturating_add(ANCHOR_CONTEXT_SCALARS).min(chars.len());
    Ok(Anchor {
        section_key: section.key.clone(),
        text_hash: text_hash(&exact),
        prefix: chars[pre_start..start].iter().collect(),
        suffix: chars[end..post_end].iter().collect(),
        exact,
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::parse_blocks;

    fn first(src: &str) -> Section {
        parse_blocks(src).sections.into_iter().next().expect("section")
    }

    #[test]
    fn offsets_are_scalar_values() {
        let s = first("# T\n\nA😀B café\n");
        // "A😀B café": 😀 is 4 bytes, 2 UTF-16 units, 1 scalar.
        let a = make_anchor(&s, 2, 3).expect("anchor");
        assert_eq!(a.exact, "B");
        assert_eq!(a.prefix, "A😀");
        assert_eq!(a.suffix, " café");
    }

    #[test]
    fn empty_too_long_and_range_rejected() {
        let s = first("# T\n\nabc\n");
        assert_eq!(make_anchor(&s, 1, 1), Err(AnchorError::Empty));
        assert_eq!(make_anchor(&s, 2, 1), Err(AnchorError::Empty));
        assert_eq!(make_anchor(&s, 0, 9), Err(AnchorError::OutOfRange));
        let long = format!("# T\n\n{}\n", "x".repeat(MAX_ANCHOR_SELECTION_SCALARS + 1));
        let s = first(&long);
        assert!(matches!(make_anchor(&s, 0, MAX_ANCHOR_SELECTION_SCALARS + 1), Err(AnchorError::TooLong(_))));
        assert!(make_anchor(&s, 0, MAX_ANCHOR_SELECTION_SCALARS).is_ok());
    }

    #[test]
    fn composed_and_decomposed_accent_share_hash_but_keep_original() {
        let composed = first("# T\n\n\u{e9}t\n");
        let decomposed = first("# T\n\ne\u{301}t\n");
        let a = make_anchor(&composed, 0, 1).expect("a");
        let b = make_anchor(&decomposed, 0, 2).expect("b");
        assert_eq!(a.text_hash, b.text_hash);
        assert_ne!(a.exact, b.exact);
        assert_eq!(nfc(&a.exact), nfc(&b.exact));
    }

    #[test]
    fn context_stops_at_section_edges_and_is_capped() {
        let body = "y".repeat(100);
        let s = first(&format!("# T\n\n{body}\n"));
        let a = make_anchor(&s, 50, 52).expect("a");
        assert_eq!(a.prefix.chars().count(), ANCHOR_CONTEXT_SCALARS);
        assert_eq!(a.suffix.chars().count(), ANCHOR_CONTEXT_SCALARS);
        let a = make_anchor(&s, 0, 2).expect("a");
        assert_eq!(a.prefix, "");
    }

    #[test]
    fn same_sentence_twice_differs_by_offset_and_context() {
        let s = first("# T\n\nfoo bar. one\n\nfoo bar. two\n");
        let text = section_text(&s);
        let second = text.rfind("foo").map(|b| text[..b].chars().count()).expect("pos");
        let a1 = make_anchor(&s, 0, 8).expect("a1");
        let a2 = make_anchor(&s, second, second + 8).expect("a2");
        assert_eq!(a1.text_hash, a2.text_hash);
        assert_ne!(a1.suffix, a2.suffix);
    }

    #[test]
    fn table_cell_and_code_block_anchor() {
        let s = first("# T\n\n```\nlet x = 1;\n```\n\n| a | b |\n|---|---|\n| c | d |\n");
        let text = section_text(&s);
        let n = text.chars().count();
        assert!(make_anchor(&s, 0, n).is_ok());
    }
}
