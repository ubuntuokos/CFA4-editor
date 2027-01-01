use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::testdb::setup;

const RUN: &str = "00000000-0000-4000-8000-000000000001";

async fn seed(store: &Store) {
    let client = store.client().await.expect("client");
    let plan = json!({ "subtasks": [
        { "id": "a", "domain": "d", "capability": "c", "node_type": "task", "depends_on": [] },
        { "id": "b", "domain": "d", "node_type": "task", "depends_on": ["a"] },
    ]});
    let digest = "0".repeat(64);
    let empty = json!({});
    client
        .execute(
            "INSERT INTO tasks.workplan_run (run_id, workplan_id, workplan_version, graph_digest, capability_digest, policy_digest, plan, bindings, \
             profile, profile_digest, state_schema, state, wait_reason, state_doc, project_uuid, created_by, version) \
             VALUES ($1::text::uuid, 'wp', 2, $2, $2, $2, $3, $4, $4, $2, 1, 'RUNNING', 'gpu', $4, 'project-a', 'me', 0)",
            &[&RUN, &digest, &plan, &empty],
        )
        .await
        .expect("run");
    let recovery = json!({ "requested": { "ramBytes": 5 }, "variant": "primary" });
    client
        .execute(
            "INSERT INTO tasks.workplan_step (run_id, step_id, attempt, step_digest, input_digest, idempotency_key, task_id, state, recovery) \
             VALUES ($1::text::uuid, 'a', 1, $2, $2, 'k', 't1', 'WAITING', $3)",
            &[&RUN, &digest, &recovery],
        )
        .await
        .expect("step");
}

#[tokio::test]
async fn a_project_sees_only_its_own_runs_with_their_steps() {
    let Some((_db, store)) = setup().await else { return };
    seed(&store).await;
    let list = store.workflow_runs("project-a", 10).await.expect("list");
    assert_eq!(list["runs"][0]["runId"], RUN);
    assert_eq!(list["runs"][0]["activeSteps"], json!(["a"]));
    assert_eq!(store.workflow_runs("project-b", 10).await.expect("list")["runs"], json!([]));
    let run = store.workflow_run("project-a", RUN).await.expect("run").expect("found");
    assert_eq!(run["waitReason"], "gpu");
    assert_eq!(run["steps"][1]["dependsOn"], json!(["a"]));
    assert_eq!(run["steps"][1]["attempts"], json!([]));
    let attempt = &run["steps"][0]["attempts"][0];
    assert_eq!(attempt["requested"]["ramBytes"], 5);
    assert_eq!(attempt["taskState"], Value::Null);
    assert_eq!(store.workflow_run("project-b", RUN).await.expect("run"), None);
    assert_eq!(store.workflow_run("project-a", "not-a-run").await.expect("run"), None);
}

#[test]
fn without_a_server_there_is_no_reader() {
    let config = StoreConfig { host: "/nonexistent/cfa4-socket".into(), connect_timeout_ms: 200, ..StoreConfig::default() };
    assert!(StoreWorkflows::start(config, Duration::from_secs(10)).is_err());
}
