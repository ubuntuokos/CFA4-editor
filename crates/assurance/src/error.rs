//! Errors with stable English codes (the UI translates them).

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum AssuranceError {
    #[error("ASSURANCE_BAD_RULE: {0}")]
    BadRule(String),
    #[error("ASSURANCE_UNKNOWN_RULE: {0}")]
    UnknownRule(String),
    #[error("ASSURANCE_BAD_RESULT: {0}")]
    BadResult(String),
    #[error("ASSURANCE_EVIDENCE: {0}")]
    Evidence(String),
    #[error("ASSURANCE_LEGACY: {0}")]
    Legacy(String),
    #[error("ASSURANCE_REPORT: {0}")]
    Report(String),
}

impl From<cfa4_audit::AuditError> for AssuranceError {
    fn from(e: cfa4_audit::AuditError) -> Self {
        AssuranceError::Report(e.to_string())
    }
}
