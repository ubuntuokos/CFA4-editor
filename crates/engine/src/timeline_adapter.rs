//! S4 (F4): the engine side of the timeline adapter contract in `cfa4-approval`.
//!
//! An [`Approved`] token only names an artifact version; what to do on the timeline comes from an
//! [`ArtifactSource`] (later the recipe store). The adapter turns that into a plan and applies it through
//! E1 `plan.prepare` + `plan.commit`: one undo step, bound to the revision the adapter saw, nothing applied
//! when the project has moved on. It never touches the project model directly.

use cfa4_approval::ApprovalError;
use cfa4_approval::ledger::Approved;
use cfa4_approval::plan::PlanStep;
use cfa4_approval::timeline::{ApplyMode, ProtectedKeys, TimelineAdapter};
use cfa4_time::TimeRange;
use serde_json::json;

use crate::Session;

/// Where the commands of an approved artifact come from.
pub trait ArtifactSource {
    /// The commands that put `item` on the timeline in `mode` over `range`. Keyframes in `protected`
    /// must not be written.
    fn steps(&self, item: &Approved, mode: ApplyMode, range: TimeRange, protected: &ProtectedKeys) -> Result<Vec<PlanStep>, ApprovalError>;
    /// Where `artifact` is used in the timeline.
    fn references(&self, artifact: &str) -> Vec<TimeRange>;
}

/// The adapter over one editing session.
pub struct SessionTimelineAdapter<'a, S: ArtifactSource> {
    session: &'a mut Session,
    source: S,
}

impl<'a, S: ArtifactSource> SessionTimelineAdapter<'a, S> {
    pub fn new(session: &'a mut Session, source: S) -> Self {
        Self { session, source }
    }
}

fn err(code: &'static str, message: impl Into<String>) -> ApprovalError {
    ApprovalError { code, message: message.into() }
}

impl<S: ArtifactSource> TimelineAdapter for SessionTimelineAdapter<'_, S> {
    fn insert_approved(&mut self, item: &Approved, mode: ApplyMode, range: TimeRange, protected: &ProtectedKeys) -> Result<(), ApprovalError> {
        let steps = self.source.steps(item, mode, range, protected)?;
        let plan: Vec<_> = steps.iter().map(|s| json!({"id": s.id, "params": s.params})).collect();
        let rev = self.session.revision;
        let prepared =
            self.session.execute("plan.prepare", json!({"plan": plan, "baseRevision": rev})).map_err(|e| err("TIMELINE_PREPARE_FAILED", e.to_string()))?;
        let token = prepared["token"].as_str().ok_or_else(|| err("TIMELINE_PREPARE_FAILED", "plan.prepare returned no token"))?.to_string();
        if let Err(e) = self.session.execute("plan.commit", json!({"token": token})) {
            // the token is single-use; drop it so it does not wait for a commit that failed
            let _ = self.session.execute("plan.discard", json!({"token": token}));
            return Err(err("TIMELINE_COMMIT_FAILED", e.to_string()));
        }
        Ok(())
    }

    /// Needs the Qt A/B view, which does not exist yet; refuses instead of pretending (registered in the README).
    fn compare_versions(&self, _a: &Approved, _b: &Approved) -> Result<(), ApprovalError> {
        Err(err("TIMELINE_COMPARE_NOT_AVAILABLE", "the A/B version view is not built yet"))
    }

    fn find_references(&self, artifact: &str) -> Vec<TimeRange> {
        self.source.references(artifact)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_approval::ledger::{Actor, ApprovalLedger};
    use cfa4_approval::status::ApprovalStatus;
    use cfa4_time::Tick;

    struct Marker;
    impl ArtifactSource for Marker {
        fn steps(&self, item: &Approved, _m: ApplyMode, _r: TimeRange, _p: &ProtectedKeys) -> Result<Vec<PlanStep>, ApprovalError> {
            Ok(vec![PlanStep { id: "markers.add".into(), params: json!({"seconds": 1.0, "name": item.artifact()}) }])
        }
        fn references(&self, _a: &str) -> Vec<TimeRange> {
            Vec::new()
        }
    }

    fn approved() -> Approved {
        let mut l = ApprovalLedger::new();
        l.register("clip.a", 1, &"a".repeat(64)).unwrap();
        l.transition("clip.a", 1, ApprovalStatus::PendingReview, Actor::Agent("a".into()), false, false, "").unwrap();
        l.transition("clip.a", 1, ApprovalStatus::Approved, Actor::User("u".into()), false, false, "").unwrap();
        l.approved("clip.a", 1).unwrap()
    }

    fn range() -> TimeRange {
        TimeRange::new(Tick::ZERO, Tick::ZERO)
    }

    #[test]
    fn an_approved_item_is_applied_as_one_undo_step() {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let (undo, rev) = (s.history.undo.len(), s.revision);
        SessionTimelineAdapter::new(&mut s, Marker).insert_approved(&approved(), ApplyMode::Append, range(), &ProtectedKeys::new()).unwrap();
        assert_ne!(s.revision, rev);
        assert_eq!(s.history.undo.len(), undo + 1);
    }

    #[test]
    fn a_failing_plan_changes_nothing() {
        struct Bad;
        impl ArtifactSource for Bad {
            fn steps(&self, _i: &Approved, _m: ApplyMode, _r: TimeRange, _p: &ProtectedKeys) -> Result<Vec<PlanStep>, ApprovalError> {
                Ok(vec![PlanStep { id: "no.such.command".into(), params: json!({}) }])
            }
            fn references(&self, _a: &str) -> Vec<TimeRange> {
                Vec::new()
            }
        }
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let (before, rev, undo) = (s.project.clone(), s.revision, s.history.undo.len());
        let e = SessionTimelineAdapter::new(&mut s, Bad).insert_approved(&approved(), ApplyMode::Replace, range(), &ProtectedKeys::new()).unwrap_err();
        assert_eq!(e.code, "TIMELINE_PREPARE_FAILED");
        assert_eq!((*s.project == *before, s.revision, s.history.undo.len()), (true, rev, undo));
    }

    #[test]
    fn compare_refuses_until_the_view_exists() {
        let mut s = Session::default();
        let a = approved();
        let e = SessionTimelineAdapter::new(&mut s, Marker).compare_versions(&a, &a).unwrap_err();
        assert_eq!(e.code, "TIMELINE_COMPARE_NOT_AVAILABLE");
    }
}
