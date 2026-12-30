//! `scene3d.validate` (CFA4-ANATOMICAL-INTELLIGENCE-001, AN-1): the technical check of a 3D
//! character asset. Read-only: it changes neither the asset file nor the project.

use cfa4_model3d::{Limits, validate_file};
use serde_json::{Value, json};
use std::path::Path;

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{Result, Session};

const C: &str = "scene3d.validate";

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: C,
        label: "Validate 3D Asset",
        menu: &[],
        shortcut: None,
        params: r#"{"id":n,"profile":"technical"?}"#,
        enabled: always,
        run: validate,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

fn validate(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    if str_p(p, "profile").is_some_and(|v| v != "technical") {
        return Err(bad(C, "the only profile is `technical`"));
    }
    let a = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?;
    let doc = s.path.as_deref().map(Path::new);
    let path = crate::doc_path::resolve(&a.path, doc).map_err(|e| bad(C, e.to_string()))?;
    let v = validate_file(Path::new(&path), &Limits::default()).map_err(|e| bad(C, e.to_string()))?;
    // the saved report is these bytes: same input, same file
    let text = serde_json::to_string_pretty(&v.report).map_err(|e| bad(C, e.to_string()))?;
    Ok(json!({
        "id": id,
        "changed": v.report.asset_sha256 != a.sha256,
        "report": v.report,
        "reportText": text + "\n",
        "joints": v.joints,
    }))
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use serde_json::json;

    const GLTF: &str = r#"{"asset":{"version":"2.0"},"nodes":[{"name":"root","children":[1]},{"name":"bone"}],
        "skins":[{"joints":[0,1]}]}"#;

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
        assert!(s.execute("scene3d.validate", json!({"id": id, "profile": "humanoid"})).is_err());
        assert!(s.execute("scene3d.validate", json!({"id": 999})).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
