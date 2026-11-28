//! Agent-skill management facade, layer L2 (CFA4-DEV-NVIDIA-SKILLEVALUATOR-001, work package P1).
//!
//! Plan: `P réteg részterv FINAL 1.0`, sections 2 and 3. The policy and the quality gate live in
//! exactly one place, the Python `cfa4_devtools.skillqa` entry point (D layer). This crate is a thin,
//! defensive facade over it:
//!
//! - [`model`]: the result envelope and the report, parsed strictly. Everything the skill QA emits is
//!   derived from a hostile skill, so every field is bounded and an inconsistent report (an incomplete
//!   scan that claims PASS or WARN) is refused, never trusted.
//! - [`registry`]: read-only access to the file registry (`<root>/<sha256>/…`), so the list and the
//!   reports work without Python. This crate never writes the registry.
//! - [`runner`]: the supervised child process: no shell, scrubbed environment, time and output limits.
//!
//! Nothing here executes a skill, and nothing panics: every failure is a [`SkillError`] with a stable
//! English code (the UI translates it).

pub mod model;
pub mod registry;
pub mod runner;

/// Everything that can go wrong; each variant has a stable English code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkillError {
    #[error("skill not found")]
    SkillNotFound,
    #[error("registry entry is invalid: {0}")]
    RegistryInvalid(String),
    #[error("skillqa is unavailable: {0}")]
    Unavailable(String),
    #[error("skillqa crashed: {0}")]
    Crashed(String),
    #[error("skillqa timed out")]
    Timeout,
    #[error("skillqa output is invalid: {0}")]
    OutputInvalid(String),
}

impl SkillError {
    /// The stable code (plan, section 2.5, plus `REGISTRY_INVALID` and `SKILLQA_UNAVAILABLE`).
    pub fn code(&self) -> &'static str {
        match self {
            Self::SkillNotFound => "SKILL_NOT_FOUND",
            Self::RegistryInvalid(_) => "REGISTRY_INVALID",
            Self::Unavailable(_) => "SKILLQA_UNAVAILABLE",
            Self::Crashed(_) => "SKILLQA_CRASHED",
            Self::Timeout => "SKILLQA_TIMEOUT",
            Self::OutputInvalid(_) => "SKILLQA_OUTPUT_INVALID",
        }
    }
}

pub type Result<T> = std::result::Result<T, SkillError>;

/// `true` for a lower-case SHA-256 hex digest: the only form of a skill id.
pub fn is_skill_id(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
