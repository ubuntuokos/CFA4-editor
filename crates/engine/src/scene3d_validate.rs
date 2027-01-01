//! `scene3d.validate` (CFA4-ANATOMICAL-INTELLIGENCE-001): the technical check of a 3D character
//! asset (AN-1) and the optional humanoid profile (AN-3). The check is read-only;
//! `scene3d.setHumanoid` stores the profile's settings in the project, never in the asset file.

use cfa4_model3d::{HUMANOID_BONES, Humanoid, Limits, validate_file, validate_humanoid};
use cfa4_project::scene3d::{HumanoidSettings, Scene3dAsset};
use serde_json::{Value, json};
use std::path::Path;

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{Result, Session};

const C: &str = "scene3d.validate";

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        c(C, "Validate 3D Asset", r#"{"id":n,"profile":"technical"|"humanoid"?}"#, validate, false),
        c(
            "scene3d.setHumanoid",
            "Set 3D Humanoid Check",
            r#"{"id":n,"roles":{role:n|null}?,"forward":[x,y,z]|null?,"symmetryPercent":n|null?,"bendDegrees":n|null?}"#,
            set_humanoid,
            true,
        ),
    ]
}

/// The stored settings laid over the check's defaults.
fn profile_of(a: &Scene3dAsset) -> Humanoid {
    let mut h = Humanoid::default();
    if let Some(s) = &a.humanoid {
        h.roles = s.roles.iter().filter_map(|(k, v)| Some((k.clone(), usize::try_from(*v).ok()?))).collect();
        h.forward = s.forward.unwrap_or(h.forward);
        h.symmetry = s.symmetry_percent.map_or(h.symmetry, |p| p / 100.0);
        h.bent_degrees = s.bend_degrees.unwrap_or(h.bent_degrees);
    }
    h
}

fn set_humanoid(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setHumanoid";
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    let a = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?;
    let mut h = a.humanoid.clone().unwrap_or_default();
    if let Some(roles) = p.get("roles") {
        let roles = roles.as_object().ok_or_else(|| bad(C, "`roles` is an object"))?;
        for (role, node) in roles {
            if !HUMANOID_BONES.contains(&role.as_str()) {
                return Err(bad(C, format!("unknown bone role `{role}`")));
            }
            if node.is_null() {
                h.roles.remove(role);
                continue;
            }
            let n = node.as_u64().filter(|&n| n < a.summary.nodes).ok_or_else(|| bad(C, format!("`{role}` needs a node below {}", a.summary.nodes)))?;
            h.roles.insert(role.clone(), n);
        }
    }
    let number = |key: &str, old: Option<f64>, max: f64| match p.get(key) {
        None => Ok(old),
        Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| (0.0..=max).contains(x)).map(Some).ok_or_else(|| bad(C, format!("`{key}` is 0 to {max}"))),
    };
    h.symmetry_percent = number("symmetryPercent", h.symmetry_percent, 100.0)?;
    h.bend_degrees = number("bendDegrees", h.bend_degrees, 180.0)?;
    match p.get("forward") {
        None => {}
        Some(Value::Null) => h.forward = None,
        Some(v) => {
            let f: [f64; 3] = serde_json::from_value(v.clone()).map_err(|_| bad(C, "`forward` is three numbers"))?;
            if !f.iter().all(|x| x.is_finite()) || f.iter().all(|x| x.abs() < 1e-9) {
                return Err(bad(C, "`forward` is a direction"));
            }
            h.forward = Some(f);
        }
    }
    let new = (h != HumanoidSettings::default()).then_some(h);
    if new == a.humanoid {
        return Ok(json!({"id": id}));
    }
    crate::scene3d::check_revision(s, C, p)?;
    s.edit("Set 3D Humanoid Check", |proj, _| {
        if let Some(a) = proj.scene3d.get_mut(id) {
            a.humanoid = new;
        }
        crate::scene3d::bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"id": id}))
}

