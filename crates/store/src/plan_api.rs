//! `plan.*` JSON methods (Plan Review, PLR-F1/F2), shared by `cfa4-cli serve` and the MCP server: `plan.submit`, `plan.list`, `plan.get`,
//! `plan.outline`, and from F2 `plan.versions`, `plan.revise`, `plan.diff`, `plan.annotations` and the user-side
//! `plan.annotation.create|edit|event|reanchor`. The MCP server exposes only `plan.submit` and `plan.revise`. They are backed by the `plan` schema of the CFA4 PostgreSQL cluster, not by the
//! project session. None of them approves anything: approval and execution authorization are `human_only`
//! commands (ADR 0017) with no method here.

use crate::plan::SubmitContext;
use crate::plan_annot::{AnnotateContext, EventContext, ReviseContext};
use crate::{Store, StoreConfig, StoreError};
use cfa4_plan_review::{PlanSubmission, validate_submission};
use serde_json::{Value, json};

/// A failure with a stable code.
#[derive(Debug)]
pub struct PlanError {
    pub code: &'static str,
    pub message: String,
}

fn bad(message: impl Into<String>) -> PlanError {
    PlanError { code: "PLAN_BAD_PARAMS", message: message.into() }
}

/// Stable codes a store refusal can carry as the start of its detail (`CODE: text`).
const REFUSAL_CODES: &[&str] = &[
    "ANCHOR_EMPTY",
    "ANCHOR_TOO_LONG",
    "ANCHOR_OUT_OF_RANGE",
    "ANNOTATION_KIND_UNKNOWN",
    "ANNOTATION_EVENT_UNKNOWN",
    "ANNOTATION_RESOLUTION_UNKNOWN",
    "ANNOTATION_USER_ONLY",
    "ANNOTATION_STATE",
    "ANNOTATION_DELETED",
    "ANNOTATION_NOT_FOUND",
    "AGENT_RESPONSE_ONLY_ON_ADDRESSED",
    "ACTOR_KIND_UNKNOWN",
    "VERSION_NOT_FOUND",
    "SECTION_NOT_FOUND",
    "PLAN_NOT_FOUND",
    "REVISE_STALE_BASE",
    "CHANGE_SUMMARY_REQUIRED",
    "REANCHOR_NOT_PENDING",
    "REANCHOR_TEXT_MISMATCH",
    "DIFF_DIFFERENT_PLANS",
];

fn store_error(e: StoreError) -> PlanError {
    if let StoreError::Query { detail } = &e
        && let Some(code) = REFUSAL_CODES.iter().find(|c| detail.starts_with(&format!("{c}:")))
    {
        return PlanError { code, message: detail.clone() };
    }
    let code = match &e {
        StoreError::Unavailable { .. } => "PLAN_STORE_UNAVAILABLE",
        StoreError::Query { .. } => "PLAN_STORE_REFUSED",
        _ => "PLAN_STORE_ERROR",
    };
    let message = match &e {
        StoreError::Unavailable { hint, .. } => format!("{e}. {hint}"),
        _ => e.to_string(),
    };
    PlanError { code, message }
}

fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, PlanError> {
    p.get(key).and_then(Value::as_str).ok_or_else(|| bad(format!("`{key}` must be a string")))
}

fn opt_text<'a>(p: &'a Value, key: &str) -> Result<Option<&'a str>, PlanError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(bad(format!("`{key}` must be a string"))),
    }
}

/// A UUIDv7 from the clock and `/dev/urandom` (Linux only, like the whole project).
fn uuid_v7() -> Result<String, PlanError> {
    use std::io::Read;
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) as u64;
    let mut rnd = [0u8; 10];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut rnd)).map_err(|e| PlanError { code: "PLAN_NO_RANDOM", message: e.to_string() })?;
    let mut b = [0u8; 16];
    b[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    b[6..].copy_from_slice(&rnd);
    b[6] = (b[6] & 0x0f) | 0x70;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]))
}

