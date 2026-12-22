//! Translation Memory data model and an in-memory TM (plan §7, phase P1 scaffold).
//!
//! This is the database-free half of §7: the [`TmEntry`] fields of `hte.tm_entry`, the match kinds
//! the plan names, its priority order (as [`TmHit::rank`]) and the "no cluster" fallback
//! ("memóriabeli tartalék az adott munkamenetre": translation and editing never need the database,
//! `docs/rules/never-crash.md` §0). The PostgreSQL `hte` schema and its migrations are phase P3,
//! `cfa4-store`'s business; they will persist these same fields.
//!
//! Every input is hostile: field lengths, the entry count, the fuzzy comparison length and the
//! number of hits are bounded, nothing panics, and a rejected entry is never offered.
//!
//! Not here yet (later phases): the *phrase* match, TMX import/export, terminology references
//! beyond carrying their ids, and the Rust-side candidate index for large memories.
//! Times are Unix milliseconds (`i64`, like `cfa4_tasks::UtcMs`); the store maps them to
//! `timestamptz`.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

use crate::LangCode;

/// Most entries the in-memory TM holds (the memory fallback is per session).
pub const MAX_ENTRIES: usize = 50_000;
/// Longest source or target text of an entry, in bytes.
pub const MAX_SEGMENT_BYTES: usize = 8 * 1024;
/// Longest id, project, module, engine, model, profile or reference, in characters.
pub const MAX_FIELD_CHARS: usize = 256;
/// Most terminology references on one entry.
pub const MAX_TERM_REFS: usize = 64;
/// Fuzzy matching compares texts up to this many characters; longer ones only match exactly.
pub const MAX_FUZZY_CHARS: usize = 256;
/// Most hits a lookup returns.
pub const MAX_HITS: usize = 20;
/// The fuzzy score below which a candidate is not offered.
pub const DEFAULT_FUZZY_THRESHOLD: f64 = 0.8;

/// What can go wrong when adding to the TM.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TmError {
    /// A field is empty, too long, has a control character, or the languages are equal.
    #[error("invalid TM field: {0}")]
    BadField(&'static str),
    /// The in-memory TM is full.
    #[error("the translation memory is full ({MAX_ENTRIES} entries)")]
    Full,
    /// No entry has this id.
    #[error("no such TM entry")]
    NoSuchEntry,
}

/// Where an entry stands with the user (plan §7: "jóváhagyási állapot").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Approval {
    /// Proposed (for example by a model), not yet reviewed.
    Proposed,
    /// Approved by the user.
    Approved,
    /// Rejected: never offered again.
    Rejected,
}

/// One translation unit (`hte.tm_entry`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TmEntry {
    /// Entry id (UUIDv7 text in the store).
    pub id: String,
    /// Source language.
    pub source_lang: LangCode,
    /// Target language.
    pub target_lang: LangCode,
    /// The original source text.
    pub source_text: String,
    /// The translation.
    pub target_text: String,
    /// The project this belongs to; `None` is the global memory.
    #[serde(default)]
    pub project: Option<String>,
    /// The module that produced it (for example `subtitle-studio`).
    #[serde(default)]
    pub origin_module: String,
    /// The engine that produced it (empty for a human translation).
    #[serde(default)]
    pub engine: String,
    /// The model version of that engine.
    #[serde(default)]
    pub model_version: String,
    /// The profile used.
    #[serde(default)]
    pub profile: String,
    /// Creation time, Unix milliseconds.
    pub created_ms: i64,
    /// Last change, Unix milliseconds.
    pub modified_ms: i64,
    /// Approval state.
    pub approval: Approval,
    /// Quality score 0..=100, if rated.
    #[serde(default)]
    pub quality: Option<u8>,
    /// Ids of the glossary terms it used.
    #[serde(default)]
    pub term_refs: Vec<String>,
    /// A fingerprint of the surrounding text (the context-aware match compares it).
    #[serde(default)]
    pub context: Option<String>,
}

