//! Hungarian Translation Engine core (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, phase P1, first slice).
//!
//! This crate holds only the model-independent part of the plan's §4: the
//! **Translation Interface** ([`TranslateRequest`], [`TranslationEngine`]) and the
//! **Orchestrator**'s translation-specific decision ([`Orchestrator::translate`]:
//! language-pair check and engine choice). It does not queue, schedule, manage
//! hardware or estimate (`cfa4-tasks`, ACS and `cfa4-route` own those), has no model,
//! no runtime and no I/O, and depends only on `serde` and `thiserror`.
//!
//! Every input is hostile (`docs/rules/never-crash.md` §0): the text length, the
//! language codes and the engine name are bounded and validated before an engine is
//! called, nothing panics, and on any error the source text is kept
//! ([`TranslateFailure::source_text`], plan §4.1).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod tm;

/// Longest accepted source text, in bytes.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
/// Longest accepted language code (BCP-47 primary subtag, ISO 639-1/-3).
pub const MAX_LANG_CHARS: usize = 3;
/// Longest accepted engine id.
pub const MAX_ENGINE_ID_CHARS: usize = 64;

/// A validated, lower-case primary language code such as `en` or `hu`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct LangCode(String);

impl LangCode {
    /// Parses a code of two or three ASCII letters (case-insensitive, stored lower-case).
    pub fn parse(s: &str) -> Result<Self, TranslateError> {
        let n = s.chars().count();
        if !(2..=MAX_LANG_CHARS).contains(&n) || !s.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(TranslateError::BadLanguage(s.chars().take(8).collect()));
        }
        Ok(Self(s.to_ascii_lowercase()))
    }

    /// The code as a lower-case string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LangCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for LangCode {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// An ordered source→target language pair an engine supports.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LangPair {
    /// Source language.
    pub source: LangCode,
    /// Target language.
    pub target: LangCode,
}

/// What can go wrong before or while translating. Never fatal to CFA4.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TranslateError {
    /// The language code is not 2–3 ASCII letters.
    #[error("invalid language code: {0:?}")]
    BadLanguage(String),
    /// The text is empty or whitespace only.
    #[error("the text to translate is empty")]
    EmptyText,
    /// The text exceeds [`MAX_TEXT_BYTES`].
    #[error("the text is {0} bytes; the limit is {MAX_TEXT_BYTES}")]
    TextTooLong(usize),
    /// Source and target are the same language.
    #[error("source and target language are the same: {0}")]
    SameLanguage(String),
    /// The engine id is empty, too long or has unsupported characters.
    #[error("invalid engine id")]
    BadEngineId,
    /// No registered engine supports the pair (or the requested engine does not).
    #[error("no engine supports {source_lang} -> {target_lang}")]
    NoEngine {
        /// Source language.
        source_lang: String,
        /// Target language.
        target_lang: String,
    },
    /// The engine reported a failure (model missing, worker crashed, timeout...).
    #[error("engine {engine} failed: {message}")]
    Engine {
        /// The engine id.
        engine: String,
        /// A short, user-facing reason.
        message: String,
    },
}

/// A failure together with the untouched source text (plan §4.1: on error the source stays).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateFailure {
    /// Why it failed.
    pub error: TranslateError,
    /// The source text exactly as given (empty only when it was never given).
    pub source_text: String,
}

impl fmt::Display for TranslateFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for TranslateFailure {}

/// A translation request as it arrives from a command (UI, CLI, MCP, control channel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslateRequest {
    /// Source language.
    pub source: LangCode,
    /// Target language.
    pub target: LangCode,
    /// The text to translate.
    pub text: String,
    /// A specific engine id, or `None` to let the orchestrator choose.
    #[serde(default)]
    pub engine: Option<String>,
}

impl TranslateRequest {
    /// Checks the request against the limits; the single entry check for every caller.
    pub fn validate(&self) -> Result<(), TranslateError> {
        if self.text.trim().is_empty() {
            return Err(TranslateError::EmptyText);
        }
        if self.text.len() > MAX_TEXT_BYTES {
            return Err(TranslateError::TextTooLong(self.text.len()));
        }
        if self.source == self.target {
            return Err(TranslateError::SameLanguage(self.source.to_string()));
        }
        if let Some(id) = &self.engine {
            check_engine_id(id)?;
        }
        Ok(())
    }
}

fn check_engine_id(id: &str) -> Result<(), TranslateError> {
    let ok = !id.is_empty() && id.chars().count() <= MAX_ENGINE_ID_CHARS && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok { Ok(()) } else { Err(TranslateError::BadEngineId) }
}

/// A translation result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    /// The translated text.
    pub text: String,
    /// The id of the engine that produced it.
    pub engine: String,
}

