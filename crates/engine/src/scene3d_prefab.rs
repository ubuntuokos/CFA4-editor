//! Prefabs of the 3D scene (CFA4-THREEJS-PLAN-001 G3, 3D-01): save a node with everything under
//! it, and place it again. Animation tracks are not part of a prefab.

use std::collections::{HashMap, HashSet};

use cfa4_project::scene3d::{MAX_PREFABS, MAX_SCENE_ITEMS, Prefab, SceneNode};
use serde_json::{Map, Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::scene3d::{bump_scene, check_revision};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: true };
    vec![
        c("scene3d.savePrefab", "Save 3D Prefab", r#"{"uuid":str,"name":str?,"revision":n?}"#, save),
        c("scene3d.placePrefab", "Place 3D Prefab", r#"{"uuid":str,"parent":str?,"revision":n?}"#, place),
        c("scene3d.removePrefab", "Remove 3D Prefab", r#"{"uuid":str,"revision":n?}"#, remove),
    ]
}

fn uuid_p(cmd: &str, p: &Value) -> Result<String> {
    str_p(p, "uuid").filter(|s| !s.is_empty() && s.len() <= 64).map(str::to_string).ok_or_else(|| bad(cmd, "need `uuid`"))
}

/// `root` and every node under it, the root first and without its parent.
fn subtree(nodes: &[SceneNode], root: &str) -> Vec<SceneNode> {
    let mut children: HashMap<&str, Vec<&SceneNode>> = HashMap::new();
    for n in nodes {
        if let Some(p) = &n.parent {
            children.entry(p.as_str()).or_default().push(n);
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<&SceneNode> = nodes.iter().find(|n| n.uuid == root).into_iter().collect();
    while let Some(n) = stack.pop() {
        if seen.insert(n.uuid.as_str()) {
            out.push(n.clone());
            stack.extend(children.get(n.uuid.as_str()).into_iter().flatten().rev().copied());
        }
    }
    if let Some(first) = out.first_mut() {
        first.parent = None;
    }
    out
}

fn save(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.savePrefab";
    check_revision(s, C, p)?;
    let root = uuid_p(C, p)?;
    let nodes = subtree(&s.project.scene3d.nodes, &root);
    let Some(first) = nodes.first() else { return Err(bad(C, format!("no node {root}"))) };
    let prefabs = &s.project.scene3d.prefabs;
    let held = prefabs.iter().fold(nodes.len(), |sum, x| sum.saturating_add(x.nodes.len()));
    if prefabs.len() >= MAX_PREFABS || held > MAX_SCENE_ITEMS {
        return Err(bad(C, "too many prefabs"));
    }
    let name = str_p(p, "name").filter(|n| !n.is_empty()).unwrap_or(&first.name).to_string();
    if name.len() > 4096 {
        return Err(bad(C, "`name` is too long"));
    }
    let uuid = uuid::Uuid::now_v7().to_string();
    let count = nodes.len();
    s.edit("Save 3D Prefab", |proj, _| {
        proj.scene3d.prefabs.push(Prefab { uuid: uuid.clone(), name, nodes, extra: Map::new() });
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "nodes": count, "revision": s.project.scene3d.revision}))
}

fn place(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.placePrefab";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p)?;
    let prefab = s.project.scene3d.prefabs.iter().find(|x| x.uuid == uuid).cloned().ok_or_else(|| bad(C, format!("no prefab {uuid}")))?;
    if s.project.scene3d.nodes.len().saturating_add(prefab.nodes.len()) > MAX_SCENE_ITEMS {
        return Err(bad(C, "too many nodes"));
    }
    let parent = str_p(p, "parent").filter(|u| !u.is_empty()).map(str::to_string);
    if let Some(u) = &parent
        && s.project.scene3d.node_by_uuid(u).is_none()
    {
        return Err(bad(C, "unknown parent"));
    }
    let root = s.edit("Place 3D Prefab", |proj, _| {
        let fresh: HashMap<&str, String> = prefab.nodes.iter().map(|n| (n.uuid.as_str(), uuid::Uuid::now_v7().to_string())).collect();
        let mut root = String::new();
        for (i, n) in prefab.nodes.iter().enumerate() {
            let mut node = n.clone();
            node.id = proj.alloc_id();
            node.uuid = fresh.get(n.uuid.as_str()).cloned().unwrap_or_default();
            // the root goes where it was asked to; a link out of the prefab goes to the root
            node.parent = if i == 0 {
                root = node.uuid.clone();
                parent.clone()
            } else {
                n.parent.as_deref().and_then(|u| fresh.get(u)).cloned().or_else(|| Some(root.clone()))
            };
            proj.scene3d.nodes.push(node);
        }
        bump_scene(proj);
        Ok(root)
    })?;
    Ok(json!({"uuid": root, "revision": s.project.scene3d.revision}))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.removePrefab";
    check_revision(s, C, p)?;
    let uuid = uuid_p(C, p)?;
    if !s.project.scene3d.prefabs.iter().any(|x| x.uuid == uuid) {
        return Err(bad(C, format!("no prefab {uuid}")));
    }
    s.edit("Remove 3D Prefab", |proj, _| {
        proj.scene3d.prefabs.retain(|x| x.uuid != uuid);
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn run(s: &mut Session, id: &str, p: serde_json::Value) -> serde_json::Value {
        s.execute(id, p).unwrap()
    }

    #[test]
    fn a_saved_group_is_placed_again_with_new_identities() {
        let mut s = Session::default();
        let table = run(&mut s, "scene3d.addNode", json!({"name": "Table"}))["uuid"].clone();
        let leg = run(&mut s, "scene3d.addNode", json!({"name": "Leg", "parent": table}))["uuid"].clone();
        run(&mut s, "scene3d.addNode", json!({"name": "Foot", "parent": leg}));
        let saved = run(&mut s, "scene3d.savePrefab", json!({"uuid": table}));
        assert_eq!(saved["nodes"], 3);
        // the prefab does not follow later edits of the scene
        run(&mut s, "scene3d.removeNode", json!({"uuid": leg}));
        let placed = run(&mut s, "scene3d.placePrefab", json!({"uuid": saved["uuid"]}))["uuid"].clone();
        let nodes = &s.project.scene3d.nodes;
        assert_eq!(nodes.len(), 5);
        let new_leg = nodes.iter().find(|n| n.name == "Leg").unwrap();
        assert_eq!(new_leg.parent.as_deref(), placed.as_str());
        assert!(nodes.iter().any(|n| n.name == "Foot" && n.parent.as_deref() == Some(new_leg.uuid.as_str())));
        let uuids: std::collections::HashSet<_> = nodes.iter().map(|n| &n.uuid).collect();
        assert_eq!(uuids.len(), nodes.len());
        run(&mut s, "scene3d.removePrefab", json!({"uuid": saved["uuid"]}));
        assert!(s.project.scene3d.prefabs.is_empty());
        assert!(s.execute("scene3d.placePrefab", json!({"uuid": saved["uuid"]})).is_err());
        assert!(s.execute("scene3d.savePrefab", json!({"uuid": "missing"})).is_err());
    }
}
