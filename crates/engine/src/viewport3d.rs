//! Versioned 3D viewport adapter protocol (CFA4-THREEJS-PLAN-001 G2).
//!
//! Messages carry protocol version `v`, request `id`, and where applicable the scene `revision`.
//! Unknown versions, malformed payloads and stale revisions are refused. A renderer restart
//! recovers from a full snapshot (T06). The adapter does not own persistent project state.

use cfa4_project::scene3d::{Scene3d, ViewportState};
use cfa4_time::Tick;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::scene3d_core;
use crate::{EngineError, Result, Session};

/// Protocol version this build speaks.
pub const PROTOCOL: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub v: u32,
    pub id: Value,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(flatten)]
    pub body: Value,
}

/// In-memory adapter cache. Cleared on renderer restart; recovered from a snapshot.
#[derive(Clone, Debug, Default)]
pub struct AdapterState {
    pub revision: u64,
    pub scene: Option<Scene3d>,
    pub time: Tick,
    pub viewport: ViewportState,
    pub selection: Vec<String>,
}

impl AdapterState {
    pub fn restart(&mut self) {
        *self = Self::default();
    }

    pub fn recover_from_snapshot(&mut self, scene: Scene3d, time: Tick) {
        self.revision = scene.revision;
        self.time = time;
        self.viewport = scene.viewport.clone();
        self.selection = scene.viewport.selection.clone();
        self.scene = Some(scene);
    }
}

fn err(id: Value, revision: Option<u64>, msg: impl Into<String>) -> Value {
    json!({"v": PROTOCOL, "id": id, "kind": "error", "ok": false, "revision": revision, "error": msg.into()})
}

fn ok(id: Value, kind: &str, revision: u64, extra: Value) -> Value {
    let mut v = json!({"v": PROTOCOL, "id": id, "kind": kind, "ok": true, "revision": revision});
    if let (Some(dst), Some(src)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in src {
            dst.insert(k.clone(), val.clone());
        }
    }
    v
}

/// Handle one protocol message against the session and adapter cache.
pub fn handle(session: &mut Session, state: &mut AdapterState, raw: &Value) -> Value {
    let id = raw.get("id").cloned().unwrap_or(Value::Null);
    let Some(v) = raw.get("v").and_then(Value::as_u64) else {
        return err(id, Some(session.project.scene3d.revision), "missing protocol version");
    };
    if v != u64::from(PROTOCOL) {
        return err(id, Some(session.project.scene3d.revision), format!("unknown protocol version {v}"));
    }
    let Some(kind) = raw.get("kind").and_then(Value::as_str) else {
        return err(id, Some(session.project.scene3d.revision), "missing kind");
    };
    match kind {
        "capability" => ok(
            id,
            "capability",
            session.project.scene3d.revision,
            json!({
                "renderer": "wgpu30-model3d-framemaps",
                "protocol": PROTOCOL,
                "features": ["snapshot", "delta", "selection", "time", "viewport", "restart"],
                "backend": "wgpu",
                "wgpu": "30"
            }),
        ),
        "snapshot" => match take_snapshot(session, state, raw) {
            Ok(body) => ok(id, "snapshot", session.project.scene3d.revision, body),
            Err(e) => err(id, Some(session.project.scene3d.revision), e.to_string()),
        },
        "delta" => match apply_delta(session, state, raw) {
            Ok(body) => ok(id, "delta", session.project.scene3d.revision, body),
            Err(e) => err(id, Some(session.project.scene3d.revision), e.to_string()),
        },
        "command" => match run_command(session, state, raw) {
            Ok(body) => ok(id, "result", session.project.scene3d.revision, body),
            Err(e) => err(id, Some(session.project.scene3d.revision), e.to_string()),
        },
        "selection" => match set_selection(session, state, raw) {
            Ok(()) => ok(id, "selection", session.project.scene3d.revision, json!({"selection": state.selection})),
            Err(e) => err(id, Some(session.project.scene3d.revision), e.to_string()),
        },
        "time" => match set_time(session, state, raw) {
            Ok(()) => ok(id, "time", session.project.scene3d.revision, json!({"time": state.time.0})),
            Err(e) => err(id, Some(session.project.scene3d.revision), e.to_string()),
        },
        "viewport" => match set_viewport(session, state, raw) {
            Ok(()) => ok(id, "viewport", session.project.scene3d.revision, json!({"viewport": state.viewport})),
            Err(e) => err(id, Some(session.project.scene3d.revision), e.to_string()),
        },
        "restart" => {
            state.restart();
            match take_snapshot(session, state, raw) {
                Ok(body) => ok(id, "snapshot", session.project.scene3d.revision, body),
                Err(e) => err(id, Some(session.project.scene3d.revision), e.to_string()),
            }
        }
        other => err(id, Some(session.project.scene3d.revision), format!("unknown kind `{other}`")),
    }
}

