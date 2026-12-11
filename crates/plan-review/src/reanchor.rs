//! Re-anchoring (PLR-F2 WP2; plan §3.3). Pure and deterministic.
//!
//! Only an exact, unambiguous match with matching context moves an annotation by itself
//! (`Carried`). Everything uncertain is `NeedsReanchor` with candidates for the user to confirm;
//! a similar text is at most a candidate, never chosen automatically.

use serde::{Deserialize, Serialize};

use crate::anchor::{Anchor, nfc, section_text, text_hash};
use crate::blocks::BlockModel;

/// Most candidates reported.
pub const MAX_CANDIDATES: usize = 5;

/// What happened to an annotation in the new version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// One match with the same context: moved automatically.
    Carried,
    /// Uncertain: the user must confirm one of the candidates.
    NeedsReanchor,
    /// The text is gone from the new version.
    Orphaned,
}

/// One possible new place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// Section key in the new version.
    pub section_key: String,
    /// Start (scalar values) in that section's canonical text.
    pub start: usize,
    /// End (exclusive).
    pub end: usize,
    /// Number of context sides that match (0..=2).
    pub context_score: u8,
}

/// The result for one annotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReanchorResult {
    /// The outcome.
    pub outcome: Outcome,
    /// For `Carried`: the single new place. For `NeedsReanchor`: up to [`MAX_CANDIDATES`], best first.
    pub candidates: Vec<Candidate>,
    /// For `Carried`: the new anchor (same `exact`, new offsets and context).
    pub carried: Option<Anchor>,
}

fn find_all(hay: &[char], needle: &[char]) -> Vec<usize> {
    let mut out = Vec::new();
    if needle.is_empty() || needle.len() > hay.len() {
        return out;
    }
    for i in 0..=(hay.len() - needle.len()) {
        if hay[i..i + needle.len()] == *needle {
            out.push(i);
        }
    }
    out
}

/// Boundaries `(original index, NFC index)` at the start of every chunk (a scalar with combining
/// class 0 and the combining marks after it). Offsets are only mapped at these boundaries; a match
/// that would split a chunk is not mapped (see [`Candidate`] handling in [`reanchor`]).
fn boundaries(orig: &[char]) -> Vec<(usize, usize)> {
    use unicode_normalization::char::canonical_combining_class;
    let mut out = Vec::new();
    let mut nfc_len = 0usize;
    let mut i = 0usize;
    while i < orig.len() {
        out.push((i, nfc_len));
        let mut j = i + 1;
        while j < orig.len() && canonical_combining_class(orig[j]) != 0 {
            j += 1;
        }
        let chunk: String = orig[i..j].iter().collect();
        nfc_len += nfc(&chunk).chars().count();
        i = j;
    }
    out.push((orig.len(), nfc_len));
    out
}

/// Map an NFC offset to an original offset at a chunk boundary.
fn to_orig(b: &[(usize, usize)], nfc_idx: usize) -> Option<usize> {
    b.binary_search_by_key(&nfc_idx, |&(_, n)| n).ok().map(|k| b[k].0)
}

/// Candidates of `needle` (NFC scalars) in one section, in original-text offsets. The `bool` is
/// `false` when the match cannot be mapped back to the original text.
fn matches_in(section_key: &str, text: &str, needle: &[char], anchor: &Anchor) -> Vec<(Candidate, bool)> {
    let orig: Vec<char> = text.chars().collect();
    let hay: Vec<char> = nfc(text).chars().collect();
    let bounds = boundaries(&orig);
    let pre: Vec<char> = nfc(&anchor.prefix).chars().collect();
    let suf: Vec<char> = nfc(&anchor.suffix).chars().collect();
    find_all(&hay, needle)
        .into_iter()
        .map(|s| {
            let e = s + needle.len();
            let pre_ok = s >= pre.len() && hay[s - pre.len()..s] == pre[..];
            let suf_ok = e + suf.len() <= hay.len() && hay[e..e + suf.len()] == suf[..];
            let mapped = to_orig(&bounds, s).zip(to_orig(&bounds, e));
            let (os, oe) = mapped.unwrap_or((s, e));
            (Candidate { section_key: section_key.to_owned(), start: os, end: oe, context_score: u8::from(pre_ok) + u8::from(suf_ok) }, mapped.is_some())
        })
        .collect()
}

