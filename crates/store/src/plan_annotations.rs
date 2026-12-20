//! Plan Review F2 (PLR-F2 WP5): annotations, revisions, version history and diff on top of the `plan` schema
//! (plan `docs/plans/CFA4-DEV-PLANNOTATOR-001-F2-RESZLETTERV.md` 3.4, 3.5, 3.6).
//!
//! Everything is append-only. An annotation never changes: a new comment text is a new revision, its state
//! is its last event, a deletion is a `deleted` event (the text stays for the audit), and its place in a
//! later version is a link row. The comment text is never written to the audit chain, only its hash.
//! A new version is made only on top of the **latest** one; the open annotations are re-anchored in the
//! same transaction, and a failure leaves no half-made version.

use cfa4_plan_review::{
    Block, BlockModel, PlanDiff, PlanSubmission, Reanchored, Section, ValidatedPlan, content_sha256, diff_plans, make_anchor_in_text, reanchor, section_text,
    validate_submission,
};
use deadpool_postgres::GenericClient;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::plan::{PlanStore, Submitted, append_audit};
use crate::{StoreError, check_text, check_uuid};

/// The ten annotation types of the plan.
pub const ANNOTATION_TYPES: &[&str] =
    &["comment", "correction", "missing_requirement", "scope_violation", "risk", "question", "blocking_issue", "acceptance_change", "dependency", "decision"];
const MAX_BODY: usize = 16_384;
const MAX_ROWS: i64 = 5_000;
const REVISE_LOCK: i32 = 4_364_102;
const ANNOTATION_LOCK: i32 = 4_364_103;

/// A refusal with a stable code at the front of the message.
fn refuse(code: &str, message: impl std::fmt::Display) -> StoreError {
    StoreError::Query { detail: format!("{code}: {message}") }
}

