//! `agentUi.*`: agent-generated surfaces (CFA4-AG-UI-INTEGRATION-001 F2).
//!
//! The session holds the A2UI surfaces of the open project; the frontend draws them. A surface is
//! data: nothing here runs a model, a tool or an action of a surface, and nothing here writes to
//! the project. Every input is untrusted and bounded by `cfa4_agent_ui::Limits`. Opening another
//! project drops the surfaces (project isolation).

use std::collections::BTreeMap;

use cfa4_agent_ui::Limits;
use cfa4_agent_ui::a2ui;
use cfa4_agent_ui::surface::{ComponentKind, Origin, Surface, SurfaceStore};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{Event, Result, Session};

/// Most messages one `agentUi.apply` takes.
pub const MAX_MESSAGES: usize = 64;
/// Most compatibility warnings kept for one surface, and the longest one.
const MAX_WARNINGS: usize = 20;
const MAX_WARNING_CHARS: usize = 300;
/// The recorded sample `agentUi.sample` replays.
const GALLERY: &str = include_str!("agent_ui_samples/gallery.json");

/// The surfaces of the open project.
#[derive(Default)]
pub struct AgentUi {
    project: String,
    store: SurfaceStore,
    warnings: BTreeMap<String, Vec<String>>,
}

impl AgentUi {
    /// The surfaces belong to one project; another one starts empty.
    fn bind(&mut self, project_uuid: &str) {
        if self.project != project_uuid {
            self.project = project_uuid.to_owned();
            let origin = Origin { project_uuid: self.project.clone(), ..Origin::default() };
            self.store = SurfaceStore::new(origin, Limits::default());
            self.warnings.clear();
        }
    }

    fn keep_warnings(&mut self, surface_id: &str, new: &[String]) {
        let kept = self.warnings.entry(surface_id.to_owned()).or_default();
        kept.extend(new.iter().take(MAX_WARNINGS).map(|w| w.chars().take(MAX_WARNING_CHARS).collect()));
        let excess = kept.len().saturating_sub(MAX_WARNINGS);
        kept.drain(..excess);
    }
}

fn bound(s: &mut Session) -> &mut AgentUi {
    let uuid = s.project.project_uuid.clone();
    s.agent_ui.bind(&uuid);
    &mut s.agent_ui
}

/// Applies one decoded A2UI message and tells the frontend what changed.
fn apply_one(s: &mut Session, message: &Value) -> Value {
    let ui = bound(s);
    let applied = serde_json::to_vec(message).map_err(|e| e.to_string()).and_then(|bytes| a2ui::apply(&mut ui.store, &bytes).map_err(|e| e.to_string()));
    match applied {
        Ok(applied) => {
            let warnings: Vec<String> = applied.warnings.iter().map(|w| w.0.clone()).collect();
            if applied.version.is_some() {
                ui.keep_warnings(&applied.surface_id, &warnings);
            } else {
                ui.warnings.remove(&applied.surface_id);
            }
            if !applied.surface_id.is_empty() {
                s.events.push(Event::AgentUiChanged { surface_id: applied.surface_id.clone(), version: applied.version });
            }
            json!({"ok": true, "surfaceId": applied.surface_id, "version": applied.version, "warnings": warnings})
        }
        Err(error) => json!({"ok": false, "error": error}),
    }
}

fn apply_all(s: &mut Session, cmd: &str, messages: &[Value]) -> Result<Value> {
    if messages.len() > MAX_MESSAGES {
        return Err(bad(cmd, format!("at most {MAX_MESSAGES} messages")));
    }
    let results: Vec<Value> = messages.iter().map(|m| apply_one(s, m)).collect();
    Ok(json!({"results": results}))
}

fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "agentUi.apply";
    let messages = p.get("messages").and_then(Value::as_array).ok_or_else(|| bad(C, "`messages` must be a list"))?;
    apply_all(s, C, messages)
}

fn sample(s: &mut Session, _p: &Value) -> Result<Value> {
    const C: &str = "agentUi.sample";
    let messages: Vec<Value> = serde_json::from_str(GALLERY).map_err(|e| bad(C, e.to_string()))?;
    // A second replay replaces the first.
    for id in messages.iter().filter_map(|m| m.pointer("/createSurface/surfaceId").and_then(Value::as_str)) {
        if bound(s).store.surface(id).is_some() {
            apply_one(s, &json!({"version": "1.0", "deleteSurface": {"surfaceId": id}}));
        }
    }
    apply_all(s, C, &messages)
}