fn validate(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    let humanoid = match str_p(p, "profile") {
        None | Some("technical") => false,
        Some("humanoid") => true,
        Some(other) => return Err(bad(C, format!("unknown profile `{other}`"))),
    };
    let a = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?;
    let doc = s.path.as_deref().map(Path::new);
    let path = crate::doc_path::resolve(&a.path, doc).map_err(|e| bad(C, e.to_string()))?;
    let path = Path::new(&path);
    let limits = Limits::default();
    let v = if humanoid { validate_humanoid(path, &limits, &profile_of(a)) } else { validate_file(path, &limits) };
    let v = v.map_err(|e| bad(C, e.to_string()))?;
    // the saved report is these bytes: same input, same file
    let text = serde_json::to_string_pretty(&v.report).map_err(|e| bad(C, e.to_string()))?;
    Ok(json!({
        "id": id,
        "changed": v.report.asset_sha256 != a.sha256,
        "report": v.report,
        "reportText": text + "\n",
        "joints": v.joints,
        "nodes": v.nodes,
        "humanoid": a.humanoid,
        "bones": HUMANOID_BONES,
    }))
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use serde_json::json;

    const GLTF: &str = r#"{"asset":{"version":"2.0"},"nodes":[{"name":"root","children":[1]},{"name":"bone"}],
        "skins":[{"joints":[0,1]}]}"#;

    #[test]
    fn humanoid_settings_are_stored_in_the_project_and_undone() {
        let d = std::env::temp_dir().join(format!("cfa4-scene3d-humanoid-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("a.gltf");
        std::fs::write(&file, GLTF).unwrap();
        let mut s = Session::default();
        let id = s.execute("scene3d.import", json!({"path": file.to_string_lossy()})).unwrap()["id"].as_u64().unwrap();
        s.execute("scene3d.setHumanoid", json!({"id": id, "roles": {"head": 1}, "forward": [0, 0, -1], "bendDegrees": 20})).unwrap();
        let r = s.execute("scene3d.validate", json!({"id": id, "profile": "humanoid"})).unwrap();
        assert_eq!(r["report"]["roles"], json!([["head", 1]]));
        assert_eq!(r["report"]["thresholds"], json!([0.05, 20.0]));
        assert_eq!(r["nodes"], json!(["root", "bone"]));
        assert_eq!(r["humanoid"]["roles"]["head"], 1);
        for wrong in [json!({"roles": {"tail": 0}}), json!({"roles": {"head": 2}}), json!({"symmetryPercent": -1}), json!({"forward": [0, 0, 0]})] {
            let mut p = wrong.clone();
            p["id"] = json!(id);
            assert!(s.execute("scene3d.setHumanoid", p).is_err(), "{wrong}");
        }
        s.execute("edit.undo", json!({})).unwrap();
        assert!(s.project.scene3d.get(id).unwrap().humanoid.is_none());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), GLTF);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn validate_reports_and_changes_nothing() {
        let d = std::env::temp_dir().join(format!("cfa4-scene3d-validate-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("a.gltf");
        std::fs::write(&file, GLTF).unwrap();
        let mut s = Session::default();
        let id = s.execute("scene3d.import", json!({"path": file.to_string_lossy()})).unwrap()["id"].as_u64().unwrap();
        let before = serde_json::to_string(&s.project.scene3d).unwrap();
        let r = s.execute("scene3d.validate", json!({"id": id})).unwrap();
        assert_eq!(r["changed"], false);
        assert_eq!(r["joints"][1]["parent"], 0);
        assert_eq!(r["report"]["profile"], "technical");
        assert_eq!(s.execute("scene3d.validate", json!({"id": id})).unwrap()["reportText"], r["reportText"]);
        assert_eq!(serde_json::to_string(&s.project.scene3d).unwrap(), before);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), GLTF);
        assert!(s.execute("scene3d.validate", json!({"id": id, "profile": "medical"})).is_err());
        assert!(s.execute("scene3d.validate", json!({"id": 999})).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
