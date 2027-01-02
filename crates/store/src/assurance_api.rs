//! `assurance.*` JSON methods (CFA4-AUDIT-PROJECT-001), served by `cfa4-cli serve` and the
//! `cfa4-cli assurance` subcommand when built with the `assurance` feature. The one method
//! that records a human judgement is apart (`handle_human`): only `serve` offers it, for the Qt
//! GUI's own `human_only` path (R5.12).

use cfa4_assurance::{EvidenceLevel, EvidenceStore, RuleSet, Run, Status, legacy, report, report_md};
use serde_json::{Value, json};

use crate::assurance::NewVerdict;
use crate::{Store, StoreConfig, StoreError};

/// The only method of the GUI's own path.
pub const HUMAN_VERDICT: &str = "assurance.recordVerdict";

/// The largest file a judgement takes as its evidence.
const MAX_PROOF_BYTES: u64 = 4 * 1024 * 1024;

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
        // the first run on a database is also what creates the schema
        store.migrate().await.map_err(store_error)?;
        store.assurance().save_run(rules, finished).await.map_err(store_error)?;
        Ok(json!({ "saved": true }))
    })
}

/// Whether `method` is one of ours.
pub fn owns(method: &str) -> bool {
    matches!(
        method,
        "assurance.rules" | "assurance.runs" | "assurance.report" | "assurance.legacyImport" | "assurance.findings" | "assurance.legacy" | "assurance.evidence"
    )
}

fn evidence_store() -> Result<EvidenceStore, AssuranceApiError> {
    EvidenceStore::default_dir().map(EvidenceStore::new).ok_or_else(|| error("ASSURANCE_EVIDENCE", "no data directory"))
}

/// A regular text file of an accepted size.
fn read_text(path: &str, limit: u64) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > limit {
        return Err("not a regular file of an accepted size".into());
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

fn now() -> String {
    chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// `assurance.recordVerdict {runId, ruleId, scope, status, note, evidencePath}`: a person's
/// judgement of a manual rule, with a text file as its evidence.
pub fn handle_human(p: &Value) -> Result<Value, AssuranceApiError> {
    let (run_id, rule_id, scope) = (text(p, "runId")?.to_owned(), text(p, "ruleId")?.to_owned(), text(p, "scope")?.to_owned());
    let status = match text(p, "status")? {
        "PASS" => Status::Pass,
        "FAIL" => Status::Fail,
        other => return Err(error("ASSURANCE_BAD_PARAMS", format!("`{other}` is not PASS or FAIL"))),
    };
    let note = text(p, "note")?.trim().to_owned();
    if note.is_empty() {
        return Err(error("ASSURANCE_BAD_PARAMS", "a judgement needs a note"));
    }
    let path = text(p, "evidencePath")?;
    let proof = read_text(path, MAX_PROOF_BYTES).map_err(|e| error("ASSURANCE_EVIDENCE", format!("{path}: {e}")))?;
    if proof.trim().is_empty() {
        return Err(error("ASSURANCE_EVIDENCE", "the evidence file is empty"));
    }
    let evidence = evidence_store()?.put(&proof, EvidenceLevel::Tested, "verdict", path, &now()).map_err(|e| error("ASSURANCE_EVIDENCE", e))?;
    let rules = RuleSet::builtin().map_err(|e| error("ASSURANCE_BAD_RULE", e))?;
    let actor = std::env::var("USER").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "local user".into());
    run(|store| async move {
        store.migrate().await.map_err(store_error)?;
        let verdict = NewVerdict { run_id: &run_id, rule_id: &rule_id, scope: &scope, status, note: &note, actor: &actor, evidence: &evidence };
        store.assurance().record_verdict(&rules, &verdict).await.map_err(store_error)?;
        Ok(json!({ "recorded": true }))
    })
}

pub fn handle(method: &str, p: &Value) -> Result<Value, AssuranceApiError> {
    match method {
        "assurance.rules" => {
            let rules = RuleSet::builtin().map_err(|e| error("ASSURANCE_BAD_RULE", e))?;
            let digest = rules.digest().map_err(|e| error("ASSURANCE_BAD_RULE", e))?;
            Ok(json!({ "rulesetSha256": digest, "rules": rules.iter().collect::<Vec<_>>() }))
        }
        "assurance.runs" => run(|store| async move { Ok(json!({ "runs": store.assurance().runs().await.map_err(store_error)? })) }),
        "assurance.findings" => run(|store| async move { Ok(json!({ "findings": store.assurance().findings().await.map_err(store_error)? })) }),
        "assurance.legacy" => run(|store| async move { Ok(json!({ "records": store.assurance().legacy_rows().await.map_err(store_error)? })) }),
        "assurance.evidence" => {
            // The store checks the name and the content; the text was redacted when it was written.
            let content = evidence_store()?.read(text(p, "sha256")?).map_err(|e| error("ASSURANCE_EVIDENCE", e))?;
            let shown: String = content.chars().take(200_000).collect();
            Ok(json!({ "truncated": shown.len() < content.len(), "text": shown }))
        }
        "assurance.report" => {
            let want_markdown = p.get("markdown").and_then(Value::as_bool).unwrap_or(false);
            let id = text(p, "runId")?.to_owned();
            let rules = RuleSet::builtin().map_err(|e| error("ASSURANCE_BAD_RULE", e))?;
            run(|store| async move {
                let stored = store.assurance().report(&id).await.map_err(store_error)?.ok_or_else(|| error("ASSURANCE_RUN_NOT_FOUND", id.clone()))?;
                // The report stays as stored; what has expired since is listed next to it.
                let expired = report::expired(&stored, &rules, chrono::DateTime::from(std::time::SystemTime::now()));
                // A database that has not had the judgement table yet has no judgements.
                let verdicts = store.assurance().verdicts(&id).await.unwrap_or_default();
                let markdown = match want_markdown {
                    true => Some(report_md::markdown(&stored).map_err(|e| error("ASSURANCE_BAD_REPORT", e))?),
                    false => None,
                };
                Ok(json!({ "report": stored, "expired": expired, "verdicts": verdicts, "markdown": markdown }))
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
