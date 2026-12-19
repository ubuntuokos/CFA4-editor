//! Terminology: the glossary data model and an in-memory glossary (plan §8, phase P1 scaffold).
//!
//! The database-free half of §8, like [`crate::tm`] is of §7: the fields of `hte.term`, the sixteen
//! subject domains, the mandatory **origin** of every term, and the checks the plan asks for
//! (a term of the source text must reach the translation as its approved Hungarian form or an
//! alternative; a forbidden translation must not). The PostgreSQL `hte` schema, the TBX/CSV
//! import and export, and the seed glossary are later phases.
//!
//! **Origin (plan §8, AGENTS R4.1/R4.3):** every term says where it comes from, and the origin is a
//! closed set of clean sources ([`Origin`]): the CFA4 catalogue, an open-licence glossary (named,
//! with its licence), the owner's own work, or the user's own entry. Terminology taken from a
//! commercial program's interface (Adobe, DaVinci, ...) has no origin value, so it cannot be
//! recorded.
//!
//! Every input is hostile: field lengths, counts and the number of terms are bounded, and nothing
//! panics. Hungarian is agglutinative, so the translation checks look for a term's *stem* (the term
//! as the start of a word); the source side matches whole words.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

use crate::LangCode;

/// Most terms the in-memory glossary holds.
pub const MAX_TERMS: usize = 50_000;
/// Longest term, alternative, forbidden form or context, in characters.
pub const MAX_TERM_CHARS: usize = 256;
/// Most alternatives, and most forbidden forms, on one term.
pub const MAX_VARIANTS: usize = 32;
/// Longest id, project, origin name or licence, in characters.
pub const MAX_FIELD_CHARS: usize = 256;
/// Longest text the checks read, in bytes.
pub const MAX_CHECK_BYTES: usize = 64 * 1024;

/// What can go wrong when adding to the glossary.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GlossaryError {
    /// A field is empty, too long, has a control character, or the languages are equal.
    #[error("invalid glossary field: {0}")]
    BadField(&'static str),
    /// The glossary is full.
    #[error("the glossary is full ({MAX_TERMS} terms)")]
    Full,
    /// The text given to a check is too long.
    #[error("the text is longer than {MAX_CHECK_BYTES} bytes")]
    TextTooLong,
    /// No term has this id.
    #[error("no such term")]
    NoSuchTerm,
}

/// The subject domains of plan §8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Domain {
    /// Video Editing.
    VideoEditing,
    /// Broadcast.
    Broadcast,
    /// Camera.
    Camera,
    /// Cinematography.
    Cinematography,
    /// Audio.
    Audio,
    /// Color Science.
    ColorScience,
    /// VFX.
    Vfx,
    /// Motion Graphics.
    MotionGraphics,
    /// AI Video.
    AiVideo,
    /// AI Audio.
    AiAudio,
    /// AI Imaging.
    AiImaging,
    /// Subtitle.
    Subtitle,
    /// Media Intelligence.
    MediaIntelligence,
    /// Codec.
    Codec,
    /// Rendering.
    Rendering,
    /// Project Management.
    ProjectManagement,
}

/// Where a term comes from. There is no value for a commercial program's interface (plan §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Origin {
    /// CFA4's own message catalogue (`i18n/hu.tsv`), once its origin is cleared.
    Cfa4Catalogue,
    /// An open-licence glossary, by name and licence.
    OpenGlossary {
        /// The glossary's name.
        name: String,
        /// Its licence (SPDX id).
        licence: String,
    },
    /// The owner's own work.
    Owner,
    /// Entered by the user in the application.
    User,
}

/// Approval state of a term.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TermApproval {
    /// A suggestion (the seed glossary is only a suggestion): not enforced.
    Proposed,
    /// Approved by the user: enforced.
    Approved,
    /// Rejected.
    Rejected,
}

