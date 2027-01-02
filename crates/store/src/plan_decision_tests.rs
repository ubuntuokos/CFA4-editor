use std::collections::BTreeMap;

use cfa4_plan_review::{PlanSubmission, validate_submission};

use super::*;
use crate::Store;
use crate::testdb::{count, setup};

fn uuid(n: u32) -> String {
    format!("0190b000-0000-7000-8000-{n:012x}")
}

fn human() -> Human {
    Human { name: "tester".into(), uid: 1000, gui_session_id: uuid(900) }
}

async fn submit(store: &Store, n: u32, text: &str) -> String {
    let plan = validate_submission(&PlanSubmission { content: text.into(), fields: BTreeMap::new() }).expect("valid");
    let ctx = crate::plan::SubmitContext {
        plan_id: uuid(n * 10 + 1),
        version_id: uuid(n * 10 + 2),
        session_ref_id: uuid(n * 10 + 3),
        project_ref: "cfa4".into(),
        plan_kind: "dev".into(),
        agent_kind: "claude-code".into(),
        agent_id: "agent-1".into(),
        session_id: format!("sess-{n}"),
        task_id: "t-1".into(),
    };
    store.plan().submit(&ctx, &plan).await.expect("submit").version_id
}

const TEXT: &str = "# My plan\n\n## Goal\n\nship\n\n## Scope\n\ncrates/store\n";

/// A challenge issued for `kind` on `vid`: its proof.
async fn issue(store: &Store, vid: &str, kind: ChallengeKind) -> Proof {
    let token = new_token().expect("token");
    let challenge_id = uuid_v7().expect("id");
    let req = BeginRequest { challenge_id: challenge_id.clone(), version_id: vid.into(), kind, token: token.clone(), human: human() };
    store.plan().begin(&req).await.expect("begin");
    Proof { challenge_id, token }
}

async fn decide(store: &Store, vid: &str, kind: ChallengeKind, proof: Proof, comment: &str) -> Result<Decided, PlanError> {
    let req = DecideRequest { decision_id: uuid_v7().expect("id"), version_id: vid.into(), kind, proof, comment: comment.into(), human: human() };
    store.plan().decide(&req).await
}

async fn approve(store: &Store, vid: &str) -> Decided {
    let p = issue(store, vid, ChallengeKind::Approve).await;
    decide(store, vid, ChallengeKind::Approve, p, "").await.expect("approve")
}

async fn authorize(store: &Store, vid: &str) -> Decided {
    let proof = issue(store, vid, ChallengeKind::Authorize).await;
    let req = AuthorizeRequest {
        auth_id: uuid_v7().expect("id"),
        version_id: vid.into(),
        proof,
        allowed_scope: vec!["crates/store".into()],
        expires_at_ms: None,
        comment: String::new(),
        human: human(),
    };
    store.plan().authorize(&req).await.expect("authorize")
}

async fn state(store: &Store, vid: &str) -> String {
    store.plan().get(vid).await.expect("get").expect("row").state
}

fn code<T: std::fmt::Debug>(r: Result<T, PlanError>) -> &'static str {
    r.expect_err("must be refused").code
}

/// A second version of the plan, as a revision would add it (the revision API is not part of F3).
async fn add_version(store: &Store, plan_version: &str, n: u32) -> String {
    let client = store.client().await.expect("client");
    let id = uuid(n);
    client
        .execute(
            "INSERT INTO plan.plan_version (id, plan_id, version_no, title, content, content_sha256, scope_sha256, meta, author_kind) \
             SELECT $1::text::uuid, plan_id, version_no + 1, title, content || 'x', repeat('b', 64), scope_sha256, meta, 'agent' FROM plan.plan_version WHERE id = $2::text::uuid",
            &[&id, &plan_version.to_owned()],
        )
        .await
        .expect("second version");
    client
        .execute(
            "INSERT INTO plan.version_state_event (version_id, seq, from_state, to_state, actor_kind, actor_ref, audit_seq) \
             VALUES ($1::text::uuid, 1, 'none', 'draft', 'agent', 'a', 1), ($1::text::uuid, 2, 'draft', 'in_review', 'agent', 'a', 1)",
            &[&id],
        )
        .await
        .expect("its states");
    id
}