/// One translation engine: a model adapter behind a model-independent interface.
///
/// Engines are `Send + Sync`: a translation runs on a background thread (`cfa4-tasks` job).
/// Implementations (supervised workers, plan §4.3) must return an error instead of
/// panicking; the orchestrator additionally never trusts a panic-free engine blindly
/// and reports engine errors as [`TranslateError::Engine`].
pub trait TranslationEngine: Send + Sync {
    /// A stable id (`[A-Za-z0-9._-]`, at most [`MAX_ENGINE_ID_CHARS`] chars).
    fn id(&self) -> &str;
    /// The language pairs this engine can translate.
    fn pairs(&self) -> Vec<LangPair>;
    /// Translates already-validated text.
    fn translate(&self, req: &TranslateRequest) -> Result<String, TranslateError>;
}

/// What `hte.models.list` reports about one registered engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineInfo {
    /// The engine id.
    pub id: String,
    /// The language pairs it supports.
    pub pairs: Vec<LangPair>,
}

/// Chooses an engine for a request and runs it. Registration order is the preference order.
#[derive(Default)]
pub struct Orchestrator {
    engines: Vec<Box<dyn TranslationEngine>>,
}

impl Orchestrator {
    /// An orchestrator with no engines.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an engine; an engine with an invalid or duplicate id is rejected.
    pub fn register(&mut self, engine: Box<dyn TranslationEngine>) -> Result<(), TranslateError> {
        check_engine_id(engine.id())?;
        if self.engines.iter().any(|e| e.id() == engine.id()) {
            return Err(TranslateError::BadEngineId);
        }
        self.engines.push(engine);
        Ok(())
    }

    /// The registered engines with their language pairs, in preference order.
    pub fn engine_infos(&self) -> Vec<EngineInfo> {
        self.engines.iter().map(|e| EngineInfo { id: e.id().to_string(), pairs: e.pairs() }).collect()
    }

    /// The ids of the registered engines that support `source -> target`, in preference order.
    pub fn engines_for(&self, source: &LangCode, target: &LangCode) -> Vec<&str> {
        self.engines.iter().filter(|e| e.pairs().iter().any(|p| &p.source == source && &p.target == target)).map(|e| e.id()).collect()
    }

    /// Validates the request and checks that an engine could take it, without running anything.
    pub fn check(&self, req: &TranslateRequest) -> Result<(), TranslateFailure> {
        let fail = |error| TranslateFailure { error, source_text: req.text.clone() };
        req.validate().map_err(fail)?;
        let candidates = self.engines_for(&req.source, &req.target);
        let ok = match &req.engine {
            Some(want) => candidates.iter().any(|c| c == want),
            None => !candidates.is_empty(),
        };
        if ok { Ok(()) } else { Err(fail(TranslateError::NoEngine { source_lang: req.source.to_string(), target_lang: req.target.to_string() })) }
    }

    /// Validates the request, picks the engine and translates. The source text survives any error.
    pub fn translate(&self, req: &TranslateRequest) -> Result<Translation, TranslateFailure> {
        let fail = |error| TranslateFailure { error, source_text: req.text.clone() };
        req.validate().map_err(fail)?;
        let candidates = self.engines_for(&req.source, &req.target);
        let id = match &req.engine {
            Some(want) => candidates.iter().copied().find(|c| c == want),
            None => candidates.first().copied(),
        };
        let no_engine = || TranslateError::NoEngine { source_lang: req.source.to_string(), target_lang: req.target.to_string() };
        let id = id.ok_or_else(no_engine).map_err(fail)?;
        let engine = self.engines.iter().find(|e| e.id() == id).ok_or_else(no_engine).map_err(fail)?;
        match engine.translate(req) {
            Ok(text) => Ok(Translation { text, engine: id.to_string() }),
            Err(e @ TranslateError::Engine { .. }) => Err(fail(e)),
            Err(other) => Err(fail(TranslateError::Engine { engine: id.to_string(), message: other.to_string() })),
        }
    }
}

