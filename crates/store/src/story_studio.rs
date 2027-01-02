//! The creative studio tables of `story` (ADR 0025, schema v2): screenplays with branches and
//! immutable revisions, versioned entities and dependency edges.
//!
//! Documents are opaque `jsonb`: this crate does not know the screenplay model, and the caller
//! supplies the content hash. Every operation is bound to one story and to the creative project
//! that owns it; a story addressed with another project reads as not found. Saves name the
//! revision they were made on, so a concurrent change is refused and never overwritten.

use serde_json::{Value, json};
use tokio_postgres::Transaction;

use crate::story::StoryStore;
use crate::{StoreError, check_sha256, check_text};

/// The largest stored document, serialised.
const MAX_DOC_BYTES: usize = 16 * 1024 * 1024;
/// The most rows one list returns.
const MAX_ROWS: i64 = 10_000;

/// Why a studio call was refused.
#[derive(Debug)]
pub enum StudioError {
    Store(StoreError),
    NotFound(String),
    Exists(String),
    /// The revision the caller saved on is no longer the current one.
    Conflict(String),
}

impl From<StoreError> for StudioError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

fn db(e: tokio_postgres::Error) -> StudioError {
    StudioError::Store(StoreError::postgres(e))
}

/// The story a call works on, and the project the caller says owns it.
#[derive(Debug, Clone, Copy)]
pub struct Scope<'a> {
    pub story_id: &'a str,
    pub project_id: Option<&'a str>,
}

/// One document to store.
#[derive(Debug, Clone, Copy)]
pub struct Doc<'a> {
    pub doc: &'a Value,
    pub content_hash: &'a str,
}

/// One dependency edge.
#[derive(Debug, Clone, Copy)]
pub struct EdgeRef<'a> {
    pub from_id: &'a str,
    pub to_id: &'a str,
    pub edge_type: &'a str,
}

fn check_id(field: &str, value: &str) -> Result<(), StoreError> {
    check_text(field, value, 1, 80)
}

fn check_doc(d: Doc<'_>) -> Result<(), StoreError> {
    check_sha256("content hash", d.content_hash)?;
    let size = serde_json::to_vec(d.doc).map_err(StoreError::query)?.len();
    if !d.doc.is_object() || size > MAX_DOC_BYTES {
        return Err(StoreError::Query { detail: format!("doc must be an object of at most {MAX_DOC_BYTES} bytes") });
    }
    Ok(())
}

/// Locks the story row for the transaction, so concurrent writers of one story take turns.
async fn owned(tx: &Transaction<'_>, scope: Scope<'_>) -> Result<(), StudioError> {
    check_id("story id", scope.story_id)?;
    let row = tx
        .query_opt(
            "SELECT 1 FROM story.screenplay WHERE story_id = $1 AND project_id IS NOT DISTINCT FROM $2 FOR UPDATE",
            &[&scope.story_id, &scope.project_id],
        )
        .await
        .map_err(db)?;
    row.map(|_| ()).ok_or_else(|| StudioError::NotFound(format!("no screenplay {} in this project", scope.story_id)))
}

async fn insert_revision(tx: &Transaction<'_>, story_id: &str, branch_id: &str, revision: i64, d: Doc<'_>) -> Result<(), StudioError> {
    tx.execute(
        "INSERT INTO story.screenplay_version (story_id, branch_id, revision, content_hash, doc) VALUES ($1, $2, $3, $4, $5)",
        &[&story_id, &branch_id, &revision, &d.content_hash, d.doc],
    )
    .await
    .map_err(db)?;
    Ok(())
}

macro_rules! transaction {
    ($self:ident, $client:ident, $tx:ident) => {
        let mut $client = $self.store.client().await?;
        let $tx = $client.transaction().await.map_err(db)?;
    };
}