#[tokio::test]
async fn plr_t10_a_valid_challenge_approves_and_the_wrong_ones_do_not() {
    let Some((_db, store)) = setup().await else { return };
    let vid = submit(&store, 1, TEXT).await;
    let plans = store.plan();
    // the challenge of another kind, a wrong token and another version's challenge are refused
    let p = issue(&store, &vid, ChallengeKind::Approve).await;
    assert_eq!(code(decide(&store, &vid, ChallengeKind::Reject, Proof { ..p.clone() }, "no").await), "PLAN_CHALLENGE_KIND");
    let wrong = Proof { challenge_id: p.challenge_id.clone(), token: "0".repeat(64) };
    assert_eq!(code(decide(&store, &vid, ChallengeKind::Approve, wrong, "").await), "PLAN_CHALLENGE_TOKEN");
    let bad_form = Proof { challenge_id: p.challenge_id.clone(), token: "zz".into() };
    assert_eq!(code(decide(&store, &vid, ChallengeKind::Approve, bad_form, "").await), "PLAN_CHALLENGE_TOKEN");
    assert_eq!(
        code(decide(&store, &vid, ChallengeKind::Approve, Proof { challenge_id: uuid(777), token: p.token.clone() }, "").await),
        "PLAN_CHALLENGE_UNKNOWN"
    );
    let other = submit(&store, 2, "# Other\n").await;
    assert_eq!(code(decide(&store, &other, ChallengeKind::Approve, p.clone(), "").await), "PLAN_CHALLENGE_VERSION");
    assert_eq!(state(&store, &vid).await, "in_review");
    assert_eq!(count(&store, "SELECT count(*) FROM plan.decision").await, 0);
    // another GUI session cannot use it
    let mut elsewhere = human();
    elsewhere.gui_session_id = uuid(901);
    let req = DecideRequest {
        decision_id: uuid(1),
        version_id: vid.clone(),
        kind: ChallengeKind::Approve,
        proof: p.clone(),
        comment: String::new(),
        human: elsewhere,
    };
    assert_eq!(code(plans.decide(&req).await), "PLAN_CHALLENGE_SESSION");
    // the right one approves
    let done = decide(&store, &vid, ChallengeKind::Approve, p.clone(), "looks fine").await.expect("approve");
    assert_eq!((done.kind.as_str(), done.state.as_str()), ("approve", "approved"));
    assert_eq!(state(&store, &vid).await, "approved");
    let status = plans.decision_status(&vid).await.expect("status");
    assert_eq!(status["validApproval"], true);
    assert_eq!(status["decisions"][0]["decidedBy"], "tester");
    assert_eq!(status["decisions"][0]["identity"], "OS user, not an authenticated person");
    // used once: the second use is refused, by the check and by the database key
    assert_eq!(code(decide(&store, &vid, ChallengeKind::Approve, p.clone(), "").await), "PLAN_CHALLENGE_USED");
    let client = store.client().await.expect("client");
    let dup = client
        .execute("INSERT INTO plan.challenge_use (challenge_id, result_kind, result_id) VALUES ($1::text::uuid, 'decision', 'x')", &[&p.challenge_id])
        .await;
    assert_eq!(dup.expect_err("unique").code(), Some(&SqlState::UNIQUE_VIOLATION));
    // the audit chain verifies, holds the hash of the comment and not the comment
    assert!(plans.verify_audit_chain().await.expect("chain") >= 4);
    assert_eq!(count(&store, "SELECT count(*) FROM plan.audit_event WHERE payload::text LIKE '%looks fine%'").await, 0);
    assert_eq!(count(&store, &format!("SELECT count(*) FROM plan.audit_event WHERE payload->>'comment_sha256' = '{}'", content_sha256("looks fine"))).await, 1);
    // the refused attempts left audit events
    assert!(count(&store, "SELECT count(*) FROM plan.audit_event WHERE kind = 'plan.decision.refused'").await >= 3);
}