/// The text compared for the normalized and fuzzy matches: Unicode NFC, runs of white space as
/// one space, trimmed, lower-cased.
pub fn normalize(text: &str) -> String {
    let nfc: String = text.nfc().collect();
    nfc.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// How a hit matched (plan §7; the *phrase* match comes later).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchKind {
    /// Identical text.
    Exact,
    /// Identical after [`normalize`].
    Normalized,
    /// Same normalized text and the same context fingerprint.
    ContextAware,
    /// Similar text; `score` is 0..1. When `context_changed`, the original translation must not
    /// replace the text silently (plan §7).
    Fuzzy {
        /// Similarity, 1 - edit distance / longer length.
        score: f64,
        /// Both sides have a context fingerprint and they differ.
        context_changed: bool,
    },
}

/// A lookup hit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TmHit {
    /// The matching entry.
    pub entry: TmEntry,
    /// How it matched.
    pub kind: MatchKind,
    /// The plan §7 priority, 1 (best) to 4: 1 approved exact in the project, 2 other project
    /// translations, 3 approved global exact, 4 fuzzy at or above the threshold.
    pub rank: u8,
}

/// What to look up.
#[derive(Debug, Clone)]
pub struct TmQuery<'a> {
    /// Source language.
    pub source_lang: &'a LangCode,
    /// Target language.
    pub target_lang: &'a LangCode,
    /// The text to translate.
    pub text: &'a str,
    /// The current project; `None` looks in the global memory only.
    pub project: Option<&'a str>,
    /// The context fingerprint of the text, if known.
    pub context: Option<&'a str>,
    /// Fuzzy threshold 0..=1 (values outside are clamped; NaN means the default).
    pub fuzzy_threshold: f64,
}

fn check_field(s: &str, what: &'static str, required: bool) -> Result<(), TmError> {
    let bad = (required && s.trim().is_empty()) || s.chars().count() > MAX_FIELD_CHARS || s.chars().any(char::is_control);
    if bad { Err(TmError::BadField(what)) } else { Ok(()) }
}

fn check_segment(s: &str, what: &'static str) -> Result<(), TmError> {
    if s.trim().is_empty() || s.len() > MAX_SEGMENT_BYTES || s.contains('\0') { Err(TmError::BadField(what)) } else { Ok(()) }
}

/// Edit distance of two char slices, or `None` when it is above `max`.
fn bounded_distance(a: &[char], b: &[char], max: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        let mut row_min = cur[0];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
            row_min = row_min.min(cur[j + 1]);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev.get(b.len()).copied().filter(|d| *d <= max)
}

/// The per-session translation memory.
#[derive(Debug, Default)]
pub struct InMemoryTm {
    entries: Vec<(TmEntry, String)>,
    /// Entry ids in use, and the position of each unit (pair, project, texts) in `entries`.
    ids: std::collections::HashSet<String>,
    units: std::collections::HashMap<String, usize>,
}

fn unit_key(e: &TmEntry) -> String {
    format!("{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}", e.source_lang, e.target_lang, e.project.as_deref().unwrap_or(""), e.source_text, e.target_text)
}

impl InMemoryTm {
    /// An empty memory.
    pub fn new() -> Self {
        Self::default()
    }

    /// Entries held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Validates and adds an entry. The same language pair, project, source text and translation
    /// updates the existing entry (its approval, quality, engine fields and `modified_ms`) instead
    /// of adding a duplicate; an id already used by another entry is refused.
    pub fn add(&mut self, entry: TmEntry) -> Result<(), TmError> {
        check_field(&entry.id, "id", true)?;
        check_segment(&entry.source_text, "source_text")?;
        check_segment(&entry.target_text, "target_text")?;
        if entry.source_lang == entry.target_lang {
            return Err(TmError::BadField("languages"));
        }
        if let Some(p) = &entry.project {
            check_field(p, "project", true)?;
        }
        for (s, what) in
            [(&entry.origin_module, "origin_module"), (&entry.engine, "engine"), (&entry.model_version, "model_version"), (&entry.profile, "profile")]
        {
            check_field(s, what, false)?;
        }
        if entry.term_refs.len() > MAX_TERM_REFS {
            return Err(TmError::BadField("term_refs"));
        }
        for r in &entry.term_refs {
            check_field(r, "term_refs", true)?;
        }
        if let Some(c) = &entry.context {
            check_field(c, "context", false)?;
        }
        if entry.quality.is_some_and(|q| q > 100) {
            return Err(TmError::BadField("quality"));
        }
        let norm = normalize(&entry.source_text);
        if let Some(&i) = self.units.get(&unit_key(&entry)) {
            if let Some((old, old_norm)) = self.entries.get_mut(i) {
                let (id, created) = (old.id.clone(), old.created_ms);
                *old = TmEntry { id, created_ms: created, ..entry };
                *old_norm = norm;
            }
            return Ok(());
        }
        if self.ids.contains(&entry.id) {
            return Err(TmError::BadField("id"));
        }
        if self.entries.len() >= MAX_ENTRIES {
            return Err(TmError::Full);
        }
        self.ids.insert(entry.id.clone());
        self.units.insert(unit_key(&entry), self.entries.len());
        self.entries.push((entry, norm));
        Ok(())
    }

