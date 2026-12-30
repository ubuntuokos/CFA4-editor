use std::sync::Arc;

use serde_json::{Value, json};

use super::WorkflowReader;
use crate::Session;

struct Fake;

impl WorkflowReader for Fake {
    fn runs(&self, project: &str, limit: usize) -> Result<Value, String> {
        Ok(json!({ "project": project, "limit": limit }))
    }

    fn run(&self, _project: &str, run_id: &str) -> Result<Value, String> {
        Ok(if run_id == "known" { json!({ "runId": run_id }) } else { Value::Null })
    }
}

#[test]
fn without_a_database_the_commands_say_so() {
    let mut s = Session::default();
    let e = s.execute("workflow.list", json!({})).expect_err("no database");
    assert!(e.to_string().contains("not available"), "{e}");
}

#[test]
fn the_runs_asked_for_are_those_of_the_open_project() {
    let mut s = Session::default();
    s.tasks.set_workflows(Arc::new(Fake));
    let project = s.project.project_uuid.clone();
    let list = s.execute("workflow.list", json!({ "limit": 9999 })).expect("list");
    assert_eq!(list, json!({ "project": project, "limit": 200 }));
    assert_eq!(s.execute("workflow.get", json!({ "runId": "known" })).expect("get")["runId"], "known");
    assert!(s.execute("workflow.get", json!({ "runId": "other" })).is_err());
    assert!(s.execute("workflow.get", json!({})).is_err());
}