#[tokio::test]
async fn plr_t10_an_expired_challenge_is_refused_by_the_check_and_by_the_database() {
    let Some((_db, store)) = setup().await else { return };
    let vid = submit(&store, 1, TEXT).await;
    let token = new_token().expect("token");
    let ch = uuid(300);
    let client = store.client().await.expect("client");
    client
        .execute(
            "INSERT INTO plan.challenge (id, version_id, kind, content_sha256, scope_sha256, findings_digest, token_sha256, gui_session_id, issued_at, expires_at) \
             SELECT $1::text::uuid, v.id, 'approve', v.content_sha256, v.scope_sha256, $2, $3, $4, now() - interval '120 seconds', now() - interval '60 seconds' FROM plan.plan_version v WHERE v.id = $5::text::uuid",
            &[&ch, &EMPTY_FINDINGS_DIGEST, &content_sha256(&token), &human().gui_session_id, &vid],
        )
        .await
        .expect("insert an old challenge");
    let proof = Proof { challenge_id: ch.clone(), token };
    assert_eq!(code(decide(&store, &vid, ChallengeKind::Approve, proof, "").await), "PLAN_CHALLENGE_EXPIRED");
    // below the check, the trigger of the use table refuses it too
    let err = client
        .execute("INSERT INTO plan.challenge_use (challenge_id, result_kind, result_id) VALUES ($1::text::uuid, 'decision', 'x')", &[&ch])
        .await
        .expect_err("expired");
    assert_eq!(err.code(), Some(&SqlState::CHECK_VIOLATION));
    // the lifetime is fixed by the schema: a 10-minute challenge cannot be inserted
    let long = client
        .execute(
            "INSERT INTO plan.challenge (id, version_id, kind, content_sha256, scope_sha256, findings_digest, token_sha256, gui_session_id, expires_at) \
             SELECT $1::text::uuid, v.id, 'approve', v.content_sha256, v.scope_sha256, $2, $2, 'g', now() + interval '10 minutes' FROM plan.plan_version v WHERE v.id = $3::text::uuid",
            &[&uuid(301), &EMPTY_FINDINGS_DIGEST, &vid],
        )
        .await;
    assert!(long.is_err());
    assert_eq!(state(&store, &vid).await, "in_review");
}

#[tokio::test]
async fn plr_t11_a_new_version_voids_the_challenge_and_the_old_approval() {
    let Some((_db, store)) = setup().await else { return };
    let v1 = submit(&store, 1, TEXT).await;
    let plans = store.plan();
    // a challenge issued before the revision arrives is void
    let p = issue(&store, &v1, ChallengeKind::Approve).await;
    let v2 = add_version(&store, &v1, 5).await;
    assert_eq!(code(decide(&store, &v1, ChallengeKind::Approve, p, "").await), "PLAN_VERSION_STALE");
    assert_eq!(state(&store, &v1).await, "in_review");
    // and no challenge is issued for the old version any more
    let req = BeginRequest { challenge_id: uuid(310), version_id: v1.clone(), kind: ChallengeKind::Approve, token: new_token().expect("t"), human: human() };
    assert_eq!(plans.begin(&req).await.expect_err("stale").code, "PLAN_VERSION_STALE");
    // an approval of the latest version stops being valid when a newer version exists; its history stays
    let done = approve(&store, &v2).await;
    assert_eq!(done.state, "approved");
    assert_eq!(plans.decision_status(&v2).await.expect("status")["validApproval"], true);
    let v3 = add_version(&store, &v2, 6).await;
    let status = plans.decision_status(&v2).await.expect("status");
    assert_eq!((status["validApproval"].clone(), status["latestVersion"].clone()), (json!(false), json!(false)));
    assert_eq!(status["decisions"].as_array().map(Vec::len), Some(1));
    // the new version inherits nothing
    let fresh = plans.decision_status(&v3).await.expect("status");
    assert_eq!((fresh["state"].clone(), fresh["validApproval"].clone()), (json!("in_review"), json!(false)));
}

#[tokio::test]
async fn plr_t12_t13_request_changes_and_reject_need_a_comment_and_end_the_version() {
    let Some((_db, store)) = setup().await else { return };
    let v1 = submit(&store, 1, TEXT).await;
    let p = issue(&store, &v1, ChallengeKind::RequestChanges).await;
    assert_eq!(code(decide(&store, &v1, ChallengeKind::RequestChanges, p.clone(), "  ").await), "PLAN_COMMENT_REQUIRED");
    // the refused comment did not use the challenge
    let done = decide(&store, &v1, ChallengeKind::RequestChanges, p, "scope is too wide").await.expect("request changes");
    assert_eq!(done.state, "changes_requested");
    // an end state for the version: no approval, no rejection, no new challenge
    let req = BeginRequest { challenge_id: uuid(320), version_id: v1.clone(), kind: ChallengeKind::Approve, token: new_token().expect("t"), human: human() };
    assert_eq!(store.plan().begin(&req).await.expect_err("end state").code, "PLAN_STATE_REFUSED");
    let status = store.plan().decision_status(&v1).await.expect("status");
    assert_eq!(status["validApproval"], false);
    let v2 = submit(&store, 2, TEXT).await;
    let p = issue(&store, &v2, ChallengeKind::Reject).await;
    assert_eq!(code(decide(&store, &v2, ChallengeKind::Reject, p.clone(), "").await), "PLAN_COMMENT_REQUIRED");
    assert_eq!(decide(&store, &v2, ChallengeKind::Reject, p, "no").await.expect("reject").state, "rejected");
    // neither gives an execution authorization
    assert_eq!(count(&store, "SELECT count(*) FROM plan.execution_auth").await, 0);
}