/// Run one async store operation on its own thread and runtime: `handle` is synchronous and can be called
/// from inside a process-wide runtime, where blocking on another one would panic.
fn run<F, Fut>(op: F) -> Result<Value, PlanError>
where
    F: FnOnce(Store) -> Fut + Send,
    Fut: std::future::Future<Output = Result<Value, PlanError>>,
{
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| PlanError { code: "PLAN_RUNTIME", message: e.to_string() })?;
                rt.block_on(async {
                    let config = StoreConfig::load().map_err(store_error)?;
                    let store = Store::connect(&config).await.map_err(store_error)?;
                    op(store).await
                })
            })
            .join()
            .unwrap_or_else(|_| Err(PlanError { code: "PLAN_INTERNAL", message: "internal error in a plan.* call; it did not complete".into() }))
    })
}

/// Whether `method` is one of ours.
pub fn owns(method: &str) -> bool {
    matches!(
        method,
        "plan.submit"
            | "plan.list"
            | "plan.get"
            | "plan.outline"
            | "plan.versions"
            | "plan.revise"
            | "plan.diff"
            | "plan.annotations"
            | "plan.annotation.create"
            | "plan.annotation.edit"
            | "plan.annotation.event"
            | "plan.annotation.reanchor"
    )
}

pub fn handle(method: &str, p: &Value) -> Result<Value, PlanError> {
    match method {
        "plan.submit" => submit(p),
        "plan.list" => {
            let project = opt_text(p, "projectRef")?.map(str::to_owned);
            run(|store| async move {
                let rows = store.plan().list(project.as_deref()).await.map_err(store_error)?;
                Ok(json!({ "plans": rows }))
            })
        }
        "plan.get" => {
            let id = text(p, "versionId")?.to_owned();
            run(|store| async move {
                match store.plan().get(&id).await.map_err(store_error)? {
                    Some(v) => Ok(json!(v)),
                    None => Err(PlanError { code: "PLAN_NOT_FOUND", message: format!("no plan version {id}") }),
                }
            })
        }
        "plan.outline" => {
            let id = text(p, "versionId")?.to_owned();
            run(|store| async move {
                let sections = store.plan().sections(&id).await.map_err(store_error)?;
                let outline: Vec<Value> = sections
                    .into_iter()
                    .map(|s| json!({"seq": s.seq, "key": s.key, "level": s.level, "title": s.title, "blockCount": s.block_count, "blocks": s.blocks}))
                    .collect();
                Ok(json!({ "versionId": id, "sections": outline }))
            })
        }
        "plan.versions" => {
            let id = text(p, "planId")?.to_owned();
            run(|store| async move { Ok(json!({ "versions": store.plan().versions(&id).await.map_err(store_error)? })) })
        }
        "plan.revise" => revise(p),
        "plan.diff" => {
            let (a, b) = (text(p, "fromVersionId")?.to_owned(), text(p, "toVersionId")?.to_owned());
            run(|store| async move {
                let d = store.plan().diff(&a, &b).await.map_err(store_error)?;
                Ok(json!({ "fromVersionId": a, "toVersionId": b, "diff": d }))
            })
        }
        "plan.annotations" => {
            let id = text(p, "versionId")?.to_owned();
            let deleted = p.get("includeDeleted").and_then(Value::as_bool).unwrap_or(false);
            run(|store| async move { Ok(json!({ "versionId": id, "annotations": store.plan().annotations(&id, deleted).await.map_err(store_error)? })) })
        }
        "plan.annotation.create" => {
            let c = AnnotateContext {
                annotation_id: uuid_v7()?,
                version_id: text(p, "versionId")?.to_owned(),
                section_key: text(p, "sectionKey")?.to_owned(),
                kind: opt_text(p, "kind")?.unwrap_or("comment").to_owned(),
                start: num(p, "start")?,
                end: num(p, "end")?,
                author_ref: text(p, "author")?.to_owned(),
                body: text(p, "body")?.to_owned(),
            };
            run(|store| async move { Ok(json!(store.plan().annotate(&c).await.map_err(store_error)?)) })
        }
        "plan.annotation.edit" => {
            let (id, body, who) = (text(p, "annotationId")?.to_owned(), text(p, "body")?.to_owned(), text(p, "author")?.to_owned());
            run(|store| async move {
                let rev = store.plan().edit_annotation(&id, &body, &who).await.map_err(store_error)?;
                Ok(json!({ "annotationId": id, "revNo": rev }))
            })
        }
        "plan.annotation.event" => {
            let c = EventContext {
                annotation_id: text(p, "annotationId")?.to_owned(),
                event: text(p, "event")?.to_owned(),
                resolution: opt_text(p, "resolution")?.unwrap_or("none").to_owned(),
                agent_response: opt_text(p, "agentResponse")?.map(str::to_owned),
                actor_kind: opt_text(p, "actorKind")?.unwrap_or("user").to_owned(),
                actor_ref: text(p, "actor")?.to_owned(),
            };
            run(|store| async move {
                let audit = store.plan().annotation_event(&c).await.map_err(store_error)?;
                Ok(json!({ "annotationId": c.annotation_id, "event": c.event, "auditSeq": audit }))
            })
        }
        "plan.annotation.reanchor" => {
            let (id, to, key) = (text(p, "annotationId")?.to_owned(), text(p, "toVersionId")?.to_owned(), text(p, "sectionKey")?.to_owned());
            let (s, e, who) = (num(p, "start")?, num(p, "end")?, text(p, "author")?.to_owned());
            run(|store| async move {
                let audit = store.plan().reanchor_by_user(&id, &to, &key, s, e, &who).await.map_err(store_error)?;
                Ok(json!({ "annotationId": id, "outcome": "reanchored_by_user", "auditSeq": audit }))
            })
        }
        _ => Err(bad(format!("unknown plan method `{method}`"))),
    }
}