fn corrupt(id: &str, e: impl std::fmt::Display) -> StoreError {
    StoreError::Corrupt { id: id.to_owned(), detail: e.to_string() }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviseContext {
    pub version_id: String,
    pub session_ref_id: String,
    /// The version this one is made on: must be the latest of its plan.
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
    pub submitted: Submitted,
    pub carried: usize,
    pub needs_reanchor: usize,
    pub orphaned: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub version_id: String,
    pub version_no: i32,
    pub title: String,
    pub state: String,
    pub author_kind: String,
    pub change_summary: Option<String>,
    pub based_on_version_id: Option<String>,
    pub content_sha256: String,
    pub scope_sha256: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAnnotation {
    pub annotation_id: String,
    pub version_id: String,
    pub section_key: String,
    pub kind: String,
    /// Scalar offsets in the section canonical text (see `cfa4_plan_review::anchor`).
    pub start: usize,
    pub end: usize,
    pub body: String,
    pub author_ref: String,
}

/// Where an annotation sits in the version that was asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// `own` (made in this version), `carried`, `reanchored_by_user`, `needs_reanchor` or `orphaned`.
    pub status: String,
    pub section_key: Option<String>,
    pub start: Option<i32>,
    pub end: Option<i32>,
    pub candidates: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationRow {
    pub annotation_id: String,
    pub made_in_version_id: String,
    pub kind: String,
    pub quote: String,
    pub text_hash: String,
    pub author_ref: String,
    pub body: String,
    pub revisions: i64,
    /// `opened`, `addressed`, `resolved` or `withdrawn`.
    pub state: String,
    pub resolution: String,
    /// What the agent answered; announced by the agent, not authenticated.
    pub agent_response: Option<String>,
    pub place: Place,
    pub created_at: i64,
}

async fn load_model<C: GenericClient>(c: &C, version_id: &str) -> Result<BlockModel, StoreError> {
    let rows = c
        .query("SELECT key, level, title, blocks FROM plan.plan_section WHERE version_id = $1::text::uuid ORDER BY seq", &[&version_id])
        .await
        .map_err(StoreError::postgres)?;
    let mut sections = Vec::with_capacity(rows.len());
    for r in &rows {
        let get = |e: tokio_postgres::Error| corrupt(version_id, e);
        let level: i16 = r.try_get("level").map_err(get)?;
        let blocks: Value = r.try_get("blocks").map_err(get)?;
        let blocks: Vec<Block> = serde_json::from_value(blocks).map_err(|e| corrupt(version_id, e))?;
        sections.push(Section {
            key: r.try_get("key").map_err(get)?,
            level: u8::try_from(level).map_err(|e| corrupt(version_id, e))?,
            title: r.try_get("title").map_err(get)?,
            blocks,
        });
    }
    Ok(BlockModel { sections, truncated: false })
}

fn to_i32(name: &str, v: usize) -> Result<i32, StoreError> {
    i32::try_from(v).map_err(|_| refuse("PLAN_BAD_PARAMS", format!("{name} is too large")))
}

/// The plan of a version and its number, or a refusal.
async fn version_head<C: GenericClient>(c: &C, version_id: &str) -> Result<(String, i32), StoreError> {
    let row = c
        .query_opt("SELECT plan_id::text, version_no FROM plan.plan_version WHERE id = $1::text::uuid", &[&version_id])
        .await
        .map_err(StoreError::postgres)?
        .ok_or_else(|| refuse("PLAN_NOT_FOUND", format!("no plan version {version_id}")))?;
    Ok((row.try_get(0).map_err(StoreError::postgres)?, row.try_get(1).map_err(StoreError::postgres)?))
}

/// The version rebuilt for the diff: the stored content with the stored explicit fields.
fn rebuild(content: &str, meta: &Value) -> Result<ValidatedPlan, StoreError> {
    let mut fields = std::collections::BTreeMap::new();
    if let Some(obj) = meta.as_object() {
        for (k, v) in obj {
            if let Some(s) = v.as_str().filter(|s| *s != "Not Provided") {
                fields.insert(k.clone(), s.to_owned());
            }
        }
    }
    validate_submission(&PlanSubmission { content: content.to_owned(), fields }).map_err(|e| corrupt("plan version", e))
}

impl PlanStore {
    /// A new version on top of the latest one, with the open annotations re-anchored in the same
    /// transaction. `REVISE_STALE_BASE` if `based_on_version_id` is not the latest version of its plan.
    pub async fn revise(&self, ctx: &ReviseContext, plan: &ValidatedPlan) -> Result<Revised, StoreError> {
        for (name, v) in [("version id", &ctx.version_id), ("session ref id", &ctx.session_ref_id), ("based-on version id", &ctx.based_on_version_id)] {
            check_uuid(name, v)?;
        }
        check_text("agent kind", &ctx.agent_kind, 1, 64)?;
        check_text("agent id", &ctx.agent_id, 1, 256)?;
        check_text("session id", &ctx.session_id, 1, 256)?;
        check_text("task id", &ctx.task_id, 0, 256)?;
        if ctx.change_summary.trim().is_empty() {
            return Err(refuse("REVISE_SUMMARY_REQUIRED", "an agent revision needs a non-empty change summary"));
        }
        check_text("change summary", &ctx.change_summary, 1, MAX_BODY)?;
        let title = plan.fields.get("title").and_then(|f| f.value()).unwrap_or_default().to_owned();
        check_text("title", &title, 1, 512)?;
        let meta = serde_json::to_value(&plan.fields).map_err(StoreError::query)?;
        let actor = format!("{}:{}", ctx.agent_id, ctx.session_id);

        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let (plan_id, base_no) = version_head(&tx, &ctx.based_on_version_id).await?;
        tx.execute("SELECT pg_advisory_xact_lock($1, hashtext($2))", &[&REVISE_LOCK, &plan_id]).await.map_err(StoreError::postgres)?;
        let latest: i32 = tx
            .query_one("SELECT max(version_no) FROM plan.plan_version WHERE plan_id = $1::text::uuid", &[&plan_id])
            .await
            .map_err(StoreError::postgres)?
            .try_get(0)
            .map_err(StoreError::postgres)?;
        if latest != base_no {
            return Err(refuse("REVISE_STALE_BASE", format!("version {base_no} is not the latest of this plan (latest is {latest})")));
        }
        let version_no = latest + 1;
        let project = tx.query_one("SELECT project_ref FROM plan.plan WHERE id = $1::text::uuid", &[&plan_id]).await.map_err(StoreError::postgres)?;
        let project_ref: String = project.try_get(0).map_err(StoreError::postgres)?;
        let row = tx
            .query_one(
                "INSERT INTO plan.agent_session_ref (id, agent_kind, agent_id, session_id, task_id, project_ref) \
                 VALUES ($1::text::uuid, $2, $3, $4, $5, $6) \
                 ON CONFLICT (agent_id, session_id, task_id) DO UPDATE SET last_seen_at = now() RETURNING id::text",
                &[&ctx.session_ref_id, &ctx.agent_kind, &ctx.agent_id, &ctx.session_id, &ctx.task_id, &project_ref],
            )
            .await
            .map_err(StoreError::postgres)?;
        let session_ref: String = row.try_get(0).map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO plan.plan_version (id, plan_id, version_no, based_on_version_id, title, content, content_sha256, scope_sha256, meta, author_kind, agent_session_ref_id, change_summary) \
             VALUES ($1::text::uuid, $2::text::uuid, $3, $4::text::uuid, $5, $6, $7, $8, $9, 'agent', $10::text::uuid, $11)",
            &[
                &ctx.version_id,
                &plan_id,
                &version_no,
                &ctx.based_on_version_id,
                &title,
                &plan.content,
                &plan.content_sha256,
                &plan.scope_sha256,
                &meta,
                &session_ref,
                &ctx.change_summary,
            ],
        )
        .await
        .map_err(StoreError::postgres)?;
        for (seq, section) in plan.model.sections.iter().enumerate() {
            let seq = to_i32("section count", seq)?;
            let blocks = serde_json::to_value(&section.blocks).map_err(StoreError::query)?;
            tx.execute(
                "INSERT INTO plan.plan_section (version_id, seq, key, level, title, blocks) VALUES ($1::text::uuid, $2, $3, $4, $5, $6)",
                &[&ctx.version_id, &seq, &section.key, &i16::from(section.level), &section.title, &blocks],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        let payload = json!({
            "plan_id": plan_id, "version_id": ctx.version_id, "version_no": version_no, "based_on_version_id": ctx.based_on_version_id,
            "content_sha256": plan.content_sha256, "scope_sha256": plan.scope_sha256, "change_summary_sha256": content_sha256(&ctx.change_summary),
        });
        let audit_seq = append_audit(&tx, "plan.revised", Some(&ctx.version_id), "agent", &actor, &payload).await?;
        // a new version never inherits a state: it starts as draft and goes to review
        for (seq, from, to) in [(1_i32, "none", "draft"), (2_i32, "draft", "in_review")] {
            tx.execute(
                "INSERT INTO plan.version_state_event (version_id, seq, from_state, to_state, actor_kind, actor_ref, reason, audit_seq) \
                 VALUES ($1::text::uuid, $2, $3, $4, 'agent', $5, 'revised', $6)",
                &[&ctx.version_id, &seq, &from, &to, &actor, &audit_seq],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        let (carried, needs, orphaned) = carry_annotations(&tx, &ctx.based_on_version_id, &ctx.version_id, &plan.model, &actor).await?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(Revised {
            submitted: Submitted { plan_id, version_id: ctx.version_id.clone(), version_no, state: "in_review".into(), audit_seq },
            carried,
            needs_reanchor: needs,
            orphaned,
        })
    }

    /// The versions of a plan, oldest first.
    pub async fn versions(&self, plan_id: &str) -> Result<Vec<VersionInfo>, StoreError> {
        check_uuid("plan id", plan_id)?;
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT v.id::text AS id, v.version_no, v.title, v.author_kind, v.change_summary, v.based_on_version_id::text AS based_on, v.content_sha256, v.scope_sha256, \
                 (SELECT e.to_state FROM plan.version_state_event e WHERE e.version_id = v.id ORDER BY e.seq DESC LIMIT 1) AS state, \
                 (extract(epoch from v.created_at) * 1000)::bigint AS created_ms \
                 FROM plan.plan_version v WHERE v.plan_id = $1::text::uuid ORDER BY v.version_no LIMIT $2",
                &[&plan_id, &MAX_ROWS],
            )
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|r| {
                let get = |e: tokio_postgres::Error| corrupt(plan_id, e);
                Ok(VersionInfo {
                    version_id: r.try_get("id").map_err(get)?,
                    version_no: r.try_get("version_no").map_err(get)?,
                    title: r.try_get("title").map_err(get)?,
                    state: r.try_get::<_, Option<String>>("state").map_err(get)?.unwrap_or_else(|| "draft".into()),
                    author_kind: r.try_get("author_kind").map_err(get)?,
                    change_summary: r.try_get("change_summary").map_err(get)?,
                    based_on_version_id: r.try_get("based_on").map_err(get)?,
                    content_sha256: r.try_get("content_sha256").map_err(get)?,
                    scope_sha256: r.try_get("scope_sha256").map_err(get)?,
                    created_at: r.try_get("created_ms").map_err(get)?,
                })
            })
            .collect()
    }

    /// The difference between two versions of one plan. Computed on every call, never stored.
    pub async fn diff(&self, from_version_id: &str, to_version_id: &str) -> Result<PlanDiff, StoreError> {
        check_uuid("from version id", from_version_id)?;
        check_uuid("to version id", to_version_id)?;
        let client = self.store.client().await?;
        let mut plans = Vec::new();
        let mut owners = Vec::new();
        for id in [from_version_id, to_version_id] {
            let row = client
                .query_opt("SELECT plan_id::text, content, meta FROM plan.plan_version WHERE id = $1::text::uuid", &[&id])
                .await
                .map_err(StoreError::postgres)?
                .ok_or_else(|| refuse("PLAN_NOT_FOUND", format!("no plan version {id}")))?;
            let get = |e: tokio_postgres::Error| corrupt(id, e);
            owners.push(row.try_get::<_, String>(0).map_err(get)?);
            plans.push(rebuild(&row.try_get::<_, String>(1).map_err(get)?, &row.try_get::<_, Value>(2).map_err(get)?)?);
        }
        if owners[0] != owners[1] {
            return Err(refuse("DIFF_DIFFERENT_PLANS", "the two versions belong to different plans"));
        }
        Ok(diff_plans(&plans[0], &plans[1]))
    }

    /// A user's annotation on a selection of one section of a version.
    pub async fn annotation_add(&self, n: &NewAnnotation) -> Result<(), StoreError> {
        check_uuid("annotation id", &n.annotation_id)?;
        check_uuid("version id", &n.version_id)?;
        check_text("section key", &n.section_key, 0, 512)?;
        check_text("comment", &n.body, 0, MAX_BODY)?;
        check_text("author", &n.author_ref, 1, 256)?;
        if !ANNOTATION_TYPES.contains(&n.kind.as_str()) {
            return Err(refuse("PLAN_BAD_PARAMS", format!("unknown annotation type {}", n.kind)));
        }
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let (plan_id, _) = version_head(&tx, &n.version_id).await?;
        let model = load_model(&tx, &n.version_id).await?;
        let section = model
            .sections
            .iter()
            .find(|s| s.key == n.section_key)
            .ok_or_else(|| refuse("ANNOTATION_SECTION_NOT_FOUND", format!("no section `{}` in this version", n.section_key)))?;
        let anchor = make_anchor_in_text(&section.key, &section_text(section), n.start, n.end).map_err(|e| refuse("ANNOTATION_BAD_ANCHOR", e))?;
        let (start, end) = (to_i32("start", anchor.start)?, to_i32("end", anchor.end)?);
        tx.execute(
            "INSERT INTO plan.annotation (id, plan_id, version_id, section_key, type, anchor_exact, anchor_prefix, anchor_suffix, text_hash, start_offset, end_offset, author_ref) \
             VALUES ($1::text::uuid, $2::text::uuid, $3::text::uuid, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            &[
                &n.annotation_id,
                &plan_id,
                &n.version_id,
                &anchor.section_key,
                &n.kind,
                &anchor.exact,
                &anchor.prefix,
                &anchor.suffix,
                &anchor.text_hash,
                &start,
                &end,
                &n.author_ref,
            ],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO plan.annotation_revision (annotation_id, rev_no, body, editor_ref) VALUES ($1::text::uuid, 1, $2, $3)",
            &[&n.annotation_id, &n.body, &n.author_ref],
        )
        .await
        .map_err(StoreError::postgres)?;
        let payload = json!({
            "annotation_id": n.annotation_id, "version_id": n.version_id, "section_key": anchor.section_key, "type": n.kind,
            "text_hash": anchor.text_hash, "body_sha256": content_sha256(&n.body),
        });
        let audit_seq = append_audit(&tx, "plan.annotation.added", Some(&n.annotation_id), "user", &n.author_ref, &payload).await?;
        insert_event(&tx, &n.annotation_id, 1, "opened", "none", None, "user", &n.author_ref, audit_seq).await?;
        tx.commit().await.map_err(StoreError::postgres)
    }

    /// A new comment text for an annotation: a new revision, the old text stays. Users only.
    pub async fn annotation_edit(&self, annotation_id: &str, body: &str, editor_ref: &str) -> Result<i32, StoreError> {
        check_uuid("annotation id", annotation_id)?;
        check_text("comment", body, 0, MAX_BODY)?;
        check_text("editor", editor_ref, 1, 256)?;
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        lock_annotation(&tx, annotation_id).await?;
        if last_event(&tx, annotation_id).await?.0 == "deleted" {
            return Err(refuse("ANNOTATION_DELETED", "a deleted annotation cannot be edited"));
        }
        let rev: i32 = tx
            .query_one("SELECT coalesce(max(rev_no), 0) + 1 FROM plan.annotation_revision WHERE annotation_id = $1::text::uuid", &[&annotation_id])
            .await
            .map_err(StoreError::postgres)?
            .try_get(0)
            .map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO plan.annotation_revision (annotation_id, rev_no, body, editor_ref) VALUES ($1::text::uuid, $2, $3, $4)",
            &[&annotation_id, &rev, &body, &editor_ref],
        )
        .await
        .map_err(StoreError::postgres)?;
        let payload = json!({"annotation_id": annotation_id, "rev_no": rev, "body_sha256": content_sha256(body)});
        append_audit(&tx, "plan.annotation.edited", Some(annotation_id), "user", editor_ref, &payload).await?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(rev)
    }

    /// Add a state event. A user may resolve, withdraw or delete (tombstone); an agent may only answer
    /// (`addressed`, with a response). A deleted annotation takes no further event.
    #[allow(clippy::too_many_arguments)]
    pub async fn annotation_event(
        &self,
        annotation_id: &str,
        event: &str,
        resolution: &str,
        agent_response: Option<&str>,
        actor_kind: &str,
        actor_ref: &str,
    ) -> Result<i32, StoreError> {
        check_uuid("annotation id", annotation_id)?;
        check_text("actor", actor_ref, 1, 256)?;
        match (actor_kind, event) {
            ("user", "resolved" | "withdrawn" | "deleted" | "opened") | ("agent", "addressed") => {}
            _ => return Err(refuse("ANNOTATION_EVENT_NOT_ALLOWED", format!("a {actor_kind} cannot record `{event}`"))),
        }
        if !["none", "accepted", "rejected", "deferred"].contains(&resolution) {
            return Err(refuse("PLAN_BAD_PARAMS", format!("unknown resolution {resolution}")));
        }
        if event == "addressed" {
            match agent_response {
                Some(r) if !r.trim().is_empty() => check_text("agent response", r, 1, MAX_BODY)?,
                _ => return Err(refuse("ANNOTATION_RESPONSE_REQUIRED", "an agent answer needs a response text")),
            }
        } else if agent_response.is_some() {
            return Err(refuse("PLAN_BAD_PARAMS", "only an `addressed` event carries an agent response"));
        }
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        lock_annotation(&tx, annotation_id).await?;
        let (last, seq) = last_event(&tx, annotation_id).await?;
        if last == "deleted" {
            return Err(refuse("ANNOTATION_DELETED", "a deleted annotation takes no further event"));
        }
        let payload = json!({
            "annotation_id": annotation_id, "event": event, "resolution": resolution,
            "agent_response_sha256": agent_response.map(content_sha256),
        });
        let audit_seq = append_audit(&tx, &format!("plan.annotation.{event}"), Some(annotation_id), actor_kind, actor_ref, &payload).await?;
        insert_event(&tx, annotation_id, seq + 1, event, resolution, agent_response, actor_kind, actor_ref, audit_seq).await?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(seq + 1)
    }

    /// The user confirms a new place for an annotation in a later version (`reanchored_by_user`).
    #[allow(clippy::too_many_arguments)]
    pub async fn annotation_reanchor(
        &self,
        annotation_id: &str,
        to_version_id: &str,
        section_key: &str,
        start: usize,
        end: usize,
        actor_ref: &str,
    ) -> Result<(), StoreError> {
        check_uuid("annotation id", annotation_id)?;
        check_uuid("version id", to_version_id)?;
        check_text("actor", actor_ref, 1, 256)?;
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        lock_annotation(&tx, annotation_id).await?;
        if last_event(&tx, annotation_id).await?.0 == "deleted" {
            return Err(refuse("ANNOTATION_DELETED", "a deleted annotation cannot be moved"));
        }
        let own = tx
            .query_opt("SELECT plan_id::text, version_id::text FROM plan.annotation WHERE id = $1::text::uuid", &[&annotation_id])
            .await
            .map_err(StoreError::postgres)?
            .ok_or_else(|| refuse("PLAN_NOT_FOUND", format!("no annotation {annotation_id}")))?;
        let (plan_id, from_version): (String, String) = (own.try_get(0).map_err(StoreError::postgres)?, own.try_get(1).map_err(StoreError::postgres)?);
        let (to_plan, to_no) = version_head(&tx, to_version_id).await?;
        let (_, from_no) = version_head(&tx, &from_version).await?;
        if to_plan != plan_id || to_no <= from_no {
            return Err(refuse("ANNOTATION_BAD_TARGET", "the target must be a later version of the same plan"));
        }
        let model = load_model(&tx, to_version_id).await?;
        let section = model
            .sections
            .iter()
            .find(|s| s.key == section_key)
            .ok_or_else(|| refuse("ANNOTATION_SECTION_NOT_FOUND", format!("no section `{section_key}` in the target version")))?;
        let anchor = make_anchor_in_text(&section.key, &section_text(section), start, end).map_err(|e| refuse("ANNOTATION_BAD_ANCHOR", e))?;
        let payload = json!({
            "annotation_id": annotation_id, "to_version_id": to_version_id, "outcome": "reanchored_by_user",
            "section_key": anchor.section_key, "start": anchor.start, "end": anchor.end, "text_hash": anchor.text_hash,
        });
        let audit_seq = append_audit(&tx, "plan.annotation.reanchored", Some(annotation_id), "user", actor_ref, &payload).await?;
        insert_link(
            &tx,
            annotation_id,
            to_version_id,
            "reanchored_by_user",
            Some((&anchor.section_key, to_i32("start", anchor.start)?, to_i32("end", anchor.end)?)),
            &json!([]),
            audit_seq,
        )
        .await?;
        tx.commit().await.map_err(StoreError::postgres)
    }

    /// The annotations shown in a version: the ones made in it and the ones carried into it. Deleted ones
    /// are left out (the tombstone is in the history).
    pub async fn annotations(&self, version_id: &str) -> Result<Vec<AnnotationRow>, StoreError> {
        check_uuid("version id", version_id)?;
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT a.id::text AS id, a.version_id::text AS made_in, a.section_key, a.type, a.anchor_exact, a.text_hash, a.start_offset, a.end_offset, a.author_ref, \
                 (extract(epoch from a.created_at) * 1000)::bigint AS created_ms, \
                 (SELECT r.body FROM plan.annotation_revision r WHERE r.annotation_id = a.id ORDER BY r.rev_no DESC LIMIT 1) AS body, \
                 (SELECT count(*) FROM plan.annotation_revision r WHERE r.annotation_id = a.id) AS revisions, \
                 (SELECT e.event FROM plan.annotation_event e WHERE e.annotation_id = a.id ORDER BY e.seq DESC LIMIT 1) AS state, \
                 (SELECT e.resolution FROM plan.annotation_event e WHERE e.annotation_id = a.id ORDER BY e.seq DESC LIMIT 1) AS resolution, \
                 (SELECT e.agent_response FROM plan.annotation_event e WHERE e.annotation_id = a.id AND e.agent_response IS NOT NULL ORDER BY e.seq DESC LIMIT 1) AS agent_response, \
                 l.outcome AS link_outcome, l.section_key AS link_section, l.start_offset AS link_start, l.end_offset AS link_end, l.candidates AS link_candidates \
                 FROM plan.annotation a \
                 LEFT JOIN LATERAL (SELECT * FROM plan.annotation_link k WHERE k.annotation_id = a.id AND k.to_version_id = $1::text::uuid ORDER BY k.seq DESC LIMIT 1) l ON true \
                 WHERE a.version_id = $1::text::uuid OR l.annotation_id IS NOT NULL ORDER BY a.created_at, a.id LIMIT $2",
                &[&version_id, &MAX_ROWS],
            )
            .await
            .map_err(StoreError::postgres)?;
        let mut out = Vec::new();
        for r in &rows {
            let id: String = r.try_get("id").map_err(StoreError::postgres)?;
            let get = |e: tokio_postgres::Error| corrupt(&id, e);
            let state: String = r.try_get::<_, Option<String>>("state").map_err(get)?.unwrap_or_else(|| "opened".into());
            if state == "deleted" {
                continue;
            }
            let made_in: String = r.try_get("made_in").map_err(get)?;
            let place = if made_in == version_id {
                Place {
                    status: "own".into(),
                    section_key: Some(r.try_get("section_key").map_err(get)?),
                    start: Some(r.try_get("start_offset").map_err(get)?),
                    end: Some(r.try_get("end_offset").map_err(get)?),
                    candidates: json!([]),
                }
            } else {
                Place {
                    status: r.try_get::<_, Option<String>>("link_outcome").map_err(get)?.unwrap_or_else(|| "orphaned".into()),
                    section_key: r.try_get("link_section").map_err(get)?,
                    start: r.try_get("link_start").map_err(get)?,
                    end: r.try_get("link_end").map_err(get)?,
                    candidates: r.try_get::<_, Option<Value>>("link_candidates").map_err(get)?.unwrap_or_else(|| json!([])),
                }
            };
            out.push(AnnotationRow {
                made_in_version_id: made_in,
                kind: r.try_get("type").map_err(get)?,
                quote: r.try_get("anchor_exact").map_err(get)?,
                text_hash: r.try_get("text_hash").map_err(get)?,
                author_ref: r.try_get("author_ref").map_err(get)?,
                body: r.try_get::<_, Option<String>>("body").map_err(get)?.unwrap_or_default(),
                revisions: r.try_get("revisions").map_err(get)?,
                resolution: r.try_get::<_, Option<String>>("resolution").map_err(get)?.unwrap_or_else(|| "none".into()),
                agent_response: r.try_get("agent_response").map_err(get)?,
                created_at: r.try_get("created_ms").map_err(get)?,
                state,
                place,
                annotation_id: id,
            });
        }
        Ok(out)
    }

    /// Everything that happened to one annotation: comment revisions, events and links, in order.
    pub async fn annotation_history(&self, annotation_id: &str) -> Result<Value, StoreError> {
        check_uuid("annotation id", annotation_id)?;
        let client = self.store.client().await?;
        let get = |e: tokio_postgres::Error| corrupt(annotation_id, e);
        let revisions = client
            .query(
                "SELECT rev_no, body, editor_ref, (extract(epoch from edited_at) * 1000)::bigint AS at_ms FROM plan.annotation_revision WHERE annotation_id = $1::text::uuid ORDER BY rev_no",
                &[&annotation_id],
            )
            .await
            .map_err(StoreError::postgres)?;
        let events = client
            .query(
                "SELECT seq, event, resolution, agent_response, actor_kind, actor_ref, audit_seq, (extract(epoch from at) * 1000)::bigint AS at_ms FROM plan.annotation_event WHERE annotation_id = $1::text::uuid ORDER BY seq",
                &[&annotation_id],
            )
            .await
            .map_err(StoreError::postgres)?;
        let links = client
            .query(
                "SELECT to_version_id::text AS to_version_id, seq, outcome, section_key, start_offset, end_offset, candidates, (extract(epoch from at) * 1000)::bigint AS at_ms FROM plan.annotation_link WHERE annotation_id = $1::text::uuid ORDER BY at, seq",
                &[&annotation_id],
            )
            .await
            .map_err(StoreError::postgres)?;
        let mut out = json!({"annotationId": annotation_id, "revisions": [], "events": [], "links": []});
        for r in &revisions {
            let v = json!({"revNo": r.try_get::<_, i32>("rev_no").map_err(get)?, "body": r.try_get::<_, String>("body").map_err(get)?,
                           "editor": r.try_get::<_, String>("editor_ref").map_err(get)?, "at": r.try_get::<_, i64>("at_ms").map_err(get)?});
            push(&mut out, "revisions", v);
        }
        for r in &events {
            let v = json!({"seq": r.try_get::<_, i32>("seq").map_err(get)?, "event": r.try_get::<_, String>("event").map_err(get)?,
                           "resolution": r.try_get::<_, String>("resolution").map_err(get)?,
                           "agentResponse": r.try_get::<_, Option<String>>("agent_response").map_err(get)?,
                           "actorKind": r.try_get::<_, String>("actor_kind").map_err(get)?, "actor": r.try_get::<_, String>("actor_ref").map_err(get)?,
                           "auditSeq": r.try_get::<_, i64>("audit_seq").map_err(get)?, "at": r.try_get::<_, i64>("at_ms").map_err(get)?});
            push(&mut out, "events", v);
        }
        for r in &links {
            let v = json!({"toVersionId": r.try_get::<_, String>("to_version_id").map_err(get)?, "seq": r.try_get::<_, i32>("seq").map_err(get)?,
                           "outcome": r.try_get::<_, String>("outcome").map_err(get)?,
                           "sectionKey": r.try_get::<_, Option<String>>("section_key").map_err(get)?,
                           "start": r.try_get::<_, Option<i32>>("start_offset").map_err(get)?, "end": r.try_get::<_, Option<i32>>("end_offset").map_err(get)?,
                           "candidates": r.try_get::<_, Value>("candidates").map_err(get)?, "at": r.try_get::<_, i64>("at_ms").map_err(get)?});
            push(&mut out, "links", v);
        }
        Ok(out)
    }
}

