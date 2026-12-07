use std::collections::BTreeMap;

use cfa4_plan_review::{PlanSubmission, ValidatedPlan, validate_submission};

use super::*;
use crate::testdb::{count, setup};

fn uuid(n: u32) -> String {
    format!("0190b000-0000-7000-8000-{n:012x}")
}

fn plan(content: &str) -> ValidatedPlan {
    validate_submission(&PlanSubmission { content: content.into(), fields: BTreeMap::new() }).expect("valid")
}

fn ctx(n: u32) -> SubmitContext {
    SubmitContext {
        plan_id: uuid(n * 10 + 1),
        version_id: uuid(n * 10 + 2),
        session_ref_id: uuid(n * 10 + 3),
        project_ref: "cfa4".into(),
        plan_kind: "dev".into(),
        agent_kind: "claude-code".into(),
        agent_id: "agent-1".into(),
        session_id: format!("sess-{n}"),
        task_id: "t-1".into(),
    }
}

const TEXT: &str = "# My plan\n\n## Goal\n\nship\n\n## Steps\n\n- [ ] one\n- [x] two\n";

#[tokio::test]
async fn a_submitted_plan_is_stored_listed_and_audited() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let p = plan(TEXT);
    let done = plans.submit(&ctx(1), &p).await.expect("submit");
    assert_eq!((done.version_no, done.state.as_str(), done.audit_seq), (1, "in_review", 1));
    let listed = plans.list(Some("cfa4")).await.expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].title.as_str(), listed[0].state.as_str()), ("My plan", "in_review"));
    assert!(plans.list(Some("other")).await.expect("list").is_empty());
    let v = plans.get(&done.version_id).await.expect("get").expect("row");
    assert_eq!(v.content, p.content);
    assert_eq!(v.content_sha256, p.content_sha256);
    assert_eq!(v.meta["goal"], "ship");
    assert_eq!(v.meta["risks"], "Not Provided");
    let sections = plans.sections(&done.version_id).await.expect("sections");
    let keys: Vec<_> = sections.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["my-plan", "goal", "steps"]);
    assert_eq!(sections[2].block_count, 2);
    assert_eq!(plans.get(&uuid(999)).await.expect("get"), None);
    assert_eq!(plans.verify_audit_chain().await.expect("chain"), 1);
    // a second plan extends the chain
    plans.submit(&ctx(2), &plan("# Other\n")).await.expect("second");
    assert_eq!(plans.verify_audit_chain().await.expect("chain"), 2);
    assert_eq!(count(&store, "SELECT count(*) FROM plan.version_state_event").await, 4);
}

#[tokio::test]
async fn rows_are_append_only_and_a_tampered_chain_is_found() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    plans.submit(&ctx(1), &plan(TEXT)).await.expect("submit");
    let client = store.client().await.expect("client");
    for sql in [
        "UPDATE plan.plan_version SET title = 'x'",
        "DELETE FROM plan.plan_version",
        "UPDATE plan.plan_section SET title = 'x'",
        "DELETE FROM plan.plan_section",
        "UPDATE plan.audit_event SET kind = 'x'",
        "DELETE FROM plan.audit_event",
        "UPDATE plan.version_state_event SET reason = 'x'",
        "DELETE FROM plan.version_state_event",
        "UPDATE plan.plan SET title = 'x'",
        "TRUNCATE plan.plan_version CASCADE",
        "UPDATE plan.agent_session_ref SET agent_id = 'x'",
        "DELETE FROM plan.agent_session_ref",
    ] {
        let err = client.batch_execute(sql).await.expect_err(sql);
        assert!(err.to_string().contains("db error"), "{sql}: {err}");
    }
    client.batch_execute("UPDATE plan.agent_session_ref SET last_seen_at = now()").await.expect("sightings stay updatable");
    assert_eq!(plans.verify_audit_chain().await.expect("chain"), 1);
    // tampering below the trigger (as the table owner would do it) is found by the chain
    client.batch_execute("ALTER TABLE plan.audit_event DISABLE TRIGGER audit_event_append_only").await.expect("disable");
    client.batch_execute("UPDATE plan.audit_event SET payload = '{\"x\":1}'::jsonb").await.expect("tamper");
    let err = plans.verify_audit_chain().await.expect_err("broken");
    assert!(err.to_string().contains("audit chain broken"), "{err}");
}

#[tokio::test]
async fn hostile_input_is_refused_before_sql() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let p = plan(TEXT);
    let mut bad = ctx(1);
    bad.plan_id = "nope".into();
    assert!(plans.submit(&bad, &p).await.is_err());
    let mut bad = ctx(1);
    bad.plan_kind = "weird".into();
    assert!(plans.submit(&bad, &p).await.is_err());
    let mut bad = ctx(1);
    bad.agent_id = String::new();
    assert!(plans.submit(&bad, &p).await.is_err());
    // nothing half-written
    assert_eq!(count(&store, "SELECT count(*) FROM plan.plan").await, 0);
    assert_eq!(count(&store, "SELECT count(*) FROM plan.audit_event").await, 0);
}
