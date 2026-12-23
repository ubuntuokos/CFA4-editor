//! The Approval Gate of the `plan` schema (Plan Review, PLR-F3; plan ch. 15): challenges, decisions,
//! execution authorizations and the minimal inbox event.
//!
//! A decision is made with a **challenge**: issued by [`PlanStore::begin`] for one kind, one version and
//! one content/scope hash pair, valid 60 seconds, usable once (the one-time use is a UNIQUE key of the
//! database, `plan.challenge_use`). Every decision runs in one transaction under a plan-level advisory
//! lock, so two decisions, or a decision and a new revision, never interleave. **Nothing here starts a
//! process, writes a file or opens a connection**: an approval and an authorization are rows and audit
//! events (PLR-T21 "no side effect"). Who may call this is not decided here: only the GUI's own path
//! reaches these functions (ADR 0017); [`human_call`] is the single JSON entry the engine's `human_only`
//! commands use, and it is **not** a `plan.*` method of the shared servers.
//!
//! Lock order: the plan lock first, the audit-chain lock (inside `append_audit`) second, everywhere.

use cfa4_plan_review::content_sha256;
use cfa4_plan_review::decision::{CHALLENGE_TTL_SECS, ChallengeKind, DecisionError, EMPTY_FINDINGS_DIGEST, check_comment, check_scope, transition};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_postgres::Transaction;
use tokio_postgres::error::SqlState;

use crate::plan::{PlanStore, append_audit};
use crate::plan_api::{PlanError, bad, opt_text, run, store_error, text, uuid_v7};
use crate::{StoreError, check_text, check_uuid};

/// The person who decides, as the engine read it from the OS (plan 15.7, variant A). "Not an authenticated person".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Human {
    pub name: String,
    pub uid: u64,
    pub gui_session_id: String,
}

fn refuse(code: &'static str, message: impl Into<String>) -> PlanError {
    PlanError { code, message: message.into() }
}

fn from_decision(e: DecisionError) -> PlanError {
    PlanError { code: e.code(), message: e.to_string() }
}

fn db(e: tokio_postgres::Error) -> PlanError {
    store_error(StoreError::postgres(e))
}

fn check_human(h: &Human) -> Result<(), PlanError> {
    check_text("decided by", &h.name, 1, 256).map_err(store_error)?;
    check_text("gui session id", &h.gui_session_id, 1, 64).map_err(store_error)?;
    if i64::try_from(h.uid).is_err() {
        return Err(bad("uid out of range"));
    }
    Ok(())
}

/// A token is 64 lowercase hex digits (32 random bytes).
fn check_token(t: &str) -> Result<(), PlanError> {
    if t.len() == 64 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        Ok(())
    } else {
        Err(refuse("PLAN_CHALLENGE_TOKEN", "the token is not a challenge token"))
    }
}

