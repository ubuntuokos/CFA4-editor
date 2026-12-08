//! Annotations, revisions and versions of the `plan` schema (Plan Review, PLR-F2).
//! Plan: `docs/plans/CFA4-DEV-PLANNOTATOR-001-F2-RESZLETTERV.md` ch. 3.4-3.7.
//!
//! Everything here only inserts. A note's state is its last event, its text its last revision, its
//! place in a later version its last link row. The audit chain gets hashes and ids, never the text.

use std::collections::BTreeMap;

use cfa4_plan_review::{
    Anchor, Block, BlockModel, Outcome, PlanDiff, PlanSubmission, Section, ValidatedPlan, diff_plans, make_anchor, nfc, reanchor, validate_submission,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::plan::{PlanStore, append_audit, corrupt};
use crate::{StoreError, check_text, check_uuid};

/// Annotation kinds (F0 plan ch. 7).
pub const KINDS: &[&str] =
    &["comment", "correction", "missing_requirement", "scope_violation", "risk", "question", "blocking_issue", "acceptance_change", "dependency", "decision"];
const MAX_TEXT: usize = 16_384;

fn hex_sha256(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn refused(code: &str, detail: impl std::fmt::Display) -> StoreError {
    StoreError::Query { detail: format!("{code}: {detail}") }
}

fn off(n: usize) -> Result<i32, StoreError> {
    i32::try_from(n).map_err(StoreError::query)
}

fn usz(n: i32) -> usize {
    usize::try_from(n).unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotateContext {
    pub annotation_id: String,
    pub version_id: String,
    pub section_key: String,
    pub kind: String,
    /// Scalar-value offsets in the canonical text of the section.
    pub start: usize,
    pub end: usize,
    pub author_ref: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Annotated {
    pub annotation_id: String,
    pub anchor: Anchor,
    pub audit_seq: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventContext {
    pub annotation_id: String,
    /// `addressed`, `resolved`, `withdrawn` or `deleted`.
    pub event: String,
    /// `none`, `accepted`, `rejected` or `deferred`.
    pub resolution: String,
    pub agent_response: Option<String>,
    pub actor_kind: String,
    pub actor_ref: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationRow {
    pub annotation_id: String,
    pub version_id: String,
    pub kind: String,
    pub author_ref: String,
    pub state: String,
    pub resolution: String,
    pub agent_response: Option<String>,
    pub body: String,
    pub revisions: i32,
    /// Section and offsets in the version asked for (the original place, or the last link).
    pub section_key: String,
    pub start: Option<i32>,
    pub end: Option<i32>,
    pub exact: String,
    /// `original`, `carried`, `needs_reanchor`, `orphaned` or `reanchored_by_user`.
    pub outcome: String,
    pub candidates: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviseContext {
    pub plan_id: String,
    pub new_version_id: String,
    pub session_ref_id: String,
    pub based_on_version_id: String,
    pub agent_kind: String,
    pub agent_id: String,
    pub session_id: String,
    pub task_id: String,
    pub change_summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revised {
    pub plan_id: String,
    pub version_id: String,
    pub version_no: i32,
    pub state: String,
    pub reanchored: Vec<(String, Outcome)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub version_id: String,
    pub version_no: i32,
    pub title: String,
    pub state: String,
    pub author_kind: String,
    pub based_on_version_id: Option<String>,
    pub change_summary: Option<String>,
    pub created_at: i64,
}

async fn load_model(tx: &tokio_postgres::Transaction<'_>, version_id: &str) -> Result<BlockModel, StoreError> {
    let rows = tx
        .query("SELECT key, level, title, blocks FROM plan.plan_section WHERE version_id = $1::text::uuid ORDER BY seq", &[&version_id])
        .await
        .map_err(StoreError::postgres)?;
    let mut sections = Vec::with_capacity(rows.len());
    for r in &rows {
        let get = |e: tokio_postgres::Error| corrupt(version_id, e);
        let blocks: Value = r.try_get("blocks").map_err(get)?;
        let blocks: Vec<Block> = serde_json::from_value(blocks).map_err(|e| corrupt(version_id, e))?;
        let level: i16 = r.try_get("level").map_err(get)?;
        sections.push(Section {
            key: r.try_get("key").map_err(get)?,
            level: u8::try_from(level).map_err(|e| corrupt(version_id, e))?,
            title: r.try_get("title").map_err(get)?,
            blocks,
        });
    }
    Ok(BlockModel { sections, truncated: false })
}

async fn insert_version_rows(tx: &tokio_postgres::Transaction<'_>, version_id: &str, sections: &[Section]) -> Result<(), StoreError> {
    for (seq, section) in sections.iter().enumerate() {
        let seq = off(seq)?;
        let blocks = serde_json::to_value(&section.blocks).map_err(StoreError::query)?;
        tx.execute(
            "INSERT INTO plan.plan_section (version_id, seq, key, level, title, blocks) VALUES ($1::text::uuid, $2, $3, $4, $5, $6)",
            &[&version_id, &seq, &section.key, &i16::from(section.level), &section.title, &blocks],
        )
        .await
        .map_err(StoreError::postgres)?;
    }
    Ok(())
}

impl PlanStore {
    /// A new annotation on a version: anchor, first revision and the `opened` event, one transaction.
    pub async fn annotate(&self, c: &AnnotateContext) -> Result<Annotated, StoreError> {
        check_uuid("annotation id", &c.annotation_id)?;
        check_uuid("version id", &c.version_id)?;
        check_text("author", &c.author_ref, 1, 256)?;
        check_text("annotation text", &c.body, 1, MAX_TEXT)?;
        if !KINDS.contains(&c.kind.as_str()) {
            return Err(refused("ANNOTATION_KIND_UNKNOWN", &c.kind));
        }
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let plan_id: String = tx
            .query_opt("SELECT plan_id::text FROM plan.plan_version WHERE id = $1::text::uuid", &[&c.version_id])
            .await
            .map_err(StoreError::postgres)?
            .ok_or_else(|| refused("VERSION_NOT_FOUND", &c.version_id))?
            .try_get(0)
            .map_err(StoreError::postgres)?;
        let model = load_model(&tx, &c.version_id).await?;
        let section = model.sections.iter().find(|s| s.key == c.section_key).ok_or_else(|| refused("SECTION_NOT_FOUND", &c.section_key))?;
        let anchor = make_anchor(section, c.start, c.end).map_err(StoreError::query)?;
        let (start, end) = (off(anchor.start)?, off(anchor.end)?);
        let payload = json!({
            "annotation_id": c.annotation_id, "version_id": c.version_id, "kind": c.kind,
            "section_key": anchor.section_key, "text_hash": anchor.text_hash, "body_sha256": hex_sha256(&c.body),
        });
        let audit_seq = append_audit(&tx, "plan.annotation.created", Some(&c.annotation_id), "user", &c.author_ref, &payload).await?;
        tx.execute(
            "INSERT INTO plan.annotation (id, plan_id, version_id, section_key, kind, anchor_exact, anchor_prefix, anchor_suffix, text_hash, start_offset, end_offset, author_kind, author_ref) \
             VALUES ($1::text::uuid, $2::text::uuid, $3::text::uuid, $4, $5, $6, $7, $8, $9, $10, $11, 'user', $12)",
            &[&c.annotation_id, &plan_id, &c.version_id, &anchor.section_key, &c.kind, &anchor.exact, &anchor.prefix, &anchor.suffix, &anchor.text_hash, &start, &end, &c.author_ref],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO plan.annotation_revision (annotation_id, rev_no, body, edited_by, audit_seq) VALUES ($1::text::uuid, 1, $2, $3, $4)",
            &[&c.annotation_id, &c.body, &c.author_ref, &audit_seq],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO plan.annotation_event (annotation_id, seq, event, actor_kind, actor_ref, audit_seq) VALUES ($1::text::uuid, 1, 'opened', 'user', $2, $3)",
            &[&c.annotation_id, &c.author_ref, &audit_seq],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(Annotated { annotation_id: c.annotation_id.clone(), anchor, audit_seq })
    }

    /// An edit is a new revision; the old text stays. Refused after deletion.
    pub async fn edit_annotation(&self, annotation_id: &str, body: &str, editor: &str) -> Result<i32, StoreError> {
        check_uuid("annotation id", annotation_id)?;
        check_text("annotation text", body, 1, MAX_TEXT)?;
        check_text("editor", editor, 1, 256)?;
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let state = last_state(&tx, annotation_id).await?;
        if state == "deleted" {
            return Err(refused("ANNOTATION_DELETED", annotation_id));
        }
        let rev: i32 = tx
            .query_one("SELECT coalesce(max(rev_no), 0) + 1 FROM plan.annotation_revision WHERE annotation_id = $1::text::uuid", &[&annotation_id])
            .await
            .map_err(StoreError::postgres)?
            .try_get(0)
            .map_err(StoreError::postgres)?;
        let payload = json!({"annotation_id": annotation_id, "rev_no": rev, "body_sha256": hex_sha256(body)});
        let audit_seq = append_audit(&tx, "plan.annotation.edited", Some(annotation_id), "user", editor, &payload).await?;
        tx.execute(
            "INSERT INTO plan.annotation_revision (annotation_id, rev_no, body, edited_by, audit_seq) VALUES ($1::text::uuid, $2, $3, $4, $5)",
            &[&annotation_id, &rev, &body, &editor, &audit_seq],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(rev)
    }

    /// Add a state event: `addressed` (an agent answered), `resolved`, `withdrawn`, or `deleted` (tombstone).
    /// Only a user resolves, withdraws or deletes. Nothing follows `deleted`; only `deleted` follows
    /// `resolved` or `withdrawn`.
    pub async fn annotation_event(&self, c: &EventContext) -> Result<i64, StoreError> {
        check_uuid("annotation id", &c.annotation_id)?;
        check_text("actor", &c.actor_ref, 1, 256)?;
        if !["addressed", "resolved", "withdrawn", "deleted"].contains(&c.event.as_str()) {
            return Err(refused("ANNOTATION_EVENT_UNKNOWN", &c.event));
        }
        if !["none", "accepted", "rejected", "deferred"].contains(&c.resolution.as_str()) {
            return Err(refused("ANNOTATION_RESOLUTION_UNKNOWN", &c.resolution));
        }
        if !["user", "agent", "system"].contains(&c.actor_kind.as_str()) {
            return Err(refused("ACTOR_KIND_UNKNOWN", &c.actor_kind));
        }
        if c.event != "addressed" && c.actor_kind != "user" {
            return Err(refused("ANNOTATION_USER_ONLY", format!("only a user may {} an annotation", c.event)));
        }
        if let Some(r) = &c.agent_response {
            check_text("agent response", r, 1, MAX_TEXT)?;
            if c.event != "addressed" {
                return Err(refused("AGENT_RESPONSE_ONLY_ON_ADDRESSED", &c.event));
            }
        }
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let state = last_state(&tx, &c.annotation_id).await?;
        let allowed = match state.as_str() {
            "deleted" => false,
            "resolved" | "withdrawn" => c.event == "deleted",
            _ => true,
        };
        if !allowed {
            return Err(refused("ANNOTATION_STATE", format!("{} after {state}", c.event)));
        }
        let seq: i32 = tx
            .query_one("SELECT coalesce(max(seq), 0) + 1 FROM plan.annotation_event WHERE annotation_id = $1::text::uuid", &[&c.annotation_id])
            .await
            .map_err(StoreError::postgres)?
            .try_get(0)
            .map_err(StoreError::postgres)?;
        let payload = json!({
            "annotation_id": c.annotation_id, "event": c.event, "resolution": c.resolution,
            "agent_response_sha256": c.agent_response.as_deref().map(hex_sha256),
        });
        let kind = format!("plan.annotation.{}", c.event);
        let audit_seq = append_audit(&tx, &kind, Some(&c.annotation_id), &c.actor_kind, &c.actor_ref, &payload).await?;
        tx.execute(
            "INSERT INTO plan.annotation_event (annotation_id, seq, event, resolution, agent_response, actor_kind, actor_ref, audit_seq) \
             VALUES ($1::text::uuid, $2, $3, $4, $5, $6, $7, $8)",
            &[&c.annotation_id, &seq, &c.event, &c.resolution, &c.agent_response, &c.actor_kind, &c.actor_ref, &audit_seq],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(audit_seq)
    }

    /// The annotations as seen in one version: the ones made on it and the ones linked to it. Deleted
    /// ones are left out unless `include_deleted`.
    pub async fn annotations(&self, version_id: &str, include_deleted: bool) -> Result<Vec<AnnotationRow>, StoreError> {
        check_uuid("version id", version_id)?;
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT a.id::text AS id, a.version_id::text AS version_id, a.kind, a.author_ref, a.anchor_exact, \
                   ev.event AS state, ev.resolution, ev.agent_response, \
                   (SELECT r.body FROM plan.annotation_revision r WHERE r.annotation_id = a.id ORDER BY r.rev_no DESC LIMIT 1) AS body, \
                   (SELECT count(*)::int FROM plan.annotation_revision r WHERE r.annotation_id = a.id) AS revisions, \
                   coalesce(l.section_key, a.section_key) AS section_key, \
                   CASE WHEN l.annotation_id IS NULL THEN a.start_offset ELSE l.start_offset END AS start_offset, \
                   CASE WHEN l.annotation_id IS NULL THEN a.end_offset ELSE l.end_offset END AS end_offset, \
                   coalesce(l.outcome, 'original') AS outcome, coalesce(l.candidates, '[]'::jsonb) AS candidates \
                 FROM plan.annotation a \
                 JOIN LATERAL (SELECT e.event, e.resolution, \
                     (SELECT x.agent_response FROM plan.annotation_event x WHERE x.annotation_id = a.id AND x.agent_response IS NOT NULL ORDER BY x.seq DESC LIMIT 1) AS agent_response \
                     FROM plan.annotation_event e WHERE e.annotation_id = a.id ORDER BY e.seq DESC LIMIT 1) ev ON true \
                 LEFT JOIN LATERAL (SELECT * FROM plan.annotation_link k WHERE k.annotation_id = a.id AND k.to_version_id = $1::text::uuid ORDER BY k.seq DESC LIMIT 1) l ON true \
                 WHERE (a.version_id = $1::text::uuid OR l.annotation_id IS NOT NULL) AND ($2 OR ev.event <> 'deleted') \
                 ORDER BY a.created_at, a.id",
                &[&version_id, &include_deleted],
            )
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|r| {
                let id: String = r.try_get("id").map_err(StoreError::postgres)?;
                let get = |e: tokio_postgres::Error| corrupt(&id, e);
                Ok(AnnotationRow {
                    version_id: r.try_get("version_id").map_err(get)?,
                    kind: r.try_get("kind").map_err(get)?,
                    author_ref: r.try_get("author_ref").map_err(get)?,
                    state: r.try_get("state").map_err(get)?,
                    resolution: r.try_get("resolution").map_err(get)?,
                    agent_response: r.try_get("agent_response").map_err(get)?,
                    body: r.try_get("body").map_err(get)?,
                    revisions: r.try_get("revisions").map_err(get)?,
                    section_key: r.try_get::<_, Option<String>>("section_key").map_err(get)?.unwrap_or_default(),
                    start: r.try_get("start_offset").map_err(get)?,
                    end: r.try_get("end_offset").map_err(get)?,
                    exact: r.try_get("anchor_exact").map_err(get)?,
                    outcome: r.try_get("outcome").map_err(get)?,
                    candidates: r.try_get("candidates").map_err(get)?,
                    annotation_id: id,
                })
            })
            .collect()
    }

    /// The versions of a plan, oldest first.
    pub async fn versions(&self, plan_id: &str) -> Result<Vec<VersionInfo>, StoreError> {
        check_uuid("plan id", plan_id)?;
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT v.id::text AS id, v.version_no, v.title, v.author_kind, v.based_on_version_id::text AS based_on, v.change_summary, \
                 (SELECT e.to_state FROM plan.version_state_event e WHERE e.version_id = v.id ORDER BY e.seq DESC LIMIT 1) AS state, \
                 (extract(epoch from v.created_at) * 1000)::bigint AS created_ms \
                 FROM plan.plan_version v WHERE v.plan_id = $1::text::uuid ORDER BY v.version_no",
                &[&plan_id],
            )
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|r| {
                let id: String = r.try_get("id").map_err(StoreError::postgres)?;
                let get = |e: tokio_postgres::Error| corrupt(&id, e);
                Ok(VersionInfo {
                    version_no: r.try_get("version_no").map_err(get)?,
                    title: r.try_get("title").map_err(get)?,
                    state: r.try_get::<_, Option<String>>("state").map_err(get)?.unwrap_or_else(|| "draft".into()),
                    author_kind: r.try_get("author_kind").map_err(get)?,
                    based_on_version_id: r.try_get("based_on").map_err(get)?,
                    change_summary: r.try_get("change_summary").map_err(get)?,
                    created_at: r.try_get("created_ms").map_err(get)?,
                    version_id: id,
                })
            })
            .collect()
    }

    /// A new version of a plan. `based_on_version_id` must be the latest version (else
    /// `REVISE_STALE_BASE`); the open annotations are re-anchored in the same transaction; the new
    /// version is `draft` then `in_review` and inherits no state. Any failure leaves nothing behind.
    pub async fn revise(&self, c: &ReviseContext, plan: &ValidatedPlan) -> Result<Revised, StoreError> {
        for (n, v) in [("plan id", &c.plan_id), ("version id", &c.new_version_id), ("session ref id", &c.session_ref_id), ("based on", &c.based_on_version_id)]
        {
            check_uuid(n, v)?;
        }
        check_text("agent kind", &c.agent_kind, 1, 64)?;
        check_text("agent id", &c.agent_id, 1, 256)?;
        check_text("session id", &c.session_id, 1, 256)?;
        check_text("task id", &c.task_id, 0, 256)?;
        if c.change_summary.trim().is_empty() {
            return Err(refused("CHANGE_SUMMARY_REQUIRED", "a revision needs a change summary"));
        }
        check_text("change summary", &c.change_summary, 1, MAX_TEXT)?;
        let title = plan.fields.get("title").and_then(|f| f.value()).unwrap_or_default().to_owned();
        check_text("title", &title, 1, 512)?;
        let meta = serde_json::to_value(&plan.fields).map_err(StoreError::query)?;
        let actor = format!("{}:{}", c.agent_id, c.session_id);

        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        tx.execute("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 4364102))", &[&c.plan_id]).await.map_err(StoreError::postgres)?;
        let latest = tx
            .query_opt("SELECT id::text, version_no FROM plan.plan_version WHERE plan_id = $1::text::uuid ORDER BY version_no DESC LIMIT 1", &[&c.plan_id])
            .await
            .map_err(StoreError::postgres)?
            .ok_or_else(|| refused("PLAN_NOT_FOUND", &c.plan_id))?;
        let (latest_id, latest_no): (String, i32) = (latest.try_get(0).map_err(StoreError::postgres)?, latest.try_get(1).map_err(StoreError::postgres)?);
        if latest_id != c.based_on_version_id {
            return Err(refused("REVISE_STALE_BASE", format!("the latest version is {latest_id}, not {}", c.based_on_version_id)));
        }
        let session_ref: String = tx
            .query_one(
                "INSERT INTO plan.agent_session_ref (id, agent_kind, agent_id, session_id, task_id, project_ref) \
                 SELECT $1::text::uuid, $2, $3, $4, $5, project_ref FROM plan.plan WHERE id = $6::text::uuid \
                 ON CONFLICT (agent_id, session_id, task_id) DO UPDATE SET last_seen_at = now() RETURNING id::text",
                &[&c.session_ref_id, &c.agent_kind, &c.agent_id, &c.session_id, &c.task_id, &c.plan_id],
            )
            .await
            .map_err(StoreError::postgres)?
            .try_get(0)
            .map_err(StoreError::postgres)?;
        let version_no = latest_no + 1;
        tx.execute(
            "INSERT INTO plan.plan_version (id, plan_id, version_no, based_on_version_id, title, content, content_sha256, scope_sha256, meta, author_kind, agent_session_ref_id, change_summary) \
             VALUES ($1::text::uuid, $2::text::uuid, $3, $4::text::uuid, $5, $6, $7, $8, $9, 'agent', $10::text::uuid, $11)",
            &[&c.new_version_id, &c.plan_id, &version_no, &c.based_on_version_id, &title, &plan.content, &plan.content_sha256, &plan.scope_sha256, &meta, &session_ref, &c.change_summary],
        )
        .await
        .map_err(StoreError::postgres)?;
        insert_version_rows(&tx, &c.new_version_id, &plan.model.sections).await?;
        let payload = json!({
            "plan_id": c.plan_id, "version_id": c.new_version_id, "version_no": version_no, "based_on_version_id": c.based_on_version_id,
            "content_sha256": plan.content_sha256, "scope_sha256": plan.scope_sha256, "change_summary_sha256": hex_sha256(&c.change_summary),
        });
        let audit_seq = append_audit(&tx, "plan.revised", Some(&c.new_version_id), "agent", &actor, &payload).await?;
        for (seq, from, to) in [(1_i32, "none", "draft"), (2_i32, "draft", "in_review")] {
            tx.execute(
                "INSERT INTO plan.version_state_event (version_id, seq, from_state, to_state, actor_kind, actor_ref, reason, audit_seq) \
                 VALUES ($1::text::uuid, $2, $3, $4, 'agent', $5, 'revised', $6)",
                &[&c.new_version_id, &seq, &from, &to, &actor, &audit_seq],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        let reanchored = reanchor_open(&tx, &c.plan_id, &c.based_on_version_id, &c.new_version_id, &plan.model, &actor).await?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(Revised { plan_id: c.plan_id.clone(), version_id: c.new_version_id.clone(), version_no, state: "in_review".into(), reanchored })
    }

    /// The user confirms a new place for an annotation that `needs_reanchor` or is `orphaned`. The
    /// text there must equal the original selection (NFC); the confirmation is a new link row.
    pub async fn reanchor_by_user(
        &self,
        annotation_id: &str,
        to_version_id: &str,
        section_key: &str,
        start: usize,
        end: usize,
        actor: &str,
    ) -> Result<i64, StoreError> {
        check_uuid("annotation id", annotation_id)?;
        check_uuid("version id", to_version_id)?;
        check_text("actor", actor, 1, 256)?;
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let row = tx
            .query_opt("SELECT anchor_exact FROM plan.annotation WHERE id = $1::text::uuid", &[&annotation_id])
            .await
            .map_err(StoreError::postgres)?
            .ok_or_else(|| refused("ANNOTATION_NOT_FOUND", annotation_id))?;
        let original: String = row.try_get(0).map_err(StoreError::postgres)?;
        if last_state(&tx, annotation_id).await? == "deleted" {
            return Err(refused("ANNOTATION_DELETED", annotation_id));
        }
        let last = tx
            .query_opt(
                "SELECT seq, outcome FROM plan.annotation_link WHERE annotation_id = $1::text::uuid AND to_version_id = $2::text::uuid ORDER BY seq DESC LIMIT 1",
                &[&annotation_id, &to_version_id],
            )
            .await
            .map_err(StoreError::postgres)?
            .ok_or_else(|| refused("REANCHOR_NOT_PENDING", "the annotation was not carried to this version"))?;
        let (seq, outcome): (i32, String) = (last.try_get(0).map_err(StoreError::postgres)?, last.try_get(1).map_err(StoreError::postgres)?);
        if outcome != "needs_reanchor" && outcome != "orphaned" {
            return Err(refused("REANCHOR_NOT_PENDING", format!("the last outcome is {outcome}")));
        }
        let model = load_model(&tx, to_version_id).await?;
        let section = model.sections.iter().find(|s| s.key == section_key).ok_or_else(|| refused("SECTION_NOT_FOUND", section_key))?;
        let anchor = make_anchor(section, start, end).map_err(StoreError::query)?;
        if nfc(&anchor.exact) != nfc(&original) {
            return Err(refused("REANCHOR_TEXT_MISMATCH", "the chosen text is not the original selection"));
        }
        let (s, e) = (off(anchor.start)?, off(anchor.end)?);
        let payload = json!({"annotation_id": annotation_id, "to_version_id": to_version_id, "outcome": "reanchored_by_user", "section_key": section_key});
        let audit_seq = append_audit(&tx, "plan.annotation.reanchored", Some(annotation_id), "user", actor, &payload).await?;
        tx.execute(
            "INSERT INTO plan.annotation_link (annotation_id, to_version_id, seq, outcome, section_key, start_offset, end_offset, audit_seq) \
             VALUES ($1::text::uuid, $2::text::uuid, $3, 'reanchored_by_user', $4, $5, $6, $7)",
            &[&annotation_id, &to_version_id, &(seq + 1), &section_key, &s, &e, &audit_seq],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(audit_seq)
    }

    /// The diff of two versions of the same plan, computed from the stored content (never stored).
    pub async fn diff(&self, from_version_id: &str, to_version_id: &str) -> Result<PlanDiff, StoreError> {
        let a = self.validated(from_version_id).await?;
        let b = self.validated(to_version_id).await?;
        if a.0 != b.0 {
            return Err(refused("DIFF_DIFFERENT_PLANS", "the two versions belong to different plans"));
        }
        Ok(diff_plans(&a.1, &b.1))
    }

    async fn validated(&self, version_id: &str) -> Result<(String, ValidatedPlan), StoreError> {
        check_uuid("version id", version_id)?;
        let client = self.store.client().await?;
        let row = client
            .query_opt("SELECT plan_id::text, content, meta, content_sha256, scope_sha256 FROM plan.plan_version WHERE id = $1::text::uuid", &[&version_id])
            .await
            .map_err(StoreError::postgres)?
            .ok_or_else(|| refused("VERSION_NOT_FOUND", version_id))?;
        let get = |e: tokio_postgres::Error| corrupt(version_id, e);
        let plan_id: String = row.try_get(0).map_err(get)?;
        let content: String = row.try_get(1).map_err(get)?;
        let meta: Value = row.try_get(2).map_err(get)?;
        let (csha, ssha): (String, String) = (row.try_get(3).map_err(get)?, row.try_get(4).map_err(get)?);
        let mut fields = BTreeMap::new();
        for (k, v) in meta.as_object().ok_or_else(|| corrupt(version_id, "meta is not an object"))? {
            if let Some(s) = v.as_str().filter(|s| *s != "Not Provided") {
                fields.insert(k.clone(), s.to_owned());
            }
        }
        let plan = validate_submission(&PlanSubmission { content, fields }).map_err(|e| corrupt(version_id, e))?;
        if plan.content_sha256 != csha || plan.scope_sha256 != ssha {
            return Err(corrupt(version_id, "stored hashes do not match the stored content"));
        }
        Ok((plan_id, plan))
    }
}

async fn last_state(tx: &tokio_postgres::Transaction<'_>, annotation_id: &str) -> Result<String, StoreError> {
    let row = tx
        .query_opt("SELECT event FROM plan.annotation_event WHERE annotation_id = $1::text::uuid ORDER BY seq DESC LIMIT 1", &[&annotation_id])
        .await
        .map_err(StoreError::postgres)?
        .ok_or_else(|| refused("ANNOTATION_NOT_FOUND", annotation_id))?;
    row.try_get(0).map_err(StoreError::postgres)
}

/// Carry every open annotation of the plan from `from` to the new version. The place to follow is the
/// last carried or user-confirmed link in `from`, else the original anchor.
async fn reanchor_open(
    tx: &tokio_postgres::Transaction<'_>,
    plan_id: &str,
    from: &str,
    to: &str,
    new_model: &BlockModel,
    actor: &str,
) -> Result<Vec<(String, Outcome)>, StoreError> {
    let rows = tx
        .query(
            "SELECT a.id::text AS id, a.version_id::text AS version_id, a.section_key, a.anchor_exact, a.anchor_prefix, a.anchor_suffix, a.text_hash, a.start_offset, a.end_offset, \
                    l.outcome, l.section_key AS l_section, l.start_offset AS l_start, l.end_offset AS l_end \
             FROM plan.annotation a \
             JOIN LATERAL (SELECT e.event FROM plan.annotation_event e WHERE e.annotation_id = a.id ORDER BY e.seq DESC LIMIT 1) ev ON ev.event IN ('opened', 'addressed') \
             LEFT JOIN LATERAL (SELECT * FROM plan.annotation_link k WHERE k.annotation_id = a.id AND k.to_version_id = $2::text::uuid ORDER BY k.seq DESC LIMIT 1) l ON true \
             WHERE a.plan_id = $1::text::uuid ORDER BY a.created_at, a.id",
            &[&plan_id, &from],
        )
        .await
        .map_err(StoreError::postgres)?;
    let mut old_model: Option<BlockModel> = None;
    let mut out = Vec::new();
    for r in &rows {
        let id: String = r.try_get("id").map_err(StoreError::postgres)?;
        let get = |e: tokio_postgres::Error| corrupt(&id, e);
        let origin: String = r.try_get("version_id").map_err(get)?;
        let link_outcome: Option<String> = r.try_get("outcome").map_err(get)?;
        let mut anchor = Anchor {
            section_key: r.try_get("section_key").map_err(get)?,
            exact: r.try_get("anchor_exact").map_err(get)?,
            prefix: r.try_get("anchor_prefix").map_err(get)?,
            suffix: r.try_get("anchor_suffix").map_err(get)?,
            text_hash: r.try_get("text_hash").map_err(get)?,
            start: usz(r.try_get("start_offset").map_err(get)?),
            end: usz(r.try_get("end_offset").map_err(get)?),
        };
        // An annotation that was neither made on `from` nor linked to it has nothing to follow.
        if origin != from && link_outcome.is_none() {
            continue;
        }
        if matches!(link_outcome.as_deref(), Some("carried" | "reanchored_by_user")) {
            let (ls, le): (Option<String>, (Option<i32>, Option<i32>)) =
                (r.try_get("l_section").map_err(get)?, (r.try_get("l_start").map_err(get)?, r.try_get("l_end").map_err(get)?));
            if let (Some(key), Some(s), Some(e)) = (ls, le.0, le.1) {
                if old_model.is_none() {
                    old_model = Some(load_model(tx, from).await?);
                }
                if let Some(sec) = old_model.as_ref().and_then(|m| m.sections.iter().find(|x| x.key == key))
                    && let Ok(a) = make_anchor(sec, usz(s), usz(e))
                {
                    anchor = a;
                }
            }
        }
        let res = reanchor(&anchor, new_model);
        let (sk, s, e) = match (&res.outcome, &res.carried) {
            (Outcome::Carried, Some(a)) => (Some(a.section_key.clone()), Some(off(a.start)?), Some(off(a.end)?)),
            _ => (None, None, None),
        };
        let outcome = match res.outcome {
            Outcome::Carried => "carried",
            Outcome::NeedsReanchor => "needs_reanchor",
            Outcome::Orphaned => "orphaned",
        };
        let candidates = serde_json::to_value(&res.candidates).map_err(StoreError::query)?;
        let payload = json!({"annotation_id": id, "from_version_id": from, "to_version_id": to, "outcome": outcome});
        let audit_seq = append_audit(tx, "plan.annotation.carried", Some(&id), "system", actor, &payload).await?;
        tx.execute(
            "INSERT INTO plan.annotation_link (annotation_id, to_version_id, seq, outcome, section_key, start_offset, end_offset, candidates, audit_seq) \
             VALUES ($1::text::uuid, $2::text::uuid, 1, $3, $4, $5, $6, $7, $8)",
            &[&id, &to, &outcome, &sk, &s, &e, &candidates, &audit_seq],
        )
        .await
        .map_err(StoreError::postgres)?;
        out.push((id, res.outcome));
    }
    Ok(out)
}
