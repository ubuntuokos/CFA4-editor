//! The decision rules of the Approval Gate (PLR-F3, plan ch. 15.4 and 15.5): which challenge kinds exist,
//! which version state allows which transition, which decisions need a comment and what an execution
//! scope may look like. Pure logic, no I/O: the store applies these rules inside its transaction and the
//! GUI shows them; nothing here approves anything.

use thiserror::Error;

/// How long a challenge lives (plan 15.4: `expires_at` = `issued_at` + 60 s).
pub const CHALLENGE_TTL_SECS: i64 = 60;
/// The longest comment of a decision or a revocation, in characters (Q-F3-5).
pub const MAX_COMMENT_CHARS: usize = 16_384;
/// The most lines of an `allowed_scope` (Q-F3-4).
pub const MAX_SCOPE_LINES: usize = 100;
/// The longest line of an `allowed_scope`, in characters (Q-F3-4).
pub const MAX_SCOPE_LINE_CHARS: usize = 1_024;
/// The digest of the findings list while the Scope Guard does not exist yet (F5): SHA-256 of the text `[]`.
pub const EMPTY_FINDINGS_DIGEST: &str = "4f53cda18c2baa0c0354bb5f9a3ecbe5ed12ab4d8e11ba873c2f11161202b945";

/// What a challenge is issued for; it is bound to exactly this kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChallengeKind {
    Approve,
    RequestChanges,
    Reject,
    /// Revoke an approval.
    Revoke,
    /// Give the execution authorization.
    Authorize,
    RevokeExecution,
}

impl ChallengeKind {
    pub const ALL: [ChallengeKind; 6] = [Self::Approve, Self::RequestChanges, Self::Reject, Self::Revoke, Self::Authorize, Self::RevokeExecution];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::RequestChanges => "request_changes",
            Self::Reject => "reject",
            Self::Revoke => "revoke",
            Self::Authorize => "authorize",
            Self::RevokeExecution => "revoke_execution",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// Whether the person must write a comment (Q-F3-5).
    pub fn comment_required(self) -> bool {
        !matches!(self, Self::Approve | Self::Authorize)
    }

    /// The state a version must be in for this kind, as the plan's table 15.5 lists it.
    pub fn allowed_from(self) -> &'static [&'static str] {
        match self {
            Self::Approve | Self::RequestChanges | Self::Reject => &["in_review"],
            Self::Revoke => &["approved", "execution_ready"],
            Self::Authorize => &["approved"],
            Self::RevokeExecution => &["execution_ready"],
        }
    }

    /// The state after the transition.
    pub fn next_state(self) -> &'static str {
        match self {
            Self::Approve | Self::RevokeExecution => "approved",
            Self::RequestChanges => "changes_requested",
            Self::Reject => "rejected",
            Self::Revoke => "in_review",
            Self::Authorize => "execution_ready",
        }
    }

    /// The `plan.decision.kind` this kind records, or `None` for the execution kinds.
    pub fn decision_kind(self) -> Option<&'static str> {
        match self {
            Self::Approve => Some("approve"),
            Self::RequestChanges => Some("request_changes"),
            Self::Reject => Some("reject"),
            Self::Revoke => Some("revoke_approval"),
            Self::Authorize | Self::RevokeExecution => None,
        }
    }
}

/// A refused decision input, with a stable code.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DecisionError {
    #[error("the {0} of a decision must be a non-empty text of at most {MAX_COMMENT_CHARS} characters without NUL")]
    Comment(&'static str),
    #[error("a `{0}` decision needs a comment")]
    CommentRequired(&'static str),
    #[error("the execution scope needs 1..={MAX_SCOPE_LINES} lines of 1..={MAX_SCOPE_LINE_CHARS} characters without NUL")]
    Scope,
    #[error("a version in state `{state}` does not allow `{kind}`")]
    State { kind: &'static str, state: String },
}

impl DecisionError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Comment(_) => "PLAN_COMMENT_INVALID",
            Self::CommentRequired(_) => "PLAN_COMMENT_REQUIRED",
            Self::Scope => "PLAN_SCOPE_INVALID",
            Self::State { .. } => "PLAN_STATE_REFUSED",
        }
    }
}

/// Check the comment of a decision of `kind`; the text is returned as it is (the person's words).
pub fn check_comment(kind: ChallengeKind, comment: &str) -> Result<(), DecisionError> {
    if comment.chars().count() > MAX_COMMENT_CHARS || comment.contains('\0') {
        return Err(DecisionError::Comment("comment"));
    }
    if kind.comment_required() && comment.trim().is_empty() {
        return Err(DecisionError::CommentRequired(kind.as_str()));
    }
    Ok(())
}

