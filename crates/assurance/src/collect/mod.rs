//! What a collector needs to turn what it saw into an outcome.

use crate::{AssuranceError, EvidenceLevel, EvidenceStore, Outcome, Reason};

pub mod ai;
pub mod database;
pub mod hardware;
pub mod interfaces;
pub mod license;
pub mod media;
pub mod models;
pub mod modules;
pub mod packaging;
pub mod qt;
pub mod release;
pub mod repro;
pub mod security;
pub mod testing;

/// The evidence store and the time of the run.
#[derive(Debug, Clone, Copy)]
pub struct Recorder<'a> {
    pub store: &'a EvidenceStore,
    /// RFC 3339 UTC.
    pub now: &'a str,
}

impl Recorder<'_> {
    pub fn pass(&self, kind: &str, source: &str, text: &str) -> Result<Outcome, AssuranceError> {
        let evidence = self.store.put(text, EvidenceLevel::Tested, kind, source, self.now)?;
        Ok(Outcome::Pass { evidence: vec![evidence] })
    }

    pub fn fail(&self, kind: &str, source: &str, text: &str, location: &str, message: &str) -> Result<Outcome, AssuranceError> {
        let evidence = self.store.put(text, EvidenceLevel::Tested, kind, source, self.now)?;
        Ok(Outcome::Fail { evidence: vec![evidence], location: location.to_owned(), message: message.to_owned() })
    }

    /// `PASS` without a problem, else `FAIL` naming them; the location is stable for the finding id.
    pub fn verdict(&self, kind: &str, source: &str, checked: &str, problems: &[String], location: &str) -> Result<Outcome, AssuranceError> {
        let text = format!("{checked}\n{}", problems.join("\n"));
        if problems.is_empty() {
            return self.pass(kind, source, &text);
        }
        let shown = problems.iter().take(10).cloned().collect::<Vec<_>>().join("; ");
        self.fail(kind, source, &text, location, &format!("{} problem(s): {shown}", problems.len()))
    }
}

pub fn blocked(reason: Reason, detail: impl Into<String>) -> Outcome {
    Outcome::Blocked { reason, detail: detail.into() }
}

pub fn not_tested(reason: Reason, detail: impl Into<String>) -> Outcome {
    Outcome::NotTested { reason, detail: detail.into() }
}

pub fn not_applicable(justification: impl Into<String>) -> Outcome {
    Outcome::NotApplicable { justification: justification.into() }
}