#[tokio::test]
async fn the_execution_authorization_is_a_separate_decision_and_revocable() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let vid = submit(&store, 1, TEXT).await;
    // no authorization without an approval
    let req = BeginRequest { challenge_id: uuid(330), version_id: vid.clone(), kind: ChallengeKind::Authorize, token: new_token().expect("t"), human: human() };
    assert_eq!(plans.begin(&req).await.expect_err("not approved").code, "PLAN_STATE_REFUSED");
    approve(&store, &vid).await;
    assert_eq!(count(&store, "SELECT count(*) FROM plan.execution_auth").await, 0, "an approval authorizes nothing");
    // an invalid scope and a past expiry are refused and keep the challenge usable
    let proof = issue(&store, &vid, ChallengeKind::Authorize).await;
    let mk = |scope: Vec<String>, expires_at_ms: Option<i64>, proof: &Proof| AuthorizeRequest {
        auth_id: uuid_v7().expect("id"),
        version_id: vid.clone(),
        proof: proof.clone(),
        allowed_scope: scope,
        expires_at_ms,
        comment: String::new(),
        human: human(),
    };
    assert_eq!(plans.authorize(&mk(vec![], None, &proof)).await.expect_err("empty").code, "PLAN_SCOPE_INVALID");
    assert_eq!(plans.authorize(&mk(vec!["a".into()], Some(1), &proof)).await.expect_err("past").code, "PLAN_EXPIRY_INVALID");
    let done = plans.authorize(&mk(vec![" crates/store ".into(), "docs".into()], None, &proof)).await.expect("authorize");
    assert_eq!(done.state, "execution_ready");
    assert_eq!(state(&store, &vid).await, "execution_ready");
    let status = plans.decision_status(&vid).await.expect("status");
    assert_eq!(status["execution"]["allowedScope"], json!(["crates/store", "docs"]));
    assert_eq!(status["execution"]["claim"], "reported by the agent, not authenticated");
    // a second authorization is refused while one is open
    let req = BeginRequest { challenge_id: uuid(331), version_id: vid.clone(), kind: ChallengeKind::Authorize, token: new_token().expect("t"), human: human() };
    assert_eq!(plans.begin(&req).await.expect_err("open").code, "PLAN_STATE_REFUSED");
    // revoking the execution only: back to approved, the approval stays valid
    let proof = issue(&store, &vid, ChallengeKind::RevokeExecution).await;
    let rev = RevokeExecutionRequest { version_id: vid.clone(), proof: proof.clone(), comment: String::new(), human: human() };
    assert_eq!(plans.revoke_execution(&rev).await.expect_err("comment").code, "PLAN_COMMENT_REQUIRED");
    let rev = RevokeExecutionRequest { comment: "changed my mind".into(), ..rev };
    assert_eq!(plans.revoke_execution(&rev).await.expect("revoke").state, "approved");
    let status = plans.decision_status(&vid).await.expect("status");
    assert_eq!((status["validApproval"].clone(), status["execution"].clone()), (json!(true), Value::Null));
    // a new authorization is possible after the revocation, and revoking the approval takes it down too
    let again = authorize(&store, &vid).await;
    assert_eq!(again.state, "execution_ready");
    let p = issue(&store, &vid, ChallengeKind::Revoke).await;
    let done = decide(&store, &vid, ChallengeKind::Revoke, p, "found a hole").await.expect("revoke approval");
    assert_eq!((done.state.as_str(), done.revoked_auth_id.is_some()), ("in_review", true));
    let status = plans.decision_status(&vid).await.expect("status");
    assert_eq!((status["validApproval"].clone(), status["execution"].clone()), (json!(false), Value::Null));
    assert_eq!(count(&store, "SELECT count(*) FROM plan.execution_event WHERE kind = 'revoked'").await, 2);
    assert!(plans.verify_audit_chain().await.expect("chain") > 5);
}

