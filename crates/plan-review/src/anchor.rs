//! Annotation anchors (PLR-F2, WP1; plan `docs/plans/CFA4-DEV-PLANNOTATOR-001-F2-RESZLETTERV.md` 3.1, 3.2).
//!
//! An anchor ties an annotation to a stretch of one section's canonical text. All offsets are in
//! **Unicode scalar values** of the section's canonical text (blocks joined by `\n`), so Rust and the Qt
//! side point at the same place. The stored quote is the **original** text; comparison (hash, later
//! re-anchoring and diff) uses the **NFC** form, so the same text typed with precomposed or decomposed
//! accents is the same anchor.

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::blocks::Section;
use crate::canon::content_sha256;
use crate::limits::{ANCHOR_CONTEXT_SCALARS, MAX_ANCHOR_SCALARS};

/// Why an anchor could not be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AnchorError {
    /// The selection is empty (`start >= end`).
    #[error("ANCHOR_EMPTY: the selection is empty")]
    Empty,
    /// The selection is longer than [`MAX_ANCHOR_SCALARS`].
    #[error("ANCHOR_TOO_LONG: the selection is longer than {MAX_ANCHOR_SCALARS} characters")]
    TooLong,
    /// The selection reaches past the end of the section text.
    #[error("ANCHOR_OUT_OF_RANGE: the selection is outside the section text")]
    OutOfRange,
}

/// An anchor, bound to one plan version and never changed afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    /// Key of the section the selection is in.
    pub section_key: String,
    /// The selected text, original (not normalised).
    pub exact: String,
    /// Up to [`ANCHOR_CONTEXT_SCALARS`] scalars before the selection (stops at the section start).
    pub prefix: String,
    /// Up to [`ANCHOR_CONTEXT_SCALARS`] scalars after the selection (stops at the section end).
    pub suffix: String,
    /// SHA-256 (hex) of the NFC form of `exact`.
    pub text_hash: String,
    /// Start offset in scalars of the section canonical text.
    pub start: usize,
    /// End offset (exclusive), in scalars.
    pub end: usize,
}

/// The canonical text of a section: its blocks' text joined by `\n`. The heading is not part of it.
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

/// The NFC form used for every comparison.
pub fn nfc(s: &str) -> String {
    s.nfc().collect()
}

/// Hex SHA-256 of the NFC form of `s`.
pub fn text_hash(s: &str) -> String {
    content_sha256(&nfc(s))
}

/// Take `len` scalars of `s` starting at scalar offset `start`; `None` if the range is outside.
fn scalar_slice(s: &str, start: usize, len: usize) -> String {
    s.chars().skip(start).take(len).collect()
}

/// Make an anchor for the scalar range `start..end` of `section`'s canonical text.
pub fn make_anchor(section: &Section, start: usize, end: usize) -> Result<Anchor, AnchorError> {
    make_anchor_in_text(&section.key, &section_text(section), start, end)
}

/// Same as [`make_anchor`] over an already built section text.
pub fn make_anchor_in_text(section_key: &str, text: &str, start: usize, end: usize) -> Result<Anchor, AnchorError> {
    if start >= end {
        return Err(AnchorError::Empty);
    }
    let len = end - start;
    if len > MAX_ANCHOR_SCALARS {
        return Err(AnchorError::TooLong);
    }
    let total = text.chars().count();
    if end > total {
        return Err(AnchorError::OutOfRange);
    }
    let exact = scalar_slice(text, start, len);
    let pre_start = start.saturating_sub(ANCHOR_CONTEXT_SCALARS);
    let prefix = scalar_slice(text, pre_start, start - pre_start);
    let suffix = scalar_slice(text, end, ANCHOR_CONTEXT_SCALARS);
    Ok(Anchor { section_key: section_key.to_owned(), text_hash: text_hash(&exact), exact, prefix, suffix, start, end })
}

