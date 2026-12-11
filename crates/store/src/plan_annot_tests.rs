use std::collections::BTreeMap;

use cfa4_plan_review::{Outcome, PlanSubmission, ValidatedPlan, validate_submission};

use crate::plan::SubmitContext;
use crate::plan_annot::{AnnotateContext, EventContext, ReviseContext};
use crate::testdb::{count, setup};

fn uuid(n: u32) -> String {
    format!("0190b100-0000-7000-8000-{n:012x}")
}

fn plan(content: &str) -> ValidatedPlan {
    validate_submission(&PlanSubmission { content: content.into(), fields: BTreeMap::new() }).expect("valid")
}

fn submit_ctx() -> SubmitContext {
    SubmitContext {
        plan_id: uuid(1),
        version_id: uuid(2),
        session_ref_id: uuid(3),
        project_ref: "cfa4".into(),
        plan_kind: "dev".into(),
        agent_kind: "claude-code".into(),
        agent_id: "agent-1".into(),
        session_id: "sess-1".into(),
        task_id: "t-1".into(),
    }
}

fn revise_ctx(n: u32, based_on: &str) -> ReviseContext {
    ReviseContext {
        plan_id: uuid(1),
        new_version_id: uuid(100 + n),
        session_ref_id: uuid(200 + n),
        based_on_version_id: based_on.into(),
        agent_kind: "claude-code".into(),
        agent_id: "agent-1".into(),
        session_id: "sess-1".into(),
        task_id: "t-1".into(),
        change_summary: "tightened the goal".into(),
    }
}

fn annotate_ctx(n: u32, version: &str, start: usize, end: usize) -> AnnotateContext {
    AnnotateContext {
        annotation_id: uuid(300 + n),
        version_id: version.into(),
        section_key: "goal".into(),
        kind: "comment".into(),
        start,
        end,
        author_ref: "istvan".into(),
        body: "personal note about this".into(),
    }
}

const V1: &str = "# Plan\n\n## Goal\n\nThe engine must not crash on bad input. Other words follow here.\n\n## Steps\n\n- one\n";

fn code(e: &crate::StoreError) -> String {
    e.to_string()
}

#[tokio::test]
async fn annotation_lifecycle_is_append_only_and_audited_without_text() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&submit_ctx(), &plan(V1)).await.expect("submit");
    let text = "The engine must not crash on bad input. Other words follow here.";
    let at = text.find("must not crash").expect("pos");
    let a = plans.annotate(&annotate_ctx(1, &v1.version_id, at, at + 14)).await.expect("annotate");
    assert_eq!(a.anchor.exact, "must not crash");
    // empty and out-of-range selections are refused before anything is written
    for (s, e, c) in [(3, 3, "ANCHOR_EMPTY"), (0, 9999, "ANCHOR_OUT_OF_RANGE")] {
        let err = plans.annotate(&annotate_ctx(2, &v1.version_id, s, e)).await.expect_err("refused");
        assert!(code(&err).contains(c), "{err}");
    }
    assert_eq!(count(&store, "SELECT count(*) FROM plan.annotation").await, 1);
    // edit = new revision, the first text stays
    assert_eq!(plans.edit_annotation(&uuid(301), "second text", "istvan").await.expect("edit"), 2);
    assert_eq!(count(&store, "SELECT count(*) FROM plan.annotation_revision").await, 2);
    // an agent answers; only a user may resolve or delete
    let ev = |event: &str, kind: &str, resp: Option<&str>| EventContext {
        annotation_id: uuid(301),
        event: event.into(),
        resolution: "accepted".into(),
        agent_response: resp.map(str::to_owned),
        actor_kind: kind.into(),
        actor_ref: "agent-1".into(),
    };
    plans.annotation_event(&ev("addressed", "agent", Some("done, see v2"))).await.expect("addressed");
    let err = plans.annotation_event(&ev("resolved", "agent", None)).await.expect_err("agent cannot resolve");
    assert!(code(&err).contains("ANNOTATION_USER_ONLY"), "{err}");
    let rows = plans.annotations(&v1.version_id, false).await.expect("list");
    assert_eq!((rows[0].state.as_str(), rows[0].body.as_str(), rows[0].revisions), ("addressed", "second text", 2));
    assert_eq!(rows[0].agent_response.as_deref(), Some("done, see v2"));
    // tombstone: gone from the list, text still stored, nothing after it
    plans.annotation_event(&ev("deleted", "user", None)).await.expect("deleted");
    assert!(plans.annotations(&v1.version_id, false).await.expect("list").is_empty());
    assert_eq!(plans.annotations(&v1.version_id, true).await.expect("list").len(), 1);
    assert_eq!(count(&store, "SELECT count(*) FROM plan.annotation_revision").await, 2);
    assert!(plans.edit_annotation(&uuid(301), "x", "istvan").await.is_err());
    assert!(plans.annotation_event(&ev("resolved", "user", None)).await.is_err());
    // the chain verifies, and no audit payload holds the note text
    plans.verify_audit_chain().await.expect("chain");
    assert_eq!(count(&store, "SELECT count(*) FROM plan.audit_event WHERE payload::text LIKE '%personal note%' OR payload::text LIKE '%second text%' OR payload::text LIKE '%see v2%'").await, 0);
}