fn push(doc: &mut Value, key: &str, v: Value) {
    if let Some(a) = doc.get_mut(key).and_then(Value::as_array_mut) {
        a.push(v);
    }
}

async fn lock_annotation<C: GenericClient>(c: &C, annotation_id: &str) -> Result<(), StoreError> {
    c.execute("SELECT pg_advisory_xact_lock($1, hashtext($2))", &[&ANNOTATION_LOCK, &annotation_id]).await.map_err(StoreError::postgres)?;
    Ok(())
}

/// The last event and its number; a refusal if the annotation does not exist.
async fn last_event<C: GenericClient>(c: &C, annotation_id: &str) -> Result<(String, i32), StoreError> {
    let row = c
        .query_opt("SELECT event, seq FROM plan.annotation_event WHERE annotation_id = $1::text::uuid ORDER BY seq DESC LIMIT 1", &[&annotation_id])
        .await
        .map_err(StoreError::postgres)?
        .ok_or_else(|| refuse("PLAN_NOT_FOUND", format!("no annotation {annotation_id}")))?;
    Ok((row.try_get(0).map_err(StoreError::postgres)?, row.try_get(1).map_err(StoreError::postgres)?))
}

#[allow(clippy::too_many_arguments)]
async fn insert_event<C: GenericClient>(
    c: &C,
    annotation_id: &str,
    seq: i32,
    event: &str,
    resolution: &str,
    agent_response: Option<&str>,
    actor_kind: &str,
    actor_ref: &str,
    audit_seq: i64,
) -> Result<(), StoreError> {
    c.execute(
        "INSERT INTO plan.annotation_event (annotation_id, seq, event, resolution, agent_response, actor_kind, actor_ref, audit_seq) \
         VALUES ($1::text::uuid, $2, $3, $4, $5, $6, $7, $8)",
        &[&annotation_id, &seq, &event, &resolution, &agent_response, &actor_kind, &actor_ref, &audit_seq],
    )
    .await
    .map_err(StoreError::postgres)?;
    Ok(())
}

