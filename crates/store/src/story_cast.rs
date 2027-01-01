//! Characters and locations have one owner, `story.entity` (CFA4-CREATIVE-AI-WORKFLOW-001 D0).
//! On a save, a canvas `CHARACTER` or `LOCATION` object that still holds text becomes the next
//! version of its entity, and its payload becomes `{"entityId", "version"}`.

use cfa4_creative_workflow::hash::hash_text;
use cfa4_creative_workflow::{CanvasObject, CanvasObjectKind, CreativeSnapshot};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

use crate::StoreError;
use crate::story_studio::StudioError;

fn db(e: tokio_postgres::Error) -> StudioError {
    StudioError::Store(StoreError::postgres(e))
}

/// The version a payload refers to, if it is a reference to the entity of `object_id`.
fn reference(object_id: &str, payload: &str) -> Option<i32> {
    let value: Value = serde_json::from_str(payload).ok()?;
    let map = value.as_object()?;
    if map.len() != 2 || map.get("entityId")?.as_str()? != object_id {
        return None;
    }
    i32::try_from(map.get("version")?.as_i64()?).ok().filter(|v| *v >= 1)
}

fn entity_doc(payload: &str) -> Value {
    match serde_json::from_str::<Value>(payload) {
        Ok(doc) if doc.is_object() => doc,
        _ => json!({ "text": payload }),
    }
}

/// The newest entity version this object is known to have seen, in `object` or in what was stored.
fn seen(object: &CanvasObject, stored: Option<&CanvasObject>) -> i32 {
    let versions = object.versions.iter().chain(stored.into_iter().flat_map(|o| o.versions.iter()));
    versions.filter_map(|v| reference(&object.id, &v.payload)).max().unwrap_or(0)
}

/// The project's oldest screenplay; a project without one gets a screenplay with no branch yet.
async fn cast_story(tx: &Transaction<'_>, project_id: &str) -> Result<String, StudioError> {
    let oldest = tx
        .query_opt("SELECT story_id FROM story.screenplay WHERE project_id = $1 ORDER BY created_at, story_id LIMIT 1 FOR UPDATE", &[&project_id])
        .await
        .map_err(db)?;
    if let Some(row) = oldest {
        return row.try_get(0).map_err(db);
    }
    let story_id = if project_id.len() <= 80 { project_id.to_owned() } else { format!("cast-{}", &hash_text(project_id)[..40]) };
    let added = tx
        .execute("INSERT INTO story.screenplay (story_id, project_id) VALUES ($1, $2) ON CONFLICT DO NOTHING", &[&story_id, &project_id])
        .await
        .map_err(db)?;
    if added == 0 {
        return Err(StudioError::Exists(format!("screenplay {story_id} belongs to another project")));
    }
    Ok(story_id)
}

/// Moves the cast of `snapshot` into `story.entity`. A change made on an outdated version is a
/// [`StudioError::Conflict`], and an unchanged object never overwrites a newer entity.
pub(crate) async fn bind(tx: &Transaction<'_>, snapshot: &mut CreativeSnapshot, stored: Option<&CreativeSnapshot>) -> Result<(), StudioError> {
    let project_id = snapshot.project.id.clone();
    let mut story_id: Option<String> = None;
    for object in &mut snapshot.canvas.objects {
        let kind = match object.kind {
            CanvasObjectKind::Character => "CHARACTER",
            CanvasObjectKind::Location => "LOCATION",
            _ => continue,
        };
        let Some(at) = object.versions.iter().position(|v| v.version == object.current) else { continue };
        let payload = object.versions.get(at).map(|v| v.payload.clone()).unwrap_or_default();
        let story = match &story_id {
            Some(id) => id.clone(),
            None => story_id.insert(cast_story(tx, &project_id).await?).clone(),
        };
        if let Some(version) = reference(&object.id, &payload) {
            let found = tx
                .query_opt("SELECT 1 FROM story.entity_version WHERE story_id = $1 AND entity_id = $2 AND version = $3", &[&story, &object.id, &version])
                .await
                .map_err(db)?;
            if found.is_none() {
                return Err(StudioError::NotFound(format!("no such entity version of {}", object.id)));
            }
            continue;
        }
        if object.id.len() > 80 {
            return Err(StudioError::Store(StoreError::Query { detail: format!("a character or location id is at most 80 bytes: {}", object.id) }));
        }
        let previous = seen(object, stored.and_then(|s| s.canvas.objects.iter().find(|o| o.id == object.id)));
        let doc = entity_doc(&payload);
        let current = tx
            .query_opt(
                "SELECT e.kind, e.current_version, v.doc FROM story.entity e JOIN story.entity_version v \
                 ON v.story_id = e.story_id AND v.entity_id = e.entity_id AND v.version = $3 \
                 WHERE e.story_id = $1 AND e.entity_id = $2",
                &[&story, &object.id, &previous],
            )
            .await
            .map_err(db)?;
        let unchanged = match &current {
            Some(row) => row.try_get::<_, Value>(2).map_err(db)? == doc,
            None => false,
        };
        let version = if unchanged {
            previous
        } else {
            let head = tx
                .query_opt("SELECT kind, current_version FROM story.entity WHERE story_id = $1 AND entity_id = $2", &[&story, &object.id])
                .await
                .map_err(db)?;
            let head: i32 = match head {
                Some(row) if row.try_get::<_, String>(0).map_err(db)? != kind => {
                    return Err(StudioError::Conflict(format!("entity {} is not a {kind}", object.id)));
                }
                Some(row) => row.try_get(1).map_err(db)?,
                None => 0,
            };
            if head != previous {
                return Err(StudioError::Conflict(format!("entity {} is at version {head}, not {previous}", object.id)));
            }
            let next = head.checked_add(1).ok_or_else(|| StudioError::Conflict("version number is out of range".into()))?;
            tx.execute(
                "INSERT INTO story.entity (story_id, entity_id, kind, current_version) VALUES ($1, $2, $3, $4) \
                 ON CONFLICT (story_id, entity_id) DO UPDATE SET current_version = EXCLUDED.current_version",
                &[&story, &object.id, &kind, &next],
            )
            .await
            .map_err(db)?;
            let hash = hash_text(&doc.to_string());
            tx.execute(
                "INSERT INTO story.entity_version (story_id, entity_id, version, content_hash, doc) VALUES ($1, $2, $3, $4, $5)",
                &[&story, &object.id, &next, &hash, &doc],
            )
            .await
            .map_err(db)?;
            next
        };
        if let Some(stored_version) = object.versions.get_mut(at) {
            stored_version.payload = json!({ "entityId": object.id, "version": version }).to_string();
            stored_version.content_hash = hash_text(&stored_version.payload);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "story_cast_tests.rs"]
mod tests;
