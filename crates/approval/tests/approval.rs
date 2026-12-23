//! Tests of the approval ledger, review, Tack, session, contact sheet and the timeline gate.

use std::collections::BTreeMap;

use cfa4_approval::session::Ended;
use cfa4_approval::{
    Actor, AgentSession, ApplyMode, ApprovalError, ApprovalLedger, ApprovalStatus, Approved, AuditFinding, Change, ChangeKind, ContactSheet, ProtectedKeys,
    Review, Severity, Tack, TackKind, TackStore, Take, TimelineAdapter,
};
use cfa4_time::{TICKS_PER_SECOND, Tick, TimeRange};

const SEC: i64 = TICKS_PER_SECOND;
const H1: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const H2: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn user() -> Actor {
    Actor::User("istvan".into())
}

fn agent() -> Actor {
    Actor::Agent("planner".into())
}

fn go(l: &mut ApprovalLedger, id: &str, v: u32, to: ApprovalStatus, who: Actor) -> Result<(), ApprovalError> {
    l.transition(id, v, to, who, false, false, "").map(|_| ())
}

fn approved_one(l: &mut ApprovalLedger, id: &str, v: u32, hash: &str) {
    l.register(id, v, hash).expect("register");
    go(l, id, v, ApprovalStatus::PendingReview, agent()).expect("pending");
    go(l, id, v, ApprovalStatus::Approved, user()).expect("approve");
}

#[test]
fn transitions_follow_the_allowed_graph() {
    use ApprovalStatus::*;
    let all = [Draft, PendingReview, Approved, Rejected, Superseded, Quarantined];
    let allowed = [
        (Draft, PendingReview),
        (PendingReview, Approved),
        (PendingReview, Rejected),
        (Rejected, Draft),
        (Approved, Superseded),
        (Draft, Quarantined),
        (PendingReview, Quarantined),
        (Approved, Quarantined),
        (Rejected, Quarantined),
        (Superseded, Quarantined),
    ];
    for from in all {
        for to in all {
            assert_eq!(from.can_become(to), allowed.contains(&(from, to)), "{from:?} -> {to:?}");
        }
    }
    assert_eq!(Approved.name(), "APPROVED");
}

#[test]
fn only_a_person_approves_and_critical_changes_need_confirmation() {
    let mut l = ApprovalLedger::new();
    l.register("clip.a", 1, H1).expect("register");
    go(&mut l, "clip.a", 1, ApprovalStatus::PendingReview, agent()).expect("pending");
    for who in [agent(), Actor::Run("r1".into()), Actor::System] {
        let e = go(&mut l, "clip.a", 1, ApprovalStatus::Approved, who).expect_err("agent approval");
        assert!(e.code == "APPROVAL_ONLY_USER_APPROVES", "{e}");
    }
    assert_eq!(l.status("clip.a", 1), Some(ApprovalStatus::PendingReview));
    assert_eq!(l.transition("clip.a", 1, ApprovalStatus::Approved, user(), true, false, "").expect_err("confirm").code, "APPROVAL_CONFIRMATION_REQUIRED");
    assert!(l.approved("clip.a", 1).is_none());
    l.transition("clip.a", 1, ApprovalStatus::Approved, user(), true, true, "ok").expect("approve");
    assert_eq!(l.status("clip.a", 1), Some(ApprovalStatus::Approved));
}

#[test]
fn a_refused_transition_changes_nothing() {
    let mut l = ApprovalLedger::new();
    l.register("a", 1, H1).expect("register");
    let before = l.log().len();
    assert_eq!(go(&mut l, "a", 1, ApprovalStatus::Approved, user()).expect_err("skip").code, "APPROVAL_TRANSITION");
    assert_eq!(go(&mut l, "a", 9, ApprovalStatus::PendingReview, user()).expect_err("missing").code, "APPROVAL_NOT_FOUND");
    let long = "x".repeat(201);
    assert_eq!(l.transition("a", 1, ApprovalStatus::PendingReview, user(), false, false, &long).expect_err("note").code, "APPROVAL_NOTE_TOO_LONG");
    assert_eq!(l.log().len(), before);
    assert_eq!(l.status("a", 1), Some(ApprovalStatus::Draft));
}

