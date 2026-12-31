//! The five statuses, severities, evidence levels and reason codes (plan ch. 4).

use serde::{Deserialize, Serialize};

/// The only five results an audit can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    Pass,
    Fail,
    Blocked,
    NotTested,
    NotApplicable,
}

impl Status {
    /// The stored and reported text.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Blocked => "BLOCKED",
            Status::NotTested => "NOT_TESTED",
            Status::NotApplicable => "NOT_APPLICABLE",
        }
    }

    /// The overall status of several: the first that applies of `FAIL`, `BLOCKED`, `NOT_TESTED`,
    /// `PASS`, else `NOT_APPLICABLE` (also for none). A partial result is never a full `PASS`.
    pub fn aggregate(items: impl IntoIterator<Item = Status>) -> Status {
        let rank = |s: Status| match s {
            Status::Fail => 4,
            Status::Blocked => 3,
            Status::NotTested => 2,
            Status::Pass => 1,
            Status::NotApplicable => 0,
        };
        items.into_iter().max_by_key(|s| rank(*s)).unwrap_or(Status::NotApplicable)
    }
}

/// How bad a failing rule is. It is a field of the rule, not a sixth status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Blocker,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "INFO",
            Severity::Low => "LOW",
            Severity::Medium => "MEDIUM",
            Severity::High => "HIGH",
            Severity::Blocker => "BLOCKER",
        }
    }
}

/// What a piece of evidence proves: documentation, configuration, or an actual run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceLevel {
    Declared,
    Configured,
    Tested,
}

impl EvidenceLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            EvidenceLevel::Declared => "declared",
            EvidenceLevel::Configured => "configured",
            EvidenceLevel::Tested => "tested",
        }
    }
}

/// Why a result is `BLOCKED` or `NOT_TESTED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Reason {
    NotRun,
    NotImplemented,
    Stale,
    Expired,
    Partial,
    NoTool,
    NoAccess,
    ManualReview,
    UpstreamBlocker,
    LegacyNoStatus,
    LegacyDoneValidityUnknown,
    LegacyOpen,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::NotRun => "NOT_RUN",
            Reason::NotImplemented => "NOT_IMPLEMENTED",
            Reason::Stale => "STALE",
            Reason::Expired => "EXPIRED",
            Reason::Partial => "PARTIAL",
            Reason::NoTool => "NO_TOOL",
            Reason::NoAccess => "NO_ACCESS",
            Reason::ManualReview => "MANUAL_REVIEW",
            Reason::UpstreamBlocker => "UPSTREAM_BLOCKER",
            Reason::LegacyNoStatus => "LEGACY_NO_STATUS",
            Reason::LegacyDoneValidityUnknown => "LEGACY_DONE_VALIDITY_UNKNOWN",
            Reason::LegacyOpen => "LEGACY_OPEN",
        }
    }
}
