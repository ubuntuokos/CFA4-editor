//! `story.*` JSON methods for Creative Workflow persistence, shared by `cfa4-cli serve`.
//! Editing never depends on these methods: a missing cluster is a handled error.
//!
//! The studio methods (ADR 0025) take `storyId`, and `projectId` when the story belongs to a
//! creative project. `doc` is stored as given, `contentHash` is its hash as the caller computes it.
//!
//! - `story.save` {snapshot, productionId?} returns `snapshot` as stored: canvas characters and
//!   locations refer to `story.entity`. The caller continues from that snapshot.
//! - `story.screenplay.create` {branchId?, doc, contentHash}; `story.screenplay.list` {projectId?}
//! - `story.branch.list`; `story.branch.fork` {branchId, parentBranch, parentSha256, doc, contentHash}
//! - `story.revision.list` {branchId}; `story.revision.load` {branchId, revision?};
//!   `story.revision.save` {branchId, expectedHead, doc, contentHash}
//! - `story.entity.save` {entityId, kind, expectedVersion, doc, contentHash};
//!   `story.entity.load` {entityId, version?}; `story.entity.list` {kind?}
//! - `story.edge.add` {fromId, toId, edgeType, invalidateOnRevision}; `story.edge.delete`
//!   {fromId, toId, edgeType}; `story.edge.list`

use cfa4_creative_workflow::CreativeSnapshot;
use serde_json::{Value, json};

use crate::story_studio::{Doc, EdgeRef, Scope, StudioError};
use crate::{Store, StoreConfig, StoreError};

/// A failure with a stable code.
#[derive(Debug)]
pub struct StoryError {
    pub code: &'static str,
    pub message: String,
}

fn bad(message: impl Into<String>) -> StoryError {
    StoryError { code: "STORY_BAD_PARAMS", message: message.into() }
}

fn store_error(e: StoreError) -> StoryError {
    let code = match &e {
        StoreError::Unavailable { .. } => "STORY_STORE_UNAVAILABLE",
        StoreError::Query { .. } => "STORY_STORE_REFUSED",
        _ => "STORY_STORE_ERROR",
    };
    let message = match &e {
        StoreError::Unavailable { hint, .. } => format!("{e}. {hint}"),
        _ => e.to_string(),
    };
    StoryError { code, message }
}

fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, StoryError> {
    p.get(key).and_then(Value::as_str).ok_or_else(|| bad(format!("`{key}` must be a string")))
}

fn studio_error(e: StudioError) -> StoryError {
    match e {
        StudioError::Store(e) => store_error(e),
        StudioError::NotFound(message) => StoryError { code: "STORY_NOT_FOUND", message },
        StudioError::Exists(message) => StoryError { code: "STORY_EXISTS", message },
        StudioError::Conflict(message) => StoryError { code: "STORY_CONFLICT", message },
    }
}

fn optional_text<'a>(p: &'a Value, key: &str) -> Result<Option<&'a str>, StoryError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => text(p, key).map(Some),
    }
}

fn integer(p: &Value, key: &str) -> Result<i64, StoryError> {
    p.get(key).and_then(Value::as_i64).ok_or_else(|| bad(format!("`{key}` must be an integer")))
}

fn optional_integer(p: &Value, key: &str) -> Result<Option<i64>, StoryError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => integer(p, key).map(Some),
    }
}

fn narrow(value: i64, key: &str) -> Result<i32, StoryError> {
    i32::try_from(value).map_err(|_| bad(format!("`{key}` is out of range")))
}

fn scope(p: &Value) -> Result<Scope<'_>, StoryError> {
    Ok(Scope { story_id: text(p, "storyId")?, project_id: optional_text(p, "projectId")? })
}

fn document(p: &Value) -> Result<Doc<'_>, StoryError> {
    Ok(Doc { doc: p.get("doc").ok_or_else(|| bad("`doc` is missing"))?, content_hash: text(p, "contentHash")? })
}

fn edge(p: &Value) -> Result<EdgeRef<'_>, StoryError> {
    Ok(EdgeRef { from_id: text(p, "fromId")?, to_id: text(p, "toId")?, edge_type: text(p, "edgeType")? })
}

/// The studio methods.
async fn studio(store: Store, method: &str, p: &Value) -> Result<Value, StoryError> {
    let story = store.story();
    let done = match method {
        "story.screenplay.create" => {
            let branch = optional_text(p, "branchId")?.unwrap_or("main");
            let s = scope(p)?;
            story.create_screenplay(s, branch, document(p)?).await.map(|()| json!({"storyId": s.story_id, "branchId": branch, "revision": 1}))
        }
        "story.screenplay.list" => story.screenplays(optional_text(p, "projectId")?).await.map(|rows| json!({ "screenplays": rows })),
        "story.branch.list" => story.branches(scope(p)?).await.map(|rows| json!({ "branches": rows })),
        "story.branch.fork" => {
            let branch = text(p, "branchId")?;
            let (parent, hash) = (text(p, "parentBranch")?, text(p, "parentSha256")?);
            story.fork_branch(scope(p)?, branch, parent, hash, document(p)?).await.map(|()| json!({"branchId": branch, "revision": 1}))
        }
        "story.revision.list" => story.revisions(scope(p)?, text(p, "branchId")?).await.map(|rows| json!({ "revisions": rows })),
        "story.revision.load" => story.revision(scope(p)?, text(p, "branchId")?, optional_integer(p, "revision")?).await,
        "story.revision.save" => story
            .save_revision(scope(p)?, text(p, "branchId")?, integer(p, "expectedHead")?, document(p)?)
            .await
            .map(|revision| json!({ "revision": revision })),
        "story.entity.save" => {
            let expected = narrow(integer(p, "expectedVersion")?, "expectedVersion")?;
            story.save_entity(scope(p)?, text(p, "entityId")?, text(p, "kind")?, expected, document(p)?).await.map(|version| json!({ "version": version }))
        }
        "story.entity.load" => {
            let version = optional_integer(p, "version")?.map(|v| narrow(v, "version")).transpose()?;
            story.entity(scope(p)?, text(p, "entityId")?, version).await
        }
        "story.entity.list" => story.entities(scope(p)?, optional_text(p, "kind")?).await.map(|rows| json!({ "entities": rows })),
        "story.edge.add" => {
            let invalidate = p.get("invalidateOnRevision").and_then(Value::as_bool).ok_or_else(|| bad("`invalidateOnRevision` must be a boolean"))?;
            story.add_edge(scope(p)?, edge(p)?, invalidate).await.map(|()| json!({ "added": true }))
        }
        "story.edge.delete" => story.delete_edge(scope(p)?, edge(p)?).await.map(|deleted| json!({ "deleted": deleted })),
        "story.edge.list" => story.edges(scope(p)?).await.map(|rows| json!({ "edges": rows })),
        _ => return Err(bad(format!("unknown story method `{method}`"))),
    };
    done.map_err(studio_error)
}