#[tokio::test]
async fn the_agent_cannot_be_the_decider_and_the_comment_check_runs_before_the_database() {
    let Some((_db, store)) = setup().await else { return };
    let vid = submit(&store, 1, TEXT).await;
    let client = store.client().await.expect("client");
    // the schema itself refuses a decision that is not the person's
    let p = issue(&store, &vid, ChallengeKind::Approve).await;
    let err = client
        .execute(
            "INSERT INTO plan.decision (id, version_id, kind, actor_kind, decided_by, decided_by_uid, gui_session_id, challenge_id, content_sha256, scope_sha256, audit_seq) \
             SELECT $1::text::uuid, v.id, 'approve', 'agent', 'agent-1', 0, 'g', $2::text::uuid, v.content_sha256, v.scope_sha256, 1 FROM plan.plan_version v WHERE v.id = $3::text::uuid",
            &[&uuid(340), &p.challenge_id, &vid],
        )
        .await
        .expect_err("agent decision");
    assert_eq!(err.code(), Some(&SqlState::CHECK_VIOLATION));
    // hostile input never reaches SQL
    let bad = DecideRequest {
        decision_id: "nope".into(),
        version_id: vid.clone(),
        kind: ChallengeKind::Approve,
        proof: p.clone(),
        comment: String::new(),
        human: human(),
    };
    assert!(store.plan().decide(&bad).await.is_err());
    let nul = DecideRequest {
        decision_id: uuid(341),
        version_id: vid.clone(),
        kind: ChallengeKind::Approve,
        proof: p.clone(),
        comment: "a\0b".into(),
        human: human(),
    };
    assert_eq!(store.plan().decide(&nul).await.expect_err("nul").code, "PLAN_COMMENT_INVALID");
    let mut nobody = human();
    nobody.name = String::new();
    let anon = DecideRequest { decision_id: uuid(342), version_id: vid.clone(), kind: ChallengeKind::Approve, proof: p, comment: String::new(), human: nobody };
    assert!(store.plan().decide(&anon).await.is_err());
    assert_eq!(count(&store, "SELECT count(*) FROM plan.decision").await, 0);
    assert_eq!(state(&store, &vid).await, "in_review");
}

/// PLR-F3 WP1: the six new tables are append-only twice over (trigger, and privilege for the app role),
/// the check running as a role that is not a superuser (Q-F2-5).
#[tokio::test]
async fn the_gate_tables_are_append_only_by_trigger_and_by_privilege() {
    let Some((_db, store)) = setup().await else { return };
    let vid = submit(&store, 1, TEXT).await;
    approve(&store, &vid).await;
    authorize(&store, &vid).await;
    let proof = issue(&store, &vid, ChallengeKind::RevokeExecution).await;
    let rev = RevokeExecutionRequest { version_id: vid.clone(), proof, comment: "again".into(), human: human() };
    store.plan().revoke_execution(&rev).await.expect("revoke");
    store.plan().record_human_only_refused("plan.approve", "engine.execute", None).await.expect("refused");
    let client = store.client().await.expect("client");
    // an agent's report cannot be a revocation: tested against real references, so only the check can refuse it
    let auth: String = client.query_one("SELECT id::text FROM plan.execution_auth LIMIT 1", &[]).await.expect("auth").get(0);
    let ch: String = client.query_one("SELECT id::text FROM plan.challenge LIMIT 1", &[]).await.expect("challenge").get(0);
    let insert = |seq: i32, actor: &'static str, report: &'static str| {
        let (client, auth, ch) = (&client, auth.clone(), ch.clone());
        async move {
            client
                .execute(
                    "INSERT INTO plan.execution_event (auth_id, seq, kind, actor_kind, gui_session_id, challenge_id, report, audit_seq) \
                     VALUES ($1::text::uuid, $2, 'revoked', $3, 'g', $4::text::uuid, $5, 1)",
                    &[&auth, &seq, &actor, &ch, &report],
                )
                .await
        }
    };
    assert_eq!(insert(5, "agent", "x").await.expect_err("agent").code(), Some(&SqlState::CHECK_VIOLATION));
    assert_eq!(insert(6, "user", "  ").await.expect_err("blank").code(), Some(&SqlState::CHECK_VIOLATION));
    // a well-formed revocation by the person is refused only because this authorization is revoked already
    assert_eq!(insert(7, "user", "x").await.expect_err("second revocation").code(), Some(&SqlState::UNIQUE_VIOLATION));
    let tables = [
        ("challenge", "kind = kind"),
        ("challenge_use", "result_id = result_id"),
        ("decision", "comment = comment"),
        ("execution_auth", "task_id = task_id"),
        ("execution_event", "report = report"),
        ("inbox_event", "command = command"),
    ];
    for (table, _) in tables {
        assert!(count(&store, &format!("SELECT count(*) FROM plan.{table}")).await >= 1, "{table} has no row to test with");
    }
    client.batch_execute("SET ROLE cfa4_app_plan").await.expect("app role");
    for (table, assignment) in tables {
        for sql in [format!("UPDATE plan.{table} SET {assignment}"), format!("DELETE FROM plan.{table}"), format!("TRUNCATE plan.{table}")] {
            let err = client.batch_execute(&sql).await.expect_err(&sql);
            let detail = format!("{:?}", err.as_db_error().map(|e| e.message().to_owned()));
            assert!(detail.contains("permission denied"), "{sql} must fail on the privilege: {detail}");
        }
    }
    client.batch_execute("RESET ROLE; SET ROLE cfa4_owner_plan").await.expect("owner role");
    for (table, assignment) in tables {
        for sql in [format!("UPDATE plan.{table} SET {assignment}"), format!("DELETE FROM plan.{table}"), format!("TRUNCATE plan.{table} CASCADE")] {
            let err = client.batch_execute(&sql).await.expect_err(&sql);
            let detail = format!("{:?}", err.as_db_error().map(|e| e.message().to_owned()));
            assert!(detail.contains("append-only"), "{sql} must fail on the trigger: {detail}");
        }
    }
    client.batch_execute("RESET ROLE").await.expect("reset");
}