fn num(p: &Value, key: &str) -> Result<usize, PlanError> {
    p.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(format!("`{key}` must be a non-negative integer")))
}

fn revise(p: &Value) -> Result<Value, PlanError> {
    let content = text(p, "content")?.to_owned();
    let mut fields = std::collections::BTreeMap::new();
    if let Some(obj) = p.get("fields") {
        let obj = obj.as_object().ok_or_else(|| bad("`fields` must be an object of strings"))?;
        for (k, v) in obj {
            let v = v.as_str().ok_or_else(|| bad(format!("field `{k}` must be a string")))?;
            fields.insert(k.clone(), v.to_owned());
        }
    }
    let plan = validate_submission(&PlanSubmission { content, fields }).map_err(|e| PlanError { code: e.code(), message: e.to_string() })?;
    let ctx = ReviseContext {
        plan_id: text(p, "planId")?.to_owned(),
        new_version_id: uuid_v7()?,
        session_ref_id: uuid_v7()?,
        based_on_version_id: text(p, "basedOnVersionId")?.to_owned(),
        agent_kind: text(p, "agentKind")?.to_owned(),
        agent_id: text(p, "agentId")?.to_owned(),
        session_id: text(p, "sessionId")?.to_owned(),
        task_id: opt_text(p, "taskId")?.unwrap_or("").to_owned(),
        change_summary: text(p, "changeSummary")?.to_owned(),
    };
    run(|store| async move {
        let done = store.plan().revise(&ctx, &plan).await.map_err(store_error)?;
        let outcomes: Vec<Value> = done.reanchored.iter().map(|(id, o)| json!({"annotationId": id, "outcome": o})).collect();
        Ok(json!({
            "planId": done.plan_id, "versionId": done.version_id, "versionNo": done.version_no, "state": done.state,
            "contentSha256": plan.content_sha256, "scopeSha256": plan.scope_sha256, "annotations": outcomes, "approved": false,
        }))
    })
}

