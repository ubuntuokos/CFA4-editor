//! Plan diff (PLR-F2, WP3; plan 3.6): a **pure function** of two validated plans, no I/O.
//!
//! Sections are paired by key, then by NFC title; moved sections are marked. Inside a paired section the
//! blocks are compared with an LCS on their NFC text, and a changed block gets a word-level view.
//! Limits are counts, not clocks (Q-F2-4), so the result never depends on timing. The structured fields
//! are compared one by one, and `Not Provided` <-> value is its own kind of change, never "empty".

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::anchor::nfc;
use crate::blocks::{Block, Section};
use crate::submission::{Field, SCOPE_FIELDS, ValidatedPlan};

/// Above this many blocks in a section (either side) there is no word-level diff and no LCS: blocks are
/// compared by position and a differing block is just `changed`.
pub const MAX_DIFF_BLOCKS: usize = 2_000;
/// Above this many tokens in a changed block (either side) the word-level view is left out.
pub const MAX_DIFF_WORDS: usize = 2_000;

/// How a section changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionChange {
    /// Same position, same content.
    Unchanged,
    /// Same section, different content.
    Modified,
    /// Only in the new plan.
    Added,
    /// Only in the old plan.
    Removed,
}

/// What happened to one block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockOp {
    /// The same block.
    Equal,
    /// A block replaced by a different one in the same place.
    Changed,
    /// Only in the new section.
    Added,
    /// Only in the old section.
    Removed,
}

/// A piece of a word-level view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordOp {
    /// `equal`, `removed` or `added`.
    pub op: String,
    /// The text of the piece.
    pub text: String,
}

/// One block of the result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockDiff {
    /// What happened.
    pub op: BlockOp,
    /// The old text, if the block existed before.
    pub old: Option<String>,
    /// The new text, if the block exists now.
    pub new: Option<String>,
    /// Word-level view of a `changed` block; `None` when over the limit.
    pub words: Option<Vec<WordOp>>,
}

/// One section of the result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionDiff {
    /// Key in the old plan.
    pub old_key: Option<String>,
    /// Key in the new plan.
    pub new_key: Option<String>,
    /// Title (new if present, else old).
    pub title: String,
    /// What happened to the section.
    pub change: SectionChange,
    /// The section sits elsewhere than before (order among the paired sections changed).
    pub moved: bool,
    /// `true` if the block limit switched off the LCS and the word-level view here.
    pub limited: bool,
    /// Block level result (empty for an unchanged section to keep the result small is **not** done: the
    /// full list is kept, the caller filters).
    pub blocks: Vec<BlockDiff>,
}

/// How a structured field changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldChange {
    /// Same value (or `Not Provided` on both sides).
    Unchanged,
    /// A value became a different value.
    Changed,
    /// `Not Provided` became a value.
    Added,
    /// A value became `Not Provided`.
    Removed,
}

/// One structured field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldDiff {
    /// Field name (see `FIELDS`).
    pub name: String,
    /// What happened.
    pub change: FieldChange,
    /// Old value (`None` = `Not Provided`).
    pub old: Option<String>,
    /// New value (`None` = `Not Provided`).
    pub new: Option<String>,
}

/// Whether the promise of the plan changed (input of the approval reset in F3 and the Scope Guard in F5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeDiff {
    /// `true` if the scope hash differs.
    pub scope_changed: bool,
    /// Old scope hash.
    pub old_scope_sha256: String,
    /// New scope hash.
    pub new_scope_sha256: String,
    /// Names of the scope fields that changed (title, time and identity are not scope).
    pub changed_fields: Vec<String>,
}

/// The whole result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanDiff {
    /// `true` if the content hash differs.
    pub content_changed: bool,
    /// Sections in new-plan order, removed ones after the section that preceded them.
    pub sections: Vec<SectionDiff>,
    /// Every field, in `FIELDS` order.
    pub fields: Vec<FieldDiff>,
    /// The scope summary.
    pub scope: ScopeDiff,
}

fn block_key(b: &Block) -> String {
    format!("{}\u{0}{}", serde_json::to_string(&b.kind).unwrap_or_default(), nfc(&b.text))
}