impl StoryStore {
    /// Creates a screenplay with its first branch and revision 1.
    pub async fn create_screenplay(&self, scope: Scope<'_>, branch_id: &str, d: Doc<'_>) -> Result<(), StudioError> {
        check_id("story id", scope.story_id)?;
        check_id("branch id", branch_id)?;
        check_doc(d)?;
        transaction!(self, client, tx);
        let added = tx
            .execute("INSERT INTO story.screenplay (story_id, project_id) VALUES ($1, $2) ON CONFLICT DO NOTHING", &[&scope.story_id, &scope.project_id])
            .await
            .map_err(db)?;
        if added == 0 {
            // a screenplay that only holds the project's canvas cast has no branch yet
            let empty = tx
                .query_opt(
                    "SELECT 1 FROM story.screenplay s WHERE s.story_id = $1 AND s.project_id IS NOT DISTINCT FROM $2 \
                     AND NOT EXISTS (SELECT 1 FROM story.screenplay_branch b WHERE b.story_id = s.story_id) FOR UPDATE",
                    &[&scope.story_id, &scope.project_id],
                )
                .await
                .map_err(db)?;
            if empty.is_none() {
                return Err(StudioError::Exists(format!("screenplay {} already exists", scope.story_id)));
            }
        }
        tx.execute("INSERT INTO story.screenplay_branch (story_id, branch_id, head_revision) VALUES ($1, $2, 1)", &[&scope.story_id, &branch_id])
            .await
            .map_err(db)?;
        insert_revision(&tx, scope.story_id, branch_id, 1, d).await?;
        tx.commit().await.map_err(db)
    }

