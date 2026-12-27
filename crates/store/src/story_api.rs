//! `story.*` JSON methods for Creative Workflow persistence, shared by `cfa4-cli serve`.
//! Editing never depends on these methods: a missing cluster is a handled error.

use cfa4_creative_workflow::CreativeSnapshot;
use serde_json::{Value, json};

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
    matches!(method, "story.save" | "story.load" | "story.list")
}

pub fn handle(method: &str, p: &Value) -> Result<Value, StoryError> {
    match method {
        "story.save" => {
            let snap: CreativeSnapshot = serde_json::from_value(p.get("snapshot").cloned().unwrap_or(Value::Null)).map_err(|e| bad(e.to_string()))?;
            let production = p.get("productionId").and_then(Value::as_str).map(str::to_owned);
            run(move |store| async move {
                store.story().save(&snap, production.as_deref()).await.map_err(store_error)?;
                Ok(json!({ "saved": snap.project.id }))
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
        _ => Err(bad(format!("unknown story method `{method}`"))),
    }
}