fn surface_id<'a>(p: &'a Value, cmd: &str) -> Result<&'a str> {
    str_p(p, "surfaceId").ok_or_else(|| bad(cmd, "`surfaceId` is required"))
}

fn summary(surface: &Surface) -> Value {
    json!({"surfaceId": surface.id, "version": surface.version})
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({"surfaces": bound(s).store.surfaces().map(summary).collect::<Vec<_>>()}))
}

fn snapshot(surface: &Surface, warnings: &[String]) -> Value {
    let components: Vec<Value> = surface
        .components()
        .iter()
        .map(|c| match &c.kind {
            ComponentKind::Known(spec) => json!({"id": c.id, "component": spec.name, "properties": c.properties}),
            ComponentKind::ErrorCard { reason } => json!({"id": c.id, "error": reason}),
        })
        .collect();
    json!({
        "surfaceId": surface.id,
        "version": surface.version,
        "catalogVersion": surface.catalog_version,
        "projectUuid": surface.origin.project_uuid,
        "components": components,
        "data": surface.data(),
        "warnings": warnings,
    })
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "agentUi.get";
    let id = surface_id(p, C)?;
    let ui = bound(s);
    let surface = ui.store.surface(id).ok_or_else(|| bad(C, "no such surface"))?;
    Ok(snapshot(surface, ui.warnings.get(id).map(Vec::as_slice).unwrap_or_default()))
}

fn close(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "agentUi.close";
    let id = surface_id(p, C)?;
    if bound(s).store.surface(id).is_none() {
        return Err(bad(C, "no such surface"));
    }
    Ok(apply_one(s, &json!({"version": "1.0", "deleteSurface": {"surfaceId": id}})))
}

/// The registry entries.
pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        spec("agentUi.apply", "Show Agent Surface Messages", r#"{"messages":[object]}"#, apply),
        spec("agentUi.sample", "Replay the Sample Agent Surface", "{}", sample),
        spec("agentUi.list", "List Agent Surfaces", "{}", list),
        spec("agentUi.get", "Read an Agent Surface", r#"{"surfaceId":str}"#, get),
        spec("agentUi.close", "Close an Agent Surface", r#"{"surfaceId":str}"#, close),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Session, id: &str, p: Value) -> Value {
        s.execute(id, p).expect(id)
    }

    #[test]
    fn the_recorded_sample_is_shown_and_closed() {
        let mut s = Session::default();
        let r = run(&mut s, "agentUi.sample", json!({}));
        assert_eq!(r["results"][0]["ok"], true, "{r}");
        // replayed twice: replaced, not an error
        let r = run(&mut s, "agentUi.sample", json!({}));
        assert_eq!(r["results"][0]["ok"], true, "{r}");
        assert_eq!(run(&mut s, "agentUi.list", json!({}))["surfaces"][0]["surfaceId"], "sample.gallery");
        let got = run(&mut s, "agentUi.get", json!({"surfaceId": "sample.gallery"}));
        let cards: Vec<&Value> = got["components"].as_array().expect("components").iter().filter(|c| c.get("error").is_some()).collect();
        assert_eq!(cards.len(), 1, "only the deferred Image: {cards:?}");
        assert!(s.drain_events().iter().any(|e| matches!(e, Event::AgentUiChanged { version: Some(1), .. })));
        run(&mut s, "agentUi.close", json!({"surfaceId": "sample.gallery"}));
        assert!(s.drain_events().iter().any(|e| matches!(e, Event::AgentUiChanged { version: None, .. })));
        assert!(s.execute("agentUi.get", json!({"surfaceId": "sample.gallery"})).is_err());
    }

    #[test]
    fn hostile_messages_are_refused_one_by_one() {
        let mut s = Session::default();
        let huge = "x".repeat(2 << 20);
        let r = run(
            &mut s,
            "agentUi.apply",
            json!({"messages": [
                {"version": "0.9", "deleteSurface": {"surfaceId": "a"}},
                {"version": "1.0", "createSurface": {"surfaceId": huge}},
                null,
            ]}),
        );
        assert!(r["results"].as_array().expect("results").iter().all(|r| r["ok"] == false), "{r}");
        assert!(s.execute("agentUi.apply", json!({"messages": vec![json!({}); MAX_MESSAGES + 1]})).is_err());
        assert!(s.execute("agentUi.apply", json!({})).is_err());
    }

    #[test]
    fn another_project_does_not_see_the_surfaces() {
        let mut s = Session::default();
        run(&mut s, "agentUi.sample", json!({}));
        run(&mut s, "file.newProject", json!({}));
        assert_eq!(run(&mut s, "agentUi.list", json!({}))["surfaces"], json!([]));
    }
}
