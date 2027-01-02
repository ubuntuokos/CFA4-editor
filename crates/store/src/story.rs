//! Complementary `story` schema for Creative Workflow P0 entities.
//!
//! Does not duplicate `backlot.production`, `workflow_definition`, `workflow_instance`, `task` or
//! `cfa4_audit.*`. Optional `production_id` is stored by value so a later BacklotHub link can be
//! added without a cross-schema foreign key.

use cfa4_creative_workflow::CreativeSnapshot;
use serde_json::Value;

use crate::story_studio::StudioError;
use crate::{Store, StoreError, check_text};

/// Typed access to `story.*`.
pub struct StoryStore {
    pub(crate) store: Store,
}

impl StoryStore {
    pub(crate) fn new(store: Store) -> Self {
        Self { store }
    }

    /// Saves one creative project snapshot and the exploded P0 rows, in one transaction. Returns
    /// the snapshot as stored: characters and locations refer to `story.entity` (D0), so a caller
    /// continues from it.
    pub async fn save(&self, snapshot: &CreativeSnapshot, production_id: Option<&str>) -> Result<CreativeSnapshot, StudioError> {
        check_text("project id", &snapshot.project.id, 1, 256)?;
        check_text("title", &snapshot.project.title, 1, 512)?;
        check_text("goal", &snapshot.project.goal, 0, 4096)?;
        if let Some(pid) = production_id {
            check_text("production id", pid, 1, 64)?;
        }
        let mut snapshot = snapshot.clone();
        let revision = i32::try_from(snapshot.project.revision).unwrap_or(i32::MAX);
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let stored: Option<CreativeSnapshot> = tx
            .query_opt("SELECT snapshot FROM story.creative_project WHERE id = $1 FOR UPDATE", &[&snapshot.project.id])
            .await
            .map_err(StoreError::postgres)?
            .and_then(|row| row.try_get::<_, Value>(0).ok())
            .and_then(|value| serde_json::from_value(value).ok());
        let snap = serde_json::to_value(&snapshot).map_err(StoreError::query)?;
        tx.execute(
            "INSERT INTO story.creative_project (id, title, goal, state, revision, production_id, snapshot, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, now()) \
             ON CONFLICT (id) DO UPDATE SET title = EXCLUDED.title, goal = EXCLUDED.goal, state = EXCLUDED.state, \
             revision = EXCLUDED.revision, production_id = EXCLUDED.production_id, snapshot = EXCLUDED.snapshot, updated_at = now()",
            &[&snapshot.project.id, &snapshot.project.title, &snapshot.project.goal, &snapshot.project.state.name(), &revision, &production_id, &snap],
        )
        .await
        .map_err(StoreError::postgres)?;
        // after the project row: a screenplay refers to it
        crate::story_cast::bind(&tx, &mut snapshot, stored.as_ref()).await?;
        let bound = serde_json::to_value(&snapshot).map_err(StoreError::query)?;
        tx.execute("UPDATE story.creative_project SET snapshot = $2 WHERE id = $1", &[&snapshot.project.id, &bound]).await.map_err(StoreError::postgres)?;
        tx.execute("DELETE FROM story.canvas_version WHERE project_id = $1", &[&snapshot.project.id]).await.map_err(StoreError::postgres)?;
        tx.execute("DELETE FROM story.canvas_object WHERE project_id = $1", &[&snapshot.project.id]).await.map_err(StoreError::postgres)?;
        tx.execute("DELETE FROM story.workflow_step WHERE project_id = $1", &[&snapshot.project.id]).await.map_err(StoreError::postgres)?;
        tx.execute("DELETE FROM story.workflow_execution WHERE project_id = $1", &[&snapshot.project.id]).await.map_err(StoreError::postgres)?;
        tx.execute("DELETE FROM story.creative_workflow WHERE project_id = $1", &[&snapshot.project.id]).await.map_err(StoreError::postgres)?;

        let workflow_doc = serde_json::to_value(&snapshot.workflow).map_err(StoreError::query)?;
        tx.execute(
            "INSERT INTO story.creative_workflow (project_id, workflow_id, name, definition) VALUES ($1, $2, $3, $4)",
            &[&snapshot.project.id, &snapshot.workflow.id, &snapshot.workflow.name, &workflow_doc],
        )
        .await
        .map_err(StoreError::postgres)?;

        let steps = snapshot.execution.as_ref().map(|e| e.steps.as_slice()).unwrap_or(snapshot.workflow.steps.as_slice());
        if let Some(exec) = &snapshot.execution {
            let doc = serde_json::to_value(exec).map_err(StoreError::query)?;
            tx.execute(
                "INSERT INTO story.workflow_execution (project_id, execution_id, cancelled, paused, doc) VALUES ($1, $2, $3, $4, $5)",
                &[&snapshot.project.id, &exec.id, &exec.cancelled, &exec.paused, &doc],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        for step in steps {
            let doc = serde_json::to_value(step).map_err(StoreError::query)?;
            tx.execute(
                "INSERT INTO story.workflow_step (project_id, step_id, mode, state, doc) VALUES ($1, $2, $3, $4, $5)",
                &[&snapshot.project.id, &step.id, &step.mode.name(), &step.state.name(), &doc],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        for skill in &snapshot.skills {
            for version in &skill.versions {
                let doc = serde_json::to_value(version).map_err(StoreError::query)?;
                let ver = i32::try_from(version.version).unwrap_or(i32::MAX);
                tx.execute(
                    "INSERT INTO story.skill_version (skill_id, version, state, content_hash, doc) VALUES ($1, $2, $3, $4, $5) \
                     ON CONFLICT (skill_id, version) DO UPDATE SET state = EXCLUDED.state, content_hash = EXCLUDED.content_hash, doc = EXCLUDED.doc",
                    &[&version.skill_id, &ver, &version.state.name(), &version.content_hash, &doc],
                )
                .await
                .map_err(StoreError::postgres)?;
            }
        }
        for object in &snapshot.canvas.objects {
            let current = i32::try_from(object.current).unwrap_or(i32::MAX);
            tx.execute(
                "INSERT INTO story.canvas_object (project_id, object_id, kind, current_version) VALUES ($1, $2, $3, $4)",
                &[&snapshot.project.id, &object.id, &object.kind.name(), &current],
            )
            .await
            .map_err(StoreError::postgres)?;
            for version in &object.versions {
                let ver = i32::try_from(version.version).unwrap_or(i32::MAX);
                tx.execute(
                    "INSERT INTO story.canvas_version (project_id, object_id, version, content_hash, payload) VALUES ($1, $2, $3, $4, $5)",
                    &[&snapshot.project.id, &object.id, &ver, &version.content_hash, &version.payload],
                )
                .await
                .map_err(StoreError::postgres)?;
            }
        }
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(snapshot)
    }

    /// Loads a stored snapshot.
    pub async fn load(&self, project_id: &str) -> Result<Option<CreativeSnapshot>, StoreError> {
        check_text("project id", project_id, 1, 256)?;
        let client = self.store.client().await?;
        let row = client.query_opt("SELECT snapshot FROM story.creative_project WHERE id = $1", &[&project_id]).await.map_err(StoreError::postgres)?;
        let Some(row) = row else { return Ok(None) };
        let value: Value = row.try_get(0).map_err(StoreError::postgres)?;
        let snap: CreativeSnapshot = serde_json::from_value(value).map_err(|e| StoreError::Corrupt { id: project_id.to_owned(), detail: e.to_string() })?;
        Ok(Some(snap))
    }

    /// Lists stored creative projects.
    pub async fn list(&self) -> Result<Vec<Value>, StoreError> {
        let client = self.store.client().await?;
        let rows = client
            .query("SELECT id, title, state, revision FROM story.creative_project ORDER BY updated_at DESC LIMIT 1000", &[])
            .await
            .map_err(StoreError::postgres)?;
        let mut out = Vec::new();
        for row in rows {
            let id: String = row.try_get(0).map_err(StoreError::postgres)?;
            let title: String = row.try_get(1).map_err(StoreError::postgres)?;
            let state: String = row.try_get(2).map_err(StoreError::postgres)?;
            let revision: i32 = row.try_get(3).map_err(StoreError::postgres)?;
            out.push(serde_json::json!({"id": id, "title": title, "state": state, "revision": revision}));
        }
        Ok(out)
    }
}

#[cfg(test)]
#[path = "story_tests.rs"]
mod tests;