/// LCS over two id sequences: the matched index pairs, ascending.
fn lcs(a: &[u32], b: &[u32]) -> Vec<(usize, usize)> {
    let mut lo = 0;
    while lo < a.len() && lo < b.len() && a[lo] == b[lo] {
        lo += 1;
    }
    let (mut ea, mut eb) = (a.len(), b.len());
    while ea > lo && eb > lo && a[ea - 1] == b[eb - 1] {
        ea -= 1;
        eb -= 1;
    }
    let (ma, mb) = (&a[lo..ea], &b[lo..eb]);
    let (n, m) = (ma.len(), mb.len());
    let mut t = vec![0u32; (n + 1) * (m + 1)];
    let w = m + 1;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if ma[i] == mb[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let mut out: Vec<(usize, usize)> = (0..lo).map(|i| (i, i)).collect();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if ma[i] == mb[j] {
            out.push((lo + i, lo + j));
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    for k in 0..(a.len() - ea) {
        out.push((ea + k, eb + k));
    }
    out
}

fn ids<'a>(a: &'a [String], b: &'a [String]) -> (Vec<u32>, Vec<u32>) {
    let mut map: HashMap<&str, u32> = HashMap::new();
    let mut conv = |v: &'a [String]| -> Vec<u32> {
        v.iter()
            .map(|s| {
                let next = map.len() as u32;
                *map.entry(s.as_str()).or_insert(next)
            })
            .collect()
    };
    let x = conv(a);
    let y = conv(b);
    (x, y)
}