/// Check the `allowed_scope` lines (trimmed, none empty).
pub fn check_scope(lines: &[String]) -> Result<Vec<String>, DecisionError> {
    if lines.is_empty() || lines.len() > MAX_SCOPE_LINES {
        return Err(DecisionError::Scope);
    }
    lines
        .iter()
        .map(|l| {
            let t = l.trim();
            if t.is_empty() || t.chars().count() > MAX_SCOPE_LINE_CHARS || t.contains('\0') { Err(DecisionError::Scope) } else { Ok(t.to_owned()) }
        })
        .collect()
}

/// The transition table: the next state, or the refusal.
pub fn transition(kind: ChallengeKind, state: &str) -> Result<&'static str, DecisionError> {
    if kind.allowed_from().contains(&state) { Ok(kind.next_state()) } else { Err(DecisionError::State { kind: kind.as_str(), state: state.to_owned() }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_round_trips_and_has_a_table_row() {
        for k in ChallengeKind::ALL {
            assert_eq!(ChallengeKind::parse(k.as_str()), Some(k));
            assert!(!k.allowed_from().is_empty());
        }
        assert_eq!(ChallengeKind::parse("Approve"), None);
        assert_eq!(ChallengeKind::parse(""), None);
    }

    #[test]
    fn the_transitions_are_the_table_of_chapter_15_5() {
        assert_eq!(transition(ChallengeKind::Approve, "in_review"), Ok("approved"));
        assert_eq!(transition(ChallengeKind::RequestChanges, "in_review"), Ok("changes_requested"));
        assert_eq!(transition(ChallengeKind::Reject, "in_review"), Ok("rejected"));
        assert_eq!(transition(ChallengeKind::Revoke, "approved"), Ok("in_review"));
        assert_eq!(transition(ChallengeKind::Revoke, "execution_ready"), Ok("in_review"));
        assert_eq!(transition(ChallengeKind::Authorize, "approved"), Ok("execution_ready"));
        assert_eq!(transition(ChallengeKind::RevokeExecution, "execution_ready"), Ok("approved"));
        // the end states and the other states allow nothing
        for state in ["draft", "changes_requested", "rejected", "executing", "completed", "weird", ""] {
            for k in ChallengeKind::ALL {
                assert!(transition(k, state).is_err(), "{k:?} from {state}");
            }
        }
        assert!(transition(ChallengeKind::Approve, "approved").is_err());
        assert!(transition(ChallengeKind::Authorize, "in_review").is_err());
    }

    #[test]
    fn comments_are_required_where_the_plan_says() {
        for k in [ChallengeKind::RequestChanges, ChallengeKind::Reject, ChallengeKind::Revoke, ChallengeKind::RevokeExecution] {
            assert_eq!(check_comment(k, "  \n"), Err(DecisionError::CommentRequired(k.as_str())));
            assert!(check_comment(k, "because").is_ok());
        }
        for k in [ChallengeKind::Approve, ChallengeKind::Authorize] {
            assert!(check_comment(k, "").is_ok());
        }
        assert!(check_comment(ChallengeKind::Approve, &"x".repeat(MAX_COMMENT_CHARS)).is_ok());
        assert!(check_comment(ChallengeKind::Approve, &"x".repeat(MAX_COMMENT_CHARS + 1)).is_err());
        assert!(check_comment(ChallengeKind::Approve, "a\0b").is_err());
        // characters, not bytes
        assert!(check_comment(ChallengeKind::Approve, &"ő".repeat(MAX_COMMENT_CHARS)).is_ok());
    }

    #[test]
    fn the_scope_is_bounded_and_trimmed() {
        assert_eq!(check_scope(&[" crates/store ".into()]), Ok(vec!["crates/store".to_owned()]));
        assert!(check_scope(&[]).is_err());
        assert!(check_scope(&["  ".into()]).is_err());
        assert!(check_scope(&["a\0".into()]).is_err());
        assert!(check_scope(&vec!["a".to_owned(); MAX_SCOPE_LINES]).is_ok());
        assert!(check_scope(&vec!["a".to_owned(); MAX_SCOPE_LINES + 1]).is_err());
        assert!(check_scope(&["x".repeat(MAX_SCOPE_LINE_CHARS)]).is_ok());
        assert!(check_scope(&["x".repeat(MAX_SCOPE_LINE_CHARS + 1)]).is_err());
    }

    #[test]
    fn the_empty_findings_digest_is_the_hash_of_an_empty_list() {
        assert_eq!(crate::content_sha256("[]"), EMPTY_FINDINGS_DIGEST);
    }
}
