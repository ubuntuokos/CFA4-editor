//! Several scenes in one project (CFA4-THREEJS-PLAN-001 G3, 3D-01). Every other `scene3d`
//! command works on the open scene; assets and prefabs are shared by all of them.

use cfa4_project::scene3d::{MAX_SCENES, Scene3d, StoredScene};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::scene3d::{bump_scene, check_revision};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: true };
    vec![
        c("scene3d.addScene", "Add 3D Scene", r#"{"name":str?,"revision":n?}"#, add),
        c("scene3d.openScene", "Open 3D Scene", r#"{"uuid":str,"revision":n?}"#, open),
        c("scene3d.renameScene", "Rename 3D Scene", r#"{"uuid":str?,"name":str,"revision":n?}"#, rename),
        c("scene3d.removeScene", "Remove 3D Scene", r#"{"uuid":str,"revision":n?}"#, remove),
    ]
}

fn name_p<'a>(cmd: &str, p: &'a Value) -> Result<Option<&'a str>> {
    match str_p(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if n.len() > 4096 => Err(bad(cmd, "`name` is too long")),
        n => Ok(n),
    }
}

fn known(s: &Session, cmd: &str, p: &Value) -> Result<String> {
    let uuid = str_p(p, "uuid").ok_or_else(|| bad(cmd, "need `uuid`"))?;
    if !s.project.scene3d.scenes.iter().any(|x| x.uuid == uuid) {
        return Err(bad(cmd, "unknown scene"));
    }
    Ok(uuid.to_string())
}

/// A project with one scene has no list yet: gives the open scene its entry.
fn list_open_scene(scene: &mut Scene3d) {
    if scene.scenes.is_empty() {
        scene.active_scene = uuid::Uuid::now_v7().to_string();
        scene.scenes.push(StoredScene { uuid: scene.active_scene.clone(), name: "Scene 1".to_string(), ..StoredScene::default() });
    }
}

/// Adds an empty scene and opens it.
fn add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.addScene";
    check_revision(s, C, p)?;
    let have = s.project.scene3d.scenes.len().max(1);
    if have >= MAX_SCENES {
        return Err(bad(C, "too many scenes"));
    }
    let name = name_p(C, p)?.map_or_else(|| format!("Scene {}", have.saturating_add(1)), str::to_string);
    let uuid = uuid::Uuid::now_v7().to_string();
    s.edit("Add 3D Scene", |proj, _| {
        list_open_scene(&mut proj.scene3d);
        proj.scene3d.scenes.push(StoredScene { uuid: uuid.clone(), name, ..StoredScene::default() });
        proj.scene3d.open_scene(&uuid);
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

fn open(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.openScene";
    check_revision(s, C, p)?;
    let uuid = known(s, C, p)?;
    if s.project.scene3d.active_scene != uuid {
        s.edit("Open 3D Scene", |proj, _| {
            proj.scene3d.open_scene(&uuid);
            bump_scene(proj);
            Ok(())
        })?;
    }
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

/// Without `uuid` renames the open scene.
fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.renameScene";
    check_revision(s, C, p)?;
    let name = name_p(C, p)?.ok_or_else(|| bad(C, "need `name`"))?.to_string();
    let uuid = match str_p(p, "uuid").filter(|u| !u.is_empty()) {
        Some(_) => Some(known(s, C, p)?),
        None => None,
    };
    s.edit("Rename 3D Scene", |proj, _| {
        list_open_scene(&mut proj.scene3d);
        let uuid = uuid.unwrap_or_else(|| proj.scene3d.active_scene.clone());
        if let Some(x) = proj.scene3d.scenes.iter_mut().find(|x| x.uuid == uuid) {
            x.name = name;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"revision": s.project.scene3d.revision}))
}

/// The last scene cannot be removed. Removing the open one opens its neighbour.
fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.removeScene";
    check_revision(s, C, p)?;
    let uuid = known(s, C, p)?;
    if s.project.scene3d.scenes.len() < 2 {
        return Err(bad(C, "the last scene cannot be removed"));
    }
    s.edit("Remove 3D Scene", |proj, _| {
        let scene = &mut proj.scene3d;
        if scene.active_scene == uuid {
            let at = scene.scenes.iter().position(|x| x.uuid == uuid).unwrap_or(0);
            let next = scene.scenes.get(at.saturating_add(1)).or_else(|| scene.scenes.get(at.saturating_sub(1))).map(|x| x.uuid.clone());
            if let Some(next) = next {
                scene.open_scene(&next);
            }
        }
        scene.scenes.retain(|x| x.uuid != uuid);
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"uuid": uuid, "revision": s.project.scene3d.revision}))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Session;

    fn run(s: &mut Session, id: &str, p: Value) -> Value {
        s.execute(id, p).unwrap()
    }

    fn names(s: &Session) -> Vec<String> {
        s.project.scene3d.nodes.iter().map(|n| n.name.clone()).collect()
    }

    #[test]
    fn scenes_keep_their_own_content_through_switching_saving_and_undo() {
        let mut s = Session::default();
        run(&mut s, "scene3d.addNode", json!({"name": "Table"}));
        let second = run(&mut s, "scene3d.addScene", json!({}))["uuid"].clone();
        assert!(names(&s).is_empty());
        run(&mut s, "scene3d.addNode", json!({"name": "Chair"}));
        let first = json!(s.project.scene3d.scenes[0].uuid);
        run(&mut s, "scene3d.openScene", json!({"uuid": first}));
        assert_eq!(names(&s), ["Table"]);
        run(&mut s, "scene3d.renameScene", json!({"uuid": second, "name": "Kitchen"}));
        assert_eq!(s.project.scene3d.scenes[1].name, "Kitchen");

        let text = serde_json::to_string(&s.project.scene3d).unwrap();
        let mut back: cfa4_project::scene3d::Scene3d = serde_json::from_str(&text).unwrap();
        assert_eq!(back.sanitize(), 0);
        assert_eq!(back, s.project.scene3d);

        run(&mut s, "scene3d.removeScene", json!({"uuid": first}));
        assert_eq!(names(&s), ["Chair"]);
        assert!(s.execute("scene3d.removeScene", json!({"uuid": second})).is_err());
        assert!(s.execute("scene3d.openScene", json!({"uuid": first})).is_err());
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(names(&s), ["Table"]);
    }

    #[test]
    fn a_damaged_list_keeps_the_open_content() {
        let mut s = Session::default();
        run(&mut s, "scene3d.addNode", json!({"name": "Table"}));
        run(&mut s, "scene3d.addScene", json!({}));
        run(&mut s, "scene3d.addNode", json!({"name": "Chair"}));
        let mut scene = s.project.scene3d.clone();
        scene.active_scene = "gone".to_string();
        scene.sanitize();
        assert_eq!(scene.scenes.len(), 3);
        assert!(scene.open_scene(&scene.scenes[1].uuid.clone()));
        assert!(scene.open_scene(&scene.scenes[0].uuid.clone()));
        assert_eq!(scene.nodes[0].name, "Chair");
    }
}
