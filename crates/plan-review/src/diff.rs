//! Plan diff (PLR-F2 WP3; plan §3.6). A pure function of two validated plans, no I/O, deterministic.
//!
//! Levels: section pairing and moves, block diff (LCS over NFC text), word diff inside a changed
//! block, the structured fields (`Not Provided` ↔ value is its own change), and the scope summary
//! that later phases use to ask for a new approval.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::anchor::nfc;
use crate::blocks::{Block, Section};
use crate::limits::{MAX_DIFF_BLOCKS, MAX_WORD_DIFF_CELLS};
use crate::submission::{Field, SCOPE_FIELDS, ValidatedPlan};

/// Kind of change of a block or a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// Same on both sides.
    Unchanged,
    /// Only in the new version (for a field: `Not Provided` before, a value now).
    Added,
    /// Only in the old version (for a field: a value before, `Not Provided` now).
    Removed,
    /// Present on both sides, different.
    Changed,
}

/// Word-level operation inside a changed block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WordOp {
    /// `equal`, `insert` or `delete`.
    pub op: &'static str,
    /// The text of the token run.
    pub text: String,
}

/// Diff of one block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockDiff {
    /// The change.
    pub kind: ChangeKind,
    /// Index of the block in the old section.
    pub old_index: Option<usize>,
    /// Index of the block in the new section.
    pub new_index: Option<usize>,
    /// Word diff, for `Changed` blocks when within the limits.
    pub words: Option<Vec<WordOp>>,
}

/// How a section relates to the other version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionStatus {
    /// Same content, same relative place.
    Unchanged,
    /// Content changed.
    Changed,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Removed,
}

/// Diff of one section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SectionDiff {
    /// Key in the new version (or the old one for a removed section).
    pub key: String,
    /// Title in the new version (or the old one for a removed section).
    pub title: String,
    /// Key in the old version; `None` for an added section. Differs from `key` for a section paired by title.
    pub old_key: Option<String>,
    /// Status.
    pub status: SectionStatus,
    /// The section changed its relative place.
    pub moved: bool,
    /// The title or key changed (paired by title or by key).
    pub renamed: bool,
    /// Block diffs (for added/removed sections: all blocks added/removed).
    pub blocks: Vec<BlockDiff>,
    /// The block-count limit stopped word-level diff here.
    pub word_diff_skipped: bool,
}

/// Diff of one structured field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldDiff {
    /// Field name.
    pub name: String,
    /// The change; `Added`/`Removed` are the `Not Provided` switches.
    pub kind: ChangeKind,
    /// Old value (`None` = `Not Provided`).
    pub old: Option<String>,
    /// New value (`None` = `Not Provided`).
    pub new: Option<String>,
}

/// Summary of the scope-defining change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScopeDiff {
    /// `true` if the scope hash differs.
    pub changed: bool,
    /// Old scope hash.
    pub old_scope_sha256: String,
    /// New scope hash.
    pub new_scope_sha256: String,
    /// Scope fields that changed.
    pub changed_fields: Vec<String>,
}

/// The whole diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanDiff {
    /// Sections in new-version order, removed ones after their old neighbours.
    pub sections: Vec<SectionDiff>,
    /// Structured field diffs, in [`SCOPE_FIELDS`] order.
    pub fields: Vec<FieldDiff>,
    /// Scope summary.
    pub scope: ScopeDiff,
    /// `true` if the content hash differs.
    pub content_changed: bool,
}

fn block_key(b: &Block) -> String {
    nfc(&b.text)
}