#[tokio::test]
async fn revise_needs_the_latest_base_and_carries_annotations() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&submit_ctx(), &plan(V1)).await.expect("submit");
    let text = "The engine must not crash on bad input. Other words follow here.";
    let at = text.find("must not crash").expect("pos");
    plans.annotate(&annotate_ctx(1, &v1.version_id, at, at + 14)).await.expect("a1");
    let at2 = text.find("Other words").expect("pos");
    plans.annotate(&annotate_ctx(2, &v1.version_id, at2, at2 + 5)).await.expect("a2");

    // v2: a new first paragraph; the first note moves unchanged, the second text is gone
    let v2_text = "# Plan\n\n## Goal\n\nNew intro.\n\nThe engine must not crash on bad input. Different ending now.\n\n## Steps\n\n- one\n";
    let mut bad = revise_ctx(1, &v1.version_id);
    bad.change_summary = "  ".into();
    assert!(code(&plans.revise(&bad, &plan(v2_text)).await.expect_err("summary")).contains("CHANGE_SUMMARY_REQUIRED"));
    let r2 = plans.revise(&revise_ctx(1, &v1.version_id), &plan(v2_text)).await.expect("revise");
    assert_eq!((r2.version_no, r2.state.as_str()), (2, "in_review"));
    let outcome_of = |r: &crate::plan_annot::Revised, id: &str| r.reanchored.iter().find(|(i, _)| i == id).map(|(_, o)| *o);
    assert_eq!(outcome_of(&r2, &uuid(301)), Some(Outcome::NeedsReanchor)); // text kept, suffix context changed
    assert_eq!(outcome_of(&r2, &uuid(302)), Some(Outcome::Orphaned)); // "Other" is gone from v2
    // stale base is refused and leaves nothing behind
    let before = count(&store, "SELECT count(*) FROM plan.plan_version").await;
    let err = plans.revise(&revise_ctx(2, &v1.version_id), &plan(v2_text)).await.expect_err("stale");
    assert!(code(&err).contains("REVISE_STALE_BASE"), "{err}");
    assert_eq!(count(&store, "SELECT count(*) FROM plan.plan_version").await, before);
    // v1 is untouched and the new version inherited no state
    let old = plans.get(&v1.version_id).await.expect("get").expect("row");
    assert_eq!(old.content, V1);
    assert_eq!(count(&store, "SELECT count(*) FROM plan.version_state_event WHERE to_state IN ('approved','execution_ready')").await, 0);
    // the annotations seen from v2 carry their link outcome
    let rows = plans.annotations(&r2.version_id, false).await.expect("list");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.outcome != "original"));
    // the user confirms the first candidate of the first note
    let first = rows.iter().find(|r| r.annotation_id == uuid(301)).expect("row");
    let cand = first.candidates.as_array().and_then(|c| c.first()).expect("candidate");
    let key = cand["section_key"].as_str().expect("key").to_owned();
    let (s, e) = (cand["start"].as_u64().expect("s") as usize, cand["end"].as_u64().expect("e") as usize);
    plans.reanchor_by_user(&uuid(301), &r2.version_id, &key, s, e, "istvan").await.expect("reanchor");
    let rows = plans.annotations(&r2.version_id, false).await.expect("list");
    let first = rows.iter().find(|r| r.annotation_id == uuid(301)).expect("row");
    assert_eq!(first.outcome, "reanchored_by_user");
    // a text that is not the original selection is refused
    let err = plans.reanchor_by_user(&uuid(302), &r2.version_id, "goal", 0, 5, "istvan").await.expect_err("mismatch");
    assert!(code(&err).contains("REANCHOR_TEXT_MISMATCH") || code(&err).contains("REANCHOR_NOT_PENDING"), "{err}");
    plans.verify_audit_chain().await.expect("chain");
}