#[test]
fn quarantine_is_final() {
    let mut l = ApprovalLedger::new();
    l.register("a", 1, H1).expect("register");
    go(&mut l, "a", 1, ApprovalStatus::Quarantined, user()).expect("quarantine");
    for to in [ApprovalStatus::Draft, ApprovalStatus::PendingReview, ApprovalStatus::Approved, ApprovalStatus::Quarantined] {
        assert!(go(&mut l, "a", 1, to, user()).is_err());
    }
}

#[test]
fn a_version_never_changes() {
    let mut l = ApprovalLedger::new();
    approved_one(&mut l, "a", 1, H1);
    l.register("a", 1, H1).expect("same content again is a no-op");
    assert_eq!(l.register("a", 1, H2).expect_err("other content").code, "APPROVAL_VERSION_IMMUTABLE");
    assert_eq!(l.status("a", 1), Some(ApprovalStatus::Approved));
    assert_eq!(l.register("", 1, H1).expect_err("id").code, "APPROVAL_ARTIFACT_ID");
    assert_eq!(l.register("b", 0, H1).expect_err("version").code, "APPROVAL_VERSION_INVALID");
    assert_eq!(l.register("b", 1, "nothex").expect_err("hash").code, "APPROVAL_VERSION_INVALID");
}

#[test]
fn approving_a_newer_version_supersedes_the_older_and_logs_both() {
    let mut l = ApprovalLedger::new();
    approved_one(&mut l, "a", 1, H1);
    l.register("a", 2, H2).expect("register");
    go(&mut l, "a", 2, ApprovalStatus::PendingReview, agent()).expect("pending");
    let rec = l.transition("a", 2, ApprovalStatus::Approved, user(), false, false, "better").expect("approve");
    assert_eq!(l.status("a", 1), Some(ApprovalStatus::Superseded));
    assert_eq!(l.status("a", 2), Some(ApprovalStatus::Approved));
    assert!(l.approved("a", 1).is_none());
    assert!(l.approved("a", 2).is_some());
    let log = l.log();
    assert_eq!(log.iter().map(|r| r.seq).collect::<Vec<_>>(), (0..log.len() as u64).collect::<Vec<_>>());
    let sup = log.iter().find(|r| r.to == ApprovalStatus::Superseded).expect("supersede record");
    assert_eq!((sup.version, &sup.actor), (1, &Actor::System));
    assert_eq!(rec.note, "better");
}

#[test]
fn the_approved_token_only_exists_for_approved_versions() {
    let mut l = ApprovalLedger::new();
    l.register("a", 1, H1).expect("register");
    assert!(l.approved("a", 1).is_none());
    approved_one(&mut l, "a", 1, H1);
    let t = l.approved("a", 1).expect("token");
    assert_eq!((t.artifact(), t.version(), t.content_hash()), ("a", 1, H1));
    go(&mut l, "a", 1, ApprovalStatus::Quarantined, user()).expect("quarantine");
    assert!(l.approved("a", 1).is_none());
    assert!(l.approved("zzz", 1).is_none());
}

#[test]
fn review_diff_is_by_entity_id_and_approve_revert_work_on_the_baseline() {
    let m = |v: &[(u64, &str)]| -> BTreeMap<u64, String> { v.iter().map(|(k, h)| (*k, (*h).to_string())).collect() };
    let base = m(&[(1, "a"), (2, "b"), (3, "c")]);
    let now = m(&[(1, "a"), (2, "B"), (4, "d")]);
    assert_eq!(
        Review::diff(&base, &now),
        vec![Change { entity: 2, kind: ChangeKind::Modified }, Change { entity: 3, kind: ChangeKind::Removed }, Change { entity: 4, kind: ChangeKind::Added }]
    );
    assert!(Review::diff(&base, &base).is_empty());
    let mut r = Review::new(10);
    assert_eq!(r.revert_all(), 10);
    r.approve_all(14).expect("approve all");
    assert_eq!((r.baseline(), r.revert_all()), (14, 14));
    assert_eq!(r.approve_all(13).expect_err("backwards").code, "APPROVAL_REVISION_BACKWARDS");
    assert_eq!(r.baseline(), 14);
}