/// Pair sections: same key first, then (on the rest) same NFC title.
fn pair_sections(old: &[Section], new: &[Section]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut new_to_old: Vec<Option<usize>> = vec![None; new.len()];
    let mut old_used = vec![false; old.len()];
    let by_key: HashMap<&str, usize> = old.iter().enumerate().map(|(i, s)| (s.key.as_str(), i)).collect();
    for (ni, n) in new.iter().enumerate() {
        if let Some(&oi) = by_key.get(n.key.as_str())
            && !old_used[oi]
        {
            old_used[oi] = true;
            new_to_old[ni] = Some(oi);
        }
    }
    let mut by_title: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (oi, s) in old.iter().enumerate() {
        if !old_used[oi] && s.level > 0 {
            by_title.entry(nfc(&s.title)).or_default().push(oi);
        }
    }
    for list in by_title.values_mut() {
        list.reverse();
    }
    for (ni, n) in new.iter().enumerate() {
        if new_to_old[ni].is_none()
            && n.level > 0
            && let Some(oi) = by_title.get_mut(&nfc(&n.title)).and_then(Vec::pop)
        {
            old_used[oi] = true;
            new_to_old[ni] = Some(oi);
        }
    }
    let mut out = Vec::new();
    // Walk the new order; emit removed old sections right after the previous paired old one.
    let mut next_old = 0usize;
    for (ni, o) in new_to_old.iter().enumerate() {
        if let Some(oi) = *o {
            while next_old < oi {
                if !old_used[next_old] {
                    out.push((Some(next_old), None));
                    old_used[next_old] = true;
                }
                next_old += 1;
            }
            next_old = next_old.max(oi + 1);
        }
        out.push((*o, Some(ni)));
    }
    for (oi, used) in old_used.iter().enumerate() {
        if !used {
            out.push((Some(oi), None));
        }
    }
    out
}

/// Indices (into `seq`) that are not on a longest increasing subsequence: the moved ones.
fn moved_flags(seq: &[usize]) -> Vec<bool> {
    let n = seq.len();
    let mut tails: Vec<usize> = Vec::new(); // indices into seq
    let mut prev: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        let pos = tails.partition_point(|&t| seq[t] < seq[i]);
        if pos > 0 {
            prev[i] = Some(tails[pos - 1]);
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }
    let mut keep = vec![false; n];
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        keep[i] = true;
        cur = prev[i];
    }
    keep.iter().map(|k| !k).collect()
}