async fn insert_link<C: GenericClient>(
    c: &C,
    annotation_id: &str,
    to_version_id: &str,
    outcome: &str,
    place: Option<(&str, i32, i32)>,
    candidates: &Value,
    audit_seq: i64,
) -> Result<(), StoreError> {
    let (section, start, end) = match place {
        Some((s, a, b)) => (Some(s), Some(a), Some(b)),
        None => (None, None, None),
    };
    c.execute(
        "INSERT INTO plan.annotation_link (annotation_id, to_version_id, seq, outcome, section_key, start_offset, end_offset, candidates, audit_seq) \
         VALUES ($1::text::uuid, $2::text::uuid, (SELECT coalesce(max(seq), 0) + 1 FROM plan.annotation_link WHERE annotation_id = $1::text::uuid AND to_version_id = $2::text::uuid), \
                 $3, $4, $5, $6, $7, $8)",
        &[&annotation_id, &to_version_id, &outcome, &section, &start, &end, candidates, &audit_seq],
    )
    .await
    .map_err(StoreError::postgres)?;
    Ok(())
}

/// Re-anchor every open annotation of `from` in `to_model`, writing a link row and an audit event for each.
/// The anchor used is the annotation's place in `from` (its own, or the last place a link gave it there);
/// an annotation that had no place in `from` is tried again with its original anchor.
async fn carry_annotations(
    tx: &deadpool_postgres::Transaction<'_>,
    from: &str,
    to: &str,
    to_model: &BlockModel,
    actor: &str,
) -> Result<(usize, usize, usize), StoreError> {
    let from_model = load_model(tx, from).await?;
    let rows = tx
        .query(
            "SELECT a.id::text AS id, a.version_id::text AS made_in, a.section_key, a.anchor_exact, a.anchor_prefix, a.anchor_suffix, a.text_hash, a.start_offset, a.end_offset, \
             l.outcome AS link_outcome, l.section_key AS link_section, l.start_offset AS link_start, l.end_offset AS link_end \
             FROM plan.annotation a \
             LEFT JOIN LATERAL (SELECT * FROM plan.annotation_link k WHERE k.annotation_id = a.id AND k.to_version_id = $1::text::uuid ORDER BY k.seq DESC LIMIT 1) l ON true \
             WHERE (a.version_id = $1::text::uuid OR l.annotation_id IS NOT NULL) \
             AND coalesce((SELECT e.event FROM plan.annotation_event e WHERE e.annotation_id = a.id ORDER BY e.seq DESC LIMIT 1), 'opened') IN ('opened', 'addressed') \
             ORDER BY a.created_at, a.id LIMIT $2",
            &[&from, &MAX_ROWS],
        )
        .await
        .map_err(StoreError::postgres)?;
    let (mut carried, mut needs, mut orphaned) = (0, 0, 0);
    for r in &rows {
        let id: String = r.try_get("id").map_err(StoreError::postgres)?;
        let get = |e: tokio_postgres::Error| corrupt(&id, e);
        let made_in: String = r.try_get("made_in").map_err(get)?;
        let mut anchor = cfa4_plan_review::Anchor {
            section_key: r.try_get("section_key").map_err(get)?,
            exact: r.try_get("anchor_exact").map_err(get)?,
            prefix: r.try_get("anchor_prefix").map_err(get)?,
            suffix: r.try_get("anchor_suffix").map_err(get)?,
            text_hash: r.try_get("text_hash").map_err(get)?,
            start: usize::try_from(r.try_get::<_, i32>("start_offset").map_err(get)?).unwrap_or(0),
            end: usize::try_from(r.try_get::<_, i32>("end_offset").map_err(get)?).unwrap_or(0),
        };
        // the place in `from` gives the freshest context
        let place: Option<(String, usize, usize)> = if made_in == from {
            Some((anchor.section_key.clone(), anchor.start, anchor.end))
        } else {
            match (
                r.try_get::<_, Option<String>>("link_section").map_err(get)?,
                r.try_get::<_, Option<i32>>("link_start").map_err(get)?,
                r.try_get::<_, Option<i32>>("link_end").map_err(get)?,
            ) {
                (Some(s), Some(a), Some(b)) => Some((s, usize::try_from(a).unwrap_or(0), usize::try_from(b).unwrap_or(0))),
                _ => None,
            }
        };
        if let Some((key, start, end)) = place
            && let Some(sec) = from_model.sections.iter().find(|s| s.key == key)
            && let Ok(fresh) = make_anchor_in_text(&sec.key, &section_text(sec), start, end)
            && fresh.text_hash == anchor.text_hash
        {
            anchor = fresh;
        }
        let (outcome, place, candidates) = match reanchor(&anchor, to_model) {
            Reanchored::Carried { to } => {
                carried += 1;
                ("carried", Some((to.section_key, to.start, to.end)), json!([]))
            }
            Reanchored::NeedsReanchor { candidates } => {
                needs += 1;
                ("needs_reanchor", None, serde_json::to_value(&candidates).map_err(StoreError::query)?)
            }
            Reanchored::Orphaned => {
                orphaned += 1;
                ("orphaned", None, json!([]))
            }
        };
        let placed = match &place {
            Some((s, a, b)) => Some((s.as_str(), to_i32("start", *a)?, to_i32("end", *b)?)),
            None => None,
        };
        let payload = json!({"annotation_id": id, "from_version_id": from, "to_version_id": to, "outcome": outcome,
                             "section_key": placed.map(|p| p.0), "start": placed.map(|p| p.1), "end": placed.map(|p| p.2)});
        let audit_seq = append_audit(tx, "plan.annotation.linked", Some(&id), "agent", actor, &payload).await?;
        insert_link(tx, &id, to, outcome, placed, &candidates, audit_seq).await?;
    }
    Ok((carried, needs, orphaned))
}