/// Number of scalars of `s`.
pub fn scalar_len(s: &str) -> usize {
    s.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::parse_blocks;

    fn sec(src: &str, idx: usize) -> Section {
        parse_blocks(src).sections[idx].clone()
    }

    #[test]
    fn basic_anchor_and_context() {
        let s = sec("# T\n\nHello brave new world.\n", 0);
        let a = make_anchor(&s, 6, 11).unwrap();
        assert_eq!(a.exact, "brave");
        assert_eq!(a.prefix, "Hello ");
        assert_eq!(a.suffix, " new world.");
        assert_eq!(a.section_key, "t");
    }

    #[test]
    fn context_stops_at_32_scalars() {
        let body = "a".repeat(100);
        let s = sec(&format!("# T\n\n{body}\n"), 0);
        let a = make_anchor(&s, 50, 52).unwrap();
        assert_eq!(scalar_len(&a.prefix), 32);
        assert_eq!(scalar_len(&a.suffix), 32);
    }

    #[test]
    fn empty_and_too_long_and_out_of_range() {
        let s = sec("# T\n\nabc\n", 0);
        assert_eq!(make_anchor(&s, 1, 1), Err(AnchorError::Empty));
        assert_eq!(make_anchor(&s, 2, 1), Err(AnchorError::Empty));
        assert_eq!(make_anchor(&s, 0, 4), Err(AnchorError::OutOfRange));
        let long = "x".repeat(MAX_ANCHOR_SCALARS + 1);
        let s = sec(&format!("# T\n\n{long}\n"), 0);
        assert_eq!(make_anchor(&s, 0, MAX_ANCHOR_SCALARS + 1), Err(AnchorError::TooLong));
        assert!(make_anchor(&s, 0, MAX_ANCHOR_SCALARS).is_ok());
    }

    #[test]
    fn offsets_are_scalars_not_bytes_or_utf16() {
        // 😀 is 4 bytes in UTF-8 and 2 units in UTF-16, but one scalar.
        let s = sec("# T\n\n😀 árvíz 😀 x\n", 0);
        let a = make_anchor(&s, 2, 7).unwrap();
        assert_eq!(a.exact, "árvíz");
        assert_eq!(a.prefix, "😀 ");
        let a = make_anchor(&s, 8, 9).unwrap();
        assert_eq!(a.exact, "😀");
    }

    #[test]
    fn nfc_equal_hash_original_quote_kept() {
        let composed = "caf\u{e9}";
        let decomposed = "cafe\u{301}";
        assert_ne!(composed, decomposed);
        assert_eq!(text_hash(composed), text_hash(decomposed));
        let s = sec(&format!("# T\n\n{decomposed}\n"), 0);
        let a = make_anchor(&s, 0, scalar_len(decomposed)).unwrap();
        assert_eq!(a.exact, decomposed, "the stored quote is not normalised");
        assert_eq!(a.text_hash, text_hash(composed));
    }

    #[test]
    fn same_sentence_twice_gets_different_context() {
        let s = sec("# T\n\nfoo bar. Then foo bar. End.\n", 0);
        let first = make_anchor(&s, 0, 8).unwrap();
        let second = make_anchor(&s, 14, 22).unwrap();
        assert_eq!(first.exact, second.exact);
        assert_ne!((&first.prefix, &first.suffix), (&second.prefix, &second.suffix));
    }

    #[test]
    fn table_cell_and_code_block_text() {
        let s = sec("# T\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nlet x = 1;\n```\n", 0);
        let text = section_text(&s);
        assert!(text.contains("let x = 1;"));
        let i = text.find("let x").unwrap();
        let start = text[..i].chars().count();
        let a = make_anchor(&s, start, start + 3).unwrap();
        assert_eq!(a.exact, "let");
    }

    #[test]
    fn preamble_has_empty_key() {
        let s = sec("intro text\n\n# T\n\nbody\n", 0);
        let a = make_anchor(&s, 0, 5).unwrap();
        assert_eq!(a.section_key, "");
        assert_eq!(a.exact, "intro");
    }

    #[test]
    fn hostile_ranges_do_not_panic() {
        let s = sec("# T\n\nabc\n", 0);
        for (a, b) in [(0, usize::MAX), (usize::MAX, 0), (usize::MAX - 1, usize::MAX), (3, 3)] {
            let _ = make_anchor(&s, a, b);
        }
    }
}