pub mod glossary;
pub mod worker;

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        id: &'static str,
        from: &'static str,
        to: &'static str,
        fail: bool,
    }

    impl TranslationEngine for Fake {
        fn id(&self) -> &str {
            self.id
        }
        fn pairs(&self) -> Vec<LangPair> {
            match (LangCode::parse(self.from), LangCode::parse(self.to)) {
                (Ok(source), Ok(target)) => vec![LangPair { source, target }],
                _ => Vec::new(),
            }
        }
        fn translate(&self, req: &TranslateRequest) -> Result<String, TranslateError> {
            if self.fail {
                return Err(TranslateError::Engine { engine: self.id.into(), message: "worker crashed".into() });
            }
            Ok(format!("[{}] {}", self.id, req.text))
        }
    }

    fn lc(s: &str) -> LangCode {
        LangCode::parse(s).unwrap()
    }

    fn req(text: &str) -> TranslateRequest {
        TranslateRequest { source: lc("en"), target: lc("hu"), text: text.into(), engine: None }
    }

    fn orch(engines: Vec<Fake>) -> Orchestrator {
        let mut o = Orchestrator::new();
        for e in engines {
            o.register(Box::new(e)).unwrap();
        }
        o
    }

    #[test]
    fn language_codes_are_validated_and_lowercased() {
        assert_eq!(lc("HU").as_str(), "hu");
        for bad in ["", "h", "hung", "h1", "h-", "é", "../", "hu\0"] {
            assert!(LangCode::parse(bad).is_err(), "{bad:?}");
        }
        assert!(LangCode::parse(&"x".repeat(10_000)).is_err());
    }

    #[test]
    fn language_code_deserialization_validates() {
        assert!(serde_json::from_str::<LangCode>("\"hu\"").is_ok());
        assert!(serde_json::from_str::<LangCode>("\"hungarian\"").is_err());
    }

    #[test]
    fn hostile_text_is_rejected_and_source_kept() {
        let o = orch(vec![Fake { id: "a", from: "en", to: "hu", fail: false }]);
        let f = o.translate(&req("   \n\t")).unwrap_err();
        assert_eq!(f.error, TranslateError::EmptyText);
        assert_eq!(f.source_text, "   \n\t");
        let big = "x".repeat(MAX_TEXT_BYTES + 1);
        let f = o.translate(&req(&big)).unwrap_err();
        assert!(matches!(f.error, TranslateError::TextTooLong(_)));
        assert_eq!(f.source_text, big);
        assert!(o.translate(&req("a\0b \u{202e} 😀")).is_ok());
    }

    #[test]
    fn same_language_and_bad_engine_id_are_rejected() {
        let o = orch(vec![Fake { id: "a", from: "en", to: "hu", fail: false }]);
        let mut r = req("hi");
        r.target = lc("en");
        assert!(matches!(o.translate(&r).unwrap_err().error, TranslateError::SameLanguage(_)));
        let mut r = req("hi");
        r.engine = Some("../x".into());
        assert_eq!(o.translate(&r).unwrap_err().error, TranslateError::BadEngineId);
        r.engine = Some("a".repeat(MAX_ENGINE_ID_CHARS + 1));
        assert_eq!(o.translate(&r).unwrap_err().error, TranslateError::BadEngineId);
    }

    #[test]
    fn first_registered_engine_for_the_pair_wins_and_can_be_overridden() {
        let o = orch(vec![
            Fake { id: "m2m", from: "en", to: "hu", fail: false },
            Fake { id: "opus", from: "hu", to: "en", fail: false },
            Fake { id: "bart", from: "en", to: "hu", fail: false },
        ]);
        assert_eq!(o.engines_for(&lc("en"), &lc("hu")), vec!["m2m", "bart"]);
        assert_eq!(o.translate(&req("hi")).unwrap().engine, "m2m");
        let mut r = req("hi");
        r.engine = Some("bart".into());
        assert_eq!(o.translate(&r).unwrap().text, "[bart] hi");
        r.engine = Some("opus".into());
        assert!(matches!(o.translate(&r).unwrap_err().error, TranslateError::NoEngine { .. }));
    }

    #[test]
    fn unsupported_pair_is_an_error_not_a_panic() {
        let o = orch(vec![Fake { id: "a", from: "en", to: "hu", fail: false }]);
        let mut r = req("hi");
        r.source = lc("de");
        let f = o.translate(&r).unwrap_err();
        assert!(matches!(f.error, TranslateError::NoEngine { .. }));
        assert_eq!(f.source_text, "hi");
        assert!(Orchestrator::new().translate(&req("hi")).is_err());
    }

    #[test]
    fn engine_failure_keeps_the_source_text() {
        let o = orch(vec![Fake { id: "w", from: "en", to: "hu", fail: true }]);
        let f = o.translate(&req("keyframe")).unwrap_err();
        assert!(matches!(f.error, TranslateError::Engine { .. }));
        assert_eq!(f.source_text, "keyframe");
    }

    #[test]
    fn registration_rejects_bad_and_duplicate_ids() {
        let mut o = Orchestrator::new();
        assert!(o.register(Box::new(Fake { id: "bad id", from: "en", to: "hu", fail: false })).is_err());
        assert!(o.register(Box::new(Fake { id: "ok", from: "en", to: "hu", fail: false })).is_ok());
        assert!(o.register(Box::new(Fake { id: "ok", from: "en", to: "hu", fail: false })).is_err());
    }

    #[test]
    fn request_round_trips_through_json_and_rejects_bad_codes() {
        let r = req("hello");
        let back: TranslateRequest = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
        assert!(serde_json::from_str::<TranslateRequest>(r#"{"source":"english","target":"hu","text":"x"}"#).is_err());
    }
}
