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

/// A harmless assignment on one column of the table, so the statement parses and only the right can stop it.
fn col(table: &str) -> &'static str {
    match table {
        "annotation" => "author_ref = author_ref",
        "annotation_revision" => "body = body",
        "annotation_event" => "actor_ref = actor_ref",
        _ => "section_key = section_key",
    }
}

const ANNOTATION_TABLES: [&str; 4] = ["annotation", "annotation_revision", "annotation_event", "annotation_link"];

/// PLR-F2 WP4: annotations are append-only twice over. The trigger refuses `UPDATE`, `DELETE` and
/// `TRUNCATE` even for the table owner, and the app role has no such right at all (Q-F2-5: the check
/// runs as a role that is not a superuser, and it must be refused by the privilege, not by the trigger).
#[tokio::test]
async fn annotations_are_append_only_by_trigger_and_by_privilege() {
    let Some((_db, store)) = setup().await else { return };
    let done = store.plan().submit(&ctx(1), &plan(TEXT)).await.expect("submit");
    let client = store.client().await.expect("client");
    let ann = uuid(501);
    let ids = (done.plan_id.as_str(), done.version_id.as_str());
    // 1. the app role can add rows to all four tables
    client.batch_execute("SET ROLE cfa4_app_plan").await.expect("app role");
    let insert = format!(
        "INSERT INTO plan.annotation (id, plan_id, version_id, section_key, type, anchor_exact, text_hash, start_offset, end_offset, author_ref) \
         VALUES ('{ann}', '{}', '{}', 'goal', 'comment', 'ship', repeat('a', 64), 0, 4, 'user'); \
         INSERT INTO plan.annotation_revision (annotation_id, rev_no, body, editor_ref) VALUES ('{ann}', 1, 'why?', 'user'); \
         INSERT INTO plan.annotation_event (annotation_id, seq, event, actor_kind, actor_ref, audit_seq) VALUES ('{ann}', 1, 'opened', 'user', 'user', 1); \
         INSERT INTO plan.annotation_link (annotation_id, to_version_id, seq, outcome, section_key, start_offset, end_offset, audit_seq) \
         VALUES ('{ann}', '{}', 1, 'carried', 'goal', 0, 4, 1);",
        ids.0, ids.1, ids.1
    );
    client.batch_execute(&insert).await.expect("the app role may insert");
    // 2. but never change or remove them: refused by the privilege
    for table in ANNOTATION_TABLES {
        for sql in [
            format!("UPDATE plan.{table} SET at_placeholder = 1").replace("at_placeholder = 1", col(table)),
            format!("DELETE FROM plan.{table}"),
            format!("TRUNCATE plan.{table}"),
        ] {
            let err = client.batch_execute(&sql).await.expect_err(&sql);
            assert!(err.to_string().contains("db error"), "{sql}: {err}");
            let detail = format!("{:?}", err.as_db_error().map(|e| e.message().to_owned()));
            assert!(detail.contains("permission denied"), "{sql} must fail on the privilege: {detail}");
        }
    }
    // 3. the owner is stopped by the trigger
    client.batch_execute("RESET ROLE; SET ROLE cfa4_owner_plan").await.expect("owner role");
    for table in ANNOTATION_TABLES {
        for sql in [
            format!("UPDATE plan.{table} SET at_placeholder = 1").replace("at_placeholder = 1", col(table)),
            format!("DELETE FROM plan.{table}"),
            format!("TRUNCATE plan.{table} CASCADE"),
        ] {
            let err = client.batch_execute(&sql).await.expect_err(&sql);
            let detail = format!("{:?}", err.as_db_error().map(|e| e.message().to_owned()));
            assert!(detail.contains("append-only"), "{sql} must fail on the trigger: {detail}");
        }
    }
    // 4. the checks of the schema
    client.batch_execute("RESET ROLE").await.expect("reset");
    for (n, bad) in [
        // a carried link needs its new place
        format!("INSERT INTO plan.annotation_link (annotation_id, to_version_id, seq, outcome, audit_seq) VALUES ('{ann}', '{}', 2, 'carried', 1)", ids.1),
        // an orphaned link has none
        format!(
            "INSERT INTO plan.annotation_link (annotation_id, to_version_id, seq, outcome, section_key, start_offset, end_offset, audit_seq) VALUES ('{ann}', '{}', 3, 'orphaned', 'goal', 0, 4, 1)",
            ids.1
        ),
        // unknown event and unknown type
        format!(
            "INSERT INTO plan.annotation_event (annotation_id, seq, event, actor_kind, actor_ref, audit_seq) VALUES ('{ann}', 2, 'edited', 'user', 'user', 1)"
        ),
        format!(
            "INSERT INTO plan.annotation (id, plan_id, version_id, section_key, type, anchor_exact, text_hash, start_offset, end_offset, author_ref) VALUES ('{}', '{}', '{}', 'goal', 'shout', 'x', repeat('a', 64), 0, 1, 'user')",
            uuid(502),
            ids.0,
            ids.1
        ),
        // an empty selection
        format!(
            "INSERT INTO plan.annotation (id, plan_id, version_id, section_key, type, anchor_exact, text_hash, start_offset, end_offset, author_ref) VALUES ('{}', '{}', '{}', 'goal', 'comment', 'x', repeat('a', 64), 3, 3, 'user')",
            uuid(503),
            ids.0,
            ids.1
        ),
        // a second revision with the same number
        format!("INSERT INTO plan.annotation_revision (annotation_id, rev_no, body, editor_ref) VALUES ('{ann}', 1, 'again', 'user')"),
    ]
    .iter()
    .enumerate()
    {
        // the message names the case by number: the statements carry ids
        assert!(client.batch_execute(bad).await.is_err(), "schema check number {n} did not refuse the row");
    }
    assert_eq!(count(&store, "SELECT count(*) FROM plan.annotation").await, 1);
    // 5. the schema now holds the six F1 tables, the four annotation tables and the six F3 tables
    drop(client);
    assert_eq!(count(&store, "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'plan'").await, 16);
}