fn take_snapshot(session: &Session, state: &mut AdapterState, raw: &Value) -> Result<Value> {
    if let Some(scene_v) = raw.get("scene") {
        let mut scene = session.project.scene3d.clone();
        scene3d_core::apply_snapshot(&mut scene, scene_v)?;
        let time = raw.get("time").and_then(Value::as_i64).map(Tick).unwrap_or(scene.viewport.time);
        state.recover_from_snapshot(scene, time);
    } else {
        let time = raw.get("time").and_then(Value::as_i64).map(Tick).unwrap_or(session.project.scene3d.viewport.time);
        state.recover_from_snapshot(session.project.scene3d.clone(), time);
    }
    let scene = state.scene.as_ref().ok_or_else(|| EngineError::Other("snapshot missing".into()))?;
    Ok(json!({
        "time": state.time.0,
        "scene": scene,
        "evaluated": scene.evaluate(state.time),
        "viewport": state.viewport,
        "selection": state.selection,
    }))
}

fn apply_delta(session: &mut Session, state: &mut AdapterState, raw: &Value) -> Result<Value> {
    let base = raw.get("base").and_then(Value::as_u64).ok_or_else(|| EngineError::Other("delta needs `base` revision".into()))?;
    if base != session.project.scene3d.revision {
        return Err(EngineError::Other(format!("stale revision {base}; current is {}", session.project.scene3d.revision)));
    }
    if state.scene.is_none() {
        return Err(EngineError::Other("no snapshot; recover with a full snapshot".into()));
    }
    if let Some(scene_v) = raw.get("scene") {
        let mut next = session.project.scene3d.clone();
        scene3d_core::apply_snapshot(&mut next, scene_v)?;
        session.edit("Viewport delta", |proj, _| {
            proj.scene3d = next;
            proj.scene3d.bump_revision();
            Ok(())
        })?;
    }
    let time = raw.get("time").and_then(Value::as_i64).map(Tick).unwrap_or(session.project.scene3d.viewport.time);
    state.recover_from_snapshot(session.project.scene3d.clone(), time);
    Ok(json!({"time": state.time.0, "evaluated": session.project.scene3d.evaluate(state.time)}))
}

fn run_command(session: &mut Session, state: &mut AdapterState, raw: &Value) -> Result<Value> {
    if let Some(rev) = raw.get("revision").and_then(Value::as_u64)
        && rev != session.project.scene3d.revision
    {
        return Err(EngineError::Other(format!("stale revision {rev}; current is {}", session.project.scene3d.revision)));
    }
    let cmd = raw.get("command").and_then(Value::as_str).ok_or_else(|| EngineError::Other("command needs `command`".into()))?;
    if !cmd.starts_with("scene3d.") {
        return Err(EngineError::Other("viewport commands are scene3d.* only".into()));
    }
    let mut params = raw.get("params").cloned().unwrap_or_else(|| json!({}));
    if params.get("revision").is_none() {
        params["revision"] = json!(session.project.scene3d.revision);
    }
    let result = session.execute(cmd, params)?;
    state.recover_from_snapshot(session.project.scene3d.clone(), session.project.scene3d.viewport.time);
    Ok(json!({"result": result}))
}