#[test]
fn a_tack_follows_content_and_goes_stale_when_the_range_plays_differently() {
    let mut s = TackStore::new();
    let range = TimeRange::new(Tick(2 * SEC), Tick(SEC));
    let id = s.add(range, TackKind::Question, "is this the right take?", "hash-a").expect("add");
    let t: &Tack = s.get(id).expect("tack");
    assert!(!t.is_stale("hash-a"));
    assert!(t.is_stale("hash-b"));
    assert!(s.follow(id, Tick(SEC)));
    assert_eq!(s.get(id).expect("tack").range.start, Tick(3 * SEC));
    assert!(!s.follow(999, Tick(1)));
    assert_eq!(s.add(TimeRange::new(Tick(0), Tick(0)), TackKind::Note, "x", "h").expect_err("range").code, "APPROVAL_TACK_RANGE");
    assert_eq!(s.add(range, TackKind::Error, &"x".repeat(1001), "h").expect_err("text").code, "APPROVAL_TACK_TEXT");
    assert!(s.remove(id) && !s.remove(id));
    assert!(s.all().is_empty());
}

#[test]
fn the_agent_session_locks_undo_fails_stale_commits_and_hands_back_findings_once() {
    let mut s = AgentSession::begin(7);
    assert!(s.is_open() && s.undo_locked());
    assert_eq!(s.checkpoint(), 7);
    assert!(s.commit_check(7, 7).is_ok());
    assert_eq!(s.commit_check(7, 8).expect_err("stale").code, "APPROVAL_STALE_REVISION");
    assert!(s.is_open(), "a stale commit leaves the session open");
    let hard = AuditFinding { rule: "legibility".into(), severity: Severity::Hard };
    let note = AuditFinding { rule: "density".into(), severity: Severity::Review };
    // Findings to hand back: once, then it closes.
    assert_eq!(s.end(&[hard.clone(), note.clone()], false), Ended::HandedBack(vec![hard.clone()]));
    assert!(s.is_open());
    assert_eq!(s.end(&[hard], false), Ended::Closed);
    assert!(!s.is_open() && !s.undo_locked());
    assert_eq!(s.commit_check(7, 7).expect_err("closed").code, "APPROVAL_SESSION_CLOSED");
    // Review-level findings alone close at once; a failure closes whatever the findings.
    let mut a = AgentSession::begin(1);
    assert_eq!(a.end(&[note], false), Ended::Closed);
    let mut b = AgentSession::begin(1);
    let warn = AuditFinding { rule: "x".into(), severity: Severity::Warning };
    assert_eq!(b.end(&[warn], true), Ended::Closed);
}

#[test]
fn the_contact_sheet_sums_exactly_and_picks_the_best_take() {
    let mut c = ContactSheet::new("scene 3");
    let t = |id: &str, cost: u64, q: u8| Take { id: id.into(), prompt: format!("prompt {id}"), cost_micro: cost, quality: q };
    assert!(c.best().is_none());
    c.add(t("a", 120_000, 70)).expect("a");
    c.add(t("b", 90_000, 85)).expect("b");
    c.add(t("c", 80_000, 85)).expect("c");
    assert_eq!(c.total_cost_micro(), 290_000);
    assert_eq!(c.best().map(|x| x.id.as_str()), Some("c"), "equal quality: the cheaper one");
    assert_eq!(c.add(t("a", 1, 1)).expect_err("duplicate").code, "APPROVAL_TAKE_DUPLICATE");
    assert_eq!(c.add(t("d", 1, 101)).expect_err("quality").code, "APPROVAL_TAKE_QUALITY");
    c.add(t("e", u64::MAX, 10)).expect("e");
    assert_eq!(c.total_cost_micro(), u64::MAX, "saturates");
}