/// One glossary term (`hte.term`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Term {
    /// Term id (UUIDv7 text in the store).
    pub id: String,
    /// Source language (for example English).
    pub source_lang: LangCode,
    /// Target language (for example Hungarian).
    pub target_lang: LangCode,
    /// The source term, e.g. `timeline`.
    pub source_term: String,
    /// The preferred translation, e.g. `idővonal`.
    pub target_term: String,
    /// Other acceptable translations.
    #[serde(default)]
    pub alternatives: Vec<String>,
    /// Translations that must not be used.
    #[serde(default)]
    pub forbidden: Vec<String>,
    /// A note on the context the term applies in.
    #[serde(default)]
    pub context: String,
    /// The subject domain.
    pub domain: Domain,
    /// The user prefers this form over an alternative that is also acceptable.
    #[serde(default)]
    pub user_preference: bool,
    /// The project it belongs to; `None` is global.
    #[serde(default)]
    pub project: Option<String>,
    /// Approval state.
    pub approval: TermApproval,
    /// Where it comes from (mandatory).
    pub origin: Origin,
}

/// A consistency finding of [`Glossary::check`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Finding {
    /// The source text has the term, but the translation has neither its translation nor an alternative.
    MissingTerm {
        /// The term's id.
        term_id: String,
        /// The form that was expected.
        expected: String,
    },
    /// The translation uses a forbidden form.
    ForbiddenUsed {
        /// The term's id.
        term_id: String,
        /// The forbidden form found.
        form: String,
    },
}

/// Lower-case, NFC, white space as one space.
fn fold(text: &str) -> String {
    let nfc: String = text.nfc().collect();
    nfc.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `needle` occurs in `hay` starting at a word start; with `whole` it must also end at a
/// word end (a suffix, as Hungarian has, is then not allowed).
fn has_word(hay: &str, needle: &str, whole: bool) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(pos) = hay.get(from..).and_then(|h| h.find(needle)) {
        let at = from + pos;
        let end = at + needle.len();
        let before_ok = hay.get(..at).and_then(|h| h.chars().next_back()).is_none_or(|c| !is_word(c));
        let after_ok = !whole || hay.get(end..).and_then(|h| h.chars().next()).is_none_or(|c| !is_word(c));
        if before_ok && after_ok {
            return true;
        }
        from = at + hay.get(at..).and_then(|h| h.chars().next()).map_or(1, char::len_utf8);
    }
    false
}

fn check_text(s: &str, what: &'static str, max: usize) -> Result<(), GlossaryError> {
    if s.trim().is_empty() || s.chars().count() > max || s.chars().any(char::is_control) { Err(GlossaryError::BadField(what)) } else { Ok(()) }
}

/// The per-session glossary.
#[derive(Debug, Default)]
pub struct Glossary {
    terms: Vec<Term>,
    ids: HashMap<String, usize>,
    units: HashMap<String, usize>,
}

fn unit_key(t: &Term) -> String {
    format!("{}\u{1}{}\u{1}{}\u{1}{}", t.source_lang, t.target_lang, t.project.as_deref().unwrap_or(""), fold(&t.source_term))
}