#[tokio::test]
async fn a_refused_human_only_call_leaves_an_audit_event_and_an_inbox_event() {
    let Some((_db, store)) = setup().await else { return };
    let plans = store.plan();
    let seq = plans.record_human_only_refused("plan.approve", "engine.execute", None).await.expect("record");
    assert_eq!(seq, 1);
    plans.record_human_only_refused("plan.execution.authorize", "mcp", None).await.expect("record");
    assert_eq!(count(&store, "SELECT count(*) FROM plan.inbox_event WHERE kind = 'human_only_refused'").await, 2);
    assert_eq!(count(&store, "SELECT count(*) FROM plan.audit_event WHERE kind = 'human_only.refused'").await, 2);
    assert_eq!(plans.verify_audit_chain().await.expect("chain"), 2);
    assert!(plans.record_human_only_refused("", "x", None).await.is_err());
    assert!(plans.record_human_only_refused("plan.approve", "x", Some("nope")).await.is_err());
}

/// Bad parameters are refused before any connection is opened (so this needs no cluster).
#[test]
fn the_json_entry_refuses_bad_parameters_before_the_store() {
    assert_eq!(human_call("plan.nope", &json!({"versionId": "x"}), &human()).expect_err("unknown").code, "PLAN_BAD_PARAMS");
    assert_eq!(human_call("plan.approve", &json!({}), &human()).expect_err("params").code, "PLAN_BAD_PARAMS");
    assert_eq!(human_call("plan.approval.begin", &json!({"versionId": "x", "kind": "eat"}), &human()).expect_err("kind").code, "PLAN_BAD_PARAMS");
    assert_eq!(
        human_call("plan.execution.authorize", &json!({"versionId": "x", "challengeId": "y", "token": "z", "allowedScope": "all"}), &human())
            .expect_err("scope")
            .code,
        "PLAN_BAD_PARAMS"
    );
    let mut nobody = human();
    nobody.gui_session_id = String::new();
    assert!(human_call("plan.approve", &json!({"versionId": "x"}), &nobody).is_err());
}

#[test]
fn tokens_are_random_hex_and_compared_without_a_shortcut() {
    let a = new_token().expect("token");
    assert_eq!(a.len(), 64);
    assert!(check_token(&a).is_ok());
    assert_ne!(a, new_token().expect("token"));
    assert!(ct_eq(&a, &a.clone()));
    assert!(!ct_eq(&a, &"0".repeat(64)));
    assert!(!ct_eq("ab", "abc"));
    for t in ["", "ABCDEF", &"g".repeat(64), &"a".repeat(63), &"a".repeat(65)] {
        assert!(check_token(t).is_err(), "{t}");
    }
}