#[tokio::test]
async fn an_unchanged_note_is_carried_automatically() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&submit_ctx(), &plan(V1)).await.expect("submit");
    plans.annotate(&annotate_ctx(1, &v1.version_id, 0, 3)).await.expect("a");
    let v2 = V1.replace("- one", "- one\n- two");
    let r2 = plans.revise(&revise_ctx(1, &v1.version_id), &plan(&v2)).await.expect("revise");
    assert_eq!(r2.reanchored, vec![(uuid(301), Outcome::Carried)]);
    // and again in v3: the carried place is followed
    let v3 = v2.replace("# Plan", "# Plan\n\nPreface.");
    let r3 = plans.revise(&revise_ctx(2, &r2.version_id), &plan(&v3)).await.expect("revise 3");
    assert_eq!(r3.reanchored, vec![(uuid(301), Outcome::Carried)]);
    let diff = plans.diff(&v1.version_id, &r3.version_id).await.expect("diff");
    assert!(diff.content_changed);
    let versions = plans.versions(&uuid(1)).await.expect("versions");
    assert_eq!(versions.iter().map(|v| v.version_no).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(versions[1].based_on_version_id.as_deref(), Some(v1.version_id.as_str()));
}

#[tokio::test]
async fn annotation_tables_refuse_change() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&submit_ctx(), &plan(V1)).await.expect("submit");
    plans.annotate(&annotate_ctx(1, &v1.version_id, 0, 3)).await.expect("a");
    plans.revise(&revise_ctx(1, &v1.version_id), &plan(&V1.replace("- one", "- one\n- two"))).await.expect("revise");
    let client = store.client().await.expect("client");
    for sql in [
        "UPDATE plan.annotation SET kind = 'risk'",
        "DELETE FROM plan.annotation",
        "UPDATE plan.annotation_revision SET body = 'x'",
        "DELETE FROM plan.annotation_revision",
        "UPDATE plan.annotation_event SET event = 'resolved'",
        "DELETE FROM plan.annotation_event",
        "UPDATE plan.annotation_link SET outcome = 'orphaned'",
        "DELETE FROM plan.annotation_link",
        "TRUNCATE plan.annotation_link",
        "TRUNCATE plan.annotation CASCADE",
    ] {
        let err = client.batch_execute(sql).await.expect_err(sql);
        assert!(err.to_string().contains("db error"), "{sql}: {err}");
    }
}

/// The privilege narrowing (not only the triggers) holds for the application role, a non-superuser
/// role that does not own the tables (F2 plan Q-F2-5; the F1 gate did not run this).
#[tokio::test]
async fn the_application_role_can_only_insert_and_select() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&submit_ctx(), &plan(V1)).await.expect("submit");
    plans.annotate(&annotate_ctx(1, &v1.version_id, 0, 3)).await.expect("a");
    let mut client = store.client().await.expect("client");
    let is_super: bool = client.query_one("SELECT rolsuper FROM pg_roles WHERE rolname = current_user", &[]).await.expect("q").get(0);
    assert!(!is_super, "the test login must not be a superuser");
    let tx = client.transaction().await.expect("tx");
    tx.batch_execute("SET LOCAL ROLE cfa4_app_plan").await.expect("the login is a member of the application role");
    let denied = |sql: &'static str| {
        let tx = &tx;
        async move {
            tx.batch_execute("SAVEPOINT s").await.expect("sp");
            let err = tx.batch_execute(sql).await.expect_err(sql);
            tx.batch_execute("ROLLBACK TO s").await.expect("rollback");
            err.to_string() + &format!("{:?}", err.as_db_error().map(|d| d.message().to_owned()))
        }
    };
    for t in ["annotation", "annotation_revision", "annotation_event", "annotation_link", "plan_version", "audit_event"] {
        let update = match t {
            "annotation" => "UPDATE plan.annotation SET kind = 'risk'",
            "annotation_revision" => "UPDATE plan.annotation_revision SET body = 'x'",
            "annotation_event" => "UPDATE plan.annotation_event SET event = 'resolved'",
            "annotation_link" => "UPDATE plan.annotation_link SET outcome = 'orphaned'",
            "plan_version" => "UPDATE plan.plan_version SET title = 'x'",
            _ => "UPDATE plan.audit_event SET kind = 'x'",
        };
        let msg = denied(update).await;
        assert!(msg.contains("permission denied"), "{t}: the privilege, not only a trigger, must refuse: {msg}");
    }
    assert!(denied("DELETE FROM plan.annotation").await.contains("permission denied"));
    assert!(denied("TRUNCATE plan.annotation_event").await.contains("permission denied"));
    // reading and inserting work
    let n: i64 = tx.query_one("SELECT count(*) FROM plan.annotation", &[]).await.expect("select").get(0);
    assert_eq!(n, 1);
    tx.rollback().await.expect("rollback");
}