    /// The screenplays of one creative project (`None`: those that belong to no project).
    pub async fn screenplays(&self, project_id: Option<&str>) -> Result<Vec<Value>, StudioError> {
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT story_id FROM story.screenplay WHERE project_id IS NOT DISTINCT FROM $1 ORDER BY created_at, story_id LIMIT $2",
                &[&project_id, &MAX_ROWS],
            )
            .await
            .map_err(db)?;
        rows.iter().map(|r| Ok(json!({"storyId": r.try_get::<_, String>(0).map_err(db)?, "projectId": project_id}))).collect()
    }

    pub async fn branches(&self, scope: Scope<'_>) -> Result<Vec<Value>, StudioError> {
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let rows = tx
            .query(
                "SELECT branch_id, parent_branch, parent_sha256, head_revision FROM story.screenplay_branch \
                 WHERE story_id = $1 ORDER BY branch_id LIMIT $2",
                &[&scope.story_id, &MAX_ROWS],
            )
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(json!({
                    "branchId": r.try_get::<_, String>(0).map_err(db)?,
                    "parentBranch": r.try_get::<_, Option<String>>(1).map_err(db)?,
                    "parentSha256": r.try_get::<_, Option<String>>(2).map_err(db)?,
                    "headRevision": r.try_get::<_, i64>(3).map_err(db)?,
                }))
            })
            .collect()
    }

    /// Starts a branch from a revision of `parent_branch`, identified by its content hash. The
    /// new branch begins at revision 1 with the given document.
    pub async fn fork_branch(&self, scope: Scope<'_>, branch_id: &str, parent_branch: &str, parent_sha256: &str, d: Doc<'_>) -> Result<(), StudioError> {
        check_id("branch id", branch_id)?;
        check_id("parent branch", parent_branch)?;
        check_sha256("parent hash", parent_sha256)?;
        check_doc(d)?;
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let parent = tx
            .query_opt(
                "SELECT 1 FROM story.screenplay_version WHERE story_id = $1 AND branch_id = $2 AND content_hash = $3 LIMIT 1",
                &[&scope.story_id, &parent_branch, &parent_sha256],
            )
            .await
            .map_err(db)?;
        if parent.is_none() {
            return Err(StudioError::NotFound(format!("branch {parent_branch} has no revision with that hash")));
        }
        let added = tx
            .execute(
                "INSERT INTO story.screenplay_branch (story_id, branch_id, parent_branch, parent_sha256, head_revision) \
                 VALUES ($1, $2, $3, $4, 1) ON CONFLICT DO NOTHING",
                &[&scope.story_id, &branch_id, &parent_branch, &parent_sha256],
            )
            .await
            .map_err(db)?;
        if added == 0 {
            return Err(StudioError::Exists(format!("branch {branch_id} already exists")));
        }
        insert_revision(&tx, scope.story_id, branch_id, 1, d).await?;
        tx.commit().await.map_err(db)
    }

    /// The revisions of a branch, newest first, without their documents.
    pub async fn revisions(&self, scope: Scope<'_>, branch_id: &str) -> Result<Vec<Value>, StudioError> {
        check_id("branch id", branch_id)?;
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let rows = tx
            .query(
                "SELECT revision, content_hash FROM story.screenplay_version WHERE story_id = $1 AND branch_id = $2 \
                 ORDER BY revision DESC LIMIT $3",
                &[&scope.story_id, &branch_id, &MAX_ROWS],
            )
            .await
            .map_err(db)?;
        rows.iter().map(|r| Ok(json!({"revision": r.try_get::<_, i64>(0).map_err(db)?, "contentHash": r.try_get::<_, String>(1).map_err(db)?}))).collect()
    }

    /// One revision of a branch; `None` loads the head.
    pub async fn revision(&self, scope: Scope<'_>, branch_id: &str, revision: Option<i64>) -> Result<Value, StudioError> {
        check_id("branch id", branch_id)?;
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let row = tx
            .query_opt(
                "SELECT v.revision, v.content_hash, v.doc FROM story.screenplay_branch b \
                 JOIN story.screenplay_version v ON v.story_id = b.story_id AND v.branch_id = b.branch_id \
                 AND v.revision = COALESCE($3, b.head_revision) WHERE b.story_id = $1 AND b.branch_id = $2",
                &[&scope.story_id, &branch_id, &revision],
            )
            .await
            .map_err(db)?
            .ok_or_else(|| StudioError::NotFound(format!("no such revision on branch {branch_id}")))?;
        Ok(json!({
            "revision": row.try_get::<_, i64>(0).map_err(db)?,
            "contentHash": row.try_get::<_, String>(1).map_err(db)?,
            "doc": row.try_get::<_, Value>(2).map_err(db)?,
        }))
    }

    /// Stores the next revision if `expected_head` is still the head. Returns the new number.
    pub async fn save_revision(&self, scope: Scope<'_>, branch_id: &str, expected_head: i64, d: Doc<'_>) -> Result<i64, StudioError> {
        check_id("branch id", branch_id)?;
        check_doc(d)?;
        let next = expected_head.checked_add(1).ok_or_else(|| StudioError::Conflict("revision number is out of range".into()))?;
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let row = tx
            .query_opt("SELECT head_revision FROM story.screenplay_branch WHERE story_id = $1 AND branch_id = $2", &[&scope.story_id, &branch_id])
            .await
            .map_err(db)?
            .ok_or_else(|| StudioError::NotFound(format!("no branch {branch_id}")))?;
        let head: i64 = row.try_get(0).map_err(db)?;
        if head != expected_head {
            return Err(StudioError::Conflict(format!("branch {branch_id} is at revision {head}, not {expected_head}")));
        }
        insert_revision(&tx, scope.story_id, branch_id, next, d).await?;
        tx.execute("UPDATE story.screenplay_branch SET head_revision = $3 WHERE story_id = $1 AND branch_id = $2", &[&scope.story_id, &branch_id, &next])
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(next)
    }

    /// Stores the next version of an entity; `expected_version` 0 creates it. The kind of an
    /// existing entity does not change. Returns the new version.
    pub async fn save_entity(&self, scope: Scope<'_>, entity_id: &str, kind: &str, expected_version: i32, d: Doc<'_>) -> Result<i32, StudioError> {
        check_id("entity id", entity_id)?;
        check_doc(d)?;
        let next = expected_version.checked_add(1).filter(|v| *v >= 1).ok_or_else(|| StudioError::Conflict("version number is out of range".into()))?;
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let row = tx
            .query_opt("SELECT kind, current_version FROM story.entity WHERE story_id = $1 AND entity_id = $2", &[&scope.story_id, &entity_id])
            .await
            .map_err(db)?;
        let current: i32 = match &row {
            Some(r) => {
                let stored: String = r.try_get(0).map_err(db)?;
                if stored != kind {
                    return Err(StudioError::Conflict(format!("entity {entity_id} is a {stored}")));
                }
                r.try_get(1).map_err(db)?
            }
            None => 0,
        };
        if current != expected_version {
            return Err(StudioError::Conflict(format!("entity {entity_id} is at version {current}, not {expected_version}")));
        }
        tx.execute(
            "INSERT INTO story.entity (story_id, entity_id, kind, current_version) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (story_id, entity_id) DO UPDATE SET current_version = EXCLUDED.current_version",
            &[&scope.story_id, &entity_id, &kind, &next],
        )
        .await
        .map_err(db)?;
        tx.execute(
            "INSERT INTO story.entity_version (story_id, entity_id, version, content_hash, doc) VALUES ($1, $2, $3, $4, $5)",
            &[&scope.story_id, &entity_id, &next, &d.content_hash, d.doc],
        )
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(next)
    }

    /// One version of an entity; `None` loads the current one.
    pub async fn entity(&self, scope: Scope<'_>, entity_id: &str, version: Option<i32>) -> Result<Value, StudioError> {
        check_id("entity id", entity_id)?;
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let row = tx
            .query_opt(
                "SELECT e.kind, v.version, v.content_hash, v.doc FROM story.entity e \
                 JOIN story.entity_version v ON v.story_id = e.story_id AND v.entity_id = e.entity_id \
                 AND v.version = COALESCE($3, e.current_version) WHERE e.story_id = $1 AND e.entity_id = $2",
                &[&scope.story_id, &entity_id, &version],
            )
            .await
            .map_err(db)?
            .ok_or_else(|| StudioError::NotFound(format!("no such entity version of {entity_id}")))?;
        Ok(json!({
            "entityId": entity_id,
            "kind": row.try_get::<_, String>(0).map_err(db)?,
            "version": row.try_get::<_, i32>(1).map_err(db)?,
            "contentHash": row.try_get::<_, String>(2).map_err(db)?,
            "doc": row.try_get::<_, Value>(3).map_err(db)?,
        }))
    }

    /// The entities of a story, optionally of one kind, without their documents.
    pub async fn entities(&self, scope: Scope<'_>, kind: Option<&str>) -> Result<Vec<Value>, StudioError> {
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let rows = tx
            .query(
                "SELECT entity_id, kind, current_version FROM story.entity WHERE story_id = $1 AND ($2::text IS NULL OR kind = $2) \
                 ORDER BY entity_id LIMIT $3",
                &[&scope.story_id, &kind, &MAX_ROWS],
            )
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(json!({
                    "entityId": r.try_get::<_, String>(0).map_err(db)?,
                    "kind": r.try_get::<_, String>(1).map_err(db)?,
                    "version": r.try_get::<_, i32>(2).map_err(db)?,
                }))
            })
            .collect()
    }

    /// Adds an edge, or updates its invalidation flag.
    pub async fn add_edge(&self, scope: Scope<'_>, edge: EdgeRef<'_>, invalidate_on_revision: bool) -> Result<(), StudioError> {
        check_id("from id", edge.from_id)?;
        check_id("to id", edge.to_id)?;
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        tx.execute(
            "INSERT INTO story.edge (story_id, from_id, to_id, edge_type, invalidate_on_revision) VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (story_id, from_id, to_id, edge_type) DO UPDATE SET invalidate_on_revision = EXCLUDED.invalidate_on_revision",
            &[&scope.story_id, &edge.from_id, &edge.to_id, &edge.edge_type, &invalidate_on_revision],
        )
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Removes an edge; returns whether there was one.
    pub async fn delete_edge(&self, scope: Scope<'_>, edge: EdgeRef<'_>) -> Result<bool, StudioError> {
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let gone = tx
            .execute(
                "DELETE FROM story.edge WHERE story_id = $1 AND from_id = $2 AND to_id = $3 AND edge_type = $4",
                &[&scope.story_id, &edge.from_id, &edge.to_id, &edge.edge_type],
            )
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(gone > 0)
    }

    pub async fn edges(&self, scope: Scope<'_>) -> Result<Vec<Value>, StudioError> {
        transaction!(self, client, tx);
        owned(&tx, scope).await?;
        let rows = tx
            .query(
                "SELECT from_id, to_id, edge_type, invalidate_on_revision FROM story.edge WHERE story_id = $1 \
                 ORDER BY from_id, to_id, edge_type LIMIT $2",
                &[&scope.story_id, &MAX_ROWS],
            )
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(json!({
                    "fromId": r.try_get::<_, String>(0).map_err(db)?,
                    "toId": r.try_get::<_, String>(1).map_err(db)?,
                    "edgeType": r.try_get::<_, String>(2).map_err(db)?,
                    "invalidateOnRevision": r.try_get::<_, bool>(3).map_err(db)?,
                }))
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "story_studio_tests.rs"]
mod tests;
