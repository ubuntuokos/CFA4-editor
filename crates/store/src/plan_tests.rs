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

fn revise_ctx(n: u32, based_on: &str) -> crate::plan_annotations::ReviseContext {
    crate::plan_annotations::ReviseContext {
        version_id: uuid(n * 10 + 2),
        session_ref_id: uuid(n * 10 + 3),
        based_on_version_id: based_on.into(),
        agent_kind: "claude-code".into(),
        agent_id: "agent-1".into(),
        session_id: format!("sess-{n}"),
        task_id: "t-1".into(),
        change_summary: "tightened the goal".into(),
    }
}

fn note(n: u32, version: &str, section: &str, start: usize, end: usize) -> crate::plan_annotations::NewAnnotation {
    crate::plan_annotations::NewAnnotation {
        annotation_id: uuid(7000 + n),
        version_id: version.into(),
        section_key: section.into(),
        kind: "comment".into(),
        start,
        end,
        body: "why this?".into(),
        author_ref: "user".into(),
    }
}

/// PLR-T04..T07: a revision is made on the latest version only, with a summary, inherits no state, carries the
/// open annotations where the text is found exactly, and keeps everything append-only and audited.
#[tokio::test]
async fn revise_carries_annotations_and_refuses_a_stale_base() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&ctx(1), &plan(TEXT)).await.expect("submit");
    plans.annotation_add(&note(1, &v1.version_id, "goal", 0, 4)).await.expect("annotate goal");
    plans.annotation_add(&note(2, &v1.version_id, "steps", 0, 5)).await.expect("annotate steps");
    // a summary is mandatory, and an unknown base is refused
    let mut empty = revise_ctx(2, &v1.version_id);
    empty.change_summary = "  ".into();
    let e = plans.revise(&empty, &plan(TEXT)).await.expect_err("no summary");
    assert!(e.to_string().contains("REVISE_SUMMARY_REQUIRED"), "{e}");
    // the goal text stays, the steps text is rewritten
    let next = "# My plan\n\n## Goal\n\nship\n\n## Steps\n\n- [ ] uno\n- [x] dos\n";
    let r = plans.revise(&revise_ctx(2, &v1.version_id), &plan(next)).await.expect("revise");
    assert_eq!((r.submitted.version_no, r.submitted.state.as_str()), (2, "in_review"));
    assert_eq!((r.carried, r.needs_reanchor, r.orphaned), (1, 0, 1));
    // the old version is a stale base now
    let e = plans.revise(&revise_ctx(3, &v1.version_id), &plan(next)).await.expect_err("stale");
    assert!(e.to_string().contains("REVISE_STALE_BASE"), "{e}");
    let versions = plans.versions(&v1.plan_id).await.expect("versions");
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1].based_on_version_id.as_deref(), Some(v1.version_id.as_str()));
    // the annotations in version 2: one carried, one orphaned; the old text stays in version 1
    let shown = plans.annotations(&r.submitted.version_id).await.expect("list v2");
    let status = |id: &str| shown.iter().find(|a| a.annotation_id == id).map(|a| a.place.status.clone());
    assert_eq!(status(&uuid(7001)).as_deref(), Some("carried"));
    assert_eq!(status(&uuid(7002)).as_deref(), Some("orphaned"));
    assert_eq!(plans.annotations(&v1.version_id).await.expect("list v1").len(), 2);
    // the difference between the two versions
    let d = plans.diff(&v1.version_id, &r.submitted.version_id).await.expect("diff");
    assert!(serde_json::to_string(&d).expect("json").contains("steps"));
    assert_eq!(plans.verify_audit_chain().await.expect("chain"), 1 + 2 + 1 + 2);
}