/// Decide what happens to `anchor` in the new version `new`.
pub fn reanchor(anchor: &Anchor, new: &BlockModel) -> ReanchorResult {
    let needle: Vec<char> = nfc(&anchor.exact).chars().collect();
    let same_key: Vec<_> = new.sections.iter().filter(|s| s.key == anchor.section_key).collect();
    let mut found: Vec<(Candidate, bool)> = Vec::new();
    for s in &same_key {
        found.extend(matches_in(&s.key, &section_text(s), &needle, anchor));
    }
    let section_exists = !same_key.is_empty();
    if found.is_empty() {
        // The section was renamed or moved, or the text left it: search everywhere else.
        for s in new.sections.iter().filter(|s| s.key != anchor.section_key) {
            found.extend(matches_in(&s.key, &section_text(s), &needle, anchor));
        }
    }
    if found.is_empty() {
        return ReanchorResult { outcome: Outcome::Orphaned, candidates: vec![], carried: None };
    }
    if section_exists && found.len() == 1 && found[0].0.context_score == 2 && found[0].1 {
        let c = found.remove(0).0;
        let carried = new.sections.iter().find(|s| s.key == c.section_key).and_then(|s| {
            let text: Vec<char> = section_text(s).chars().collect();
            let ctx = crate::limits::ANCHOR_CONTEXT_SCALARS;
            let ps = c.start.saturating_sub(ctx);
            let pe = c.end.saturating_add(ctx).min(text.len());
            let exact: String = text.get(c.start..c.end)?.iter().collect();
            if nfc(&exact).chars().ne(needle.iter().copied()) {
                return None;
            }
            Some(Anchor {
                section_key: c.section_key.clone(),
                text_hash: text_hash(&exact),
                exact,
                prefix: text.get(ps..c.start)?.iter().collect(),
                suffix: text.get(c.end..pe)?.iter().collect(),
                start: c.start,
                end: c.end,
            })
        });
        if carried.is_some() {
            return ReanchorResult { outcome: Outcome::Carried, candidates: vec![c], carried };
        }
        return ReanchorResult { outcome: Outcome::NeedsReanchor, candidates: vec![c], carried: None };
    }
    // Best context first, then document order: deterministic. Unmappable matches are left out.
    let mut cands: Vec<Candidate> = found.into_iter().filter(|(_, ok)| *ok).map(|(c, _)| c).collect();
    cands.sort_by(|a, b| b.context_score.cmp(&a.context_score).then(a.section_key.cmp(&b.section_key)).then(a.start.cmp(&b.start)));
    cands.truncate(MAX_CANDIDATES);
    ReanchorResult { outcome: Outcome::NeedsReanchor, candidates: cands, carried: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchor::make_anchor;
    use crate::blocks::parse_blocks;

    fn anchor_of(src: &str, needle: &str) -> Anchor {
        let m = parse_blocks(src);
        let s = &m.sections[0];
        let t = section_text(s);
        let b = t.find(needle).expect("needle");
        let st = t[..b].chars().count();
        make_anchor(s, st, st + needle.chars().count()).expect("anchor")
    }

    const OLD: &str = "# Scope\n\nThe engine must not crash on bad input. Other text here.\n";

    #[test]
    fn unchanged_text_is_carried_with_new_offsets() {
        let a = anchor_of(OLD, "must not crash");
        let new = parse_blocks("# Scope\n\nIntro line.\n\nThe engine must not crash on bad input. Other text here.\n");
        let r = reanchor(&a, &new);
        assert_eq!(r.outcome, Outcome::Carried);
        let c = r.carried.expect("carried");
        assert_eq!(c.exact, "must not crash");
        assert!(c.start > a.start);
    }

    #[test]
    fn changed_context_needs_user() {
        let a = anchor_of(OLD, "must not crash");
        let new = parse_blocks("# Scope\n\nA totally different sentence: it must not crash ever.\n");
        let r = reanchor(&a, &new);
        assert_eq!(r.outcome, Outcome::NeedsReanchor);
        assert!(r.carried.is_none());
        assert_eq!(r.candidates.len(), 1);
    }

    #[test]
    fn repeated_text_is_ambiguous_never_automatic() {
        let a = anchor_of(OLD, "must not crash");
        let new =
            parse_blocks("# Scope\n\nThe engine must not crash on bad input. Other text here.\n\nThe engine must not crash on bad input. Other text here.\n");
        let r = reanchor(&a, &new);
        assert_eq!(r.outcome, Outcome::NeedsReanchor);
        assert_eq!(r.candidates.len(), 2);
    }

    #[test]
    fn missing_text_is_orphaned() {
        let a = anchor_of(OLD, "must not crash");
        let r = reanchor(&a, &parse_blocks("# Scope\n\nNothing like it.\n"));
        assert_eq!(r.outcome, Outcome::Orphaned);
    }

    #[test]
    fn moved_or_renamed_section_needs_user_never_carried() {
        let a = anchor_of(OLD, "must not crash");
        let r = reanchor(&a, &parse_blocks("# Boundary\n\nThe engine must not crash on bad input. Other text here.\n"));
        assert_eq!(r.outcome, Outcome::NeedsReanchor);
        assert_eq!(r.candidates[0].section_key, "boundary");
    }

    #[test]
    fn decomposed_accent_still_matches() {
        let a = anchor_of("# S\n\nel\u{e9}g sok sz\u{f6}veg\n", "sok");
        let r = reanchor(&a, &parse_blocks("# S\n\nele\u{301}g sok sz\u{f6}veg\n"));
        assert_eq!(r.outcome, Outcome::Carried);
        // Offsets are in the ORIGINAL (decomposed) text: one scalar more before "sok".
        assert_eq!(r.carried.expect("c").start, a.start + 1);
    }

    #[test]
    fn deterministic_and_candidates_capped() {
        let a = anchor_of("# S\n\nxx\n", "xx");
        let body: String = (0..9).map(|i| format!("xx {i}\n\n")).collect();
        let new = parse_blocks(&format!("# S\n\n{body}"));
        let r1 = reanchor(&a, &new);
        let r2 = reanchor(&a, &new);
        assert_eq!(r1, r2);
        assert_eq!(r1.outcome, Outcome::NeedsReanchor);
        assert_eq!(r1.candidates.len(), MAX_CANDIDATES);
    }
}