    /// Sets the approval state of an entry.
    pub fn set_approval(&mut self, id: &str, approval: Approval, now_ms: i64) -> Result<(), TmError> {
        let (e, _) = self.entries.iter_mut().find(|(e, _)| e.id == id).ok_or(TmError::NoSuchEntry)?;
        e.approval = approval;
        e.modified_ms = now_ms;
        Ok(())
    }

    /// The best matches for a query, best first (rank, then score, then newest), at most
    /// [`MAX_HITS`]. Rejected entries are never returned.
    pub fn lookup(&self, q: &TmQuery<'_>) -> Vec<TmHit> {
        let threshold = if q.fuzzy_threshold.is_nan() { DEFAULT_FUZZY_THRESHOLD } else { q.fuzzy_threshold.clamp(0.0, 1.0) };
        let qnorm = normalize(q.text);
        let qchars: Vec<char> = qnorm.chars().collect();
        let mut hits = Vec::new();
        for (e, enorm) in &self.entries {
            if e.approval == Approval::Rejected || &e.source_lang != q.source_lang || &e.target_lang != q.target_lang {
                continue;
            }
            let in_project = q.project.is_some() && e.project.as_deref() == q.project;
            let global = e.project.is_none();
            if !in_project && !global {
                continue;
            }
            let approved = e.approval == Approval::Approved;
            let kind = if e.source_text == q.text {
                Some(MatchKind::Exact)
            } else if *enorm == qnorm {
                if q.context.is_some() && q.context == e.context.as_deref() { Some(MatchKind::ContextAware) } else { Some(MatchKind::Normalized) }
            } else {
                self.fuzzy(enorm, &qchars, threshold)
                    .map(|score| MatchKind::Fuzzy { score, context_changed: matches!((q.context, e.context.as_deref()), (Some(a), Some(b)) if a != b) })
            };
            let Some(kind) = kind else { continue };
            let exactish = !matches!(kind, MatchKind::Fuzzy { .. });
            let rank = match (in_project, exactish, approved) {
                (true, true, true) if matches!(kind, MatchKind::Exact) => 1,
                (true, true, _) => 2,
                (false, true, true) => 3,
                (false, true, false) => continue,
                (_, false, _) => 4,
            };
            hits.push(TmHit { entry: e.clone(), kind, rank });
        }
        let score = |h: &TmHit| match h.kind {
            MatchKind::Fuzzy { score, .. } => score,
            _ => 1.0,
        };
        hits.sort_by(|a, b| a.rank.cmp(&b.rank).then(score(b).total_cmp(&score(a))).then(b.entry.modified_ms.cmp(&a.entry.modified_ms)));
        hits.truncate(MAX_HITS);
        hits
    }