/// Equal without an early exit on the first different byte.
fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A fresh challenge token: 32 bytes from `/dev/urandom`, as hex (Linux only, like the whole project).
pub fn new_token() -> Result<String, PlanError> {
    use std::io::Read;
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| PlanError { code: "PLAN_NO_RANDOM", message: e.to_string() })?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn token_hash(token: &str) -> String {
    content_sha256(token)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeginRequest {
    pub challenge_id: String,
    pub version_id: String,
    pub kind: ChallengeKind,
    /// The plain token; only its hash is stored.
    pub token: String,
    pub human: Human,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issued {
    pub challenge_id: String,
    pub version_id: String,
    pub kind: String,
    pub content_sha256: String,
    pub scope_sha256: String,
    pub findings_digest: String,
    pub expires_at_ms: i64,
    pub ttl_seconds: i64,
    pub state: String,
}

/// What a decision names: the challenge and the proof of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proof {
    pub challenge_id: String,
    pub token: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecideRequest {
    pub decision_id: String,
    pub version_id: String,
    /// `Approve`, `RequestChanges`, `Reject` or `Revoke`.
    pub kind: ChallengeKind,
    pub proof: Proof,
    pub comment: String,
    pub human: Human,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorizeRequest {
    pub auth_id: String,
    pub version_id: String,
    pub proof: Proof,
    pub allowed_scope: Vec<String>,
    /// Optional expiry, milliseconds since the epoch; none by default (Q-F3-4).
    pub expires_at_ms: Option<i64>,
    pub comment: String,
    pub human: Human,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevokeExecutionRequest {
    pub version_id: String,
    pub proof: Proof,
    pub comment: String,
    pub human: Human,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decided {
    pub version_id: String,
    pub kind: String,
    pub state: String,
    /// The id of the decision, of the authorization or of the revoked authorization.
    pub result_id: String,
    pub audit_seq: i64,
    /// An execution authorization revoked in the same transaction (a revoked approval).
    pub revoked_auth_id: Option<String>,
}

struct Version {
    content_sha256: String,
    scope_sha256: String,
    latest: bool,
    state: String,
    last_seq: i32,
}

/// Find the version, take the plan-level lock, then read the state under the lock.
async fn lock_version(tx: &Transaction<'_>, version_id: &str) -> Result<Version, PlanError> {
    let plan_id: String = match tx.query_opt("SELECT plan_id::text FROM plan.plan_version WHERE id = $1::text::uuid", &[&version_id]).await.map_err(db)? {
        Some(r) => r.try_get(0).map_err(db)?,
        None => return Err(refuse("PLAN_NOT_FOUND", format!("no plan version {version_id}"))),
    };
    tx.execute("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 4364102))", &[&plan_id]).await.map_err(db)?;
    let r = tx
        .query_one(
            "SELECT v.content_sha256, v.scope_sha256, \
             v.version_no = (SELECT max(w.version_no) FROM plan.plan_version w WHERE w.plan_id = v.plan_id) AS latest, \
             COALESCE((SELECT e.to_state FROM plan.version_state_event e WHERE e.version_id = v.id ORDER BY e.seq DESC LIMIT 1), 'draft') AS state, \
             COALESCE((SELECT max(e.seq) FROM plan.version_state_event e WHERE e.version_id = v.id), 0) AS last_seq \
             FROM plan.plan_version v WHERE v.id = $1::text::uuid",
            &[&version_id],
        )
        .await
        .map_err(db)?;
    Ok(Version {
        content_sha256: r.try_get("content_sha256").map_err(db)?,
        scope_sha256: r.try_get("scope_sha256").map_err(db)?,
        latest: r.try_get("latest").map_err(db)?,
        state: r.try_get("state").map_err(db)?,
        last_seq: r.try_get("last_seq").map_err(db)?,
    })
}

fn require_latest(v: &Version) -> Result<(), PlanError> {
    if v.latest { Ok(()) } else { Err(refuse("PLAN_VERSION_STALE", "a newer version of this plan exists; a decision is about the latest version only")) }
}

/// Checks 2 and 3 of plan 15.5 on a challenge, inside the transaction and under the plan lock.
async fn check_challenge(tx: &Transaction<'_>, proof: &Proof, kind: ChallengeKind, version_id: &str, human: &Human, v: &Version) -> Result<(), PlanError> {
    check_uuid("challenge id", &proof.challenge_id).map_err(store_error)?;
    check_token(&proof.token)?;
    let r = tx
        .query_opt(
            "SELECT c.version_id::text AS version_id, c.kind, c.content_sha256, c.scope_sha256, c.findings_digest, c.token_sha256, c.gui_session_id, \
             c.expires_at > clock_timestamp() AS live, EXISTS (SELECT 1 FROM plan.challenge_use u WHERE u.challenge_id = c.id) AS used \
             FROM plan.challenge c WHERE c.id = $1::text::uuid",
            &[&proof.challenge_id],
        )
        .await
        .map_err(db)?;
    let Some(r) = r else { return Err(refuse("PLAN_CHALLENGE_UNKNOWN", "there is no such challenge")) };
    let get = |name: &str| -> Result<String, PlanError> { r.try_get::<_, String>(name).map_err(db) };
    if r.try_get::<_, bool>("used").map_err(db)? {
        return Err(refuse("PLAN_CHALLENGE_USED", "the challenge was already used"));
    }
    if !r.try_get::<_, bool>("live").map_err(db)? {
        return Err(refuse("PLAN_CHALLENGE_EXPIRED", "the challenge has expired"));
    }
    if get("kind")? != kind.as_str() {
        return Err(refuse("PLAN_CHALLENGE_KIND", "the challenge was issued for another kind of decision"));
    }
    if !ct_eq(&get("token_sha256")?, &token_hash(&proof.token)) {
        return Err(refuse("PLAN_CHALLENGE_TOKEN", "the token does not match the challenge"));
    }
    if get("gui_session_id")? != human.gui_session_id {
        return Err(refuse("PLAN_CHALLENGE_SESSION", "the challenge was issued to another GUI session"));
    }
    if !get("version_id")?.eq_ignore_ascii_case(version_id) {
        return Err(refuse("PLAN_CHALLENGE_VERSION", "the challenge was issued for another plan version"));
    }
    require_latest(v)?;
    // a revision, or a change of the scope, since the challenge was issued voids it (PLR-T11)
    if get("content_sha256")? != v.content_sha256 || get("scope_sha256")? != v.scope_sha256 || get("findings_digest")? != EMPTY_FINDINGS_DIGEST {
        return Err(refuse("PLAN_VERSION_STALE", "the plan changed since the challenge was issued"));
    }
    Ok(())
}

async fn use_challenge(tx: &Transaction<'_>, challenge_id: &str, result_kind: &str, result_id: &str) -> Result<(), PlanError> {
    tx.execute(
        "INSERT INTO plan.challenge_use (challenge_id, result_kind, result_id) VALUES ($1::text::uuid, $2, $3)",
        &[&challenge_id, &result_kind, &result_id],
    )
    .await
    .map(|_| ())
    .map_err(|e| match e.code() {
        Some(c) if *c == SqlState::UNIQUE_VIOLATION => refuse("PLAN_CHALLENGE_USED", "the challenge was already used"),
        Some(c) if *c == SqlState::CHECK_VIOLATION => refuse("PLAN_CHALLENGE_EXPIRED", "the challenge has expired"),
        _ => db(e),
    })
}

async fn push_state(tx: &Transaction<'_>, version_id: &str, v: &Version, to: &str, human: &Human, reason: &str, audit_seq: i64) -> Result<(), PlanError> {
    let seq = v.last_seq.checked_add(1).ok_or_else(|| refuse("PLAN_STORE_ERROR", "state event counter overflow"))?;
    tx.execute(
        "INSERT INTO plan.version_state_event (version_id, seq, from_state, to_state, actor_kind, actor_ref, reason, audit_seq) \
         VALUES ($1::text::uuid, $2, $3, $4, 'user', $5, $6, $7)",
        &[&version_id, &seq, &v.state, &to, &human.name, &reason, &audit_seq],
    )
    .await
    .map_err(db)?;
    Ok(())
}

fn uid(h: &Human) -> Result<i64, PlanError> {
    i64::try_from(h.uid).map_err(|_| bad("uid out of range"))
}

/// The open (not revoked) authorization of the version.
async fn open_auth(tx: &Transaction<'_>, version_id: &str) -> Result<Option<String>, PlanError> {
    let r = tx.query_one("SELECT plan.open_execution_auth($1::text::uuid)::text", &[&version_id]).await.map_err(db)?;
    r.try_get(0).map_err(db)
}

async fn revoke_auth(tx: &Transaction<'_>, auth_id: &str, human: &Human, challenge_id: &str, comment: &str, audit_seq: i64) -> Result<(), PlanError> {
    let r = tx.query_one("SELECT COALESCE(max(seq), 0) FROM plan.execution_event WHERE auth_id = $1::text::uuid", &[&auth_id]).await.map_err(db)?;
    let last: i32 = r.try_get(0).map_err(db)?;
    let seq = last.checked_add(1).ok_or_else(|| refuse("PLAN_STORE_ERROR", "event counter overflow"))?;
    tx.execute(
        "INSERT INTO plan.execution_event (auth_id, seq, kind, actor_kind, actor_ref, gui_session_id, challenge_id, report, audit_seq) \
         VALUES ($1::text::uuid, $2, 'revoked', 'user', $3, $4, $5::text::uuid, $6, $7)",
        &[&auth_id, &seq, &human.name, &human.gui_session_id, &challenge_id, &comment, &audit_seq],
    )
    .await
    .map_err(db)?;
    Ok(())
}

/// The codes a refusal is worth an audit event for (a failed attempt is evidence).
fn audited(code: &str) -> bool {
    code.starts_with("PLAN_CHALLENGE_")
        || matches!(
            code,
            "PLAN_VERSION_STALE"
                | "PLAN_STATE_REFUSED"
                | "PLAN_NOT_VALID_APPROVAL"
                | "PLAN_AUTH_OPEN"
                | "PLAN_NO_OPEN_AUTH"
                | "PLAN_COMMENT_REQUIRED"
                | "PLAN_COMMENT_INVALID"
                | "PLAN_SCOPE_INVALID"
                | "PLAN_EXPIRY_INVALID"
        )
}

impl PlanStore {
    /// Issue a challenge for one decision of the person (plan.approval.begin). It changes nothing else.
    pub async fn begin(&self, req: &BeginRequest) -> Result<Issued, PlanError> {
        check_uuid("challenge id", &req.challenge_id).map_err(store_error)?;
        check_uuid("version id", &req.version_id).map_err(store_error)?;
        check_token(&req.token)?;
        check_human(&req.human)?;
        let mut client = self.store().client().await.map_err(store_error)?;
        let tx = client.transaction().await.map_err(db)?;
        let v = lock_version(&tx, &req.version_id).await?;
        require_latest(&v)?;
        transition(req.kind, &v.state).map_err(from_decision)?;
        if req.kind == ChallengeKind::Authorize {
            let valid: bool = tx.query_one("SELECT plan.valid_approval($1::text::uuid)", &[&req.version_id]).await.map_err(db)?.try_get(0).map_err(db)?;
            if !valid {
                return Err(refuse("PLAN_NOT_VALID_APPROVAL", "the version has no valid approval"));
            }
            if open_auth(&tx, &req.version_id).await?.is_some() {
                return Err(refuse("PLAN_AUTH_OPEN", "the version already has an execution authorization"));
            }
        }
        if req.kind == ChallengeKind::RevokeExecution && open_auth(&tx, &req.version_id).await?.is_none() {
            return Err(refuse("PLAN_NO_OPEN_AUTH", "the version has no execution authorization to revoke"));
        }
        let hash = token_hash(&req.token);
        let row = tx
            .query_one(
                // `issued_at` is read from the clock now, after the plan lock was taken: `now()` is the start of the
                // transaction, and a long wait for the lock would hand out a challenge that has already run out
                "INSERT INTO plan.challenge (id, version_id, kind, content_sha256, scope_sha256, findings_digest, token_sha256, gui_session_id, issued_at, expires_at) \
                 SELECT $1::text::uuid, $2::text::uuid, $3, $4, $5, $6, $7, $8, c.t, c.t + make_interval(secs => $9::int) FROM (SELECT clock_timestamp() AS t) c \
                 RETURNING (extract(epoch from expires_at) * 1000)::bigint",
                &[
                    &req.challenge_id,
                    &req.version_id,
                    &req.kind.as_str(),
                    &v.content_sha256,
                    &v.scope_sha256,
                    &EMPTY_FINDINGS_DIGEST,
                    &hash,
                    &req.human.gui_session_id,
                    &i32::try_from(CHALLENGE_TTL_SECS).map_err(|_| bad("ttl"))?,
                ],
            )
            .await
            .map_err(db)?;
        let expires_at_ms: i64 = row.try_get(0).map_err(db)?;
        let payload = json!({
            "challenge_id": req.challenge_id, "kind": req.kind.as_str(), "version_id": req.version_id,
            "content_sha256": v.content_sha256, "scope_sha256": v.scope_sha256, "gui_session_id": req.human.gui_session_id,
            "expires_at_ms": expires_at_ms,
        });
        append_audit(&tx, "plan.challenge.issued", Some(&req.version_id), "user", &req.human.name, &payload).await.map_err(store_error)?;
        tx.commit().await.map_err(db)?;
        Ok(Issued {
            challenge_id: req.challenge_id.clone(),
            version_id: req.version_id.clone(),
            kind: req.kind.as_str().into(),
            content_sha256: v.content_sha256,
            scope_sha256: v.scope_sha256,
            findings_digest: EMPTY_FINDINGS_DIGEST.into(),
            expires_at_ms,
            ttl_seconds: CHALLENGE_TTL_SECS,
            state: v.state,
        })
    }

    /// Approve, request changes, reject or revoke the approval of a version (one decision, one challenge).
    pub async fn decide(&self, req: &DecideRequest) -> Result<Decided, PlanError> {
        let r = self.decide_inner(req).await;
        if let Err(e) = &r {
            self.audit_refusal(req.kind, &req.version_id, &req.proof.challenge_id, &req.human, e).await;
        }
        r
    }

    async fn decide_inner(&self, req: &DecideRequest) -> Result<Decided, PlanError> {
        let Some(decision_kind) = req.kind.decision_kind() else { return Err(bad("not a decision kind")) };
        check_uuid("decision id", &req.decision_id).map_err(store_error)?;
        check_uuid("version id", &req.version_id).map_err(store_error)?;
        check_human(&req.human)?;
        check_comment(req.kind, &req.comment).map_err(from_decision)?;
        let mut client = self.store().client().await.map_err(store_error)?;
        let tx = client.transaction().await.map_err(db)?;
        let v = lock_version(&tx, &req.version_id).await?;
        check_challenge(&tx, &req.proof, req.kind, &req.version_id, &req.human, &v).await?;
        let to = transition(req.kind, &v.state).map_err(from_decision)?;
        let comment_sha = content_sha256(&req.comment);
        let payload = json!({
            "kind": decision_kind, "version_id": req.version_id, "content_sha256": v.content_sha256, "scope_sha256": v.scope_sha256,
            "decided_by": req.human.name, "decided_by_uid": req.human.uid, "gui_session_id": req.human.gui_session_id,
            "challenge_id": req.proof.challenge_id, "comment_sha256": comment_sha, "from_state": v.state, "to_state": to,
        });
        let audit_seq =
            append_audit(&tx, &format!("plan.{decision_kind}"), Some(&req.version_id), "user", &req.human.name, &payload).await.map_err(store_error)?;
        use_challenge(&tx, &req.proof.challenge_id, "decision", &req.decision_id).await?;
        tx.execute(
            "INSERT INTO plan.decision (id, version_id, kind, comment, actor_kind, decided_by, decided_by_uid, gui_session_id, challenge_id, content_sha256, scope_sha256, audit_seq) \
             VALUES ($1::text::uuid, $2::text::uuid, $3, $4, 'user', $5, $6, $7, $8::text::uuid, $9, $10, $11)",
            &[
                &req.decision_id,
                &req.version_id,
                &decision_kind,
                &req.comment,
                &req.human.name,
                &uid(&req.human)?,
                &req.human.gui_session_id,
                &req.proof.challenge_id,
                &v.content_sha256,
                &v.scope_sha256,
                &audit_seq,
            ],
        )
        .await
        .map_err(db)?;
        push_state(&tx, &req.version_id, &v, to, &req.human, decision_kind, audit_seq).await?;
        // revoking an approval also revokes the authorization that stood on it, in the same transaction
        let mut revoked_auth_id = None;
        if req.kind == ChallengeKind::Revoke
            && let Some(auth) = open_auth(&tx, &req.version_id).await?
        {
            let seq = append_audit(
                &tx,
                "plan.execution.revoked",
                Some(&req.version_id),
                "user",
                &req.human.name,
                &json!({"auth_id": auth, "version_id": req.version_id, "challenge_id": req.proof.challenge_id, "comment_sha256": comment_sha, "with_approval_revocation": true}),
            )
            .await
            .map_err(store_error)?;
            revoke_auth(&tx, &auth, &req.human, &req.proof.challenge_id, &req.comment, seq).await?;
            revoked_auth_id = Some(auth);
        }
        tx.commit().await.map_err(db)?;
        Ok(Decided {
            version_id: req.version_id.clone(),
            kind: decision_kind.into(),
            state: to.into(),
            result_id: req.decision_id.clone(),
            audit_seq,
            revoked_auth_id,
        })
    }

    /// Give the execution authorization (a decision of its own, separate from the approval).
    pub async fn authorize(&self, req: &AuthorizeRequest) -> Result<Decided, PlanError> {
        let r = self.authorize_inner(req).await;
        if let Err(e) = &r {
            self.audit_refusal(ChallengeKind::Authorize, &req.version_id, &req.proof.challenge_id, &req.human, e).await;
        }
        r
    }

    async fn authorize_inner(&self, req: &AuthorizeRequest) -> Result<Decided, PlanError> {
        check_uuid("authorization id", &req.auth_id).map_err(store_error)?;
        check_uuid("version id", &req.version_id).map_err(store_error)?;
        check_human(&req.human)?;
        check_comment(ChallengeKind::Authorize, &req.comment).map_err(from_decision)?;
        let scope = check_scope(&req.allowed_scope).map_err(from_decision)?;
        let mut client = self.store().client().await.map_err(store_error)?;
        let tx = client.transaction().await.map_err(db)?;
        let v = lock_version(&tx, &req.version_id).await?;
        check_challenge(&tx, &req.proof, ChallengeKind::Authorize, &req.version_id, &req.human, &v).await?;
        let to = transition(ChallengeKind::Authorize, &v.state).map_err(from_decision)?;
        let approval: Option<String> = tx
            .query_one("SELECT CASE WHEN plan.valid_approval($1::text::uuid) THEN (SELECT d.id::text FROM plan.decision d WHERE d.version_id = $1::text::uuid ORDER BY d.audit_seq DESC LIMIT 1) END", &[&req.version_id])
            .await
            .map_err(db)?
            .try_get(0)
            .map_err(db)?;
        let Some(approval) = approval else { return Err(refuse("PLAN_NOT_VALID_APPROVAL", "the version has no valid approval")) };
        if open_auth(&tx, &req.version_id).await?.is_some() {
            return Err(refuse("PLAN_AUTH_OPEN", "the version already has an execution authorization"));
        }
        if let Some(ms) = req.expires_at_ms {
            let ok: bool = tx.query_one("SELECT to_timestamp($1::bigint / 1000.0) > clock_timestamp()", &[&ms]).await.map_err(db)?.try_get(0).map_err(db)?;
            if !ok {
                return Err(refuse("PLAN_EXPIRY_INVALID", "the expiry of an execution authorization must be in the future"));
            }
        }
        let scope_json = json!(scope);
        let task_id: String = tx
            .query_opt(
                "SELECT COALESCE(s.task_id, '') FROM plan.plan_version v LEFT JOIN plan.agent_session_ref s ON s.id = v.agent_session_ref_id WHERE v.id = $1::text::uuid",
                &[&req.version_id],
            )
            .await
            .map_err(db)?
            .map(|r| r.try_get::<_, String>(0))
            .transpose()
            .map_err(db)?
            .unwrap_or_default();
        let payload = json!({
            "auth_id": req.auth_id, "version_id": req.version_id, "approval_decision_id": approval,
            "allowed_scope_sha256": content_sha256(&scope_json.to_string()), "scope_lines": scope.len(), "expires_at_ms": req.expires_at_ms,
            "authorized_by": req.human.name, "authorized_by_uid": req.human.uid, "gui_session_id": req.human.gui_session_id,
            "challenge_id": req.proof.challenge_id, "comment_sha256": content_sha256(&req.comment),
        });
        let audit_seq = append_audit(&tx, "plan.execution.authorized", Some(&req.version_id), "user", &req.human.name, &payload).await.map_err(store_error)?;
        use_challenge(&tx, &req.proof.challenge_id, "execution_auth", &req.auth_id).await?;
        tx.execute(
            "INSERT INTO plan.execution_auth (id, approval_decision_id, version_id, allowed_scope, task_id, authorized_by, authorized_by_uid, gui_session_id, challenge_id, expires_at, audit_seq) \
             VALUES ($1::text::uuid, $2::text::uuid, $3::text::uuid, $4, $5, $6, $7, $8, $9::text::uuid, CASE WHEN $10::bigint IS NULL THEN NULL ELSE to_timestamp($10::bigint / 1000.0) END, $11)",
            &[
                &req.auth_id,
                &approval,
                &req.version_id,
                &scope_json,
                &task_id,
                &req.human.name,
                &uid(&req.human)?,
                &req.human.gui_session_id,
                &req.proof.challenge_id,
                &req.expires_at_ms,
                &audit_seq,
            ],
        )
        .await
        .map_err(db)?;
        push_state(&tx, &req.version_id, &v, to, &req.human, "execution_authorized", audit_seq).await?;
        tx.commit().await.map_err(db)?;
        Ok(Decided {
            version_id: req.version_id.clone(),
            kind: "authorize".into(),
            state: to.into(),
            result_id: req.auth_id.clone(),
            audit_seq,
            revoked_auth_id: None,
        })
    }

    /// Revoke the execution authorization only; the approval stays.
    pub async fn revoke_execution(&self, req: &RevokeExecutionRequest) -> Result<Decided, PlanError> {
        let r = self.revoke_execution_inner(req).await;
        if let Err(e) = &r {
            self.audit_refusal(ChallengeKind::RevokeExecution, &req.version_id, &req.proof.challenge_id, &req.human, e).await;
        }
        r
    }

    async fn revoke_execution_inner(&self, req: &RevokeExecutionRequest) -> Result<Decided, PlanError> {
        check_uuid("version id", &req.version_id).map_err(store_error)?;
        check_human(&req.human)?;
        check_comment(ChallengeKind::RevokeExecution, &req.comment).map_err(from_decision)?;
        let mut client = self.store().client().await.map_err(store_error)?;
        let tx = client.transaction().await.map_err(db)?;
        let v = lock_version(&tx, &req.version_id).await?;
        check_challenge(&tx, &req.proof, ChallengeKind::RevokeExecution, &req.version_id, &req.human, &v).await?;
        let to = transition(ChallengeKind::RevokeExecution, &v.state).map_err(from_decision)?;
        let Some(auth) = open_auth(&tx, &req.version_id).await? else {
            return Err(refuse("PLAN_NO_OPEN_AUTH", "the version has no execution authorization to revoke"));
        };
        let payload = json!({
            "auth_id": auth, "version_id": req.version_id, "challenge_id": req.proof.challenge_id,
            "comment_sha256": content_sha256(&req.comment), "revoked_by": req.human.name, "gui_session_id": req.human.gui_session_id,
        });
        let audit_seq = append_audit(&tx, "plan.execution.revoked", Some(&req.version_id), "user", &req.human.name, &payload).await.map_err(store_error)?;
        use_challenge(&tx, &req.proof.challenge_id, "execution_event", &format!("{auth}:revoked")).await?;
        revoke_auth(&tx, &auth, &req.human, &req.proof.challenge_id, &req.comment, audit_seq).await?;
        push_state(&tx, &req.version_id, &v, to, &req.human, "execution_revoked", audit_seq).await?;
        tx.commit().await.map_err(db)?;
        Ok(Decided {
            version_id: req.version_id.clone(),
            kind: "revoke_execution".into(),
            state: to.into(),
            result_id: auth.clone(),
            audit_seq,
            revoked_auth_id: Some(auth),
        })
    }

    /// A refused attempt is evidence: an audit event in a transaction of its own. Best effort; the refusal is
    /// returned to the caller whether or not this succeeds.
    async fn audit_refusal(&self, kind: ChallengeKind, version_id: &str, challenge_id: &str, human: &Human, e: &PlanError) {
        if !audited(e.code) || check_uuid("version id", version_id).is_err() || check_uuid("challenge id", challenge_id).is_err() {
            return;
        }
        let Ok(mut client) = self.store().client().await else { return };
        let Ok(tx) = client.transaction().await else { return };
        let payload =
            json!({"kind": kind.as_str(), "version_id": version_id, "challenge_id": challenge_id, "code": e.code, "gui_session_id": human.gui_session_id});
        if append_audit(&tx, "plan.decision.refused", Some(version_id), "user", &human.name, &payload).await.is_ok() {
            // a commit that fails leaves nothing behind; the caller has its refusal anyway
            let _ = tx.commit().await;
        }
    }

    /// A `human_only` command was refused at a shared entry point (ADR 0017 A-4): an audit event and the
    /// minimal inbox event, in one transaction. Returns the audit sequence number.
    pub async fn record_human_only_refused(&self, command: &str, channel: &str, plan_id: Option<&str>) -> Result<i64, PlanError> {
        check_text("command", command, 1, 128).map_err(store_error)?;
        check_text("channel", channel, 1, 128).map_err(store_error)?;
        if let Some(p) = plan_id {
            check_uuid("plan id", p).map_err(store_error)?;
        }
        let inbox_id = uuid_v7()?;
        let mut client = self.store().client().await.map_err(store_error)?;
        let tx = client.transaction().await.map_err(db)?;
        let payload = json!({"command": command, "channel": channel, "plan_id": plan_id, "reason": "human_only"});
        let audit_seq = append_audit(&tx, "human_only.refused", plan_id, "system", channel, &payload).await.map_err(store_error)?;
        tx.execute(
            "INSERT INTO plan.inbox_event (id, kind, plan_id, command, channel, audit_seq) VALUES ($1::text::uuid, 'human_only_refused', $2::text::uuid, $3, $4, $5)",
            &[&inbox_id, &plan_id, &command, &channel, &audit_seq],
        )
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(audit_seq)
    }

    /// The decision state of a version (read only): state, whether the approval is valid, the open
    /// authorization, the decision history and the number of refused attempts.
    pub async fn decision_status(&self, version_id: &str) -> Result<Value, PlanError> {
        check_uuid("version id", version_id).map_err(store_error)?;
        // one snapshot: the head, the authorization and the history are read in one repeatable-read transaction, so a
        // revocation in another GUI session cannot fall between them
        let mut client = self.store().client().await.map_err(store_error)?;
        let client = client.build_transaction().isolation_level(tokio_postgres::IsolationLevel::RepeatableRead).read_only(true).start().await.map_err(db)?;
        let head = client
            .query_opt(
                "SELECT COALESCE((SELECT e.to_state FROM plan.version_state_event e WHERE e.version_id = v.id ORDER BY e.seq DESC LIMIT 1), 'draft') AS state, \
                 plan.valid_approval(v.id) AS valid, plan.open_execution_auth(v.id)::text AS auth, \
                 v.version_no = (SELECT max(w.version_no) FROM plan.plan_version w WHERE w.plan_id = v.plan_id) AS latest, \
                 (SELECT count(*) FROM plan.inbox_event WHERE kind = 'human_only_refused') AS refused \
                 FROM plan.plan_version v WHERE v.id = $1::text::uuid",
                &[&version_id],
            )
            .await
            .map_err(db)?;
        let Some(head) = head else { return Err(refuse("PLAN_NOT_FOUND", format!("no plan version {version_id}"))) };
        let auth_id: Option<String> = head.try_get("auth").map_err(db)?;
        let execution = match &auth_id {
            Some(id) => {
                let r = client
                    .query_one(
                        "SELECT allowed_scope, authorized_by, authorized_by_uid, (extract(epoch from at) * 1000)::bigint AS at_ms, \
                         (extract(epoch from expires_at) * 1000)::bigint AS expires_ms, (expires_at IS NOT NULL AND expires_at <= clock_timestamp()) AS expired \
                         FROM plan.execution_auth WHERE id = $1::text::uuid",
                        &[id],
                    )
                    .await
                    .map_err(db)?;
                json!({
                    "authId": id, "allowedScope": r.try_get::<_, Value>("allowed_scope").map_err(db)?,
                    "authorizedBy": r.try_get::<_, String>("authorized_by").map_err(db)?, "authorizedByUid": r.try_get::<_, i64>("authorized_by_uid").map_err(db)?,
                    "atMs": r.try_get::<_, i64>("at_ms").map_err(db)?, "expiresAtMs": r.try_get::<_, Option<i64>>("expires_ms").map_err(db)?,
                    "expired": r.try_get::<_, bool>("expired").map_err(db)?,
                    "claim": "reported by the agent, not authenticated",
                })
            }
            None => Value::Null,
        };
        let rows = client
            .query(
                "SELECT id::text AS id, kind, comment, decided_by, decided_by_uid, gui_session_id, audit_seq, (extract(epoch from at) * 1000)::bigint AS at_ms \
                 FROM plan.decision WHERE version_id = $1::text::uuid ORDER BY audit_seq DESC LIMIT 100",
                &[&version_id],
            )
            .await
            .map_err(db)?;
        let mut decisions = Vec::new();
        for r in &rows {
            decisions.push(json!({
                "id": r.try_get::<_, String>("id").map_err(db)?, "kind": r.try_get::<_, String>("kind").map_err(db)?,
                "comment": r.try_get::<_, String>("comment").map_err(db)?, "decidedBy": r.try_get::<_, String>("decided_by").map_err(db)?,
                "decidedByUid": r.try_get::<_, i64>("decided_by_uid").map_err(db)?, "guiSessionId": r.try_get::<_, String>("gui_session_id").map_err(db)?,
                "auditSeq": r.try_get::<_, i64>("audit_seq").map_err(db)?, "atMs": r.try_get::<_, i64>("at_ms").map_err(db)?,
                "identity": "OS user, not an authenticated person",
            }));
        }
        Ok(json!({
            "versionId": version_id, "state": head.try_get::<_, String>("state").map_err(db)?, "validApproval": head.try_get::<_, bool>("valid").map_err(db)?,
            "latestVersion": head.try_get::<_, bool>("latest").map_err(db)?, "execution": execution, "decisions": decisions,
            "refusedAttempts": head.try_get::<_, i64>("refused").map_err(db)?,
        }))
    }
}

fn kind_of(command: &str) -> Option<ChallengeKind> {
    match command {
        "plan.approve" => Some(ChallengeKind::Approve),
        "plan.request_changes" => Some(ChallengeKind::RequestChanges),
        "plan.reject" => Some(ChallengeKind::Reject),
        "plan.approval.revoke" => Some(ChallengeKind::Revoke),
        _ => None,
    }
}

fn scope_lines(p: &Value) -> Result<Vec<String>, PlanError> {
    let arr = p.get("allowedScope").and_then(Value::as_array).ok_or_else(|| bad("`allowedScope` must be a list of strings"))?;
    arr.iter().map(|v| v.as_str().map(str::to_owned).ok_or_else(|| bad("`allowedScope` must be a list of strings"))).collect()
}

fn proof(p: &Value) -> Result<Proof, PlanError> {
    Ok(Proof { challenge_id: text(p, "challengeId")?.to_owned(), token: text(p, "token")?.to_owned() })
}

/// The one JSON entry of the seven `human_only` Plan Review commands. **Only the engine's `human_only`
/// commands call it, and only on the GUI's own path** (`Session::execute_human`); it is not a method of
/// `cfa4-cli serve` or of the MCP server, and no `plan.*` method of those reaches it.
pub fn human_call(command: &str, p: &Value, human: &Human) -> Result<Value, PlanError> {
    check_human(human)?;
    let human = human.clone();
    match command {
        "plan.approval.begin" => {
            let kind = ChallengeKind::parse(text(p, "kind")?).ok_or_else(|| bad("`kind` is not a challenge kind"))?;
            let version_id = text(p, "versionId")?.to_owned();
            let token = new_token()?;
            let req = BeginRequest { challenge_id: uuid_v7()?, version_id, kind, token: token.clone(), human };
            run(|store| async move {
                let issued = store.plan().begin(&req).await?;
                let mut v = json!(issued);
                v["token"] = json!(token);
                Ok(v)
            })
        }
        "plan.execution.authorize" => {
            let req = AuthorizeRequest {
                auth_id: uuid_v7()?,
                version_id: text(p, "versionId")?.to_owned(),
                proof: proof(p)?,
                allowed_scope: scope_lines(p)?,
                expires_at_ms: match p.get("expiresAtMs") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(v.as_i64().ok_or_else(|| bad("`expiresAtMs` must be an integer"))?),
                },
                comment: opt_text(p, "comment")?.unwrap_or_default().to_owned(),
                human,
            };
            run(|store| async move { Ok(json!(store.plan().authorize(&req).await?)) })
        }
        "plan.execution.revoke" => {
            let req = RevokeExecutionRequest {
                version_id: text(p, "versionId")?.to_owned(),
                proof: proof(p)?,
                comment: opt_text(p, "comment")?.unwrap_or_default().to_owned(),
                human,
            };
            run(|store| async move { Ok(json!(store.plan().revoke_execution(&req).await?)) })
        }
        other => {
            let kind = kind_of(other).ok_or_else(|| bad(format!("`{other}` is not a Plan Review decision command")))?;
            let req = DecideRequest {
                decision_id: uuid_v7()?,
                version_id: text(p, "versionId")?.to_owned(),
                kind,
                proof: proof(p)?,
                comment: opt_text(p, "comment")?.unwrap_or_default().to_owned(),
                human,
            };
            run(|store| async move { Ok(json!(store.plan().decide(&req).await?)) })
        }
    }
}

/// Record a refused `human_only` call (ADR 0017 A-4); the shared entry point calls it through the engine's backend.
pub fn refused_call(command: &str, channel: &str) -> Result<Value, PlanError> {
    let (command, channel) = (command.to_owned(), channel.to_owned());
    run(|store| async move { Ok(json!({"auditSeq": store.plan().record_human_only_refused(&command, &channel, None).await?})) })
}

#[cfg(test)]
#[path = "plan_decision_tests.rs"]
mod tests;