fn set_selection(session: &mut Session, state: &mut AdapterState, raw: &Value) -> Result<()> {
    let arr = raw.get("selection").and_then(Value::as_array).ok_or_else(|| EngineError::Other("need `selection`".into()))?;
    let mut selection = Vec::new();
    for v in arr {
        let u = v.as_str().ok_or_else(|| EngineError::Other("selection items are strings".into()))?;
        selection.push(u.to_string());
    }
    session.execute("scene3d.setSelection", json!({"selection": selection, "revision": session.project.scene3d.revision}))?;
    state.selection = session.project.scene3d.viewport.selection.clone();
    state.revision = session.project.scene3d.revision;
    Ok(())
}

fn set_time(session: &mut Session, state: &mut AdapterState, raw: &Value) -> Result<()> {
    let t = raw.get("time").and_then(Value::as_i64).ok_or_else(|| EngineError::Other("need `time` as Tick".into()))?;
    session.execute("scene3d.setViewport", json!({"time": t, "revision": session.project.scene3d.revision}))?;
    state.time = Tick(t);
    state.revision = session.project.scene3d.revision;
    Ok(())
}

fn set_viewport(session: &mut Session, state: &mut AdapterState, raw: &Value) -> Result<()> {
    let mut params = raw.get("viewport").cloned().unwrap_or_else(|| json!({}));
    params["revision"] = json!(session.project.scene3d.revision);
    if let Some(u) = raw.get("cameraUuid") {
        params["cameraUuid"] = u.clone();
    }
    session.execute("scene3d.setViewport", params)?;
    state.viewport = session.project.scene3d.viewport.clone();
    state.revision = session.project.scene3d.revision;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unknown_version_and_malformed_are_errors() {
        let mut s = Session::default();
        let mut st = AdapterState::default();
        let bad_v = handle(&mut s, &mut st, &json!({"v": 9, "id": 1, "kind": "capability"}));
        assert_eq!(bad_v["ok"], false);
        let bad_json = handle(&mut s, &mut st, &json!({"v": 1, "id": 2}));
        assert_eq!(bad_json["ok"], false);
        let cap = handle(&mut s, &mut st, &json!({"v": 1, "id": 3, "kind": "capability"}));
        assert_eq!(cap["ok"], true);
        assert_eq!(cap["renderer"], "wgpu30-model3d-framemaps");
    }

    #[test]
    fn restart_recovers_from_full_snapshot() {
        let mut s = Session::default();
        let added = s.execute("scene3d.addCamera", json!({"name": "A"})).unwrap();
        let uuid = added["uuid"].as_str().unwrap().to_string();
        let mut st = AdapterState::default();
        let snap = handle(&mut s, &mut st, &json!({"v": 1, "id": 1, "kind": "snapshot"}));
        assert_eq!(snap["ok"], true);
        assert!(st.scene.as_ref().unwrap().cameras.iter().any(|c| c.uuid == uuid));
        st.restart();
        assert!(st.scene.is_none());
        let again = handle(&mut s, &mut st, &json!({"v": 1, "id": 2, "kind": "restart"}));
        assert_eq!(again["ok"], true);
        assert!(st.scene.as_ref().unwrap().cameras.iter().any(|c| c.uuid == uuid), "T06 snapshot recovery");
    }

    #[test]
    fn stale_delta_is_rejected() {
        let mut s = Session::default();
        s.execute("scene3d.addCamera", json!({})).unwrap();
        let mut st = AdapterState::default();
        handle(&mut s, &mut st, &json!({"v": 1, "id": 1, "kind": "snapshot"}));
        let stale = handle(&mut s, &mut st, &json!({"v": 1, "id": 2, "kind": "delta", "base": 0}));
        assert_eq!(stale["ok"], false);
        assert!(stale["error"].as_str().unwrap_or("").contains("stale"));
    }
}