    fn fuzzy(&self, enorm: &str, qchars: &[char], threshold: f64) -> Option<f64> {
        let echars: Vec<char> = enorm.chars().collect();
        let longer = echars.len().max(qchars.len());
        if longer == 0 || longer > MAX_FUZZY_CHARS {
            return None;
        }
        let max_dist = ((1.0 - threshold) * longer as f64).floor() as usize;
        let d = bounded_distance(&echars, qchars, max_dist)?;
        let score = 1.0 - d as f64 / longer as f64;
        (score >= threshold).then_some(score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lc(s: &str) -> LangCode {
        LangCode::parse(s).unwrap()
    }

    fn entry(id: &str, src: &str, dst: &str, project: Option<&str>, approval: Approval) -> TmEntry {
        TmEntry {
            id: id.into(),
            source_lang: lc("en"),
            target_lang: lc("hu"),
            source_text: src.into(),
            target_text: dst.into(),
            project: project.map(str::to_string),
            origin_module: "test".into(),
            engine: String::new(),
            model_version: String::new(),
            profile: String::new(),
            created_ms: 1,
            modified_ms: 1,
            approval,
            quality: None,
            term_refs: Vec::new(),
            context: None,
        }
    }

    fn q<'a>(en: &'a LangCode, hu: &'a LangCode, text: &'a str, project: Option<&'a str>) -> TmQuery<'a> {
        TmQuery { source_lang: en, target_lang: hu, text, project, context: None, fuzzy_threshold: DEFAULT_FUZZY_THRESHOLD }
    }

    #[test]
    fn normalize_folds_case_space_and_unicode_form() {
        assert_eq!(normalize("  Color   Grading\n"), "color grading");
        assert_eq!(normalize("e\u{301}"), normalize("\u{e9}"));
        assert_eq!(normalize(""), "");
    }

    #[test]
    fn exact_and_normalized_matches_and_the_priority_order() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut tm = InMemoryTm::new();
        tm.add(entry("g", "Color grading", "globális", None, Approval::Approved)).unwrap();
        tm.add(entry("p", "Color grading", "projekt", Some("P1"), Approval::Approved)).unwrap();
        tm.add(entry("n", "color  grading", "normalizált", Some("P1"), Approval::Proposed)).unwrap();
        let hits = tm.lookup(&q(&en, &hu, "Color grading", Some("P1")));
        let ids: Vec<(&str, u8)> = hits.iter().map(|h| (h.entry.id.as_str(), h.rank)).collect();
        assert_eq!(ids, vec![("p", 1), ("n", 2), ("g", 3)]);
        assert_eq!(hits[0].kind, MatchKind::Exact);
        assert_eq!(hits[1].kind, MatchKind::Normalized);
        // a different project sees only the global memory
        let other = tm.lookup(&q(&en, &hu, "Color grading", Some("P2")));
        assert_eq!(other.iter().map(|h| h.entry.id.as_str()).collect::<Vec<_>>(), vec!["g"]);
        assert!(tm.lookup(&q(&en, &hu, "Color grading", None)).iter().all(|h| h.entry.project.is_none()));
    }

    #[test]
    fn rejected_entries_and_other_language_pairs_are_never_offered() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut tm = InMemoryTm::new();
        tm.add(entry("r", "keyframe", "kulcskocka", None, Approval::Approved)).unwrap();
        tm.set_approval("r", Approval::Rejected, 5).unwrap();
        assert!(tm.lookup(&q(&en, &hu, "keyframe", None)).is_empty());
        let de = lc("de");
        assert!(tm.lookup(&q(&de, &hu, "keyframe", None)).is_empty());
        assert_eq!(tm.set_approval("nope", Approval::Approved, 0), Err(TmError::NoSuchEntry));
    }