const STUDIO_METHODS: [&str; 13] = [
    "story.screenplay.create",
    "story.screenplay.list",
    "story.branch.list",
    "story.branch.fork",
    "story.revision.list",
    "story.revision.load",
    "story.revision.save",
    "story.entity.save",
    "story.entity.load",
    "story.entity.list",
    "story.edge.add",
    "story.edge.delete",
    "story.edge.list",
];

fn run<F, Fut>(op: F) -> Result<Value, StoryError>
where
    F: FnOnce(Store) -> Fut + Send,
    Fut: std::future::Future<Output = Result<Value, StoryError>>,
{
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| StoryError { code: "STORY_RUNTIME", message: e.to_string() })?;
                rt.block_on(async {
                    let config = StoreConfig::load().map_err(store_error)?;
                    let store = Store::connect(&config).await.map_err(store_error)?;
                    store.migrate().await.map_err(store_error)?;
                    op(store).await
                })
            })
            .join()
            .unwrap_or_else(|_| Err(StoryError { code: "STORY_INTERNAL", message: "internal error in a story.* call; it did not complete".into() }))
    })
}

/// Whether `method` is one of ours.
pub fn owns(method: &str) -> bool {
    matches!(method, "story.save" | "story.load" | "story.list") || STUDIO_METHODS.contains(&method)
}

pub fn handle(method: &str, p: &Value) -> Result<Value, StoryError> {
    match method {
        "story.save" => {
            let snap: CreativeSnapshot = serde_json::from_value(p.get("snapshot").cloned().unwrap_or(Value::Null)).map_err(|e| bad(e.to_string()))?;
            let production = p.get("productionId").and_then(Value::as_str).map(str::to_owned);
            run(move |store| async move {
                let stored = store.story().save(&snap, production.as_deref()).await.map_err(studio_error)?;
                Ok(json!({ "saved": stored.project.id, "snapshot": stored }))
            })
        }
        "story.load" => {
            let id = text(p, "id")?.to_owned();
            run(move |store| async move {
                match store.story().load(&id).await.map_err(store_error)? {
                    Some(snap) => serde_json::to_value(snap).map_err(|e| StoryError { code: "STORY_STORE_ERROR", message: e.to_string() }),
                    None => Err(StoryError { code: "STORY_NOT_FOUND", message: format!("no creative project {id}") }),
                }
            })
        }
        "story.list" => run(|store| async move {
            let rows = store.story().list().await.map_err(store_error)?;
            Ok(json!({ "projects": rows }))
        }),
        _ if STUDIO_METHODS.contains(&method) => {
            let (method, p) = (method.to_owned(), p.clone());
            run(move |store| async move { studio(store, &method, &p).await })
        }
        _ => Err(bad(format!("unknown story method `{method}`"))),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{STUDIO_METHODS, owns, studio};
    use crate::testdb::setup;

    #[tokio::test]
    async fn the_studio_methods_take_their_parameters_and_report_stable_codes() {
        assert!(STUDIO_METHODS.iter().all(|m| owns(m)));
        let Some((_db, store)) = setup().await else { return };
        store.migrate().await.expect("migrate");
        let hash = "a".repeat(64);
        let call = async |method: &str, mut p: serde_json::Value| {
            p["storyId"] = json!("s1");
            studio(store.clone(), method, &p).await.map_err(|e| e.code)
        };
        let doc = json!({ "doc": {}, "contentHash": hash });
        assert_eq!(call("story.screenplay.create", doc.clone()).await.map(|v| v["branchId"].clone()), Ok(json!("main")));
        assert_eq!(call("story.screenplay.create", doc).await, Err("STORY_EXISTS"));
        let save = json!({ "branchId": "main", "expectedHead": 1, "doc": {}, "contentHash": hash });
        assert_eq!(call("story.revision.save", save.clone()).await, Ok(json!({ "revision": 2 })));
        assert_eq!(call("story.revision.save", save).await, Err("STORY_CONFLICT"));
        assert_eq!(call("story.revision.load", json!({ "branchId": "main" })).await.map(|v| v["revision"].clone()), Ok(json!(2)));
        assert_eq!(call("story.revision.load", json!({ "branchId": "main", "projectId": "p" })).await, Err("STORY_NOT_FOUND"));
        assert_eq!(call("story.revision.load", json!({ "branchId": 1 })).await, Err("STORY_BAD_PARAMS"));
        assert_eq!(call("story.entity.load", json!({ "entityId": "c", "version": 1_i64 << 40 })).await, Err("STORY_BAD_PARAMS"));
    }
}