fn submit(p: &Value) -> Result<Value, PlanError> {
    let content = text(p, "content")?.to_owned();
    let mut fields = std::collections::BTreeMap::new();
    if let Some(obj) = p.get("fields") {
        let obj = obj.as_object().ok_or_else(|| bad("`fields` must be an object of strings"))?;
        for (k, v) in obj {
            let v = v.as_str().ok_or_else(|| bad(format!("field `{k}` must be a string")))?;
            fields.insert(k.clone(), v.to_owned());
        }
    }
    let plan = validate_submission(&PlanSubmission { content, fields }).map_err(|e| PlanError { code: e.code(), message: e.to_string() })?;
    let ctx = SubmitContext {
        plan_id: uuid_v7()?,
        version_id: uuid_v7()?,
        session_ref_id: uuid_v7()?,
        project_ref: text(p, "projectRef")?.to_owned(),
        plan_kind: opt_text(p, "planKind")?.unwrap_or("dev").to_owned(),
        agent_kind: text(p, "agentKind")?.to_owned(),
        agent_id: text(p, "agentId")?.to_owned(),
        session_id: text(p, "sessionId")?.to_owned(),
        task_id: opt_text(p, "taskId")?.unwrap_or("").to_owned(),
    };
    run(|store| async move {
        let done = store.plan().submit(&ctx, &plan).await.map_err(store_error)?;
        Ok(json!({
            "planId": done.plan_id, "versionId": done.version_id, "versionNo": done.version_no, "state": done.state,
            "contentSha256": plan.content_sha256, "scopeSha256": plan.scope_sha256,
            "notProvided": plan.fields.iter().filter(|(_, f)| f.value().is_none()).map(|(k, _)| k.clone()).collect::<Vec<_>>(),
            "approved": false,
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_v7_has_the_version_and_variant_bits() {
        let a = uuid_v7().unwrap_or_default();
        assert_eq!(a.len(), 36);
        assert_eq!(a.as_bytes()[14], b'7');
        assert!(matches!(a.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
        assert_ne!(a, uuid_v7().unwrap_or_default());
    }

    #[test]
    fn bad_params_are_refused_before_the_store() {
        for p in [json!({}), json!({"content": 3}), json!({"content": "# t\n", "fields": []}), json!({"content": "# t\n"})] {
            let err = handle("plan.submit", &p).err().map(|e| e.code);
            assert!(err.is_some_and(|c| c.starts_with("PLAN_")), "{p}: {err:?}");
        }
        assert_eq!(handle("plan.submit", &json!({"content": "  "})).err().map(|e| e.code), Some("PLAN_CONTENT_EMPTY"));
        assert_eq!(handle("plan.get", &json!({})).err().map(|e| e.code), Some("PLAN_BAD_PARAMS"));
    }

    #[test]
    fn f2_bad_params_are_refused_before_the_store() {
        let cases = [
            ("plan.revise", json!({"content": "# t\n"})),
            ("plan.revise", json!({"content": "  ", "planId": "x"})),
            ("plan.diff", json!({"fromVersionId": "a"})),
            ("plan.annotations", json!({})),
            ("plan.annotation.create", json!({"versionId": "a", "sectionKey": "k", "start": -1, "end": 2, "author": "u", "body": "b"})),
            ("plan.annotation.event", json!({"annotationId": "a"})),
            ("plan.annotation.reanchor", json!({"annotationId": "a", "toVersionId": "b", "sectionKey": "k", "start": "1", "end": 2, "author": "u"})),
        ];
        for (m, p) in cases {
            assert!(owns(m), "{m}");
            let err = handle(m, &p).err().map(|e| e.code);
            assert!(err.is_some_and(|c| c.starts_with("PLAN_")), "{m} {p}: {err:?}");
        }
    }

    #[test]
    fn refusal_codes_survive_the_store_error() {
        let e = store_error(StoreError::Query { detail: "REVISE_STALE_BASE: the latest version is x".into() });
        assert_eq!(e.code, "REVISE_STALE_BASE");
        let e = store_error(StoreError::Query { detail: "something else".into() });
        assert_eq!(e.code, "PLAN_STORE_REFUSED");
    }

    #[test]
    fn there_is_no_approval_method() {
        for m in ["plan.annotation.approve", "plan.approve", "plan.approval.begin", "plan.reject", "plan.request_changes", "plan.execution.authorize"] {
            assert!(!owns(m), "{m}");
        }
    }
}