    #[test]
    fn unapproved_global_exact_is_not_offered_but_fuzzy_is_ranked_last() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut tm = InMemoryTm::new();
        tm.add(entry("a", "Export the sequence now", "x", None, Approval::Proposed)).unwrap();
        tm.add(entry("b", "Export the sequence", "y", None, Approval::Approved)).unwrap();
        let hits = tm.lookup(&q(&en, &hu, "Export the sequence now", None));
        assert_eq!(hits.iter().map(|h| h.entry.id.as_str()).collect::<Vec<_>>(), vec!["b"], "the unapproved global exact `a` is not offered");
        assert!(matches!(hits[0].kind, MatchKind::Fuzzy { score, .. } if score > 0.8));
        assert_eq!(hits[0].rank, 4);
    }

    #[test]
    fn context_fingerprint_makes_a_context_aware_match_and_flags_a_changed_context_on_fuzzy() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut tm = InMemoryTm::new();
        let mut e = entry("c", "Cut", "Vágás", None, Approval::Approved);
        e.context = Some("menu".into());
        tm.add(e).unwrap();
        let mut query = q(&en, &hu, "cut", None);
        query.context = Some("menu");
        assert_eq!(tm.lookup(&query)[0].kind, MatchKind::ContextAware);
        let mut e2 = entry("d", "Render the project", "Renderelés", None, Approval::Approved);
        e2.context = Some("a".into());
        tm.add(e2).unwrap();
        let mut query = q(&en, &hu, "Render the projects", None);
        query.context = Some("b");
        let h = tm.lookup(&query);
        assert!(matches!(h[0].kind, MatchKind::Fuzzy { context_changed: true, .. }), "{:?}", h[0].kind);
    }

    #[test]
    fn the_same_unit_updates_instead_of_duplicating() {
        let mut tm = InMemoryTm::new();
        tm.add(entry("a", "Hello", "Szia", None, Approval::Proposed)).unwrap();
        let mut again = entry("zzz", "Hello", "Szia", None, Approval::Approved);
        again.modified_ms = 9;
        tm.add(again).unwrap();
        assert_eq!(tm.len(), 1);
        let (e, _) = &tm.entries[0];
        assert_eq!((e.id.as_str(), e.approval, e.modified_ms, e.created_ms), ("a", Approval::Approved, 9, 1));
        assert_eq!(tm.add(entry("a", "Other", "Más", None, Approval::Proposed)), Err(TmError::BadField("id")));
    }

    #[test]
    fn hostile_entries_are_refused() {
        let mut tm = InMemoryTm::new();
        let ok = || entry("a", "Hello", "Szia", None, Approval::Proposed);
        let cases: Vec<(&str, Box<dyn Fn(&mut TmEntry)>)> = vec![
            ("source_text", Box::new(|e| e.source_text = "  ".into())),
            ("target_text", Box::new(|e| e.target_text = "x".repeat(MAX_SEGMENT_BYTES + 1))),
            ("source_text", Box::new(|e| e.source_text = "a\0b".into())),
            ("id", Box::new(|e| e.id = String::new())),
            ("id", Box::new(|e| e.id = "a\nb".into())),
            ("project", Box::new(|e| e.project = Some("x".repeat(MAX_FIELD_CHARS + 1)))),
            ("languages", Box::new(|e| e.target_lang = e.source_lang.clone())),
            ("term_refs", Box::new(|e| e.term_refs = vec!["t".into(); MAX_TERM_REFS + 1])),
            ("quality", Box::new(|e| e.quality = Some(101))),
        ];
        for (what, f) in cases {
            let mut e = ok();
            f(&mut e);
            assert_eq!(tm.add(e), Err(TmError::BadField(what)), "{what}");
        }
        assert!(tm.is_empty());
    }

    #[test]
    fn memory_is_bounded() {
        let mut tm = InMemoryTm::new();
        for i in 0..MAX_ENTRIES {
            tm.add(entry(&format!("e{i}"), &format!("s{i}"), "t", None, Approval::Proposed)).unwrap();
        }
        assert_eq!(tm.add(entry("late", "late", "t", None, Approval::Proposed)), Err(TmError::Full));
    }

    #[test]
    fn fuzzy_is_bounded_and_survives_odd_queries() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut tm = InMemoryTm::new();
        tm.add(entry("a", &"x".repeat(MAX_FUZZY_CHARS + 50), "t", None, Approval::Approved)).unwrap();
        let long = "x".repeat(MAX_FUZZY_CHARS + 49);
        assert!(tm.lookup(&q(&en, &hu, &long, None)).is_empty(), "too long to compare fuzzily");
        for text in ["", "   ", "😀😀😀", "\u{0}", "a"] {
            let _ = tm.lookup(&q(&en, &hu, text, None));
        }
        let mut query = q(&en, &hu, "x", None);
        query.fuzzy_threshold = f64::NAN;
        let _ = tm.lookup(&query);
        query.fuzzy_threshold = -5.0;
        let _ = tm.lookup(&query);
        query.fuzzy_threshold = 9.0;
        let _ = tm.lookup(&query);
    }

    #[test]
    fn hits_are_limited() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut tm = InMemoryTm::new();
        for i in 0..(MAX_HITS * 2) {
            tm.add(entry(&format!("e{i}"), "same text", &format!("t{i}"), Some("P"), Approval::Approved)).unwrap();
        }
        assert_eq!(tm.lookup(&q(&en, &hu, "same text", Some("P"))).len(), MAX_HITS);
    }

    #[test]
    fn bounded_distance_basics() {
        let d = |a: &str, b: &str, m| bounded_distance(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>(), m);
        assert_eq!(d("kitten", "sitting", 3), Some(3));
        assert_eq!(d("kitten", "sitting", 2), None);
        assert_eq!(d("", "abc", 3), Some(3));
        assert_eq!(d("same", "same", 0), Some(0));
    }
}
