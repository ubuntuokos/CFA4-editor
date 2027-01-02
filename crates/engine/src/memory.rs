//! The `memory.*` commands: the project memory (CFA4-AGENTIC-INTELLIGENCE-001 6.8).
//!
//! The engine never reaches the database (layering, `cargo xtask layers`): it calls the
//! [`ProjectMemory`] the application injected with [`crate::Session::set_project_memory`]. The
//! project identity, its file and who is acting come from the session, never from the parameters.
//! Without a memory the commands say it is not available; editing does not depend on it.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{Result, Session, project_id};

/// One call on the open project's memory.
#[derive(Debug)]
pub struct MemoryCall<'a> {
    /// The command id, `memory.*`.
    pub method: &'a str,
    pub project_uuid: &'a str,
    /// The absolute path of the project file.
    pub project_file: &'a str,
    /// The call came in on the GUI's own user-gesture path.
    pub human: bool,
    pub params: &'a Value,
}

/// The project memory of the application. A failure is a message that starts with its stable code.
pub trait ProjectMemory: Send + Sync {
    fn call(&self, call: &MemoryCall<'_>) -> std::result::Result<Value, String>;
}

fn call(s: &mut Session, method: &str, params: &Value) -> Result<Value> {
    let memory: Arc<dyn ProjectMemory> = s
        .project_memory
        .clone()
        .ok_or_else(|| bad(method, "the project memory is not available (it needs the CFA4 PostgreSQL cluster; editing works without it)"))?;
    let path = s.path.as_deref().ok_or_else(|| bad(method, "save the project first: its memory belongs to a project file"))?;
    let file = std::path::absolute(path).map_err(|e| bad(method, format!("cannot resolve the project path: {e}")))?;
    let file = file.to_str().ok_or_else(|| bad(method, "the project path is not UTF-8"))?;
    let call = MemoryCall { method, project_uuid: &s.project.project_uuid, project_file: file, human: s.human_gesture, params };
    memory.call(&call).map_err(|e| bad(method, e))
}

fn status(s: &mut Session, p: &Value) -> Result<Value> {
    call(s, "memory.status", p)
}

fn search(s: &mut Session, p: &Value) -> Result<Value> {
    call(s, "memory.search", p)
}

fn history(s: &mut Session, p: &Value) -> Result<Value> {
    call(s, "memory.history", p)
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    call(s, "memory.add", p)
}

fn supersede(s: &mut Session, p: &Value) -> Result<Value> {
    call(s, "memory.supersede", p)
}

fn reject(s: &mut Session, p: &Value) -> Result<Value> {
    call(s, "memory.reject", p)
}

fn confirm(s: &mut Session, p: &Value) -> Result<Value> {
    call(s, "memory.confirm", p)
}

/// `memory.space.resolve`: answered for the open file, the one that turned up second. A copy gets
/// its own `project_uuid` and so starts with an empty memory; the file must then be saved.
fn resolve(s: &mut Session, p: &Value) -> Result<Value> {
    let answer = call(s, "memory.space.resolve", p)?;
    if answer.get("resolved").and_then(Value::as_str) != Some("copied") {
        return Ok(answer);
    }
    let id = project_id::new_uuid();
    Arc::make_mut(&mut s.project).project_uuid = id.clone();
    s.keep_project_identity(&id);
    s.revision += 1;
    Ok(json!({ "resolved": "copied", "projectUuid": id }))
}

fn spec(id: &'static str, label: &'static str, params: &'static str, run: crate::commands::Run, journal: bool) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal }
}

/// The `memory.*` command registry.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        spec("memory.status", "Project Memory Status", "{}", status, false),
        spec("memory.search", "Search Project Memory", r#"{"text":str,"limit":int?}"#, search, false),
        spec("memory.history", "Project Memory History", r#"{"id":str}"#, history, false),
        spec("memory.add", "Add to Project Memory", r#"{"record":object}"#, add, true),
        spec("memory.supersede", "Supersede Memory Record", r#"{"id":str,"successorId":str}"#, supersede, true),
        spec("memory.reject", "Reject Memory Record", r#"{"id":str}"#, reject, true),
        spec("memory.confirm", "Confirm Memory Record", r#"{"id":str}"#, confirm, true),
        spec("memory.space.resolve", "Resolve Moved or Copied Project", r#"{"answer":"moved"|"copied"}"#, resolve, true),
    ]
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    type Seen = (String, String, String, bool);

    #[derive(Default)]
    struct Fake(Mutex<Vec<Seen>>);

    impl ProjectMemory for Fake {
        fn call(&self, c: &MemoryCall<'_>) -> std::result::Result<Value, String> {
            self.0.lock().unwrap().push((c.method.into(), c.project_uuid.into(), c.project_file.into(), c.human));
            Ok(match c.method {
                "memory.space.resolve" => json!({ "resolved": c.params["answer"] }),
                _ => json!({}),
            })
        }
    }

    #[test]
    fn the_session_names_the_project_and_the_actor() {
        let mut s = Session::default();
        let without = s.execute("memory.status", json!({})).unwrap_err().to_string();
        assert!(without.contains("not available"), "{without}");

        let fake = Arc::new(Fake::default());
        s.set_project_memory(fake.clone());
        let unsaved = s.execute("memory.status", json!({})).unwrap_err().to_string();
        assert!(unsaved.contains("save the project first"), "{unsaved}");
        assert!(fake.0.lock().unwrap().is_empty());

        s.path = Some("/films/a.fcproj".into());
        let id = s.project.project_uuid.clone();
        s.execute("memory.add", json!({ "projectUuid": "other", "actor": "user" })).unwrap();
        let refused = s.execute("memory.confirm", json!({ "id": "x" })).unwrap_err().to_string();
        assert!(refused.starts_with("HUMAN_ONLY_REFUSED"), "{refused}");
        let refused = s.execute("memory.space.resolve", json!({ "answer": "copied" })).unwrap_err().to_string();
        assert!(refused.starts_with("HUMAN_ONLY_REFUSED"), "{refused}");
        assert_eq!(*fake.0.lock().unwrap(), [("memory.add".to_string(), id.clone(), "/films/a.fcproj".to_string(), false)]);

        s.execute_human("memory.space.resolve", json!({ "answer": "moved" })).unwrap();
        assert_eq!(s.project.project_uuid, id);
        s.execute_human("memory.space.resolve", json!({ "answer": "copied" })).unwrap();
        assert_ne!(s.project.project_uuid, id);
        assert!(fake.0.lock().unwrap().iter().skip(1).all(|c| c.3 && c.1 == id));
    }
}
