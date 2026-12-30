//! `assurance.*` JSON methods (CFA4-AUDIT-PROJECT-001), served by `cfa4-cli serve` and the
//! `cfa4-cli assurance` subcommand when built with the `assurance` feature. No method records a
//! human verdict: that is the Qt GUI's own `human_only` path (R5.12).

use cfa4_assurance::{RuleSet, Run, legacy, report};
use serde_json::{Value, json};

use crate::{Store, StoreConfig, StoreError};

/// A failure with a stable code.
#[derive(Debug)]
pub struct AssuranceApiError {
    pub code: &'static str,
    pub message: String,
}

fn error(code: &'static str, message: impl std::fmt::Display) -> AssuranceApiError {
    AssuranceApiError { code, message: message.to_string() }
}

fn store_error(e: StoreError) -> AssuranceApiError {
    match &e {
        // the message already ends with the hint
        StoreError::Unavailable { .. } => error("ASSURANCE_STORE_UNAVAILABLE", e),
        _ => error("ASSURANCE_STORE_ERROR", e),
    }
}

fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, AssuranceApiError> {
    p.get(key).and_then(Value::as_str).ok_or_else(|| error("ASSURANCE_BAD_PARAMS", format!("`{key}` must be a string")))
}

/// Run one store operation on its own thread and runtime, as `plan_api` does.
fn run<F, Fut>(op: F) -> Result<Value, AssuranceApiError>
where
    F: FnOnce(Store) -> Fut + Send,
    Fut: std::future::Future<Output = Result<Value, AssuranceApiError>>,
{
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| error("ASSURANCE_RUNTIME", e))?;
                rt.block_on(async {
                    let config = StoreConfig::load().map_err(store_error)?;
                    let store = Store::connect(&config).await.map_err(store_error)?;
                    op(store).await
                })
            })
            .join()
            .unwrap_or_else(|_| Err(error("ASSURANCE_INTERNAL", "internal error in an assurance.* call; it did not complete")))
    })
}

/// Store a finished run of `cfa4-cli assurance run --save`.
pub fn save(rules: &RuleSet, finished: &Run) -> Result<Value, AssuranceApiError> {
    run(|store| async move {
        store.assurance().save_run(rules, finished).await.map_err(store_error)?;
        Ok(json!({ "saved": true }))
    })
}

/// Whether `method` is one of ours.
pub fn owns(method: &str) -> bool {
    matches!(method, "assurance.rules" | "assurance.runs" | "assurance.report" | "assurance.legacyImport")
}

pub fn handle(method: &str, p: &Value) -> Result<Value, AssuranceApiError> {
    match method {
        "assurance.rules" => {
            let rules = RuleSet::builtin().map_err(|e| error("ASSURANCE_BAD_RULE", e))?;
            let digest = rules.digest().map_err(|e| error("ASSURANCE_BAD_RULE", e))?;
            Ok(json!({ "rulesetSha256": digest, "rules": rules.iter().collect::<Vec<_>>() }))
        }
        "assurance.runs" => run(|store| async move { Ok(json!({ "runs": store.assurance().runs().await.map_err(store_error)? })) }),
        "assurance.report" => {
            let id = text(p, "runId")?.to_owned();
            let rules = RuleSet::builtin().map_err(|e| error("ASSURANCE_BAD_RULE", e))?;
            run(|store| async move {
                let stored = store.assurance().report(&id).await.map_err(store_error)?.ok_or_else(|| error("ASSURANCE_RUN_NOT_FOUND", id))?;
                // The report stays as stored; what has expired since is listed next to it.
                let expired = report::expired(&stored, &rules, chrono::DateTime::from(std::time::SystemTime::now()));
                Ok(json!({ "report": stored, "expired": expired }))
            })
        }
        "assurance.legacyImport" => {
            let path = text(p, "path")?;
            let size = std::fs::metadata(path).map_err(|e| error("ASSURANCE_LEGACY", e))?;
            if !size.is_file() || size.len() > legacy::MAX_INVENTORY_BYTES as u64 {
                return Err(error("ASSURANCE_LEGACY", "not a regular file of an accepted size"));
            }
            let content = std::fs::read_to_string(path).map_err(|e| error("ASSURANCE_LEGACY", e))?;
            let records = legacy::parse_inventory(&content).map_err(|e| error("ASSURANCE_LEGACY", e))?;
            run(|store| async move {
                store.migrate().await.map_err(store_error)?;
                let added = store.assurance().import_legacy(&records).await.map_err(store_error)?;
                Ok(json!({ "records": records.len(), "added": added }))
            })
        }
        _ => Err(error("ASSURANCE_BAD_PARAMS", format!("unknown method {method}"))),
    }
}