/// Editing makes a new revision, an agent may only answer, a user resolves, and a delete is a tombstone.
#[tokio::test]
async fn annotation_edit_events_and_tombstone() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&ctx(1), &plan(TEXT)).await.expect("submit");
    let n = note(1, &v1.version_id, "goal", 0, 4);
    plans.annotation_add(&n).await.expect("add");
    assert_eq!(plans.annotation_edit(&n.annotation_id, "better words", "user").await.expect("edit"), 2);
    let id = n.annotation_id.as_str();
    // an agent may not resolve, a user may not answer in the agent's name
    for (event, kind) in [("resolved", "agent"), ("deleted", "agent"), ("addressed", "user")] {
        let e = plans.annotation_event(id, event, "none", None, kind, "x").await.expect_err("refused");
        assert!(e.to_string().contains("ANNOTATION_EVENT_NOT_ALLOWED"), "{e}");
    }
    let e = plans.annotation_event(id, "addressed", "none", None, "agent", "a").await.expect_err("response needed");
    assert!(e.to_string().contains("ANNOTATION_RESPONSE_REQUIRED"), "{e}");
    plans.annotation_event(id, "addressed", "none", Some("done, see section 2"), "agent", "agent-1").await.expect("answer");
    plans.annotation_event(id, "resolved", "accepted", None, "user", "user").await.expect("resolve");
    let row = plans.annotations(&v1.version_id).await.expect("list").remove(0);
    assert_eq!((row.state.as_str(), row.resolution.as_str(), row.revisions), ("resolved", "accepted", 2));
    assert_eq!(row.agent_response.as_deref(), Some("done, see section 2"));
    plans.annotation_event(id, "deleted", "none", None, "user", "user").await.expect("delete");
    assert!(plans.annotations(&v1.version_id).await.expect("list").is_empty());
    let e = plans.annotation_event(id, "opened", "none", None, "user", "user").await.expect_err("after tombstone");
    assert!(e.to_string().contains("ANNOTATION_DELETED"), "{e}");
    // the history keeps everything, and the comment text is not in the audit chain
    let h = plans.annotation_history(id).await.expect("history");
    assert_eq!((h["revisions"].as_array().map(Vec::len), h["events"].as_array().map(Vec::len)), (Some(2), Some(4)));
    assert_eq!(count(&store, "SELECT count(*) FROM plan.audit_event WHERE payload::text LIKE '%better words%'").await, 0);
    assert!(plans.verify_audit_chain().await.is_ok());
}

/// A bad anchor, an unknown section and a bad type are refused before anything is written.
#[tokio::test]
async fn bad_annotations_are_refused() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&ctx(1), &plan(TEXT)).await.expect("submit");
    let mut cases = vec![note(1, &v1.version_id, "goal", 2, 2), note(2, &v1.version_id, "goal", 0, 9999), note(3, &v1.version_id, "nope", 0, 1)];
    let mut kind = note(4, &v1.version_id, "goal", 0, 4);
    kind.kind = "approval".into();
    cases.push(kind);
    let mut huge = note(5, &v1.version_id, "goal", 0, 4);
    huge.body = "x".repeat(16_385);
    cases.push(huge);
    for (i, c) in cases.iter().enumerate() {
        assert!(plans.annotation_add(c).await.is_err(), "case {i} was accepted");
    }
    assert_eq!(count(&store, "SELECT count(*) FROM plan.annotation").await, 0);
}

/// PLR-T07, fourth outcome: a note whose text was rewritten is placed again by the user, only on a later
/// version of the same plan, and the old placement stays in the history.
#[tokio::test]
async fn a_user_can_place_an_orphaned_annotation_again() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let v1 = plans.submit(&ctx(1), &plan(TEXT)).await.expect("submit");
    plans.annotation_add(&note(2, &v1.version_id, "steps", 0, 5)).await.expect("annotate");
    let next = "# My plan\n\n## Goal\n\nship\n\n## Steps\n\n- [ ] uno\n- [x] dos\n";
    let v2 = plans.revise(&revise_ctx(2, &v1.version_id), &plan(next)).await.expect("revise").submitted;
    let id = uuid(7002);
    // not onto the version it was made in, and not onto a section that is not there
    let e = plans.annotation_reanchor(&id, &v1.version_id, "steps", 0, 3, "user").await.expect_err("same version");
    assert!(e.to_string().contains("ANNOTATION_BAD_TARGET"), "{e}");
    let e = plans.annotation_reanchor(&id, &v2.version_id, "nope", 0, 3, "user").await.expect_err("no section");
    assert!(e.to_string().contains("ANNOTATION_SECTION_NOT_FOUND"), "{e}");
    let e = plans.annotation_reanchor(&id, &v2.version_id, "steps", 5, 5, "user").await.expect_err("empty");
    assert!(e.to_string().contains("ANNOTATION_BAD_ANCHOR"), "{e}");
    plans.annotation_reanchor(&id, &v2.version_id, "steps", 4, 7, "user").await.expect("place");
    let shown = plans.annotations(&v2.version_id).await.expect("list");
    let place = &shown.iter().find(|a| a.annotation_id == id).expect("listed").place;
    assert_eq!((place.status.as_str(), place.start, place.end), ("reanchored_by_user", Some(4), Some(7)));
    let h = plans.annotation_history(&id).await.expect("history");
    let outcomes: Vec<_> = h["links"].as_array().expect("links").iter().filter_map(|l| l["outcome"].as_str()).collect();
    assert_eq!(outcomes, ["orphaned", "reanchored_by_user"]);
    assert!(plans.verify_audit_chain().await.is_ok());
}