impl Glossary {
    /// An empty glossary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Terms held.
    pub fn len(&self) -> usize {
        self.terms.len()
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Validates and adds a term. The same language pair, project and source term (compared
    /// folded) replaces the existing entry's content and keeps its id.
    pub fn add(&mut self, term: Term) -> Result<(), GlossaryError> {
        check_text(&term.id, "id", MAX_FIELD_CHARS)?;
        check_text(&term.source_term, "source_term", MAX_TERM_CHARS)?;
        check_text(&term.target_term, "target_term", MAX_TERM_CHARS)?;
        if term.source_lang == term.target_lang {
            return Err(GlossaryError::BadField("languages"));
        }
        for (v, what) in [(&term.alternatives, "alternatives"), (&term.forbidden, "forbidden")] {
            if v.len() > MAX_VARIANTS {
                return Err(GlossaryError::BadField(what));
            }
            for s in v {
                check_text(s, what, MAX_TERM_CHARS)?;
            }
        }
        if term.context.chars().count() > MAX_TERM_CHARS || term.context.chars().any(char::is_control) {
            return Err(GlossaryError::BadField("context"));
        }
        if let Some(p) = &term.project {
            check_text(p, "project", MAX_FIELD_CHARS)?;
        }
        if let Origin::OpenGlossary { name, licence } = &term.origin {
            check_text(name, "origin.name", MAX_FIELD_CHARS)?;
            check_text(licence, "origin.licence", MAX_FIELD_CHARS)?;
        }
        let key = unit_key(&term);
        if let Some(&i) = self.units.get(&key) {
            if let Some(old) = self.terms.get_mut(i) {
                let id = old.id.clone();
                *old = Term { id, ..term };
            }
            return Ok(());
        }
        if self.ids.contains_key(&term.id) {
            return Err(GlossaryError::BadField("id"));
        }
        if self.terms.len() >= MAX_TERMS {
            return Err(GlossaryError::Full);
        }
        self.ids.insert(term.id.clone(), self.terms.len());
        self.units.insert(key, self.terms.len());
        self.terms.push(term);
        Ok(())
    }

    /// Sets the approval state of a term.
    pub fn set_approval(&mut self, id: &str, approval: TermApproval) -> Result<(), GlossaryError> {
        let i = *self.ids.get(id).ok_or(GlossaryError::NoSuchTerm)?;
        self.terms.get_mut(i).ok_or(GlossaryError::NoSuchTerm)?.approval = approval;
        Ok(())
    }

    /// The approved terms of a language pair that occur in `text` as whole words, project terms
    /// before global ones and, within a scope, longer terms first. A project term hides the
    /// global term with the same source term.
    pub fn find_terms(&self, source: &LangCode, target: &LangCode, project: Option<&str>, text: &str) -> Result<Vec<&Term>, GlossaryError> {
        if text.len() > MAX_CHECK_BYTES {
            return Err(GlossaryError::TextTooLong);
        }
        let hay = fold(text);
        let mut found: Vec<&Term> = self
            .terms
            .iter()
            .filter(|t| t.approval == TermApproval::Approved && &t.source_lang == source && &t.target_lang == target)
            .filter(|t| t.project.is_none() || (project.is_some() && t.project.as_deref() == project))
            .filter(|t| has_word(&hay, &fold(&t.source_term), true))
            .collect();
        found.sort_by(|a, b| b.project.is_some().cmp(&a.project.is_some()).then(b.source_term.chars().count().cmp(&a.source_term.chars().count())));
        let mut seen = std::collections::HashSet::new();
        found.retain(|t| seen.insert(fold(&t.source_term)));
        Ok(found)
    }

    /// Checks a translation against the terms of its source text: every found term must appear as
    /// its translation or an alternative (as the start of a word, for Hungarian suffixes), and no
    /// forbidden form may appear.
    pub fn check(
        &self,
        source: &LangCode,
        target: &LangCode,
        project: Option<&str>,
        source_text: &str,
        target_text: &str,
    ) -> Result<Vec<Finding>, GlossaryError> {
        if target_text.len() > MAX_CHECK_BYTES {
            return Err(GlossaryError::TextTooLong);
        }
        let hay = fold(target_text);
        let mut out = Vec::new();
        for t in self.find_terms(source, target, project, source_text)? {
            let accepted = std::iter::once(&t.target_term).chain(&t.alternatives);
            if !accepted.into_iter().any(|f| has_word(&hay, &fold(f), false)) {
                out.push(Finding::MissingTerm { term_id: t.id.clone(), expected: t.target_term.clone() });
            }
            for f in &t.forbidden {
                if has_word(&hay, &fold(f), false) {
                    out.push(Finding::ForbiddenUsed { term_id: t.id.clone(), form: f.clone() });
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lc(s: &str) -> LangCode {
        LangCode::parse(s).unwrap()
    }

    fn term(id: &str, src: &str, dst: &str) -> Term {
        Term {
            id: id.into(),
            source_lang: lc("en"),
            target_lang: lc("hu"),
            source_term: src.into(),
            target_term: dst.into(),
            alternatives: Vec::new(),
            forbidden: Vec::new(),
            context: String::new(),
            domain: Domain::VideoEditing,
            user_preference: false,
            project: None,
            approval: TermApproval::Approved,
            origin: Origin::User,
        }
    }

    #[test]
    fn fold_and_word_matching() {
        assert_eq!(fold("  Time  Line "), "time line");
        assert!(has_word("the timeline is", "timeline", true));
        assert!(!has_word("timelines", "timeline", true), "whole word only");
        assert!(has_word("az idővonalat látod", "idővonal", false), "Hungarian suffix allowed");
        assert!(!has_word("felidővonal", "idővonal", false), "must start a word");
        assert!(!has_word("anything", "", true));
        assert!(has_word("ábra: idővonal", "idővonal", false), "non-ASCII before is fine");
    }

    #[test]
    fn a_missing_term_and_a_forbidden_form_are_found() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut g = Glossary::new();
        let mut t = term("t1", "timeline", "idővonal");
        t.alternatives = vec!["időtengely".into()];
        t.forbidden = vec!["időrend".into()];
        g.add(t).unwrap();
        assert!(g.check(&en, &hu, None, "Open the timeline.", "Nyisd meg az idővonalat.").unwrap().is_empty());
        assert!(g.check(&en, &hu, None, "Open the timeline.", "Nyisd meg az időtengelyt.").unwrap().is_empty(), "an alternative is fine");
        assert_eq!(
            g.check(&en, &hu, None, "Open the timeline.", "Nyisd meg a sávot.").unwrap(),
            vec![Finding::MissingTerm { term_id: "t1".into(), expected: "idővonal".into() }]
        );
        let f = g.check(&en, &hu, None, "Open the timeline.", "Nyisd meg az idővonalat, az időrend szerint.").unwrap();
        assert_eq!(f, vec![Finding::ForbiddenUsed { term_id: "t1".into(), form: "időrend".into() }]);
        assert!(g.check(&en, &hu, None, "Nothing here.", "Semmi.").unwrap().is_empty(), "no term in the source: nothing to check");
    }

    #[test]
    fn only_approved_terms_are_enforced_and_scope_is_respected() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut g = Glossary::new();
        let mut p = term("p", "clip", "klip");
        p.approval = TermApproval::Proposed;
        g.add(p).unwrap();
        assert!(g.find_terms(&en, &hu, None, "a clip").unwrap().is_empty(), "a proposal is a suggestion");
        g.set_approval("p", TermApproval::Approved).unwrap();
        assert_eq!(g.find_terms(&en, &hu, None, "a clip").unwrap().len(), 1);
        g.set_approval("p", TermApproval::Rejected).unwrap();
        assert!(g.find_terms(&en, &hu, None, "a clip").unwrap().is_empty());
        let mut q = term("q", "grade", "színkorrekció");
        q.project = Some("P1".into());
        g.add(q).unwrap();
        assert!(g.find_terms(&en, &hu, None, "grade").unwrap().is_empty(), "a project term is not global");
        assert!(g.find_terms(&en, &hu, Some("P2"), "grade").unwrap().is_empty());
        assert_eq!(g.find_terms(&en, &hu, Some("P1"), "grade").unwrap().len(), 1);
        assert_eq!(g.set_approval("zz", TermApproval::Approved), Err(GlossaryError::NoSuchTerm));
    }

    #[test]
    fn a_project_term_hides_the_global_one_and_longer_terms_come_first() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut g = Glossary::new();
        g.add(term("g", "render", "renderelés")).unwrap();
        let mut p = term("p", "render", "kirenderelés");
        p.project = Some("P1".into());
        g.add(p).unwrap();
        g.add(term("l", "render queue", "renderelési sor")).unwrap();
        let ids: Vec<&str> = g.find_terms(&en, &hu, Some("P1"), "the render queue and render").unwrap().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["p", "l"]);
    }

    #[test]
    fn the_same_source_term_replaces_and_keeps_the_id() {
        let mut g = Glossary::new();
        g.add(term("a", "Timeline", "idővonal")).unwrap();
        g.add(term("b", "timeline", "idősáv")).unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!((g.terms[0].id.as_str(), g.terms[0].target_term.as_str()), ("a", "idősáv"));
        assert_eq!(g.add(term("a", "other", "más")), Err(GlossaryError::BadField("id")));
    }

    #[test]
    fn hostile_terms_are_refused() {
        let mut g = Glossary::new();
        let cases: Vec<(&str, Box<dyn Fn(&mut Term)>)> = vec![
            ("source_term", Box::new(|t| t.source_term = " ".into())),
            ("target_term", Box::new(|t| t.target_term = "x".repeat(MAX_TERM_CHARS + 1))),
            ("target_term", Box::new(|t| t.target_term = "a\nb".into())),
            ("id", Box::new(|t| t.id = String::new())),
            ("languages", Box::new(|t| t.target_lang = t.source_lang.clone())),
            ("alternatives", Box::new(|t| t.alternatives = vec!["a".into(); MAX_VARIANTS + 1])),
            ("forbidden", Box::new(|t| t.forbidden = vec![String::new()])),
            ("context", Box::new(|t| t.context = "x\u{0}".into())),
            ("project", Box::new(|t| t.project = Some(String::new()))),
            ("origin.licence", Box::new(|t| t.origin = Origin::OpenGlossary { name: "G".into(), licence: String::new() })),
        ];
        for (what, f) in cases {
            let mut t = term("a", "clip", "klip");
            f(&mut t);
            assert_eq!(g.add(t), Err(GlossaryError::BadField(what)), "{what}");
        }
        assert!(g.is_empty());
    }

    #[test]
    fn the_glossary_and_the_checked_text_are_bounded() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut g = Glossary::new();
        for i in 0..MAX_TERMS {
            g.add(term(&format!("t{i}"), &format!("term{i}"), "x")).unwrap();
        }
        assert_eq!(g.add(term("late", "late", "x")), Err(GlossaryError::Full));
        let big = "a".repeat(MAX_CHECK_BYTES + 1);
        assert_eq!(g.find_terms(&en, &hu, None, &big), Err(GlossaryError::TextTooLong));
        assert_eq!(g.check(&en, &hu, None, "x", &big), Err(GlossaryError::TextTooLong));
    }

    #[test]
    fn odd_texts_do_not_panic() {
        let (en, hu) = (lc("en"), lc("hu"));
        let mut g = Glossary::new();
        g.add(term("a", "ß", "x")).unwrap();
        for text in ["", "\u{0}", "😀😀", "ǅ İ ß ẞ", "a\u{301}"] {
            let _ = g.check(&en, &hu, None, text, text);
        }
    }

    #[test]
    fn origin_has_no_commercial_value_and_serializes_by_kind() {
        let o = Origin::OpenGlossary { name: "Some glossary".into(), licence: "CC-BY-4.0".into() };
        let v = serde_json::to_value(&o).unwrap();
        assert_eq!(v["kind"], "openGlossary");
        assert!(serde_json::from_str::<Origin>(r#"{"kind":"adobe"}"#).is_err());
        assert_eq!(serde_json::from_str::<Origin>(r#"{"kind":"owner"}"#).unwrap(), Origin::Owner);
    }
}