fn lcs_pairs<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if a[i] == b[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut ws = None;
    for c in s.chars() {
        let is_ws = c.is_whitespace();
        if ws.is_some_and(|w| w != is_ws) {
            out.push(std::mem::take(&mut cur));
        }
        ws = Some(is_ws);
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn push_op(ops: &mut Vec<WordOp>, op: &'static str, text: &str) {
    match ops.last_mut() {
        Some(l) if l.op == op => l.text.push_str(text),
        _ => ops.push(WordOp { op, text: text.to_owned() }),
    }
}

fn word_diff(old: &str, new: &str) -> Option<Vec<WordOp>> {
    let (a, b) = (tokens(&nfc(old)), tokens(&nfc(new)));
    if a.len().saturating_mul(b.len()) > MAX_WORD_DIFF_CELLS {
        return None;
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (pi, pj) in lcs_pairs(&a, &b) {
        for t in &a[i..pi] {
            push_op(&mut ops, "delete", t);
        }
        for t in &b[j..pj] {
            push_op(&mut ops, "insert", t);
        }
        push_op(&mut ops, "equal", &a[pi]);
        i = pi + 1;
        j = pj + 1;
    }
    for t in &a[i..] {
        push_op(&mut ops, "delete", t);
    }
    for t in &b[j..] {
        push_op(&mut ops, "insert", t);
    }
    Some(ops)
}

fn changed_block(o: usize, n: usize, ob: &Block, nb: &Block, words: bool) -> BlockDiff {
    BlockDiff { kind: ChangeKind::Changed, old_index: Some(o), new_index: Some(n), words: if words { word_diff(&ob.text, &nb.text) } else { None } }
}

/// Block diff of two sections. Returns the diffs and whether the word level was skipped.
fn diff_blocks(old: &[Block], new: &[Block]) -> (Vec<BlockDiff>, bool) {
    let big = old.len() > MAX_DIFF_BLOCKS || new.len() > MAX_DIFF_BLOCKS;
    let ok: Vec<String> = old.iter().map(block_key).collect();
    let nk: Vec<String> = new.iter().map(block_key).collect();
    // Trim the common prefix and suffix; for big sections that is all the matching we do.
    let mut pre = 0;
    while pre < ok.len() && pre < nk.len() && ok[pre] == nk[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < ok.len() - pre && suf < nk.len() - pre && ok[ok.len() - 1 - suf] == nk[nk.len() - 1 - suf] {
        suf += 1;
    }
    let mut out: Vec<BlockDiff> = (0..pre).map(|i| BlockDiff { kind: ChangeKind::Unchanged, old_index: Some(i), new_index: Some(i), words: None }).collect();
    let (om, nm) = (&ok[pre..ok.len() - suf], &nk[pre..nk.len() - suf]);
    if big {
        let common = om.len().min(nm.len());
        for k in 0..common {
            out.push(changed_block(pre + k, pre + k, &old[pre + k], &new[pre + k], false));
        }
        for k in common..om.len() {
            out.push(BlockDiff { kind: ChangeKind::Removed, old_index: Some(pre + k), new_index: None, words: None });
        }
        for k in common..nm.len() {
            out.push(BlockDiff { kind: ChangeKind::Added, old_index: None, new_index: Some(pre + k), words: None });
        }
    } else {
        let pairs = lcs_pairs(om, nm);
        let (mut i, mut j) = (0, 0);
        let gap = |out: &mut Vec<BlockDiff>, i_to: usize, j_to: usize, i: &mut usize, j: &mut usize| {
            // Pair the leftover blocks of the gap by position as "changed", the rest added/removed.
            let (dl, il) = (i_to - *i, j_to - *j);
            for k in 0..dl.min(il) {
                let (o, n) = (pre + *i + k, pre + *j + k);
                out.push(changed_block(o, n, &old[o], &new[n], true));
            }
            for k in il.min(dl)..dl {
                out.push(BlockDiff { kind: ChangeKind::Removed, old_index: Some(pre + *i + k), new_index: None, words: None });
            }
            for k in dl.min(il)..il {
                out.push(BlockDiff { kind: ChangeKind::Added, old_index: None, new_index: Some(pre + *j + k), words: None });
            }
            *i = i_to;
            *j = j_to;
        };
        for (pi, pj) in pairs {
            gap(&mut out, pi, pj, &mut i, &mut j);
            out.push(BlockDiff { kind: ChangeKind::Unchanged, old_index: Some(pre + pi), new_index: Some(pre + pj), words: None });
            i = pi + 1;
            j = pj + 1;
        }
        gap(&mut out, om.len(), nm.len(), &mut i, &mut j);
    }
    for k in 0..suf {
        out.push(BlockDiff { kind: ChangeKind::Unchanged, old_index: Some(ok.len() - suf + k), new_index: Some(nk.len() - suf + k), words: None });
    }
    (out, big)
}

fn field_value(f: &BTreeMap<String, Field>, name: &str) -> Option<String> {
    f.get(name).and_then(Field::value).map(str::to_owned)
}

/// Diff two validated plans.
pub fn diff_plans(old: &ValidatedPlan, new: &ValidatedPlan) -> PlanDiff {
    let (os, ns) = (&old.model.sections, &new.model.sections);
    let pairs = pair_sections(os, ns);
    // Moves: among paired sections in new order, those off the longest increasing run of old positions.
    let paired_old: Vec<usize> = pairs.iter().filter_map(|(o, n)| o.zip(*n).map(|(o, _)| o)).collect();
    let moved = moved_flags(&paired_old);
    let mut mi = 0usize;
    let mut sections = Vec::new();
    for (o, n) in pairs {
        match (o, n) {
            (Some(oi), Some(ni)) => {
                let (a, b) = (&os[oi], &ns[ni]);
                let (blocks, skipped) = diff_blocks(&a.blocks, &b.blocks);
                let is_moved = moved.get(mi).copied().unwrap_or(false);
                mi += 1;
                let renamed = a.key != b.key || nfc(&a.title) != nfc(&b.title);
                let changed = blocks.iter().any(|d| d.kind != ChangeKind::Unchanged) || renamed;
                sections.push(SectionDiff {
                    key: b.key.clone(),
                    title: b.title.clone(),
                    old_key: Some(a.key.clone()),
                    status: if changed { SectionStatus::Changed } else { SectionStatus::Unchanged },
                    moved: is_moved,
                    renamed,
                    blocks,
                    word_diff_skipped: skipped,
                });
            }
            (None, Some(ni)) => {
                let b = &ns[ni];
                sections.push(SectionDiff {
                    key: b.key.clone(),
                    title: b.title.clone(),
                    old_key: None,
                    status: SectionStatus::Added,
                    moved: false,
                    renamed: false,
                    blocks: (0..b.blocks.len()).map(|k| BlockDiff { kind: ChangeKind::Added, old_index: None, new_index: Some(k), words: None }).collect(),
                    word_diff_skipped: false,
                });
            }
            (Some(oi), None) => {
                let a = &os[oi];
                sections.push(SectionDiff {
                    key: a.key.clone(),
                    title: a.title.clone(),
                    old_key: Some(a.key.clone()),
                    status: SectionStatus::Removed,
                    moved: false,
                    renamed: false,
                    blocks: (0..a.blocks.len()).map(|k| BlockDiff { kind: ChangeKind::Removed, old_index: Some(k), new_index: None, words: None }).collect(),
                    word_diff_skipped: false,
                });
            }
            (None, None) => {}
        }
    }
    let fields: Vec<FieldDiff> = SCOPE_FIELDS
        .iter()
        .map(|name| {
            let (o, n) = (field_value(&old.fields, name), field_value(&new.fields, name));
            let kind = match (&o, &n) {
                (None, None) => ChangeKind::Unchanged,
                (None, Some(_)) => ChangeKind::Added,
                (Some(_), None) => ChangeKind::Removed,
                (Some(a), Some(b)) if a == b => ChangeKind::Unchanged,
                _ => ChangeKind::Changed,
            };
            FieldDiff { name: (*name).to_owned(), kind, old: o, new: n }
        })
        .collect();
    let changed_fields: Vec<String> = fields.iter().filter(|f| f.kind != ChangeKind::Unchanged).map(|f| f.name.clone()).collect();
    let scope = ScopeDiff {
        changed: old.scope_sha256 != new.scope_sha256,
        old_scope_sha256: old.scope_sha256.clone(),
        new_scope_sha256: new.scope_sha256.clone(),
        changed_fields,
    };
    PlanDiff { sections, fields, scope, content_changed: old.content_sha256 != new.content_sha256 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::submission::{PlanSubmission, validate_submission};

    fn plan(content: &str) -> ValidatedPlan {
        validate_submission(&PlanSubmission { content: content.to_owned(), fields: BTreeMap::new() }).expect("valid")
    }

    #[test]
    fn identical_plans_are_unchanged() {
        let p = plan("# T\n\n## Goal\n\nDo it.\n\n## Scope\n\nA.\n");
        let d = diff_plans(&p, &p);
        assert!(d.sections.iter().all(|s| s.status == SectionStatus::Unchanged && !s.moved));
        assert!(!d.scope.changed && !d.content_changed);
    }

    #[test]
    fn word_level_change_in_block() {
        let a = plan("# T\n\n## Goal\n\nBuild the fast engine now.\n");
        let b = plan("# T\n\n## Goal\n\nBuild the stable engine now.\n");
        let d = diff_plans(&a, &b);
        let sec = d.sections.iter().find(|s| s.key == "goal").expect("goal");
        assert_eq!(sec.status, SectionStatus::Changed);
        let w = sec.blocks[0].words.as_ref().expect("words");
        assert!(w.contains(&WordOp { op: "delete", text: "fast".into() }));
        assert!(w.contains(&WordOp { op: "insert", text: "stable".into() }));
    }

    #[test]
    fn added_and_removed_sections_and_blocks() {
        let a = plan("# T\n\n## Goal\n\nOne.\n\nTwo.\n\n## Old\n\nx\n");
        let b = plan("# T\n\n## Goal\n\nOne.\n\n## New\n\ny\n");
        let d = diff_plans(&a, &b);
        let st = |k: &str| d.sections.iter().find(|s| s.key == k).map(|s| s.status);
        assert_eq!(st("old"), Some(SectionStatus::Removed));
        assert_eq!(st("new"), Some(SectionStatus::Added));
        let g = d.sections.iter().find(|s| s.key == "goal").expect("g");
        assert!(g.blocks.iter().any(|b| b.kind == ChangeKind::Removed));
    }

    #[test]
    fn move_and_rename_are_detected() {
        let a = plan("# T\n\n## A\n\na\n\n## B\n\nb\n\n## C\n\nc\n");
        let b = plan("# T\n\n## B\n\nb\n\n## C\n\nc\n\n## A\n\na\n");
        let d = diff_plans(&a, &b);
        let moved: Vec<_> = d.sections.iter().filter(|s| s.moved).map(|s| s.key.as_str()).collect();
        assert_eq!(moved, vec!["a"]);
        // A renamed heading has a new key and title: by the plan (3.6) it pairs by neither, so it
        // shows as removed + added (the re-anchoring step is what follows text across renames).
        let r = diff_plans(&plan("# T\n\n## Old name\n\nsame\n"), &plan("# T\n\n## New name\n\nsame\n"));
        assert!(r.sections.iter().any(|s| s.status == SectionStatus::Removed));
        assert!(r.sections.iter().any(|s| s.status == SectionStatus::Added));
    }

    #[test]
    fn not_provided_switch_is_its_own_change() {
        let a = plan("# T\n\nbody\n");
        let b = plan("# T\n\n## Goal\n\nShip.\n");
        let d = diff_plans(&a, &b);
        let g = d.fields.iter().find(|f| f.name == "goal").expect("goal");
        assert_eq!(g.kind, ChangeKind::Added);
        assert_eq!(g.old, None);
        assert!(d.scope.changed && d.scope.changed_fields.contains(&"goal".to_owned()));
    }

    #[test]
    fn title_and_time_are_not_scope() {
        let a = plan("# One title\n\n## Goal\n\nShip.\n");
        let b = plan("# Other title\n\n## Goal\n\nShip.\n");
        let d = diff_plans(&a, &b);
        assert!(!d.scope.changed);
        assert!(d.content_changed);
    }

    #[test]
    fn over_limit_blocks_skip_word_level() {
        let many = |tail: &str| {
            let mut s = String::from("# T\n\n## Big\n\n");
            for i in 0..(MAX_DIFF_BLOCKS + 5) {
                s.push_str(&format!("para {i}\n\n"));
            }
            s.push_str(tail);
            s
        };
        let a = plan(&many("last one\n"));
        let b = plan(&many("last two\n"));
        let d = diff_plans(&a, &b);
        let big = d.sections.iter().find(|s| s.key == "big").expect("big");
        assert!(big.word_diff_skipped);
        let ch: Vec<_> = big.blocks.iter().filter(|b| b.kind == ChangeKind::Changed).collect();
        assert_eq!(ch.len(), 1);
        assert!(ch[0].words.is_none());
    }

    #[test]
    fn deterministic() {
        let a = plan("# T\n\n## A\n\nx y z\n\n## B\n\n1\n");
        let b = plan("# T\n\n## B\n\n2\n\n## A\n\nx q z\n");
        assert_eq!(diff_plans(&a, &b), diff_plans(&a, &b));
    }
}