/// Words and the whitespace between them as separate tokens.
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut ws = false;
    for c in s.chars() {
        if !cur.is_empty() && c.is_whitespace() != ws {
            out.push(std::mem::take(&mut cur));
        }
        ws = c.is_whitespace();
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn word_diff(old: &str, new: &str) -> Option<Vec<WordOp>> {
    let (a, b) = (tokens(&nfc(old)), tokens(&nfc(new)));
    if a.len() > MAX_DIFF_WORDS || b.len() > MAX_DIFF_WORDS {
        return None;
    }
    let (x, y) = ids(&a, &b);
    let mut out: Vec<WordOp> = Vec::new();
    let mut push = |op: &str, text: &str| match out.last_mut() {
        Some(l) if l.op == op => l.text.push_str(text),
        _ => out.push(WordOp { op: op.to_owned(), text: text.to_owned() }),
    };
    let (mut i, mut j) = (0, 0);
    for (p, q) in lcs(&x, &y).into_iter().chain(std::iter::once((a.len(), b.len()))) {
        while i < p {
            push("removed", &a[i]);
            i += 1;
        }
        while j < q {
            push("added", &b[j]);
            j += 1;
        }
        if p < a.len() {
            push("equal", &a[p]);
            i += 1;
            j += 1;
        }
    }
    Some(out)
}

fn block_diffs(old: &[Block], new: &[Block]) -> (Vec<BlockDiff>, bool) {
    let ka: Vec<String> = old.iter().map(block_key).collect();
    let kb: Vec<String> = new.iter().map(block_key).collect();
    let limited = old.len() > MAX_DIFF_BLOCKS || new.len() > MAX_DIFF_BLOCKS;
    let pairs: Vec<(usize, usize)> = if limited {
        (0..old.len().min(new.len())).filter(|&i| ka[i] == kb[i]).map(|i| (i, i)).collect()
    } else {
        let (x, y) = ids(&ka, &kb);
        lcs(&x, &y)
    };
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let gap = |out: &mut Vec<BlockDiff>, i: &mut usize, p: usize, j: &mut usize, q: usize| {
        // A gap of r removed and a added blocks: the first min(r, a) pair up as `changed`.
        let (r, a) = (p - *i, q - *j);
        for k in 0..r.max(a) {
            let o = (k < r).then(|| &old[*i + k]);
            let n = (k < a).then(|| &new[*j + k]);
            out.push(match (o, n) {
                (Some(o), Some(n)) => BlockDiff {
                    op: BlockOp::Changed,
                    old: Some(o.text.clone()),
                    new: Some(n.text.clone()),
                    words: if limited { None } else { word_diff(&o.text, &n.text) },
                },
                (Some(o), None) => BlockDiff { op: BlockOp::Removed, old: Some(o.text.clone()), new: None, words: None },
                (None, Some(n)) => BlockDiff { op: BlockOp::Added, old: None, new: Some(n.text.clone()), words: None },
                (None, None) => continue,
            });
        }
        *i = p;
        *j = q;
    };
    for (p, q) in pairs.into_iter().chain(std::iter::once((old.len(), new.len()))) {
        gap(&mut out, &mut i, p, &mut j, q);
        if p < old.len() && q < new.len() {
            out.push(BlockDiff { op: BlockOp::Equal, old: Some(old[p].text.clone()), new: Some(new[q].text.clone()), words: None });
            i += 1;
            j += 1;
        }
    }
    (out, limited)
}

/// Indices (into `seq`) that are NOT part of a longest increasing subsequence: the moved ones.
fn moved_indices(seq: &[usize]) -> Vec<bool> {
    let n = seq.len();
    let mut tails: Vec<usize> = Vec::new(); // index into seq of the smallest tail per length
    let mut prev = vec![usize::MAX; n];
    for i in 0..n {
        let pos = tails.partition_point(|&t| seq[t] < seq[i]);
        if pos > 0 {
            prev[i] = tails[pos - 1];
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }
    let mut keep = vec![false; n];
    let mut k = tails.last().copied();
    while let Some(i) = k {
        keep[i] = true;
        k = (prev[i] != usize::MAX).then_some(prev[i]);
    }
    keep.iter().map(|k| !k).collect()
}

fn same_blocks(a: &Section, b: &Section) -> bool {
    a.blocks.len() == b.blocks.len() && a.blocks.iter().zip(&b.blocks).all(|(x, y)| block_key(x) == block_key(y))
}

fn section_diffs(old: &[Section], new: &[Section]) -> Vec<SectionDiff> {
    // pair[new_idx] = Some(old_idx)
    let mut pair: Vec<Option<usize>> = vec![None; new.len()];
    let mut used = vec![false; old.len()];
    for (ni, n) in new.iter().enumerate() {
        if let Some(oi) = old.iter().position(|o| o.key == n.key) {
            pair[ni] = Some(oi);
            used[oi] = true;
        }
    }
    for (ni, n) in new.iter().enumerate() {
        if pair[ni].is_some() || n.level == 0 {
            continue;
        }
        let t = nfc(&n.title);
        if let Some(oi) = (0..old.len()).find(|&oi| !used[oi] && old[oi].level > 0 && nfc(&old[oi].title) == t) {
            pair[ni] = Some(oi);
            used[oi] = true;
        }
    }
    let paired: Vec<(usize, usize)> = pair.iter().enumerate().filter_map(|(ni, p)| p.map(|oi| (ni, oi))).collect();
    let order: Vec<usize> = paired.iter().map(|&(_, oi)| oi).collect();
    let moved_flags = moved_indices(&order);
    let moved_new: Vec<bool> = {
        let mut v = vec![false; new.len()];
        for (k, &(ni, _)) in paired.iter().enumerate() {
            v[ni] = moved_flags[k];
        }
        v
    };

    let mut removed_after: HashMap<Option<usize>, Vec<usize>> = HashMap::new(); // new idx after which to insert
    for oi in (0..old.len()).filter(|&oi| !used[oi]) {
        let anchor = (0..oi).rev().find(|&p| used[p]).and_then(|p| pair.iter().position(|x| *x == Some(p)));
        removed_after.entry(anchor).or_default().push(oi);
    }
    let removed_diff = |oi: usize| -> SectionDiff {
        let (blocks, limited) = block_diffs(&old[oi].blocks, &[]);
        SectionDiff {
            old_key: Some(old[oi].key.clone()),
            new_key: None,
            title: old[oi].title.clone(),
            change: SectionChange::Removed,
            moved: false,
            limited,
            blocks,
        }
    };

    let mut out: Vec<SectionDiff> = removed_after.get(&None).into_iter().flatten().map(|&oi| removed_diff(oi)).collect();
    for (ni, n) in new.iter().enumerate() {
        out.push(match pair[ni] {
            Some(oi) => {
                let o = &old[oi];
                let (blocks, limited) = block_diffs(&o.blocks, &n.blocks);
                let same = same_blocks(o, n) && nfc(&o.title) == nfc(&n.title);
                SectionDiff {
                    old_key: Some(o.key.clone()),
                    new_key: Some(n.key.clone()),
                    title: n.title.clone(),
                    change: if same { SectionChange::Unchanged } else { SectionChange::Modified },
                    moved: moved_new[ni],
                    limited,
                    blocks,
                }
            }
            None => {
                let (blocks, limited) = block_diffs(&[], &n.blocks);
                SectionDiff { old_key: None, new_key: Some(n.key.clone()), title: n.title.clone(), change: SectionChange::Added, moved: false, limited, blocks }
            }
        });
        out.extend(removed_after.get(&Some(ni)).into_iter().flatten().map(|&oi| removed_diff(oi)));
    }
    out
}

fn field_diff(name: &str, old: &Field, new: &Field) -> FieldDiff {
    let (o, n) = (old.value().map(str::to_owned), new.value().map(str::to_owned));
    let change = match (&o, &n) {
        (None, None) => FieldChange::Unchanged,
        (None, Some(_)) => FieldChange::Added,
        (Some(_), None) => FieldChange::Removed,
        (Some(a), Some(b)) if nfc(a) == nfc(b) => FieldChange::Unchanged,
        _ => FieldChange::Changed,
    };
    FieldDiff { name: name.to_owned(), change, old: o, new: n }
}

/// Compare two validated plans. Pure and deterministic.
pub fn diff_plans(old: &ValidatedPlan, new: &ValidatedPlan) -> PlanDiff {
    let mut names: Vec<&String> = old.fields.keys().chain(new.fields.keys()).collect();
    names.sort_by_key(|n| crate::submission::FIELDS.iter().position(|(f, _)| f == n).unwrap_or(usize::MAX));
    names.dedup();
    let np = Field::NotProvided;
    let fields: Vec<FieldDiff> = names.into_iter().map(|n| field_diff(n, old.fields.get(n).unwrap_or(&np), new.fields.get(n).unwrap_or(&np))).collect();
    let changed_fields: Vec<String> =
        fields.iter().filter(|f| f.change != FieldChange::Unchanged && SCOPE_FIELDS.contains(&f.name.as_str())).map(|f| f.name.clone()).collect();
    PlanDiff {
        content_changed: old.content_sha256 != new.content_sha256,
        sections: section_diffs(&old.model.sections, &new.model.sections),
        scope: ScopeDiff {
            scope_changed: old.scope_sha256 != new.scope_sha256,
            old_scope_sha256: old.scope_sha256.clone(),
            new_scope_sha256: new.scope_sha256.clone(),
            changed_fields,
        },
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::submission::{PlanSubmission, validate_submission};
    use std::collections::BTreeMap;

    fn plan(content: &str) -> ValidatedPlan {
        validate_submission(&PlanSubmission { content: content.to_owned(), fields: BTreeMap::new() }).unwrap()
    }

    fn sec<'a>(d: &'a PlanDiff, key: &str) -> &'a SectionDiff {
        d.sections.iter().find(|s| s.new_key.as_deref() == Some(key) || s.old_key.as_deref() == Some(key)).unwrap()
    }

    #[test]
    fn identical_plans_have_no_change() {
        let p = plan("# T\n\n## Goal\n\nDo it.\n\n## Risks\n\nNone.\n");
        let d = diff_plans(&p, &p);
        assert!(!d.content_changed && !d.scope.scope_changed);
        assert!(d.sections.iter().all(|s| s.change == SectionChange::Unchanged && !s.moved));
        assert!(d.fields.iter().all(|f| f.change == FieldChange::Unchanged));
    }

    #[test]
    fn section_added_removed_and_block_changes() {
        let a = plan("# T\n\n## One\n\nalpha\n\nbeta\n\n## Gone\n\nx\n");
        let b = plan("# T\n\n## One\n\nalpha\n\nbeta two\n\ngamma\n\n## New\n\ny\n");
        let d = diff_plans(&a, &b);
        assert_eq!(sec(&d, "gone").change, SectionChange::Removed);
        assert_eq!(sec(&d, "new").change, SectionChange::Added);
        let one = sec(&d, "one");
        assert_eq!(one.change, SectionChange::Modified);
        let ops: Vec<BlockOp> = one.blocks.iter().map(|b| b.op).collect();
        assert_eq!(ops, vec![BlockOp::Equal, BlockOp::Changed, BlockOp::Added]);
        let words = one.blocks[1].words.as_ref().unwrap();
        assert!(words.iter().any(|w| w.op == "added" && w.text.contains("two")));
    }

    #[test]
    fn moved_section_is_marked_and_not_modified() {
        let a = plan("# T\n\n## A\n\na\n\n## B\n\nb\n\n## C\n\nc\n");
        let b = plan("# T\n\n## B\n\nb\n\n## C\n\nc\n\n## A\n\na\n");
        let d = diff_plans(&a, &b);
        let moved: Vec<&str> = d.sections.iter().filter(|s| s.moved).filter_map(|s| s.new_key.as_deref()).collect();
        assert_eq!(moved, vec!["a"]);
        assert!(d.sections.iter().all(|s| s.change == SectionChange::Unchanged));
    }

    #[test]
    fn renamed_key_pairs_by_title() {
        // The second "Notes" gets key notes-2 in the new plan, but its title still pairs it.
        let a = plan("# T\n\n## Notes\n\nx\n");
        let b = plan("# T\n\n## Intro\n\ni\n\n## Notes\n\nx\n");
        let d = diff_plans(&a, &b);
        assert_eq!(sec(&d, "notes").change, SectionChange::Unchanged);
        assert_eq!(sec(&d, "intro").change, SectionChange::Added);
    }

    #[test]
    fn not_provided_is_not_empty() {
        let a = plan("# T\n\ntext\n");
        let b = plan("# T\n\ntext\n\n## Goal\n\nShip it.\n");
        let d = diff_plans(&a, &b);
        let g = d.fields.iter().find(|f| f.name == "goal").unwrap();
        assert_eq!(g.change, FieldChange::Added);
        assert_eq!(g.old, None);
        let d2 = diff_plans(&b, &a);
        assert_eq!(d2.fields.iter().find(|f| f.name == "goal").unwrap().change, FieldChange::Removed);
    }

    #[test]
    fn scope_change_flagged_title_and_time_are_not_scope() {
        let mut f1 = BTreeMap::new();
        f1.insert("created_at".to_owned(), "2026-01-01T00:00:00Z".to_owned());
        let a = validate_submission(&PlanSubmission { content: "# One\n\n## Goal\n\nShip.\n".into(), fields: f1 }).unwrap();
        let mut f2 = BTreeMap::new();
        f2.insert("created_at".to_owned(), "2027-02-02T00:00:00Z".to_owned());
        let b = validate_submission(&PlanSubmission { content: "# Two\n\n## Goal\n\nShip.\n".into(), fields: f2 }).unwrap();
        let d = diff_plans(&a, &b);
        assert!(d.content_changed);
        assert!(!d.scope.scope_changed, "title and time are not scope");
        assert!(d.scope.changed_fields.is_empty());
        let c = plan("# One\n\n## Goal\n\nShip more.\n");
        let d = diff_plans(&a, &c);
        assert!(d.scope.scope_changed);
        assert_eq!(d.scope.changed_fields, vec!["goal".to_owned()]);
    }

    #[test]
    fn nfc_equal_text_is_unchanged() {
        let a = plan("# T\n\ncaf\u{e9}\n");
        let b = plan("# T\n\ncafe\u{301}\n");
        let d = diff_plans(&a, &b);
        assert!(d.sections.iter().all(|s| s.change == SectionChange::Unchanged));
    }

    #[test]
    fn over_the_block_limit_there_is_no_word_diff() {
        let many = |tail: &str| {
            let mut s = String::from("# T\n\n## Big\n\n");
            for i in 0..(MAX_DIFF_BLOCKS + 5) {
                s.push_str(&format!("- item {i}\n"));
            }
            s.push_str(tail);
            s
        };
        let d = diff_plans(&plan(&many("")), &plan(&many("- extra\n")));
        let big = sec(&d, "big");
        assert!(big.limited);
        assert!(big.blocks.iter().all(|b| b.words.is_none()));
        assert!(big.blocks.iter().any(|b| b.op == BlockOp::Added));
    }

    #[test]
    fn deterministic() {
        let a = plan("# T\n\n## A\n\none two three\n");
        let b = plan("# T\n\n## A\n\none three four\n");
        assert_eq!(diff_plans(&a, &b), diff_plans(&a, &b));
    }
}