#[test]
fn protected_keys_are_never_offered_for_writing() {
    let mut p = ProtectedKeys::new();
    p.protect("title", "position_x", Tick(SEC));
    p.protect("title", "position_x", Tick(SEC));
    assert!(p.is_protected("title", "position_x", Tick(SEC)));
    assert!(!p.is_protected("title", "position_y", Tick(SEC)));
    assert_eq!(p.writable("title", "position_x", &[Tick(0), Tick(SEC), Tick(2 * SEC)]), vec![Tick(0), Tick(2 * SEC)]);
}

/// A stand-in for the editor: it can only be handed `Approved` tokens, which only the ledger makes.
#[derive(Default)]
struct FakeTimeline {
    inserted: Vec<(String, u32, ApplyMode, Tick)>,
}

impl TimelineAdapter for FakeTimeline {
    fn insert_approved(&mut self, item: &Approved, mode: ApplyMode, range: TimeRange, protected: &ProtectedKeys) -> Result<(), ApprovalError> {
        let _ = protected.is_protected(item.artifact(), "position_x", range.start);
        self.inserted.push((item.artifact().to_string(), item.version(), mode, range.start));
        Ok(())
    }
    fn compare_versions(&self, _a: &Approved, _b: &Approved) -> Result<(), ApprovalError> {
        Ok(())
    }
    fn find_references(&self, artifact: &str) -> Vec<TimeRange> {
        self.inserted.iter().filter(|i| i.0 == artifact).map(|i| TimeRange::new(i.3, Tick(SEC))).collect()
    }
}

#[test]
fn the_timeline_gate_takes_approved_tokens_only() {
    let mut l = ApprovalLedger::new();
    l.register("clip.a", 1, H1).expect("register");
    let mut tl = FakeTimeline::default();
    let p = ProtectedKeys::new();
    let range = TimeRange::new(Tick(SEC), Tick(2 * SEC));
    // An unapproved version yields no token, so there is nothing to hand to the timeline.
    assert!(l.approved("clip.a", 1).is_none());
    approved_one_for(&mut l);
    let tok = l.approved("clip.a", 1).expect("token");
    for mode in [ApplyMode::Replace, ApplyMode::Append, ApplyMode::Mix, ApplyMode::NewLayer, ApplyMode::NestedGroup] {
        tl.insert_approved(&tok, mode, range, &p).expect("insert");
    }
    assert_eq!(tl.inserted.len(), 5);
    assert_eq!(tl.find_references("clip.a").len(), 5);
    assert!(tl.compare_versions(&tok, &tok).is_ok());
}

fn approved_one_for(l: &mut ApprovalLedger) {
    go(l, "clip.a", 1, ApprovalStatus::PendingReview, agent()).expect("pending");
    go(l, "clip.a", 1, ApprovalStatus::Approved, user()).expect("approve");
}

#[test]
fn a_plan_revision_mismatch_is_plan_revision_conflict() {
    let err = cfa4_approval::plan::check_revision(3, 4).unwrap_err();
    assert_eq!(err.code, cfa4_approval::PLAN_REVISION_CONFLICT);
    assert!(cfa4_approval::plan::check_revision(4, 4).is_ok());
}

#[test]
fn plan_tokens_are_deterministic_and_nested_plan_steps_are_refused() {
    assert_eq!(cfa4_approval::plan::token_for(1), "e1-1");
    assert!(cfa4_approval::plan::valid_token("e1-1"));
    assert!(!cfa4_approval::plan::valid_token(""));
    let nested = [cfa4_approval::PlanStep { id: "plan.commit".into(), params: serde_json::json!({}) }];
    let err = cfa4_approval::plan::check_steps(&nested).unwrap_err();
    assert_eq!(err.code, "PLAN_NESTED");
}
