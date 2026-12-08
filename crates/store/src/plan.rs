//! The `plan` schema (Plan Review, PLR-F1): plans, immutable versions, sections, the state events and the
//! hash-chained audit trail. Plan: `docs/plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md` ch. 5.
//!
//! The store only records what [`cfa4_plan_review::validate_submission`] has accepted. A version is
//! never changed; its state is its last `version_state_event`. Ids are UUIDs chosen by the caller (UUIDv7).
//! No personal text goes into the audit chain, only hashes and ids.

use cfa4_plan_review::ValidatedPlan;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_postgres::Row;

use crate::{Store, StoreError, check_text, check_uuid};

/// Serialises the writers of the audit chain (a transaction-scoped advisory lock).
pub(crate) const CHAIN_LOCK: &str = "SELECT pg_advisory_xact_lock(4364101)";
const MAX_ROWS: i64 = 1_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitContext {
    pub plan_id: String,
    pub version_id: String,
    pub session_ref_id: String,
    pub project_ref: String,
    /// `dev`, `dev_import`, `film`, `script`, `edit` or `production`.
    pub plan_kind: String,
    /// Announced, not authenticated.
    pub agent_kind: String,
    pub agent_id: String,
    pub session_id: String,
    pub task_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submitted {
    pub plan_id: String,
    pub version_id: String,
    pub version_no: i32,
    pub state: String,
    pub audit_seq: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSummary {
    pub plan_id: String,
    pub version_id: String,
    pub version_no: i32,
    pub project_ref: String,
    pub plan_kind: String,
    pub title: String,
    pub state: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionRow {
    pub version_id: String,
    pub plan_id: String,
    pub version_no: i32,
    pub title: String,
    pub content: String,
    pub content_sha256: String,
    pub scope_sha256: String,
    pub meta: Value,
    pub author_kind: String,
    pub state: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionRow {
    pub seq: i32,
    pub key: String,
    pub level: i16,
    pub title: String,
    pub block_count: usize,
    pub blocks: Value,
}

pub struct PlanStore {
    pub(crate) store: Store,
}

pub(crate) const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const KINDS: &[&str] = &["dev", "dev_import", "film", "script", "edit", "production"];

pub(crate) fn corrupt(id: &str, e: impl std::fmt::Display) -> StoreError {
    StoreError::Corrupt { id: id.to_owned(), detail: e.to_string() }
}

fn chain_hash(event: &Value) -> Result<String, StoreError> {
    let h = cfa4_audit::event_hash(event).map_err(StoreError::query)?;
    Ok(cfa4_audit::to_hex(&h))
}

impl PlanStore {
    pub(crate) fn new(store: Store) -> Self {
        PlanStore { store }
    }

    /// Record a new plan with its first version, its sections, the `draft` and `in_review` state events and
    /// the audit event `plan.submitted`, in one transaction.
    pub async fn submit(&self, ctx: &SubmitContext, plan: &ValidatedPlan) -> Result<Submitted, StoreError> {
        for (name, v) in [("plan id", &ctx.plan_id), ("version id", &ctx.version_id), ("session ref id", &ctx.session_ref_id)] {
            check_uuid(name, v)?;
        }
        check_text("project ref", &ctx.project_ref, 1, 256)?;
        check_text("agent kind", &ctx.agent_kind, 1, 64)?;
        check_text("agent id", &ctx.agent_id, 1, 256)?;
        check_text("session id", &ctx.session_id, 1, 256)?;
        check_text("task id", &ctx.task_id, 0, 256)?;
        if !KINDS.contains(&ctx.plan_kind.as_str()) {
            return Err(StoreError::Query { detail: format!("unknown plan kind {}", ctx.plan_kind) });
        }
        let title = plan.fields.get("title").and_then(|f| f.value()).unwrap_or_default().to_owned();
        check_text("title", &title, 1, 512)?;
        let meta = serde_json::to_value(&plan.fields).map_err(StoreError::query)?;
        let actor = format!("{}:{}", ctx.agent_id, ctx.session_id);

        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO plan.plan (id, plan_kind, project_ref, title) VALUES ($1::text::uuid, $2, $3, $4)",
            &[&ctx.plan_id, &ctx.plan_kind, &ctx.project_ref, &title],
        )
        .await
        .map_err(StoreError::postgres)?;
        let row = tx
            .query_one(
                "INSERT INTO plan.agent_session_ref (id, agent_kind, agent_id, session_id, task_id, project_ref) \
                 VALUES ($1::text::uuid, $2, $3, $4, $5, $6) \
                 ON CONFLICT (agent_id, session_id, task_id) DO UPDATE SET last_seen_at = now() RETURNING id::text",
                &[&ctx.session_ref_id, &ctx.agent_kind, &ctx.agent_id, &ctx.session_id, &ctx.task_id, &ctx.project_ref],
            )
            .await
            .map_err(StoreError::postgres)?;
        let session_ref: String = row.try_get(0).map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO plan.plan_version (id, plan_id, version_no, title, content, content_sha256, scope_sha256, meta, author_kind, agent_session_ref_id) \
             VALUES ($1::text::uuid, $2::text::uuid, 1, $3, $4, $5, $6, $7, 'agent', $8::text::uuid)",
            &[&ctx.version_id, &ctx.plan_id, &title, &plan.content, &plan.content_sha256, &plan.scope_sha256, &meta, &session_ref],
        )
        .await
        .map_err(StoreError::postgres)?;
        for (seq, section) in plan.model.sections.iter().enumerate() {
            let seq = i32::try_from(seq).map_err(StoreError::query)?;
            let blocks = serde_json::to_value(&section.blocks).map_err(StoreError::query)?;
            tx.execute(
                "INSERT INTO plan.plan_section (version_id, seq, key, level, title, blocks) VALUES ($1::text::uuid, $2, $3, $4, $5, $6)",
                &[&ctx.version_id, &seq, &section.key, &i16::from(section.level), &section.title, &blocks],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        let payload = json!({
            "plan_id": ctx.plan_id, "version_id": ctx.version_id, "version_no": 1,
            "content_sha256": plan.content_sha256, "scope_sha256": plan.scope_sha256,
            "plan_kind": ctx.plan_kind, "project_ref": ctx.project_ref,
        });
        let audit_seq = append_audit(&tx, "plan.submitted", Some(&ctx.version_id), "agent", &actor, &payload).await?;
        for (seq, from, to) in [(1_i32, "none", "draft"), (2_i32, "draft", "in_review")] {
            tx.execute(
                "INSERT INTO plan.version_state_event (version_id, seq, from_state, to_state, actor_kind, actor_ref, reason, audit_seq) \
                 VALUES ($1::text::uuid, $2, $3, $4, 'agent', $5, 'submitted', $6)",
                &[&ctx.version_id, &seq, &from, &to, &actor, &audit_seq],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(Submitted { plan_id: ctx.plan_id.clone(), version_id: ctx.version_id.clone(), version_no: 1, state: "in_review".into(), audit_seq })
    }

    /// The latest version of each plan, newest first, optionally of one project.
    pub async fn list(&self, project_ref: Option<&str>) -> Result<Vec<PlanSummary>, StoreError> {
        if let Some(p) = project_ref {
            check_text("project ref", p, 1, 256)?;
        }
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT p.id::text AS plan_id, v.id::text AS version_id, v.version_no, p.project_ref, p.plan_kind, v.title, \
                 (SELECT e.to_state FROM plan.version_state_event e WHERE e.version_id = v.id ORDER BY e.seq DESC LIMIT 1) AS state, \
                 (extract(epoch from v.created_at) * 1000)::bigint AS created_ms \
                 FROM plan.plan p JOIN plan.plan_version v ON v.plan_id = p.id \
                 WHERE v.version_no = (SELECT max(version_no) FROM plan.plan_version WHERE plan_id = p.id) \
                 AND ($1::text IS NULL OR p.project_ref = $1) ORDER BY v.created_at DESC, p.id LIMIT $2",
                &[&project_ref, &MAX_ROWS],
            )
            .await
            .map_err(StoreError::postgres)?;
        rows.iter().map(summary_from).collect()
    }

    /// One version with its state, or `None`.
    pub async fn get(&self, version_id: &str) -> Result<Option<VersionRow>, StoreError> {
        check_uuid("version id", version_id)?;
        let client = self.store.client().await?;
        let row = client
            .query_opt(
                "SELECT v.id::text AS id, v.plan_id::text AS plan_id, v.version_no, v.title, v.content, v.content_sha256, v.scope_sha256, v.meta, v.author_kind, \
                 (SELECT e.to_state FROM plan.version_state_event e WHERE e.version_id = v.id ORDER BY e.seq DESC LIMIT 1) AS state, \
                 (extract(epoch from v.created_at) * 1000)::bigint AS created_ms FROM plan.plan_version v WHERE v.id = $1::text::uuid",
                &[&version_id],
            )
            .await
            .map_err(StoreError::postgres)?;
        row.as_ref().map(version_from).transpose()
    }

    /// The sections of a version in document order.
    pub async fn sections(&self, version_id: &str) -> Result<Vec<SectionRow>, StoreError> {
        check_uuid("version id", version_id)?;
        let client = self.store.client().await?;
        let rows = client
            .query("SELECT seq, key, level, title, blocks FROM plan.plan_section WHERE version_id = $1::text::uuid ORDER BY seq", &[&version_id])
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|r| {
                let get = |e: tokio_postgres::Error| corrupt(version_id, e);
                let blocks: Value = r.try_get("blocks").map_err(get)?;
                let block_count = blocks.as_array().map_or(0, Vec::len);
                Ok(SectionRow {
                    seq: r.try_get("seq").map_err(get)?,
                    key: r.try_get("key").map_err(get)?,
                    level: r.try_get("level").map_err(get)?,
                    title: r.try_get("title").map_err(get)?,
                    block_count,
                    blocks,
                })
            })
            .collect()
    }

    /// Walk the whole audit chain and return the number of events, or an error naming the first broken link.
    pub async fn verify_audit_chain(&self) -> Result<u64, StoreError> {
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT seq, prev_hash, hash, kind, subject_id::text AS subject_id, actor_kind, actor_ref, payload, at_ms FROM plan.audit_event ORDER BY seq",
                &[],
            )
            .await
            .map_err(StoreError::postgres)?;
        let mut prev = GENESIS.to_owned();
        let mut n = 0u64;
        for r in &rows {
            let get = |e: tokio_postgres::Error| StoreError::Corrupt { id: "plan.audit_event".into(), detail: e.to_string() };
            let seq: i64 = r.try_get("seq").map_err(get)?;
            let stored_prev: String = r.try_get("prev_hash").map_err(get)?;
            let stored: String = r.try_get("hash").map_err(get)?;
            let event = event_json(
                seq,
                &stored_prev,
                &r.try_get::<_, String>("kind").map_err(get)?,
                r.try_get::<_, Option<String>>("subject_id").map_err(get)?.as_deref(),
                &r.try_get::<_, String>("actor_kind").map_err(get)?,
                &r.try_get::<_, String>("actor_ref").map_err(get)?,
                &r.try_get::<_, Value>("payload").map_err(get)?,
                r.try_get("at_ms").map_err(get)?,
            );
            if stored_prev != prev || chain_hash(&event)? != stored {
                return Err(StoreError::Corrupt { id: format!("plan.audit_event#{seq}"), detail: "audit chain broken".into() });
            }
            prev = stored;
            n += 1;
        }
        Ok(n)
    }
}

#[allow(clippy::too_many_arguments)]
fn event_json(seq: i64, prev: &str, kind: &str, subject: Option<&str>, actor_kind: &str, actor_ref: &str, payload: &Value, at_ms: i64) -> Value {
    json!({"seq": seq, "prev_hash": prev, "kind": kind, "subject_id": subject, "actor_kind": actor_kind, "actor_ref": actor_ref, "payload": payload, "at_ms": at_ms})
}

pub(crate) async fn append_audit(
    tx: &tokio_postgres::Transaction<'_>,
    kind: &str,
    subject: Option<&str>,
    actor_kind: &str,
    actor_ref: &str,
    payload: &Value,
) -> Result<i64, StoreError> {
    check_text("audit actor", actor_ref, 1, 256)?;
    tx.execute(CHAIN_LOCK, &[]).await.map_err(StoreError::postgres)?;
    let last = tx.query_opt("SELECT seq, hash FROM plan.audit_event ORDER BY seq DESC LIMIT 1", &[]).await.map_err(StoreError::postgres)?;
    let (seq, prev) = match last {
        Some(r) => {
            let s: i64 = r.try_get(0).map_err(StoreError::postgres)?;
            let h: String = r.try_get(1).map_err(StoreError::postgres)?;
            (s + 1, h)
        }
        None => (1, GENESIS.to_owned()),
    };
    let at: i64 = tx
        .query_one("SELECT (extract(epoch from clock_timestamp()) * 1000)::bigint", &[])
        .await
        .map_err(StoreError::postgres)?
        .try_get(0)
        .map_err(StoreError::postgres)?;
    let hash = chain_hash(&event_json(seq, &prev, kind, subject, actor_kind, actor_ref, payload, at))?;
    tx.execute(
        "INSERT INTO plan.audit_event (seq, prev_hash, hash, kind, subject_id, actor_kind, actor_ref, payload, at_ms) \
         VALUES ($1, $2, $3, $4, $5::text::uuid, $6, $7, $8, $9)",
        &[&seq, &prev, &hash, &kind, &subject, &actor_kind, &actor_ref, payload, &at],
    )
    .await
    .map_err(StoreError::postgres)?;
    Ok(seq)
}

fn summary_from(row: &Row) -> Result<PlanSummary, StoreError> {
    let plan_id: String = row.try_get("plan_id").map_err(StoreError::postgres)?;
    let get = |e: tokio_postgres::Error| corrupt(&plan_id, e);
    Ok(PlanSummary {
        version_id: row.try_get("version_id").map_err(get)?,
        version_no: row.try_get("version_no").map_err(get)?,
        project_ref: row.try_get("project_ref").map_err(get)?,
        plan_kind: row.try_get("plan_kind").map_err(get)?,
        title: row.try_get("title").map_err(get)?,
        state: row.try_get::<_, Option<String>>("state").map_err(get)?.unwrap_or_else(|| "draft".into()),
        created_at: row.try_get("created_ms").map_err(get)?,
        plan_id,
    })
}

fn version_from(row: &Row) -> Result<VersionRow, StoreError> {
    let id: String = row.try_get("id").map_err(StoreError::postgres)?;
    let get = |e: tokio_postgres::Error| corrupt(&id, e);
    Ok(VersionRow {
        plan_id: row.try_get("plan_id").map_err(get)?,
        version_no: row.try_get("version_no").map_err(get)?,
        title: row.try_get("title").map_err(get)?,
        content: row.try_get("content").map_err(get)?,
        content_sha256: row.try_get("content_sha256").map_err(get)?,
        scope_sha256: row.try_get("scope_sha256").map_err(get)?,
        meta: row.try_get("meta").map_err(get)?,
        author_kind: row.try_get("author_kind").map_err(get)?,
        state: row.try_get::<_, Option<String>>("state").map_err(get)?.unwrap_or_else(|| "draft".into()),
        created_at: row.try_get("created_ms").map_err(get)?,
        version_id: id,
    })
}

// not `plan/tests.rs`: the repository's `.gitignore` ignores every directory named `plan`
#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "plan_annot_tests.rs"]
mod annot_tests;
